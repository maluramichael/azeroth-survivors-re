# Puts "re-azeroth-survivors (dev)" on the desktop: it starts the newest local build (`cargo survivors`
# builds target/play/warcraft-survivors.exe), with the icon from the exe. Working folder is the repo
# root, so the game finds wow-data/ the same way `cargo survivors` does.
#   pwsh -File scripts/desktop-link.ps1 [-Name "re-azeroth-survivors (dev)"]
param([string]$Name = "re-azeroth-survivors (dev)")
$ErrorActionPreference = "Stop"
$repo = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $repo "target/play/warcraft-survivors.exe"
if (-not (Test-Path $exe)) { throw "no exe at ${exe}, run cargo survivors once" }
$link = Join-Path ([Environment]::GetFolderPath("Desktop")) "$Name.lnk"
$sc = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$sc.TargetPath = (Resolve-Path $exe).Path
$sc.WorkingDirectory = $repo
$sc.IconLocation = "$((Resolve-Path $exe).Path),0"
$sc.Description = "re-azeroth-survivors: newest local build"
$sc.Save()
Write-Host "Shortcut: $link"
