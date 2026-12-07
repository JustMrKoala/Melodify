# Build Melodify (pywebview) with icon
# Run from project root in the venv activated or via full path

$ErrorActionPreference = "Stop"

Write-Host "=== Building Melodify (webview edition) ===" -ForegroundColor Cyan

# Make sure we are in the right folder
if (-not (Test-Path "melodifywebview.py")) {
    Write-Error "Run this from the Melodify project root"
    exit 1
}

# Clean previous
if (Test-Path "dist") { Remove-Item -Recurse -Force dist }
if (Test-Path "build") { Remove-Item -Recurse -Force build }

# Use the spec (recommended for complex data/hooks)
pyinstaller --clean --noconfirm melodify.spec

if ($LASTEXITCODE -ne 0) {
    Write-Error "PyInstaller failed"
    exit 1
}

$exe = "dist\Melodify.exe"
if (Test-Path $exe) {
    Write-Host "`nBuild successful!" -ForegroundColor Green
    Write-Host "Executable: $((Resolve-Path $exe).Path)"
    Write-Host "Icon embedded: icon.ico"

    # Optional: show file info
    $item = Get-Item $exe
    Write-Host "Size: $([math]::Round($item.Length / 1MB, 2)) MB"
} else {
    Write-Warning "Expected exe not found at $exe"
}

Write-Host "`nDone. You can distribute dist\Melodify.exe" -ForegroundColor Green
