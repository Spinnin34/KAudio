param(
    [Parameter(Mandatory = $true)]
    [string]$WixBin,
    [string]$Destination = 'dist',
    [string]$Binaries
)

$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$work = Join-Path $project 'target/installer'
$versionMatch = Select-String -LiteralPath (Join-Path $project 'Cargo.toml') -Pattern '^version\s*=\s*"(\d+\.\d+\.\d+)"$' | Select-Object -First 1
if (!$versionMatch) { throw 'No se encontró la versión de KAudio en Cargo.toml.' }
$version = $versionMatch.Matches[0].Groups[1].Value
if (!$Binaries) { $Binaries = Join-Path $project "dist/KAudio-$version" }

$WixBin = (Resolve-Path -LiteralPath $WixBin).Path
$Binaries = (Resolve-Path -LiteralPath $Binaries).Path
New-Item -ItemType Directory -Force -Path $work,$Destination | Out-Null
$Destination = (Resolve-Path -LiteralPath $Destination).Path

$object = Join-Path $work 'KAudio.wixobj'
& (Join-Path $WixBin 'candle.exe') -nologo -arch x64 "-dAppVersion=$version" "-dBinaries=$Binaries" "-dSourceRoot=$project" -out $object (Join-Path $PSScriptRoot 'KAudio.wxs')
if ($LASTEXITCODE -ne 0) { throw "Error al compilar el instalador ($LASTEXITCODE)." }

$msi = Join-Path $Destination "KAudio-$version-Setup-x64.msi"
# ICE91 warns about per-user files in a per-machine installation. This package is per-user only.
& (Join-Path $WixBin 'light.exe') -nologo -sice:ICE91 -ext WixUIExtension -cultures:es-es -out $msi -pdbout (Join-Path $work 'KAudio.wixpdb') $object
if ($LASTEXITCODE -ne 0) { throw "Error al vincular el instalador ($LASTEXITCODE)." }
Get-Item -LiteralPath $msi | Select-Object FullName,Length
