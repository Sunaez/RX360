# Gets the newest Xenia, PCSX2 and RPCS3 from the pages that RX360 opens, unpacks them in Downloads, and runs the test that
# looks for them there. It also lets RX360 install them by itself while Microsoft Defender looks on. It is part of .github/workflows/build.yml when that is started by hand.
param([Parameter(Mandatory)] [string] $Tests)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
# GitHub turns off most of Defender on these machines. It sends no files.
Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -MAPSReporting Advanced -SubmitSamplesConsent NeverSend -ErrorAction Continue
$all = @(
    @{ Repo = 'xenia-canary/xenia-canary'; Source = 'src/xbox/xenia.rs'; File = 'windows.*\.(zip|7z)$' }
    @{ Repo = 'PCSX2/pcsx2'; Source = 'src/ps2/pcsx2.rs'; File = 'windows-x64-Qt\.7z$' }
    @{ Repo = 'RPCS3/rpcs3-binaries-win'; Source = 'src/ps3/rpcs3.rs'; File = '(win64|msvc).*\.7z$' }
)
foreach ($p in $all) {
    $page = "https://github.com/$($p.Repo)/releases/latest"
    if (-not (Select-String -SimpleMatch $page $p.Source -Quiet)) { throw "RX360 opens another page than $page" }
    $code = (Invoke-WebRequest $page).StatusCode
    $r = gh api "repos/$($p.Repo)/releases/latest" | ConvertFrom-Json
    Write-Host "$($p.Repo) $($r.tag_name): $($r.assets.name -join ', ')"
    $a = $r.assets | Where-Object name -match $p.File | Select-Object -First 1
    if (-not $a) { throw "There is no file for Windows on $page" }
    $file = "$env:USERPROFILE\Downloads\$($a.name)"
    Invoke-WebRequest $a.browser_download_url -OutFile $file
    7z x $file "-o$env:USERPROFILE\Downloads\$([IO.Path]::GetFileNameWithoutExtension($a.name))" -y | Out-Null
    if ($LASTEXITCODE) { throw "$($a.name) cannot be unpacked" }
    Write-Host "::notice title=emulators::$page gave $code, and $($a.name) is unpacked"
}
& $Tests the_real_ones --ignored --nocapture
if ($LASTEXITCODE) { throw 'RX360 cannot use them, or cannot install them' }
$threats = @(Get-MpThreatDetection -ErrorAction Ignore)
Write-Host "::notice title=emulators::Defender found: $($threats.Count)"
$threats | Format-List | Out-String | Write-Host
if ($threats) { throw 'Microsoft Defender found something' }
