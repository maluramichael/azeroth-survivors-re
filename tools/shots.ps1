# Erzeugt die Galerie-Bilder neu und schreibt die Galerie ins README.
#   pwsh -File tools/shots.ps1 [-Only name1,name2] [-Copy <ordner>]   Bilder aufnehmen (braucht Spieldaten, wow-data/Data)
#   pwsh -File tools/shots.ps1 -Check                                  nur prüfen: Galerie im README passt zu
#                                                                      docs/screenshots/shots.txt, alle Bilder da
# Nach re-playbook/templates/tools/shots.ps1 (HANDBUCH.md Abschnitt 21), angepasst: Das Spiel nimmt selbst auf
# (--shots <ordner> --script "<sek> shot <name>; ..."), kein -shot-Schalter. Jede Zeile von docs/screenshots/shots.txt:
#   name | Bildunterschrift (englisch) | Klasse | Zone | Skript   ({shot} im Skript steht für den Namen)
# Jede Aufnahme: Spiel im Hintergrundmodus (WOW_BG=1, ohne Ton, Wegwerf-Home), danach JPEG, 1600 breit, nach
# docs/screenshots/gallery-<name>.jpg. Das Rohbild wandert nach ~/.claude/screenshots/<repo>/galerie/<zeit>/ (nie löschen).
# Die Galerie steht im README zwischen <!-- gallery:start --> und <!-- gallery:end -->.
param([string[]]$Only = @(), [string]$Copy = "", [switch]$Check)
$ErrorActionPreference = "Stop"

# Projekt
$Exe = "target/play/warcraft-survivors.exe"   # cargo build --profile play -p warcraft-survivors
$Limit = 240                                  # Sekunden je Aufnahme
$Width = 1600

$repo = Split-Path -Parent $PSScriptRoot
$images = Join-Path $repo "docs/screenshots"
$list = Join-Path $images "shots.txt"
if (-not (Test-Path $list)) { throw "docs/screenshots/shots.txt fehlt" }
$shots = Get-Content $list -Encoding utf8 | Where-Object { $_.Trim() -and -not $_.TrimStart().StartsWith("#") } | ForEach-Object {
	$name, $caption, $class, $zone, $script = $_ -split "\|", 5 | ForEach-Object { $_.Trim() }
	if ($name -notmatch '^[a-z0-9-]+$') { throw "Name '$name' in shots.txt: nur a-z, 0-9 und -" }
	[pscustomobject]@{ Name = $name; Caption = $caption; Class = $class; Zone = $zone; Script = $script.Replace("{shot}", $name) }
}

function Get-Gallery {
	$rows = @("| | |", "|---|---|")
	for ($i = 0; $i -lt $shots.Count; $i += 2) {
		$cells = foreach ($s in $shots[$i..([Math]::Min($i + 1, $shots.Count - 1))]) { "![$($s.Caption)](docs/screenshots/gallery-$($s.Name).jpg)<br>$($s.Caption)" }
		if (@($cells).Count -eq 1) { $cells = @($cells) + "" }
		$rows += "| $($cells -join ' | ') |"
	}
	return ($rows -join "`n")
}

function Set-Gallery([string]$text) {
	$block = "<!-- gallery:start -->`n$(Get-Gallery)`n<!-- gallery:end -->"
	if ($text -match "<!-- gallery:start -->") { return [regex]::Replace($text, "(?s)<!-- gallery:start -->.*?<!-- gallery:end -->", { param($m) $block }) }
	return $text.TrimEnd() + "`n`n## Gallery`n`n$block`n"
}

$readmePath = Join-Path $repo "README.md"
$readme = (Get-Content $readmePath -Raw -Encoding utf8) -replace "`r`n", "`n"

if ($Check) {
	$missing = @($shots | Where-Object { -not (Test-Path (Join-Path $images "gallery-$($_.Name).jpg")) } | ForEach-Object { "docs/screenshots/gallery-$($_.Name).jpg" })
	$stale = (Set-Gallery $readme) -ne $readme
	if ($missing.Count) { Write-Host "Bilder fehlen: $($missing -join ', ')" }
	if ($stale) { Write-Host "Galerie im README passt nicht zu docs/screenshots/shots.txt: pwsh -File tools/shots.ps1" }
	if ($missing.Count -or $stale) { exit 1 }
	Write-Host "Galerie passt ($($shots.Count) Bilder)"
	exit 0
}

Add-Type -AssemblyName System.Drawing
$exe = Join-Path $repo $Exe
if (-not (Test-Path $exe)) { throw "$Exe fehlt: cargo build --profile play -p warcraft-survivors" }
$data = Join-Path $repo "wow-data/Data"
$tmp = Join-Path $repo "target/gallery"
$env:WOW_BG = "1"
$jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq "image/jpeg" }
$quality = [System.Drawing.Imaging.EncoderParameters]::new(1)
$quality.Param[0] = [System.Drawing.Imaging.EncoderParameter]::new([System.Drawing.Imaging.Encoder]::Quality, [long]88)
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$failed = @()
foreach ($s in $shots) {
	if ($Only.Count -and $Only -notcontains $s.Name) { continue }
	$dir = Join-Path $tmp $s.Name
	Remove-Item $dir -Recurse -Force -ErrorAction SilentlyContinue
	New-Item -ItemType Directory -Force (Join-Path $dir "home") | Out-Null
	$png = Join-Path $dir "$($s.Name).png"
	$argv = @("--no-sound", "--home", (Join-Path $dir "home"), "--data", $data, "--debug", "--class", $s.Class, "--zone", $s.Zone, "-w", "--shots", $dir, "--script", $s.Script)
	$p = Start-Process $exe -ArgumentList ($argv | ForEach-Object { '"' + $_ + '"' }) -WorkingDirectory $repo -WindowStyle Minimized -PassThru
	if (-not $p.WaitForExit($Limit * 1000)) { $p.Kill(); Write-Host "$($s.Name): Zeitgrenze" }
	if (-not (Test-Path $png)) { Write-Host "$($s.Name): kein Bild (Exit $($p.ExitCode))"; $failed += $s.Name; continue }
	$src = [System.Drawing.Image]::FromFile($png)
	$h = [int][Math]::Round($src.Height * $Width / $src.Width)
	$dst = [System.Drawing.Bitmap]::new($Width, $h)
	$g = [System.Drawing.Graphics]::FromImage($dst)
	$g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
	$g.DrawImage($src, 0, 0, $Width, $h)
	$g.Dispose(); $src.Dispose()
	$out = Join-Path $images "gallery-$($s.Name).jpg"
	$dst.Save($out, $jpeg, $quality)
	$dst.Dispose()
	# Aufnahmen werden nie gelöscht: das Rohbild wandert als Beleg weg.
	$keep = Join-Path $HOME ".claude/screenshots/$(Split-Path -Leaf $repo)/galerie/$stamp"
	New-Item -ItemType Directory -Force $keep | Out-Null
	Move-Item $png $keep -Force
	if ($Copy) {
		New-Item -ItemType Directory -Force $Copy | Out-Null
		Copy-Item $out (Join-Path $Copy "$stamp-$($s.Name).jpg")
	}
	Write-Host "$($s.Name): $out"
}
[System.IO.File]::WriteAllText($readmePath, (Set-Gallery $readme), [System.Text.UTF8Encoding]::new($false))
Write-Host "Galerie im README aktualisiert ($($shots.Count) Bilder)"
if ($failed.Count) { throw "ohne Bild: $($failed -join ', ')" }
