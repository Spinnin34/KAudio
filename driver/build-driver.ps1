param([string]$NuGet, [string]$Destination)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $root 'target/driver-tools'
$upstream = Join-Path $root 'target/driver-source'
$pin = 'd49bb7d72f3651952b2b6e4ad28d14fe2247eb69'
if (!$Destination) { $Destination = Join-Path $root 'dist/driver-x64' }
$destinationPath = (New-Item -Force -ItemType Directory $Destination).FullName
New-Item -Force -ItemType Directory $tools | Out-Null
if (!(Test-Path "$upstream/.git")) {
    git init -q $upstream
    git -C $upstream remote add origin https://github.com/microsoft/Windows-driver-samples.git
    git -C $upstream sparse-checkout init --cone
    git -C $upstream sparse-checkout set audio/simpleaudiosample
    git -C $upstream fetch -q --filter=blob:none --depth=1 origin $pin
    if ($LASTEXITCODE) { throw 'No se pudo obtener la fuente de Microsoft.' }
    git -C $upstream checkout -q --detach $pin
}
if ((git -C $upstream rev-parse HEAD) -ne $pin) { throw 'Revisión del controlador de referencia inesperada.' }
$patch = Join-Path $PSScriptRoot 'render.patch'
git -C $upstream apply --reverse --check --quiet $patch 2>$null
if ($LASTEXITCODE) {
    git -C $upstream apply $patch
    if ($LASTEXITCODE) { throw 'No se pudo aplicar la adaptación de KAudio.' }
}
$wdk = Join-Path $tools 'Microsoft.Windows.WDK.x64.10.0.26100.6584/c'
if (!(Test-Path $wdk)) {
    if (!$NuGet) { $NuGet = (Get-Command nuget.exe -ErrorAction Stop).Source }
    & $NuGet install Microsoft.Windows.WDK.x64 -Version 10.0.26100.6584 -Source https://api.nuget.org/v3/index.json -OutputDirectory $tools -NonInteractive
    if ($LASTEXITCODE) { throw 'Error al obtener el WDK.' }
}
$vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
Import-Module "$vs/Common7/Tools/Microsoft.VisualStudio.DevShell.dll"
Enter-VsDevShell -VsInstallPath $vs -SkipAutomaticLocation -DevCmdArguments '-arch=x64 -host_arch=x64' | Out-Null
$src = "$upstream/audio/simpleaudiosample/Source"
$version = '10.0.26100.0'
$obj = (New-Item -Force -ItemType Directory "$root/target/driver-obj").FullName
$includes = @("$wdk/Include/$version/km", "$wdk/Include/$version/km/crt", "$wdk/Include/wdf/kmdf/1.31", "$src/Inc","$src/Main","$src/Utilities","$src/Filters")
$flags = @('/nologo','/c','/O2','/GS','/kernel','/GR-','/Zp8','/Gy','/D_AMD64_','/DAMD64','/D_USE_WAVERT_','/D_USE_IPortClsRuntimePower','/D_NEW_DELETE_OPERATORS_','/DNTDDI_VERSION=0x0A00000B','/D_WIN32_WINNT=0x0A00','/DWINVER=0x0A00','/DKMDF_VERSION_MAJOR=1','/DKMDF_VERSION_MINOR=31')
$cpp = Get-ChildItem "$src/Main/*.cpp","$src/Filters/*.cpp","$src/Utilities/*.cpp"
Push-Location $obj
try {
    & cl.exe @flags @($includes | ForEach-Object { "/I$_" }) @($cpp.FullName)
    if ($LASTEXITCODE) { throw 'Error de compilación WDK.' }
    $objs = $cpp | ForEach-Object { "$obj/$($_.BaseName).obj" }
    & link.exe /nologo /DRIVER /SUBSYSTEM:NATIVE /ENTRY:FxDriverEntry /NODEFAULTLIB /OPT:REF /INTEGRITYCHECK /DYNAMICBASE /NXCOMPAT "/OUT:$destinationPath/KAudioRender.sys" "/LIBPATH:$wdk/Lib/$version/km/x64" "/LIBPATH:$wdk/Lib/wdf/kmdf/x64/1.31" @objs ntoskrnl.lib hal.lib wmilib.lib portcls.lib stdunk.lib libcntpr.lib ks.lib ksguid.lib uuid.lib wdfldr.lib wdfdriverentry.lib BufferOverflowFastFailK.lib
    if ($LASTEXITCODE) { throw 'Error al enlazar KAudioRender.sys.' }
    & cl.exe /nologo /EHsc /std:c++17 /O2 /MT "$PSScriptRoot/device-setup.cpp" "/Fe:$destinationPath/device-setup.exe"
    if ($LASTEXITCODE) { throw 'Error al compilar el instalador de dispositivo.' }
    Copy-Item "$PSScriptRoot/KAudioRender.inf" $destinationPath -Force
    & "$wdk/bin/$version/x86/Inf2Cat.exe" "/driver:$destinationPath" /os:10_CO_X64 /uselocaltime
    if ($LASTEXITCODE) { throw 'Error al crear el catálogo.' }
} finally { Pop-Location }
