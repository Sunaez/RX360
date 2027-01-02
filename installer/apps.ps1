# Lets RX360 get and install Liner or VacuumTube from their tiles, or update VacuumTube, and sees what Microsoft Defender makes
# of it, as part of .github/workflows/build.yml when that is started by hand. It presses keys for whatever is in front and
# installs programs, so do not run it elsewhere. With -Gone the app is there when RX360 starts, and is uninstalled while it is
# open.
param([Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [ValidateSet('liner', 'youtube', 'update')] [string] $App, [switch] $Gone, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
$right, $down, $enter = 0x27, 0x28, 0x0D
# The section with its tile, the keys that lead to the question, and those that say yes.
$what = @{
    liner   = @{ Name = 'Liner'; Listed = '^Liner( \d|$)'; Section = 'music'; Ask = $right, $enter; Yes = @($enter) }
    youtube = @{ Name = 'VacuumTube'; Listed = '^VacuumTube'; Section = 'media'; Ask = @($enter); Yes = @($enter) }
    update  = @{ Name = 'VacuumTube'; Listed = '^VacuumTube'; Section = 'media'; Ask = @($enter); Yes = $down, $enter; Old = '2.1.0' }
}[$App]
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
    $b.Save((Join-Path (Resolve-Path $Pictures) "$App-$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Front-Name { (Get-Process -Id ([Keys]::Front()) -ErrorAction Ignore).ProcessName }
function Find-It {
    Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*' -ErrorAction Ignore |
        Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -match $what.Listed } | Select-Object -First 1
}
function Say([string] $text) { Write-Host "::notice title=$App`::$text" }

$home360 = "$env:APPDATA\RX360"
$log = "$home360\logs\rx360.log"
# GitHub turns off most of Defender on these machines. What it makes of this is what matters here. It sends no files.
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -ErrorAction Continue
Get-MpPreference | Select-Object -ExpandProperty ExclusionPath -ErrorAction Ignore | ForEach-Object { Remove-MpPreference -ExclusionPath $_ -ErrorAction Continue }
for ($i = 0; $i -lt 30 -and -not (Get-MpComputerStatus).RealTimeProtectionEnabled; $i++) { Start-Sleep 1 }
$defender = Get-MpComputerStatus -ErrorAction Ignore
Say "Defender is on: $($defender.AntivirusEnabled), looks at files: $($defender.RealTimeProtectionEnabled), watches what programs do: $($defender.BehaviorMonitorEnabled), signatures of $($defender.AntivirusSignatureLastUpdated)"
if (Find-It) { throw "$($what.Name) is installed already, so this shows nothing" }
if ($what.Old) {
    # An older version, as somebody would have it who installed it a while ago.
    $setup = "$env:RUNNER_TEMP\old-setup.exe"
    Invoke-WebRequest "https://github.com/shy1132/VacuumTube/releases/download/v$($what.Old)/VacuumTube-Setup.exe" -OutFile $setup
    Start-Process $setup '/S', '/currentuser' -Wait
    Say "Before: $((Find-It).DisplayName) $((Find-It).DisplayVersion)"
    if ((Find-It).DisplayVersion -ne $what.Old) { throw 'The old version was not installed' }
}
$null = New-Item -ItemType Directory -Force $home360
# A build says that it is 0.9.0, and the notice that there is a newer one would take the first key.
@{ start_section = $what.Section; check_updates = $false } | ConvertTo-Json | Set-Content "$home360\settings.json"
if ($Gone) {
    # Something by its name, that is listed the way Windows lists it.
    $dir = New-Item -ItemType Directory -Force "$env:TEMP\gone"
    $exe = "$dir\$($what.Name).exe"
    Copy-Item "$env:WINDIR\System32\where.exe" $exe
    $link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\$($what.Name).lnk"
    $key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\rx360-gone'
    $shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $shortcut.TargetPath = $exe
    $shortcut.Save()
    $null = New-Item -Force $key
    @{ DisplayName = "$($what.Name) 99.0.0"; DisplayVersion = '99.0.0'; DisplayIcon = "$exe,0" }.GetEnumerator() | ForEach-Object { Set-ItemProperty $key $_.Key $_.Value }
    # Windows takes a moment to list it.
    for ($i = 0; $i -lt 30 -and -not (Get-StartApps $what.Name); $i++) { Start-Sleep 1 }
    Say "Listed: $((Get-StartApps $what.Name).AppID)"
}
$rx = Start-Process (Resolve-Path $New).Path '--debug' -PassThru
try {
    $began = Get-Date
    # Until the opening is over, only Enter and Back do something.
    while (-not ((Test-Path $log) -and (Select-String 'the buttons work now' $log -Quiet)) -and ((Get-Date) - $began).TotalSeconds -lt 60 -and -not $rx.HasExited) { Start-Sleep -Milliseconds 200 }
    Say "Ready after $([int]((Get-Date) - $began).TotalSeconds) seconds"
    # It asks GitHub for the newest version at the start.
    Start-Sleep 5
    if ($Gone) { Remove-Item $link, $exe; Remove-Item $key }
    foreach ($press in $what.Ask) { Save-Screen "1-tile"; [Keys]::Press($press); Start-Sleep 2 }
    # Windows can take a while to say that something is gone.
    for ($i = 0; $Gone -and $i -lt 30 -and -not (Select-String 'it is not there any more' $log -Quiet); $i++) { Start-Sleep 1 }
    if ($Gone) { Say "Windows said so after $i seconds"; Start-Sleep 1 }
    Save-Screen '2-question'
    $opened = @(Get-Content $log | Where-Object { $_ -match '"opening something"' })
    if ($Gone) {
        # It was tried, and turned out to be gone.
        $missing = @(Get-Content $log | Where-Object { $_ -match '"it is not there any more"' })
        Say "Tried: $opened, and then: $missing"
        if ($opened.Count -ne 1 -or $missing.Count -ne 1) { throw 'RX360 did not take it for installed, so this shows nothing' }
        $opened = @()
    }
    if ($opened -or [Keys]::Front() -ne $rx.Id) {
        # Who started it, and when.
        $all = Get-CimInstance Win32_Process
        $it = $all | Where-Object ProcessId -eq ([Keys]::Front())
        for ($i = 0; $it -and $i -lt 4; $i++) {
            Say "In front: $($it.Name) since $($it.CreationDate.ToString('HH:mm:ss')), with $($it.CommandLine)"
            $it = $all | Where-Object ProcessId -eq $it.ParentProcessId
        }
        Say "RX360 is $($rx.Id) since $($rx.StartTime.ToString('HH:mm:ss')), and opened $($opened.Count)"
        Get-Content $log | Select-Object -Last 60 | ForEach-Object { Write-Host $_ }
        throw "Something was opened without a question, and $(Front-Name) is in front"
    }
    foreach ($key in $what.Yes) { [Keys]::Press($key); Start-Sleep 1 }
    $start = Get-Date
    Start-Sleep 2
    Save-Screen '3-getting'
    while (-not (Get-Process $what.Name -ErrorAction Ignore) -and ((Get-Date) - $start).TotalSeconds -lt 240 -and -not $rx.HasExited) { Start-Sleep 1 }
    Say "It took $([int]((Get-Date) - $start).TotalSeconds) seconds"
    Start-Sleep 12
    Save-Screen '4-opened'
    $found = Find-It
    Say "Installed: $($found.DisplayName) $($found.DisplayVersion), for this user only: $($found.PSPath -match 'HKEY_CURRENT_USER'), icon $($found.DisplayIcon)"
    Say "Listed in the Start menu as: $((Get-StartApps | Where-Object Name -eq $what.Name).AppID)"
    Say "Runs: $(@(Get-Process $what.Name -ErrorAction Ignore).Count) processes, and in front is $(Front-Name)"
    Say "What was downloaded is still there: $(Test-Path "$home360\liner", "$home360\youtube")"
    if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
    if (-not $found -or $found.DisplayVersion -eq $what.Old) { throw 'It was not installed' }
    if (-not (Get-Process $what.Name -ErrorAction Ignore)) { throw 'It was not opened' }
} finally {
    if (Test-Path $log) { Get-Content $log | Where-Object { $_ -match ' (liner|youtube|play|focus) ' } | ForEach-Object { Write-Host $_ } }
    $threats = @(Get-MpThreatDetection -ErrorAction Ignore)
    Say "Defender found: $($threats.Count)"
    $threats | ForEach-Object { Say "$((Get-MpThreat -ThreatID $_.ThreatID -ErrorAction Ignore).ThreatName) ($($_.ThreatID)) in $($_.Resources)" }
    $threats | Format-List | Out-String | Write-Host
    if ($rx -and -not $rx.HasExited) { $rx | Stop-Process -Force }
    Get-Process $what.Name -ErrorAction Ignore | Stop-Process -Force
}
if ($threats) { throw 'Microsoft Defender found something' }
