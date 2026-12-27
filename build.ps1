$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

# The version the app reports and compares against GitHub releases. Tag the release "v<version>".
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
Write-Host "Building Vaultpack $version"

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

New-Item -ItemType Directory -Force dist | Out-Null
Remove-Item dist\Vaultpack-Setup.exe, dist\SHA256SUMS.txt -ErrorAction SilentlyContinue
Copy-Item target\release\vaultpack.exe dist\Vaultpack-Portable.exe -Force

# Find makensis: PATH, both Program Files folders, then the NSIS registry key.
$nsis = (Get-Command makensis.exe -ErrorAction SilentlyContinue).Source
if (-not $nsis) {
    $candidates = @(
        "${env:ProgramFiles(x86)}\NSIS\makensis.exe",
        "$env:ProgramFiles\NSIS\makensis.exe"
    )
    foreach ($key in "HKLM:\SOFTWARE\NSIS", "HKLM:\SOFTWARE\WOW6432Node\NSIS", "HKCU:\SOFTWARE\NSIS") {
        $dir = (Get-ItemProperty $key -ErrorAction SilentlyContinue).'(default)'
        if ($dir) { $candidates += Join-Path $dir "makensis.exe" }
    }
    $nsis = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
}
if ($nsis) {
    Write-Host "Using $nsis"
    & $nsis "/DVERSION=$version" installer\vaultpack.nsi
    if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
    if (-not (Test-Path dist\Vaultpack-Setup.exe)) { throw "Vaultpack-Setup.exe was not created" }
} else {
    Write-Warning "NSIS not found, so the installer was not built. Install it with:  winget install NSIS.NSIS  (then reopen PowerShell and run this again)"
}

# Checksums the in-app updater verifies every download against. Upload this file with the exes.
Get-ChildItem dist\*.exe | ForEach-Object { "{0}  {1}" -f (Get-FileHash $_ -Algorithm SHA256).Hash.ToLower(), $_.Name } | Set-Content -Encoding ascii dist\SHA256SUMS.txt

Write-Host ""
Write-Host "Done. Upload these to a GitHub release tagged v$version :"
Get-ChildItem dist\*.exe, dist\SHA256SUMS.txt | ForEach-Object { Write-Host "  $($_.Name)" }
