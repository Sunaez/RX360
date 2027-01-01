# Tries the installer on a real Windows, as part of .github/workflows/build.yml. It installs, changes and
# removes RX360 for the user it runs as, so do not run it where RX360 is in use.
param([Parameter(Mandatory)] [string] $Msi, [Parameter(Mandatory)] [string] $Next, [Parameter(Mandatory)] [string] $Again)
$ErrorActionPreference = 'Stop'
$Msi = (Resolve-Path $Msi).Path
$Next = (Resolve-Path $Next).Path
$Again = (Resolve-Path $Again).Path
$whole = (Get-FileHash (Join-Path (Split-Path $Msi) rx360.exe)).Hash
if (-not $env:CI) { throw 'This is for the build machine only' }

$program = "$env:LOCALAPPDATA\Programs\RX360\rx360.exe"
$start = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\RX360.lnk"
$desktop = "$([Environment]::GetFolderPath('Desktop'))\RX360.lnk"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$data = "$env:APPDATA\RX360"
$said = [System.Collections.Generic.List[string]]::new()
$bad = 0

function Check([string] $what, $is, $should) {
    if ("$is" -eq "$should") { $said.Add("ok: $what") } else { $said.Add("WRONG: $what (is '$is', should be '$should')"); $script:bad++ }
    Write-Host $said[-1]
}
function Install([string[]] $words) {
    # Rights are asked for with a window that nobody could answer, so a wrong installer would hang here.
    $p = Start-Process msiexec -ArgumentList ($words + '/qn', '/norestart', '/l*v', 'msi.log') -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw 'The installer is waiting for something' }
    $p.ExitCode
}
# Its place on the list of installed apps. Windows keeps that of an administrator without a UAC prompt,
# which the user of a build machine is, with those of the whole PC.
function Entry {
    'HKCU:', 'HKLM:' | ForEach-Object { Get-ChildItem "$_\Software\Microsoft\Windows\CurrentVersion\Uninstall" -ErrorAction Ignore } |
        ForEach-Object { $_ | Get-ItemProperty } | Where-Object DisplayName -eq 'RX360'
}
# Whom Windows says it is installed for: 1 and 2 are one user, 4 is everybody
function Whom([string] $code) {
    $i = New-Object -ComObject WindowsInstaller.Installer
    $all = $i.GetType().InvokeMember('ProductsEx', 'GetProperty', $null, $i, @($code, '', 7))
    foreach ($p in $all) { $p.GetType().InvokeMember('Context', 'GetProperty', $null, $p, $null) }
}
function Startup { (Get-ItemProperty $run -ErrorAction Ignore).RX360 }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string t);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr after, string c, string t);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);
}
'@
# A button of the installer's window that can be seen
function Button([string] $text) {
    foreach ($i in 1..60) {
        $w = [Win]::FindWindowW('MsiDialogCloseClass', 'RX360 Setup')
        $b = if ($w -ne 0) { [Win]::FindWindowExW($w, 0, 'Button', $text) } else { 0 }
        if ($b -ne 0 -and [Win]::IsWindowVisible($b)) { return $b }
        Start-Sleep -Milliseconds 500
    }
    throw "There is no button '$text'"
}
function Click([string] $text) { [void] [Win]::PostMessageW((Button $text), 0xF5, 0, 0); Start-Sleep -Milliseconds 700 }
function Ticked([string] $text) { [Win]::SendMessageW((Button $text), 0xF0, 0, 0) -eq 1 }
function Window([string] $what, [scriptblock] $do) {
    $p = Start-Process msiexec -ArgumentList $what -PassThru
    & $do
    if (-not $p.WaitForExit(60000)) { $p.Kill(); throw 'The installer did not finish' }
    $p.ExitCode
}

