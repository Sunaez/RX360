# Lets a browser play two songs and looks whether RX360 knows it, as part of .github/workflows/build.yml. With --debug RX360
# writes down what it hears from Windows, and which tile shows it. It is for the build machine only.
param([Parameter(Mandatory)] [string] $New, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Keys {
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    public static int W { get { return GetSystemMetrics(0); } }
    public static int H { get { return GetSystemMetrics(1); } }
    public static void Press(params byte[] keys) {
        foreach (var k in keys) keybd_event(k, 0, 0, UIntPtr.Zero);
        Thread.Sleep(60);
        for (int i = keys.Length; i-- > 0;) keybd_event(keys[i], 0, 2, UIntPtr.Zero);
    }
}
'@
function Save-Screen([string] $name) {
    $b = [Drawing.Bitmap]::new([Keys]::W, [Keys]::H)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save((Join-Path (Resolve-Path $Pictures) "song-$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Say([string] $text) { Write-Host "::notice title=Song::$text" }
$wrong = [System.Collections.Generic.List[string]]::new()
function Assert-That([string] $what, [bool] $good) { Say "$what`: $good"; if (-not $good) { $wrong.Add($what) } }

# A quiet tone of a minute, and a page that plays it twice as two songs, with a gap of a second in which there is none.
$dir = New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\song"
$rate, $seconds = 8000, 60
$w = [IO.BinaryWriter]::new([IO.File]::Create("$dir\tone.wav"))
$w.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $w.Write([int](36 + $rate * $seconds)); $w.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
$w.Write([int]16); $w.Write([int16]1); $w.Write([int16]1); $w.Write([int]$rate); $w.Write([int]$rate); $w.Write([int16]1); $w.Write([int16]8)
$w.Write([Text.Encoding]::ASCII.GetBytes('data')); $w.Write([int]($rate * $seconds))
$tone = [byte[]]::new($rate * $seconds)
for ($i = 0; $i -lt $tone.Length; $i++) { $tone[$i] = 128 + 6 * [Math]::Sin($i * 0.345) }
$w.Write($tone); $w.Close()
@'
<!doctype html><meta charset="utf-8"><title>YouTube Music</title>
<script>
let audio;
function play(name) {
    audio = new Audio('tone.wav');
    navigator.mediaSession.metadata = new MediaMetadata({ title: name, artist: 'The Demo Tapes' });
    document.title = name + ' - YouTube Music';
    audio.play();
}
play('Harbour Lights');
setTimeout(() => { audio.pause(); audio.src = ''; navigator.mediaSession.metadata = null; }, 34000);
setTimeout(() => play('Night Courier'), 35000);
</script>
'@ | Set-Content "$dir\song.html"

$log = "$env:APPDATA\RX360\logs\rx360.log"
function Read-Log([string] $what) { if (Test-Path $log) { @(Get-Content $log | Where-Object { $_ -match " media .*`"$what`"" }) } else { @() } }
function Wait-For([string] $what, [string] $facts, [int] $seconds) {
    for ($i = 0; $i -lt $seconds * 5; $i++) {
        $last = Read-Log $what | Select-Object -Last 1
        if ($last -match $facts) { return $true }
        Start-Sleep -Milliseconds 200
    }
    $false
}
Remove-Item $log -ErrorAction Ignore
$null = New-Item -ItemType Directory -Force "$env:APPDATA\RX360"
@{ start_section = 'music'; check_updates = $false } | ConvertTo-Json | Set-Content "$env:APPDATA\RX360\settings.json"
$chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
$began = Get-Date
$browser = Start-Process $chrome "--user-data-dir=`"$dir\profile`"", '--no-first-run', '--no-default-browser-check', '--autoplay-policy=no-user-gesture-required', '--allow-file-access-from-files', '--window-size=700,500', "`"file:///$("$dir\song.html".Replace('\', '/'))`"" -PassThru
$rx = $other = $null
try {
    Start-Sleep 4
    $rx = Start-Process (Resolve-Path $New).Path '--debug' -PassThru
    Assert-That 'The song that was there first is heard' (Wait-For 'what plays is another one now' 'app=\S*Chrome\S* playing=true' 20)
    Assert-That 'It is on the tile of YouTube Music' (Wait-For 'a tile shows the song' 'tile=music.ytmusic' 5)
    Start-Sleep 3
    Save-Screen '1-tile'
    [Keys]::Press(0x11, 0x12, 0x47) # Ctrl + Alt + G
    Start-Sleep 6
    Save-Screen '2-guide'
    [Keys]::Press(0x1B)
    Start-Sleep 1
    # RX360 is on the screen, but another program is in use.
    $other = Start-Process notepad -PassThru
    Start-Sleep 2
    $before = (Read-Log 'a song was heard').Count
    Start-Sleep 5
    Assert-That 'It is still heard next to another program' ((Read-Log 'a song was heard').Count -gt $before)
    # The song, by the clock of the PC: how much one is ahead of the other has to stay the same.
    $first = Read-Log 'a song was heard' | ForEach-Object {
        if ($_ -match '^(\S+) .* at=([\d.]+) length=\d+ playing=true') { [double] $Matches[2] - ([DateTimeOffset]::Parse($Matches[1]) - [DateTimeOffset] $began).TotalSeconds }
    }
    $most = $first | Measure-Object -Minimum -Maximum
    Say ('Heard {0} times, and the time of the song was off by {1:n3} seconds at most' -f $first.Count, ($most.Maximum - $most.Minimum))
    Assert-That 'The time of the song goes as fast as the clock' ($first.Count -gt 15 -and $most.Maximum - $most.Minimum -lt 0.3)
    while (((Get-Date) - $began).TotalSeconds -lt 42) { Start-Sleep -Milliseconds 200 }
    Save-Screen '3-next'
    $changes = Read-Log 'what plays is another one now'
    Assert-That 'The gap before the second song is not seen' ($changes.Count -eq 1)
    Assert-That 'The second song is on its tile' ((Read-Log 'a tile shows the song' | Select-Object -Last 1) -match 'tile=music.ytmusic')
    Get-Process chrome -ErrorAction Ignore | Stop-Process -Force
    Assert-That 'It is gone with the browser' (Wait-For 'what plays is another one now' 'playing=false' 12)
    if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
} finally {
    if (Test-Path $log) { Get-Content $log | Where-Object { $_ -match ' media ' } | ForEach-Object { Write-Host $_ } }
    $rx, $other, $browser | Where-Object { $_ -and -not $_.HasExited } | Stop-Process -Force
    Get-Process chrome, notepad -ErrorAction Ignore | Stop-Process -Force
}
if ($wrong) { throw "Not as it should be: $($wrong -join '. ')" }
