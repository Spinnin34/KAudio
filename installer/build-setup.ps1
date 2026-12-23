param([Parameter(Mandatory)][string]$WixBin, [string]$DriverFiles)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String -Path "$root/Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$dist = "$root/dist/KAudio-$version"
$obj = (New-Item -Force -Type Directory "$root/target/installer").FullName
& "$PSScriptRoot/build-msi.ps1" -WixBin $WixBin -Destination $dist
$defines = @("-dAppVersion=$version","-dLogo=$root/assets/kaudio.ico","-dBanner=$root/assets/kaudio-ui.png","-dAppMsi=$dist/KAudio-$version-Setup-x64.msi")
if ($DriverFiles) {
    $DriverFiles = (Resolve-Path $DriverFiles).Path
    $signtool = Get-ChildItem "$([Environment]::GetFolderPath('ProgramFilesX86'))/Windows Kits/10/bin/*/x64/signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
    & $signtool.FullName verify /kp /c "$DriverFiles/kaudiorender.cat" "$DriverFiles/KAudioRender.sys"
    if ($LASTEXITCODE) { throw 'El controlador necesita el catálogo firmado por Microsoft que corresponde al SYS.' }
    & $signtool.FullName verify /kp /c "$DriverFiles/kaudiorender.cat" "$DriverFiles/KAudioRender.inf"
    if ($LASTEXITCODE) { throw 'El catálogo no acredita el INF.' }
    & "$WixBin/candle.exe" -nologo -arch x64 "-dAppVersion=$version" "-dDriverFiles=$DriverFiles" -out "$obj/driver.wixobj" "$PSScriptRoot/driver.wxs"
    if ($LASTEXITCODE) { throw 'Driver MSI: candle' }
    & "$WixBin/light.exe" -nologo -out "$dist/KAudioRender.msi" "$obj/driver.wixobj"
    if ($LASTEXITCODE) { throw 'Driver MSI: light' }
    $defines += "-dDriverMsi=$dist/KAudioRender.msi"
}
& "$WixBin/candle.exe" -nologo -ext WixUtilExtension -ext WixBalExtension @defines -out "$obj/setup.wixobj" "$PSScriptRoot/bundle.wxs"
if ($LASTEXITCODE) { throw 'Setup: candle' }
& "$WixBin/light.exe" -nologo -ext WixBalExtension -ext WixUtilExtension -out "$dist/KAudio-$version-Setup-x64.exe" "$obj/setup.wixobj"
if ($LASTEXITCODE) { throw 'Setup: light' }
