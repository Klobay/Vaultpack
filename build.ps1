$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

cargo build --release
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

New-Item -ItemType Directory -Force dist | Out-Null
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
if (-not $nsis) {
    throw "NSIS not found, so the installer was not built. Install it with:  winget install NSIS.NSIS  (then reopen PowerShell and run this again)"
}

Write-Host "Using $nsis"
& $nsis installer\vaultpack.nsi
if ($LASTEXITCODE -ne 0) { throw "makensis failed" }
if (-not (Test-Path dist\Vaultpack-Setup.exe)) { throw "Vaultpack-Setup.exe was not created" }

Write-Host "Done:"
Get-ChildItem dist\*.exe | ForEach-Object { Write-Host "  $($_.Name)" }
