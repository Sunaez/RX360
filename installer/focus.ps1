# Looks whether RX360 takes the controllers only while it is in front, and whether every press of the button for the
# Guide counts, as part of .github/workflows/build.yml.
# There is no controller on that machine, but with --debug RX360 writes down whenever it has them or not. It
# presses keys for whatever is in front, so do not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Focus {
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    public static int W { get { return GetSystemMetrics(0); } }
    public static int H { get { return GetSystemMetrics(1); } }
    public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
    public static void Press(params byte[] keys) {
        foreach (var k in keys) keybd_event(k, 0, 0, UIntPtr.Zero);
        Thread.Sleep(60);
        for (int i = keys.Length; i-- > 0;) keybd_event(keys[i], 0, 2, UIntPtr.Zero);
    }
    public static void Down(byte key) { keybd_event(key, 0, 0, UIntPtr.Zero); }
    public static void Up(byte key) { keybd_event(key, 0, 2, UIntPtr.Zero); }
    // Over the whole screen, as a game or a film is. It stays where it is among the others.
    public static void Fill(IntPtr w) { SetWindowPos(w, IntPtr.Zero, 0, 0, W, H, 0x0014); }
    public static void Close(IntPtr w) { SendMessage(w, 0x0010, IntPtr.Zero, IntPtr.Zero); } // WM_CLOSE
    // Tell a window that it is active and has the keyboard, though it is behind another one
    public static void Mislead(IntPtr w) {
        SendMessage(w, 0x0086, (IntPtr)1, IntPtr.Zero); // WM_NCACTIVATE
        SendMessage(w, 0x0007, IntPtr.Zero, IntPtr.Zero); // WM_SETFOCUS
    }
}
'@

