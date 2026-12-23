param(
    [string]$Destination = 'dist'
)


$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    cargo build --release --locked --bins
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    Copy-Item -LiteralPath target/release/kaudio-gui.exe,target/release/kaudio.exe -Destination $Destination
    Get-Item -LiteralPath (Join-Path $Destination 'kaudio-gui.exe'),(Join-Path $Destination 'kaudio.exe') | Select-Object Name,Length
}
finally {
    Pop-Location
}
