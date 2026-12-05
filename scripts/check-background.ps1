# Playbook case 10 (re-playbook HANDBUCH.md, section 22): a background run never takes the
# foreground. Starts an unattended hands-off run (WOW_UNATTENDED=1 makes it a background run, see
# crates/benilla-world/src/bgwin.rs), samples the foreground window every 200 ms and fails if it
# ever belongs to the game. Windows only; reads the foreground, never sets it or sends input.
#
#   pwsh scripts/check-background.ps1 [-Exe target/play/warcraft-survivors.exe] [-Seconds 40]
#
# Exit 0: never in front. Exit 1: the game took the foreground. Exit 2: it did not start.
param(
    [string]$Exe = "target/play/warcraft-survivors.exe",
    [string]$Data = "wow-data/Data",
    [int]$Seconds = 40
)

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Fg {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
}
"@

function Get-ForegroundPid {
    $h = [Fg]::GetForegroundWindow()
    $fgPid = [uint32]0
    [void][Fg]::GetWindowThreadProcessId($h, [ref]$fgPid)
    return @{ Hwnd = $h; Pid = $fgPid }
}

$home_ = Join-Path ([IO.Path]::GetTempPath()) "survivors-bgcheck"
New-Item -ItemType Directory -Force $home_ | Out-Null
$before = Get-ForegroundPid

$psi = [Diagnostics.ProcessStartInfo]::new((Resolve-Path $Exe).Path)
$psi.UseShellExecute = $false
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$psi.Environment["WOW_UNATTENDED"] = "1"
$psi.Environment["WOW_DATA"] = $Data
$psi.Environment["WOW_WIN"] = "1280x720"
$psi.Environment["WOW_SURVIVORS_AUTO"] = "mage"
# Hermetic: the run writes no player state of the person at the desk.
$psi.Environment["BENILLA_HOME"] = $home_
$game = [Diagnostics.Process]::Start($psi)
if (-not $game) { Write-Output "FAIL: the game did not start"; exit 2 }
$game.StandardOutput.ReadToEndAsync() | Out-Null
$game.StandardError.ReadToEndAsync() | Out-Null

$samples = 0
$inFront = 0
$deadline = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $deadline -and -not $game.HasExited) {
    $now = Get-ForegroundPid
    $samples++
    if ($now.Pid -eq $game.Id) { $inFront++ }
    Start-Sleep -Milliseconds 200
}
$ran = -not $game.HasExited
if ($ran) { $game.Kill() }

if (-not $ran) {
    Write-Output "FAIL: the game exited after $samples samples (code $($game.ExitCode))"
    exit 2
}
if ($inFront -gt 0) {
    Write-Output "FAIL: the game was the foreground window in $inFront of $samples samples"
    exit 1
}
Write-Output "PASS: $samples samples over $Seconds s, the game never in front (foreground before: pid $($before.Pid))"
exit 0