$log = "$env:APPDATA\RX360\logs\rx360.log"
Remove-Item $log -ErrorAction Ignore
function Save-Screen([string] $name) {
    $b = [Drawing.Bitmap]::new([Focus]::W, [Focus]::H)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save((Join-Path (Resolve-Path $Pictures) "focus-$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Read-Log { if (Test-Path $log) { @(Get-Content $log) } else { @() } }
$wrong = [System.Collections.Generic.List[string]]::new()
function Assert-Pads([string] $when, [bool] $ours) {
    $last = Read-Log | Where-Object { $_ -match ' has the controllers"' } | Select-Object -Last 1
    $is = if (-not $last) { 'nothing was written down' } elseif ($last -match '"RX360 has') { 'RX360' } else { 'the other program' }
    $good = $is -eq $(if ($ours) { 'RX360' } else { 'the other program' })
    $front = (Get-Process -Id ([Focus]::Front()) -ErrorAction Ignore).ProcessName
    Write-Host "::notice title=Controllers::$when`: $is ($front is in front)"
    if (-not $good) { $wrong.Add("$when`: $is") }
}

function Assert-Front([string] $when, [string] $name) {
    $front = (Get-Process -Id ([Focus]::Front()) -ErrorAction Ignore).ProcessName
    Write-Host "::notice title=In front::$when`: $front"
    if ($front -ne $name) { $wrong.Add("$when`: $front is in front, not $name") }
}

# With this, closing the dashboard hides it, and RX360 waits for the button of the Guide.
$null = New-Item -ItemType Directory -Force "$env:APPDATA\RX360"
@{ startup = $true; check_updates = $false } | ConvertTo-Json | Set-Content "$env:APPDATA\RX360\settings.json"
$rx = Start-Process (Resolve-Path $New).Path '--debug' -PassThru
Start-Sleep 6
$other = $over = $null
try {
    Assert-Pads 'With the dashboard in front' $true
    $rx.Refresh()
    $window = $rx.MainWindowHandle
    $other = Start-Process notepad -PassThru
    Start-Sleep 3
    Assert-Pads 'With another program in front' $false
    [Focus]::Mislead($window)
    Start-Sleep 2
    Assert-Pads 'When told wrongly that the dashboard is in front' $false
    [Focus]::Press(0x11, 0x12, 0x47) # Ctrl + Alt + G
    Start-Sleep 3
    Save-Screen '1-guide'
    Assert-Pads 'With the Guide over the other program' $true
    # The first row goes back to it, but not before the key is up. The other program would take it for its own.
    [Focus]::Down(0x0D)
    Start-Sleep -Milliseconds 1200
    Assert-Front 'While the key that goes back is down' 'rx360'
    [Focus]::Up(0x0D)
    Start-Sleep -Milliseconds 700
    Assert-Front 'Once it is up' 'notepad'
    Start-Sleep 2
    Save-Screen '2-back'
    Assert-Pads 'After going back to the other program' $false
    [Focus]::Press(0x11, 0x12, 0x47)
    Start-Sleep 3
    [Focus]::Press(0x46) # F is Y, which goes home.
    Start-Sleep 3
    Save-Screen '3-home'
    Assert-Pads 'Back on the dashboard' $true
    # One program over the whole dashboard, and another that is in use over that one.
    Stop-Process $other -Force
    $other = Start-Process notepad -PassThru
    Start-Sleep 3
    $other.Refresh()
    [Focus]::Fill($other.MainWindowHandle)
    Start-Sleep 1
    [Focus]::Press(0x11, 0x12, 0x47)
    Start-Sleep 3
    [Focus]::Press(0x1B) # Escape is B.
    Start-Sleep 3
    Assert-Front 'Back from the Guide, with one program open' 'notepad'
    $over = Start-Process charmap -PassThru
    Start-Sleep 3
    [Focus]::Press(0x11, 0x12, 0x47)
    Start-Sleep 3
    Save-Screen '4-two'
    Assert-Pads 'With the Guide over two programs' $true
    $covered = Read-Log | Where-Object { $_ -match '"it opens"' } | Select-Object -Last 1
    if ($covered -notmatch 'dashboard_covered=true') { $wrong.Add("The dashboard was not covered, so this shows nothing: $covered") }
    [Focus]::Press(0x1B)
    Start-Sleep 3
    Assert-Front 'Back from the Guide, with another program over that one' 'charmap'
    Assert-Pads 'After going back to the second program' $false
    # However fast the button for the Guide is pressed, every press opens or closes it. All are odd numbers.
    $open = $false
    foreach ($case in @(9, 40), @(11, 40), @(7, 120), @(9, 120), @(5, 250), @(7, 250), @(5, 400), @(3, 400)) {
        $times, $pause = $case
        foreach ($i in 1..$times) { [Focus]::Press(0x11, 0x12, 0x47); Start-Sleep -Milliseconds $pause }
        Start-Sleep 2
        $open = -not $open
        $when = "After $times presses, one every $($pause + 60) ms, the Guide is $(if ($open) { 'open' } else { 'closed' })"
        Assert-Front $when $(if ($open) { 'rx360' } else { 'charmap' })
        Assert-Pads $when $open
    }
    # Exit the dashboard with no other window open, so that there is none for Windows to give the keyboard to.
    $other, $over | Where-Object { -not $_.HasExited } | Stop-Process -Force
    Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
    (New-Object -ComObject Shell.Application).MinimizeAll()
    Start-Sleep 2
    [Focus]::Press(0x11, 0x12, 0x47)
    Start-Sleep 3
    [Focus]::Press(0x46)
    Start-Sleep 3
    Assert-Pads 'On the dashboard, with nothing else open' $true
    [Focus]::Close($window) # As its X does, which hides it like Exit Dashboard
    Start-Sleep 5
    Save-Screen '5-exit'
    $hidden = Read-Log | Where-Object { $_ -match '"the dashboard is hidden"' } | Select-Object -Last 1
    Write-Host "::notice title=Exit::$hidden"
    if (-not $hidden) { $wrong.Add('The dashboard was not hidden') }
    Assert-Pads 'After leaving the dashboard with nothing else open' $false
    Assert-Front 'After leaving the dashboard with nothing else open' 'explorer'
    if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
    if (-not (Read-Log | Where-Object { $_ -match 'it was not as it was said to be' })) { $wrong.Add('The wrong message was not noticed') }
} finally {
    Read-Log | Where-Object { $_ -match ' (input|focus|guide) ' } | ForEach-Object { Write-Host $_ }
    $rx, $other, $over | Where-Object { $_ -and -not $_.HasExited } | Stop-Process -Force
    Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
}
if ($wrong) { throw "The controllers were not where they should be. $($wrong -join '. ')" }