try {
    # Without windows
    Check 'installs' (Install '/i', "`"$Msi`"") 0
    Check 'the program is there' (Test-Path $program) $true
    Check 'the credits are there' (Test-Path "$env:LOCALAPPDATA\Programs\RX360\THIRD-PARTY.md") $true
    Check 'it is in the Start menu' (Test-Path $start) $true
    Check 'it is not on the desktop' (Test-Path $desktop) $false
    Check 'it does not start with Windows' (Startup) ''
    Check 'it is on the list of apps' (@(Entry).Count) 1
    $said.Add("its place there: $((Entry).PSPath -replace '.*::', '')")
    Check 'it is installed for one user' ((Whom (Entry).PSChildName) -join ',') 2
    Check 'the list offers Modify' ((Entry).NoModify) ''

    # The program itself
    New-Item -ItemType Directory -Force $data | Out-Null
    '{"fullscreen":false,"startup":true,"download_artwork":false}' | Set-Content "$data\settings.json"
    $p = Start-Process $program -PassThru
    Start-Sleep 20
    $p.Refresh()
    Check 'RX360 runs' (-not $p.HasExited) $true
    Check 'it has a window' $p.MainWindowTitle 'RX360'
    Check 'it answers' $p.Responding $true
    $log = Get-Content "$data\error.log" -Raw -ErrorAction Ignore
    if ($log) { $said.Add("error.log: $log") }
    if (-not $p.HasExited) {
        $w = $p.MainWindowHandle
        [void] [Win]::SendMessageW($w, 0x11, 0, 1)
        [void] [Win]::SendMessageW($w, 0x16, 1, 1)
        Check 'it stops when an installer asks' $p.WaitForExit(8000) $true
        if (-not $p.HasExited) { $p.Kill() }
    }

    # Updating from inside RX360 0.9.5 or older: its installer is closed by it, and opens the new one
    $old = Start-Process $program -PassThru
    Start-Sleep 20
    $u = Start-Process msiexec -ArgumentList '/i', "`"$Next`"", '/passive', '/norestart', 'RELAUNCH=1', '/l*v', 'msi.log' -PassThru
    if (-not $u.WaitForExit(120000)) { $u.Kill(); throw 'The update is waiting for something' }
    Start-Sleep 10
    Check 'an update from inside works' $u.ExitCode 0
    Check 'the old one was closed' $old.HasExited $true
    $new = @(Get-Process rx360 -ErrorAction Ignore | Where-Object Id -ne $old.Id)
    Check 'the new one was opened' $new.Count 1
    Check 'it is the new version' ((Entry).DisplayVersion) '99.0.0'
    $new | Stop-Process -Force
    # Back to how it was
    Check 'uninstalls again' (Install '/x', (Entry).PSChildName) 0
    Check 'installs again' (Install '/i', "`"$Msi`"") 0

    # Changing it, as Modify does
    $code = (Entry).PSChildName
    Check 'Modify works' (Window "/i $code" {
        Check 'Start menu is ticked' (Ticked 'Show RX360 in the &Start menu') $true
        Check 'desktop is not ticked' (Ticked 'Put RX360 on the &desktop') $false
        Click 'Show RX360 in the &Start menu'
        Click 'Put RX360 on the &desktop'
        Click 'Save &changes'
        Click '&Finish'
    }) 0
    Check 'it left the Start menu' (Test-Path $start) $false
    Check 'it is on the desktop' (Test-Path $desktop) $true

    # Repairing it
    'broken' | Set-Content $program
    Check 'Repair works' (Window "/i $code" {
        Check 'Start menu is not ticked' (Ticked 'Show RX360 in the &Start menu') $false
        Check 'desktop is ticked' (Ticked 'Put RX360 on the &desktop') $true
        Click '&Repair'
        Click '&Finish'
    }) 0
    Check 'the program is whole again' (Get-FileHash $program).Hash $whole

    # Updating it
    if (-not (Test-Path $run)) { New-Item $run | Out-Null }
    Set-ItemProperty $run RX360 "`"$program`" --background"
    Set-ItemProperty $run Other 'other.exe'
    Check 'updates' (Install '/i', "`"$Next`"") 0
    Check 'only the new version is on the list' ((Entry).DisplayVersion) '99.0.0'
    Check 'the program is whole' (Get-FileHash $program).Hash $whole
    Check 'another build of the same version installs' (Install '/i', "`"$Again`"") 0
    Check 'there is still only one' (@(Entry).Count) 1
    Check 'the program is still whole' (Get-FileHash $program).Hash $whole
    Check 'the Start menu stays as chosen' (Test-Path $start) $false
    Check 'the desktop stays as chosen' (Test-Path $desktop) $true
    Check 'starting with Windows stays on' (Startup) "`"$program`" --background"
    Check 'an older version is refused' (Install '/i', "`"$Msi`"") 1603

    # Uninstalling it
    $code = (Entry).PSChildName
    Check 'Uninstall works' (Window "/i $code" { Click '&Uninstall'; Click '&Uninstall'; Click '&Finish' }) 0
    Check 'the program is gone' (Test-Path (Split-Path $program)) $false
    Check 'the shortcuts are gone' ((Test-Path $start) -or (Test-Path $desktop)) $false
    Check 'it no longer starts with Windows' (Startup) ''
    Check 'other startup apps are untouched' ((Get-ItemProperty $run).Other) 'other.exe'
    Check 'the settings are kept' (Test-Path "$data\settings.json") $true
    Check 'it is off the list of apps' (@(Entry).Count) 0

    # What Microsoft Defender says of the files, where it is there to ask
    $defender = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
    if (Test-Path $defender) {
        $out = & $defender -Scan -ScanType 3 -DisableRemediation -File (Split-Path $Msi) | Out-String
        if ($LASTEXITCODE -eq 2 -and $out -match 'Threat') { Check 'Microsoft Defender finds nothing' $out.Trim() '' }
        else { $said.Add("Microsoft Defender ($LASTEXITCODE): $(($out.Trim() -split "`n")[-1])") }
    }
} catch {
    $bad++
    $said.Add("STOPPED: $_ at line $($_.InvocationInfo.ScriptLineNumber)")
} finally {
    # In a form that can be read without opening the log
    $kind = if ($bad) { 'error' } else { 'notice' }
    Write-Host "::$kind title=On Windows::$($said -join '%0A')"
}
exit $bad
