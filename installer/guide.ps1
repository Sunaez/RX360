# Opens the Guide over another program, chooses Personalise in it, and looks whether that can be seen, as
# part of .github/workflows/build.yml. It presses keys for whatever is in front, so do not run it elsewhere.
param([Parameter(Mandatory)] [string] $New, [string] $Old, [string] $Pictures = 'pictures')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'This is for the build machine only' }
$null = New-Item -ItemType Directory -Force $Pictures
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Desk {
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr w);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
    static readonly IntPtr All = GetDC(IntPtr.Zero);
    public static int W { get { return GetSystemMetrics(0); } }
    public static int H { get { return GetSystemMetrics(1); } }
    public static void Press(params byte[] keys) {
        // The arrows and their neighbours are extended keys.
        foreach (var k in keys) keybd_event(k, 0, k >= 0x21 && k <= 0x2E ? 1u : 0u, UIntPtr.Zero);
        Thread.Sleep(60);
        for (int i = keys.Length; i-- > 0;) keybd_event(keys[i], 0, keys[i] >= 0x21 && keys[i] <= 0x2E ? 3u : 2u, UIntPtr.Zero);
    }
    // Whether a place of the dashboard, which is 1280 by 720 to itself, has the green of what is selected
    public static bool Green(double x, double y) {
        double s = Math.Min(W / 1280.0, H / 720.0);
        uint c = GetPixel(All, (int)((W - 1280 * s) / 2 + x * s), (int)((H - 720 * s) / 2 + y * s));
        int r = (int)(c & 255), g = (int)(c >> 8 & 255), b = (int)(c >> 16 & 255);
        return g > r + 60 && g > b + 60;
    }
}
'@

function Save-Screen([string] $name) {
    $b = [Drawing.Bitmap]::new([Desk]::W, [Desk]::H)
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
    $b.Save((Join-Path (Resolve-Path $Pictures) "$name.png"))
    $g.Dispose(); $b.Dispose()
}
function Test-Personalise([string] $which, [string] $program) {
    $rx = Start-Process $program -PassThru
    Start-Sleep 5
    $other = Start-Process notepad -PassThru
    Start-Sleep 3
    try {
        Save-Screen "$which-1-other"
        [Desk]::Press(0x11, 0x12, 0x47) # Ctrl + Alt + G
        Start-Sleep 3
        Save-Screen "$which-2-guide"
        foreach ($i in 1, 2) { [Desk]::Press(0x22); Start-Sleep -Milliseconds 700 } # Page Down
        Save-Screen "$which-3-settings"
        [Desk]::Press(0x0D)
        Start-Sleep 2
        Save-Screen "$which-4-personalise"
        # The first row of Personalise is selected, and nothing else is green there.
        $seen = [Desk]::Green(330, 180)
        if ($rx.HasExited) { throw "RX360 stopped with code $($rx.ExitCode)" }
        $seen
    } finally {
        $rx, $other | Where-Object { -not $_.HasExited } | Stop-Process -Force
        Get-Process notepad -ErrorAction Ignore | Stop-Process -Force
        Start-Sleep 1
    }
}
if ($Old) {
    $r = try { Test-Personalise 'old' (Resolve-Path $Old).Path } catch { "$_" }
    Write-Host "::notice title=Guide::Personalise can be seen in the last release: $r"
}
$r = Test-Personalise 'new' (Resolve-Path $New).Path
Write-Host "::notice title=Guide::Personalise can be seen in this version: $r"
if (-not $r) { throw 'Personalise was chosen in the Guide over another program, but it cannot be seen' }
