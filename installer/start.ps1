# Times how long RX360 takes until the dashboard can be seen, next to the last release, as part of
# .github/workflows/build.yml. It uses the settings of the user it runs as, so do not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [Parameter(Mandatory)] [string] $Old, [int] $Times = 5)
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
    public static bool Green() {
        int w = GetSystemMetrics(0), h = GetSystemMetrics(1);
        double s = Math.Min(w / 1280.0, h / 720.0);
        uint c = GetPixel(All, (int)((w - 1280 * s) / 2 + 240 * s), (int)((h - 720 * s) / 2 + 218 * s));
        int r = (int)(c & 255), g = (int)(c >> 8 & 255), b = (int)(c >> 16 & 255);
        return g > r + 25 && g > b + 25;
    }
    // Milliseconds until the dashboard can be seen
    public static double Wait(string program, out int pid) {
        var t = Stopwatch.StartNew();
        var p = Process.Start(new ProcessStartInfo(program, "--boot") { UseShellExecute = false });
        pid = p.Id;
        while (!Green()) {
            if (t.ElapsedMilliseconds > 40000 || p.HasExited) return -1;
            Thread.Sleep(2);
        }
        return t.Elapsed.TotalMilliseconds;
    }
}
'@

function Middle($all) { $s = @($all | Sort-Object); $s[[int][math]::Floor($s.Count / 2)] }
function Measure-Start([string] $what) {
    $took = @{ old = @(); new = @() }
    foreach ($i in 0..$Times) {
        foreach ($k in $programs.Keys) {
            $id = 0
            $ms = [Screen]::Wait($programs[$k], [ref] $id)
            # The first time, files are read that Windows remembers from then on.
            if ($i) { $took[$k] += [math]::Round($ms) }
            # Its own account of the last start
            if ($i -eq $Times -and $k -eq 'new') { Start-Sleep 8 }
            Stop-Process -Id $id -Force -ErrorAction Ignore
            while (Get-Process -Id $id -ErrorAction Ignore) { Start-Sleep -Milliseconds 50 }
            while ([Screen]::Green()) { Start-Sleep -Milliseconds 50 }
        }
    }
    foreach ($k in $programs.Keys) { $said.Add("$what, ${k}: $(Middle $took[$k]) ms ($($took[$k] -join ', '))") }
    $own = Get-Content "$data\start-up.txt" -ErrorAction Ignore | Where-Object { $_ -match ' s  ' }
    $said.Add("$what, step by step: $(($own | ForEach-Object { $_.Trim() -replace '\s+', ' ' }) -join '; ')")
    Write-Host ($said -join "`n")
}

$busy = @()
try {
    Measure-Start 'idle'
    # As it is just after signing in, when everything starts at once
    $busy = 1..([Environment]::ProcessorCount) | ForEach-Object { Start-Process pwsh -ArgumentList '-NoProfile', '-Command', 'while ($true) {}' -PassThru -WindowStyle Hidden }
    Start-Sleep 3
    Measure-Start 'busy'
} catch {
    $said.Add("STOPPED: $_ at line $($_.InvocationInfo.ScriptLineNumber)")
} finally {
    $busy | Stop-Process -Force -ErrorAction Ignore
    $log = Get-Content "$data\error.log" -Raw -ErrorAction Ignore
    if ($log) { $said.Add("error.log: $log") }
    Write-Host "::notice title=Starting::$($said -join '%0A')"
}
