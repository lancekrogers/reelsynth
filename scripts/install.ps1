# Installs reelsynth for this user, with a Start menu shortcut; -Remove takes both away again.
# Run by `just install` and `just uninstall`.
param([switch]$Remove)
$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot)

if ($env:REELSYNTH_INSTALL_DIR) {
    $dir = $env:REELSYNTH_INSTALL_DIR
    $link = Join-Path $dir 'reelsynth.lnk'
} else {
    $dir = Join-Path $env:LOCALAPPDATA 'Programs\reelsynth'
    $link = Join-Path ([Environment]::GetFolderPath('Programs')) 'reelsynth.lnk'
}
$exe = Join-Path $dir 'reelsynth.exe'
$ico = Join-Path $dir 'reelsynth.ico'

if (Get-Process reelsynth -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }) {
    Write-Host 'reelsynth is open: close it, then run this again'
    exit 1
}

if ($Remove) {
    foreach ($f in $link, $exe, $ico) { if (Test-Path $f) { Remove-Item $f } }
    if ((Test-Path $dir) -and -not (Get-ChildItem $dir -Force)) { Remove-Item $dir }
    Write-Host "removed $exe and its shortcut"
    exit 0
}

# Built as a windowed program, so no console opens beside it.
cargo rustc --release -p reel-app --bin reelsynth -- -C link-args='/SUBSYSTEM:WINDOWS /ENTRY:mainCRTStartup'
if ($LASTEXITCODE) { exit $LASTEXITCODE }
$target = (cargo metadata --format-version 1 --no-deps | ConvertFrom-Json).target_directory
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item (Join-Path $target 'release\reelsynth.exe') $exe -Force

# An .ico file is a short header and then the picture.
$png = [IO.File]::ReadAllBytes((Resolve-Path 'assets\icons\reelsynth-256.png'))
$head = [byte[]](0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0) + [BitConverter]::GetBytes([uint32]$png.Length) + [BitConverter]::GetBytes([uint32]22)
[IO.File]::WriteAllBytes($ico, [byte[]]($head + $png))

$s = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
$s.TargetPath = $exe
$s.IconLocation = $ico
$s.WorkingDirectory = $dir
$s.Description = 'Four-track tape synthesizer'
$s.Save()
Write-Host "installed $exe"
Write-Host 'open it from the Start menu: reelsynth'
