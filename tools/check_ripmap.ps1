. "$PSScriptRoot\msvc_local.ps1"
$libs="$root\upstream\blender\lib\windows_x64"
$dir="$root\target\rip129"
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$env:PATH="$libs\openexr\bin;$libs\imath\bin;$libs\openjph\bin;$env:PATH"
& cl.exe /nologo /std:c++17 /EHsc /O2 /MD /DOPENEXR_DLL /DIMATH_DLL "/I$libs\openexr\include" "/I$libs\openexr\include\OpenEXR" "/I$libs\imath\include" "/I$libs\imath\include\Imath" "$root\tests\differential\ripmap129.cpp" "$libs\openexr\lib\OpenEXR.lib" "$libs\imath\lib\Imath.lib" "/Fo$dir\ref.obj" "/Fe$dir\ref.exe"
if ($LASTEXITCODE) {throw "OpenEXR fixture build failed"}
& "$dir\ref.exe" "$dir\down.exr" "$dir\up.exr" | Set-Content -Encoding Ascii -LiteralPath "$dir\levels.txt"
if ($LASTEXITCODE) {throw "OpenEXR fixture generation failed"}
& cargo run --quiet --manifest-path "$root\Cargo.toml" --example ripmap129 -p aether_io -- "$dir"
if ($LASTEXITCODE) {throw "OpenEXR RIP map mismatch"}
