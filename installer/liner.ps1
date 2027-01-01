# Gets Liner from its tile in Music and installs it, as part of .github/workflows/build.yml when that is started by
# hand. It presses keys for whatever is in front and installs a program, so do not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Keys {
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    public static int W { get { return GetSystemMetrics(0); } }
    public static int H { get { return GetSystemMetrics(1); } }
    public static uint Front() { uint pid; GetWindowThreadProcessId(GetForegroundWindow(), out pid); return pid; }
    public static void Press(byte key) { keybd_event(key, 0, 0, UIntPtr.Zero); Thread.Sleep(60); keybd_event(key, 0, 2, UIntPtr.Zero); }
}
'@
function Save-Screen([string] $name) {
    $b = [Drawing.Bitmap]::new([Keys]::W, [Keys]::H)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save((Join-Path (Resolve-Path $Pictures) "liner-$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Front-Name { (Get-Process -Id ([Keys]::Front()) -ErrorAction Ignore).ProcessName }
function Find-Liner {
    Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction Ignore |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -match '^Liner( \d|$)' } | Select-Object -First 1
}
function Say([string] $text) { Write-Host "::notice title=Liner::$text" }

$home360 = "$env:APPDATA\RX360"
$log = "$home360\logs\rx360.log"
# GitHub turns off most of Defender on these machines. What it makes of this is what matters here. It sends no files.
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -ErrorAction Continue
Get-MpPreference | Select-Object -ExpandProperty ExclusionPath -ErrorAction Ignore | ForEach-Object { Remove-MpPreference -ExclusionPath $_ -ErrorAction Continue }
for ($i = 0; $i -lt 30 -and -not (Get-MpComputerStatus).RealTimeProtectionEnabled; $i++) { Start-Sleep 1 }
$defender = Get-MpComputerStatus -ErrorAction Ignore
Say "Defender is on: $($defender.AntivirusEnabled), looks at files: $($defender.RealTimeProtectionEnabled), watches what programs do: $($defender.BehaviorMonitorEnabled), signatures of $($defender.AntivirusSignatureLastUpdated)"
if (Find-Liner) { throw 'Liner is installed already, so this shows nothing' }
# Starts the dashboard for somebody new and presses the tile. Returns its process.
function Start-Dashboard([int] $n) {
    if (Test-Path $home360) { Remove-Item $home360 -Recurse -Force }
    $null = New-Item -ItemType Directory -Force $home360
    # It opens on Music, with Spotify selected. Liner is to the right of it.
    '{"start_section": "music"}' | Set-Content "$home360\settings.json"
    # The pointer rests where Liner will be. That must not select anything.
    $null = [Keys]::SetCursorPos([Keys]::W / 2, [Keys]::H / 2)
    $rx = Start-Process (Resolve-Path $New).Path '--debug' -PassThru
    $began = Get-Date
    while ([Keys]::Front() -ne $rx.Id -and ((Get-Date) - $began).TotalSeconds -lt 60 -and -not $rx.HasExited) { Start-Sleep -Milliseconds 200 }
    $took = [Math]::Round(((Get-Date) - $began).TotalSeconds, 1)
    # Until the opening is over, only Enter and Back do something.
    while (-not (Select-String 'the buttons work now' $log -Quiet -ErrorAction Ignore) -and ((Get-Date) - $began).TotalSeconds -lt 60 -and -not $rx.HasExited) { Start-Sleep -Milliseconds 200 }
    $works = [Math]::Round(((Get-Date) - $began).TotalSeconds, 1)
    Start-Sleep 1
    $front = @(Front-Name)
    [Keys]::Press(0x27) # Right
    Start-Sleep 1
    Save-Screen "$n-music"
    $front += Front-Name
    [Keys]::Press(0x0D)
    Start-Sleep 2
    Save-Screen "$n-question"
    $opened = @(Get-Content $log -ErrorAction Ignore | Where-Object { $_ -match '"opening something"' }).Count
    $site = Get-CimInstance Win32_Process -Filter "Name = 'msedge.exe'" | ForEach-Object { if ($_.CommandLine -match 'https://[a-z.]+') { $Matches[0] } } | Select-Object -First 1
    Say "Start $n`: in front after $took seconds and ready after $works, then $($front -join ' and ') got the keys, and it opened $opened things $site"
    if ($opened) { $script:wrong += "start $n" }
    # A browser that was opened would be in front at the next one.
    Get-Process msedge -ErrorAction Ignore | Stop-Process -Force -ErrorAction Ignore
    $rx
}

$wrong = @()
$rx = $null
try {
    foreach ($n in 1, 2, 3) {
        $rx = Start-Dashboard $n
        $rx | Stop-Process -Force
        $rx.WaitForExit()
    }
    $rx = Start-Dashboard 4
    if ($wrong) { throw "Something else was opened at $($wrong -join ' and ')" }
    [Keys]::Press(0x0D)
    $start = Get-Date
    Start-Sleep 2
    Save-Screen 'getting'
    while (-not (Get-Process liner -ErrorAction Ignore) -and ((Get-Date) - $start).TotalSeconds -lt 240 -and -not $rx.HasExited) { Start-Sleep 1 }
    Say "It took $([int]((Get-Date) - $start).TotalSeconds) seconds"
    Start-Sleep 12
    Save-Screen 'installed'
    $found = Find-Liner
    Say "Installed: $($found.DisplayName), for this user only: $($found.PSPath -match 'HKEY_CURRENT_USER'), icon $($found.DisplayIcon)"
    Say "Listed in the Start menu as: $((Get-StartApps | Where-Object Name -eq 'Liner').AppID)"
    Say "Runs: $(@(Get-Process liner -ErrorAction Ignore).Count) processes, and in front is $(Front-Name)"
    Say "What was downloaded is still there: $(Test-Path "$home360\liner")"
    if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
    if (-not $found) { throw 'Liner was not installed' }
    if (-not (Get-Process liner -ErrorAction Ignore)) { throw 'Liner was not opened' }
} finally {
    if (Test-Path $log) { Get-Content $log | Where-Object { $_ -match ' (liner|play|focus) ' } | ForEach-Object { Write-Host $_ } }
    $threats = @(Get-MpThreatDetection -ErrorAction Ignore)
    Say "Defender found: $($threats.Count)"
    $threats | Format-List | Out-String | Write-Host
    if ($rx -and -not $rx.HasExited) { $rx | Stop-Process -Force }
    Get-Process liner -ErrorAction Ignore | Stop-Process -Force
}
if ($threats) { throw 'Microsoft Defender found something' }
