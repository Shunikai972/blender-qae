. "$PSScriptRoot\msvc_local.ps1"
$libs = "$root\upstream\blender\lib\windows_x64"
$dir = "$root\target\oidn"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
& cl.exe /nologo /std:c++17 /EHsc /O2 /MD "/I$libs\openimagedenoise\include" "$PSScriptRoot\oidn_filter.cpp" "$libs\openimagedenoise\lib\openimagedenoise.lib" "/Fo$dir\filter.obj" "/Fe$dir\aether-oidn.exe"
if ($LASTEXITCODE) {throw "OIDN build failed"}
foreach ($name in 'OpenImageDenoise','OpenImageDenoise_core','OpenImageDenoise_device_cpu') {
    Copy-Item -LiteralPath "$libs\openimagedenoise\bin\$name.dll" -Destination $dir
}
Copy-Item -LiteralPath "$libs\tbb\bin\tbb12.dll" -Destination $dir
