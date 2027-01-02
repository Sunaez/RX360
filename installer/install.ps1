# Lets RX360 itself install the newest Xenia, PCSX2 or RPCS3 from its question, starts what it installed, and sees what
# Microsoft Defender makes of it. Or lets an installed RX360 update itself to the newest release. It is part of
# .github/workflows/build.yml when that is started by hand. It presses keys for whatever is in front and installs programs, so do
# not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [string] $Msi, [Parameter(Mandatory)] [ValidateSet('xbox', 'ps2', 'ps3', 'update')] [string] $What, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
$right, $down, $enter = 0x27, 0x28, 0x0D
# The keys go from the settings to the question, as in the test a_few_keys_lead_to_it_in_the_settings.
$it = @{
    xbox   = @{ Folder = 'xenia'; File = 'xenia_canary.exe'; Kept = 'xbox.json'; Ask = $down, $right, $enter, $down, $enter }
    ps2    = @{ Folder = 'pcsx2'; File = 'pcsx2-qt.exe'; Kept = 'ps2.json'; Ask = $down, $right, $right, $enter, $down, $enter }
    ps3    = @{ Folder = 'rpcs3'; File = 'rpcs3.exe'; Kept = 'ps3.json'; Ask = $down, $right, $right, $right, $enter, $down, $enter }
    update = @{ Ask = @() }
}[$What]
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
    $b.Save((Join-Path (Resolve-Path $Pictures) "$What-$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Front-Name { (Get-Process -Id ([Keys]::Front()) -ErrorAction Ignore).ProcessName }
function Say([string] $text) { Write-Host "::notice title=$What`::$text" }

$home360 = "$env:APPDATA\RX360"
$log = "$home360\logs\rx360.log"
# GitHub turns off most of Defender on these machines. What it makes of this is what matters here. It sends no files.
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -ErrorAction Continue
Get-MpPreference | Select-Object -ExpandProperty ExclusionPath -ErrorAction Ignore | ForEach-Object { Remove-MpPreference -ExclusionPath $_ -ErrorAction Continue }
for ($i = 0; $i -lt 30 -and -not (Get-MpComputerStatus).RealTimeProtectionEnabled; $i++) { Start-Sleep 1 }
$defender = Get-MpComputerStatus
Say "Defender looks at files: $($defender.RealTimeProtectionEnabled), watches what programs do: $($defender.BehaviorMonitorEnabled)"
$exe = (Resolve-Path $New).Path
function Version { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction Ignore | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'RX360' } | Select-Object -First 1).DisplayVersion }
if ($What -eq 'update') {
    # Only an installed copy updates itself.
    $p = Start-Process msiexec '/i', "`"$((Resolve-Path $Msi).Path)`"", '/qn', '/norestart' -Wait -PassThru
    $exe = "$env:LOCALAPPDATA\Programs\RX360\rx360.exe"
    $before = Version
    Say "Installed $before, which gave $($p.ExitCode)"
    $newest = (Invoke-WebRequest 'https://github.com/Sunaez/RX360/releases/latest').BaseResponse.RequestMessage.RequestUri.Segments[-1].TrimStart('v')
    if ([version] $newest -le [version] $before) { throw "The newest release is $newest, so this $before has nothing to update to, and this shows nothing" }
}
$null = New-Item -ItemType Directory -Force $home360
@{ start_section = 'settings'; check_updates = ($What -eq 'update') } | ConvertTo-Json | Set-Content "$home360\settings.json"
$rx = Start-Process $exe '--debug' -PassThru
$program = $null
try {
    $began = Get-Date
    # Until the opening is over, only Enter and Back do something.
    while (-not ((Test-Path $log) -and (Select-String 'the buttons work now' $log -Quiet)) -and ((Get-Date) - $began).TotalSeconds -lt 60 -and -not $rx.HasExited) { Start-Sleep -Milliseconds 200 }
    Start-Sleep 8
    foreach ($key in $it.Ask) { [Keys]::Press($key); Start-Sleep 1 }
    # It looks for one on this PC first.
    Start-Sleep 8
    Save-Screen '1-question'
    if ([Keys]::Front() -ne $rx.Id) { throw "$(Front-Name) is in front" }
    [Keys]::Press($enter)
    $start = Get-Date
    Start-Sleep 2
    Save-Screen '2-getting'
    if ($What -eq 'update') {
        while ((-not (Version) -or (Version) -eq $before) -and ((Get-Date) - $start).TotalSeconds -lt 180) { Start-Sleep 1 }
        Say "Now $(Version) is installed, after $([int]((Get-Date) - $start).TotalSeconds) seconds"
        Start-Sleep 15
        Save-Screen '3-updated'
        if (-not (Version) -or (Version) -eq $before) { throw 'It was not updated' }
        Say "The program says it is $((Get-Item $exe).VersionInfo.ProductVersion)"
        $again = @(Get-Process rx360 -ErrorAction Ignore | Where-Object Id -ne $rx.Id)
        Say "The old one is closed: $($rx.HasExited), and the new one runs: $($again.Count)"
        if (-not $rx.HasExited -or $again.Count -ne 1) { throw 'The new one was not opened in place of the old one' }
    } else {
        $done = { if (Test-Path "$home360\$($it.Kept)") { (Get-Content -Raw "$home360\$($it.Kept)" | ConvertFrom-Json).build } }
        while (-not (& $done) -and ((Get-Date) - $start).TotalSeconds -lt 180 -and -not $rx.HasExited) { Start-Sleep 1 }
        $build = & $done
        Say "RX360 uses $build after $([int]((Get-Date) - $start).TotalSeconds) seconds"
        Start-Sleep 5
        Save-Screen '3-ready'
        $file = "$home360\$($it.Folder)\builds\$build\$($it.File)"
        if (-not $build -or -not (Test-Path $file)) { throw 'It was not installed' }
        $program = Start-Process $file -WorkingDirectory (Split-Path $file) -PassThru
        Start-Sleep 15
        Save-Screen '4-started'
        Say "$($it.File) started: $(-not $program.HasExited), window: $((Get-Process -Id $program.Id -ErrorAction Ignore).MainWindowTitle)"
        if ($program.HasExited) { throw "$($it.File) stopped with code $($program.ExitCode)" }
    }
    # Defender found something up to half a minute after an installer.
    Start-Sleep 60
    if ($What -ne 'update' -and $rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
    Say "RX360 is still there: $(Test-Path $exe)"
} finally {
    if (Test-Path $log) { Get-Content $log | Select-Object -Last 60 | ForEach-Object { Write-Host $_ } }
    $threats = @(Get-MpThreatDetection -ErrorAction Ignore)
    Say "Defender found: $($threats.Count)"
    $threats | ForEach-Object { Say "$((Get-MpThreat -ThreatID $_.ThreatID -ErrorAction Ignore).ThreatName) in $($_.Resources) at $($_.InitialDetectionTime)" }
    if ($program -and -not $program.HasExited) { $program | Stop-Process -Force }
    Get-Process rx360 -ErrorAction Ignore | Stop-Process -Force
}
if ($threats) { throw 'Microsoft Defender found something' }
