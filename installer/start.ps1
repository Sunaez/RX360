# Times how long RX360 takes until the dashboard can be seen, next to the last release, as part of
# .github/workflows/build.yml, and fails if that has become much slower. It uses the settings of the user it
# runs as, so do not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [string] $Old, [int] $Times = 5, [double] $Limit = 1.25)
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$programs = [ordered] @{ old = (Resolve-Path $Old).Path; new = (Resolve-Path $New).Path }
$data = "$env:APPDATA\RX360"
$said = [System.Collections.Generic.List[string]]::new()

Add-Type @'
using System; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class Screen {
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
    static readonly IntPtr All = GetDC(IntPtr.Zero);
    // Inside the tile My Games, which is green, and not where its picture or name is
    static uint Colour() {
        int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
        double s = Math.Min(w / 1280.0, h / 720.0);
        return GetPixel(All, (int)((w - 1280 * s) / 2 + 240 * s), (int)((h - 720 * s) / 2 + 218 * s));
    }
    static bool Green(uint c) {
        int r = (int)(c & 255), g = (int)(c >> 8 & 255), b = (int)(c >> 16 & 255);
        return g > r + 25 && g > b + 25;
    }
    static Process running;
    // What could be seen there during the last start, and when
    public static string Seen;
    // Milliseconds until the dashboard can be seen
    public static double Wait(string program) {
        uint last = Colour();
        Seen = "";
        var t = Stopwatch.StartNew();
        running = Process.Start(new ProcessStartInfo(program, "--boot") { UseShellExecute = false });
        for (;;) {
            uint c = Colour();
            double ms = t.Elapsed.TotalMilliseconds;
            if (c != last) Seen += string.Format(" {0:0}:{1:x2}{2:x2}{3:x2}", ms, c & 255, c >> 8 & 255, c >> 16 & 255);
            last = c;
            if (Green(c)) return Math.Round(ms);
            if (ms > 20000) throw new Exception("the dashboard did not appear");
            if (running.HasExited) throw new Exception("RX360 stopped with code " + running.ExitCode);
            Thread.Sleep(1);
        }
    }
    // Only one copy runs at a time, so the last one has to be gone altogether.
    public static void Stop() {
        if (running == null) return;
        if (!running.HasExited) running.Kill();
        running.WaitForExit();
        running = null;
        while (Green(Colour())) Thread.Sleep(20);
        Thread.Sleep(700);
    }
}
'@

function Middle($all) { $s = @($all | Sort-Object); $s[[int][math]::Floor($s.Count / 2)] }
function Measure-Start([string] $what) {
    $took = @{ old = @(); new = @() }
    foreach ($i in 0..$Times) {
        foreach ($k in $programs.Keys) {
            $ms = [Screen]::Wait($programs[$k])
            # The first time, files are read that Windows remembers from then on.
            if ($i) { $took[$k] += $ms }
            if ($i -eq $Times) { $said.Add("$what, $k, what could be seen:$([Screen]::Seen)") }
            # Its own account of the last start
            if ($i -eq $Times -and $k -eq 'new') { Start-Sleep 8 }
            [Screen]::Stop()
        }
    }
    foreach ($k in $programs.Keys) { $said.Add("$what, ${k}: $(Middle $took[$k]) ms ($($took[$k] -join ', '))") }
    $own = Get-Content "$data\start-up.txt" -ErrorAction Ignore | Where-Object { $_ -match ' s  ' }
    $said.Add("$what, step by step: $(($own | ForEach-Object { $_.Trim() -replace '\s+', ' ' }) -join '; ')")
    Write-Host ($said -join "`n")
    @{ old = (Middle $took.old); new = (Middle $took.new) }
}
$slow = [System.Collections.Generic.List[string]]::new()
function Test-Start([string] $what) {
    # Other work on the build machine can slow a round down, so it has to be slow twice. A few hundredths
    # of a second are nothing anyone would see, however large a part of the whole they are.
    foreach ($try in 1..2) {
        $ms = Measure-Start $what
        if ($ms.new -le $ms.old * $Limit -or $ms.new - $ms.old -lt 40) { return }
    }
    $slow.Add("${what}: $($ms.new) ms, and $($ms.old) ms in the last release")
}

$busy = @()
try {
    Test-Start 'idle'
    # As it is just after signing in, when everything starts at once
    $busy = 1..([Environment]::ProcessorCount) | ForEach-Object { Start-Process pwsh -ArgumentList '-NoProfile', '-Command', 'while ($true) {}' -PassThru -WindowStyle Hidden }
    Start-Sleep 3
    Test-Start 'busy'
} catch {
    $slow.Add("it could not be timed: $_")
    $said.Add("STOPPED: $_ at line $($_.InvocationInfo.ScriptLineNumber)")
} finally {
    [Screen]::Stop()
    $busy | Stop-Process -Force -ErrorAction Ignore
    $log = Get-Content "$data\error.log" -Raw -ErrorAction Ignore
    if ($log) { $said.Add("error.log: $log") }
    Write-Host "::notice title=Starting::$($said -join '%0A')"
}
if ($slow.Count) {
    Write-Host "::error title=Starting is slower::$($slow -join '%0A')"
    throw "Starting takes more than $([math]::Round(($Limit - 1) * 100))% longer than in the last release, or could not be timed"
}
