# Downloads programs of RX360 the way a browser does, and sees what Microsoft Defender says of each, as part of
# .github/workflows/build.yml when that is started by hand. It changes the settings of Defender, so do not run it elsewhere.
param([Parameter(Mandatory)] [hashtable] $From)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("73db1241-1e85-4581-8e4f-a81e1d0f8c57"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAttachmentExecute {
    [PreserveSig] int SetClientTitle([MarshalAs(UnmanagedType.LPWStr)] string s);
    [PreserveSig] int SetClientGuid(ref Guid g);
    [PreserveSig] int SetLocalPath([MarshalAs(UnmanagedType.LPWStr)] string s);
    [PreserveSig] int SetFileName([MarshalAs(UnmanagedType.LPWStr)] string s);
    [PreserveSig] int SetSource([MarshalAs(UnmanagedType.LPWStr)] string s);
    [PreserveSig] int SetReferrer([MarshalAs(UnmanagedType.LPWStr)] string s);
    [PreserveSig] int CheckPolicy();
    [PreserveSig] int Prompt(IntPtr w, int p, out int a);
    [PreserveSig] int Save();
}
[ComImport, Guid("4125dd96-e03a-4103-8f70-e0597d803b9c")] public class AttachmentServices { }
public static class Browser {
    // Browsers hand every download to Windows like this, which marks it as from the internet and has it looked at.
    public static int Save(string path, string url) {
        var a = (IAttachmentExecute) new AttachmentServices();
        var g = new Guid("2b6f2c0e-6b1c-4c53-9a53-8b7c6a4f9d11");
        a.SetClientGuid(ref g); a.SetLocalPath(path); a.SetSource(url);
        return a.Save();
    }
}
'@
function Say([string] $text) { Write-Host "::notice title=download::$text" }
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -PUAProtection Enabled -ErrorAction Continue
Get-MpPreference | Select-Object -ExpandProperty ExclusionPath -ErrorAction Ignore | ForEach-Object { Remove-MpPreference -ExclusionPath $_ -ErrorAction Continue }
for ($i = 0; $i -lt 30 -and -not (Get-MpComputerStatus).RealTimeProtectionEnabled; $i++) { Start-Sleep 1 }
$tool = "$env:ProgramFiles\Windows Defender\MpCmdRun.exe"
& $tool -SignatureUpdate | Out-Host
& $tool -ValidateMapsConnection | Out-Host
$d = Get-MpComputerStatus
Say "Defender is on: $($d.RealTimeProtectionEnabled), looks at downloads: $($d.IoavProtectionEnabled), signatures $($d.AntivirusSignatureVersion), cloud: $($LASTEXITCODE -eq 0)"
$bad = @()
foreach ($name in $From.Keys | Sort-Object) {
    $dir = New-Item -ItemType Directory -Force "$env:USERPROFILE\Downloads\$name"
    $file = "$dir\$(([uri] $From[$name]).Segments[-1])"
    $seen = @(Get-MpThreatDetection -ErrorAction Ignore).Count
    try {
        Invoke-WebRequest $From[$name] -OutFile $file
        $sum = (Get-FileHash $file).Hash.Substring(0, 12)
        $saved = '0x{0:X8}' -f [Browser]::Save($file, $From[$name])
        Start-Sleep 4
        $there = Test-Path $file
        $scan = if ($there) { & $tool -Scan -ScanType 3 -File $file -DisableRemediation | Out-String } else { 'not scanned' }
        $code = $LASTEXITCODE
    } catch { $saved = "$_"; $there = Test-Path $file; $scan = ''; $code = '-' }
    Start-Sleep 2
    $new = @(Get-MpThreatDetection -ErrorAction Ignore | Where-Object { "$($_.Resources)" -match "\\$name\\" } | ForEach-Object { (Get-MpThreat -ThreatID $_.ThreatID -ErrorAction Ignore).ThreatName })
    $named = @([regex]::Matches("$scan", 'Threat\s+:\s*(\S+)') | ForEach-Object { $_.Groups[1].Value })
    $all = @($new + $named | Where-Object { $_ } | Select-Object -Unique)
    Say "$name ($sum): saving gave $saved, still there: $there, scan gave $code, found: $(if ($all) { $all -join ', ' } else { 'nothing' })"
    Write-Host $scan
    if ($all -or -not $there) { $bad += $name }
}
if ($bad) { throw "Microsoft Defender stopped $($bad -join ', ')" }
