# Looks whether RX360 takes the controllers only while it is in front, as part of .github/workflows/build.yml.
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
    public static int W { get { return GetSystemMetrics(0); } }
    public static int H { get { return GetSystemMetrics(1); } }
    public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
    public static void Press(params byte[] keys) {
        foreach (var k in keys) keybd_event(k, 0, 0, UIntPtr.Zero);
        Thread.Sleep(60);
        for (int i = keys.Length; i-- > 0;) keybd_event(keys[i], 0, 2, UIntPtr.Zero);
    }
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

$rx = Start-Process (Resolve-Path $New).Path '--debug' -PassThru
Start-Sleep 6
$other = $null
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
    [Focus]::Press(0x0D) # The first row goes back to it.
    Start-Sleep 3
    Save-Screen '2-back'
    Assert-Pads 'After going back to the other program' $false
    [Focus]::Press(0x11, 0x12, 0x47)
    Start-Sleep 3
    [Focus]::Press(0x46) # F is Y, which goes home.
    Start-Sleep 3
    Save-Screen '3-home'
    Assert-Pads 'Back on the dashboard' $true
    if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
    if (-not (Read-Log | Where-Object { $_ -match 'it was not as it was said to be' })) { $wrong.Add('The wrong message was not noticed') }
} finally {
    Read-Log | Where-Object { $_ -match ' (input|focus|guide) ' } | ForEach-Object { Write-Host $_ }
    $rx, $other | Where-Object { $_ -and -not $_.HasExited } | Stop-Process -Force
    Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
}
if ($wrong) { throw "The controllers were not where they should be. $($wrong -join '. ')" }
