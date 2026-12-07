# Builds an optimized Melodify.exe into .\dist
Set-Location $PSScriptRoot

Write-Host "Building Melodify (release)..." -ForegroundColor Cyan
# cargo prints progress on stderr, which Windows PowerShell 5.1 would treat as an error
cmd /c "cargo build --release 2>&1"
if ($LASTEXITCODE -ne 0) { Write-Host "cargo build failed" -ForegroundColor Red; exit 1 }
$ErrorActionPreference = "Stop"

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item target\release\melodify.exe dist\Melodify.exe -Force

$exe = Get-Item dist\Melodify.exe
Write-Host ("Done: {0} ({1:N1} MB)" -f $exe.FullName, ($exe.Length / 1MB)) -ForegroundColor Green
Write-Host "Tip: put yt-dlp.exe and ffmpeg.exe next to Melodify.exe to make it fully portable."
