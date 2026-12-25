param([int]$Jobs=8,[switch]$ConfigureOnly)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$src = "$root\upstream\blender"
$build = "$root\target\blender522"
$libs = "$src\lib\windows_x64"
$env:TEMP = $env:TMP = "$root\target\tmp"
New-Item -ItemType Directory -Force $env:TEMP | Out-Null
if ((git -C $src rev-parse HEAD) -ne 'd13f752e3b9c4f8c261cda552b1021f8bcc0382c') { throw 'Unexpected Blender revision' }
if (!(Test-Path "$libs\.git")) {
    git -C $src submodule update --init --checkout --depth 1 lib/windows_x64
    if ($LASTEXITCODE) {throw 'Blender library checkout failed'}
}
if ((git -C $libs rev-parse HEAD) -ne '60d6e96b917568278d400a4024c98da0fb777338') { throw 'Unexpected library revision' }
git -C $libs lfs pull
if ($LASTEXITCODE) {throw 'Git LFS pull failed'}
if (git -C $libs lfs ls-files | Select-String '^[0-9a-f]+ - ') {throw 'Missing LFS payloads'}
if (!(Test-Path "$root\target\win-build\sdk\c\bin\10.0.26100.0\x64\rc.exe") -or !(Test-Path "$root\target\win-build\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\cl.exe")) {
    python "$PSScriptRoot\bootstrap_windows.py"
    if ($LASTEXITCODE) {throw 'Toolchain setup failed'}
}
. "$PSScriptRoot\msvc_local.ps1"
cmake -S $src -B $build -G Ninja -DCMAKE_C_COMPILER=cl -DCMAKE_CXX_COMPILER=cl -DCMAKE_BUILD_TYPE=Release -DCMAKE_EXPORT_COMPILE_COMMANDS=ON -DWITH_WINDOWS_BUNDLE_CRT=OFF -DWITH_WINDOWS_RELEASE_STRIPPED_PDB=OFF "-DMSVC_REDIST_DIR:PATH=$($env:VCToolsRedistDir.TrimEnd('\'))"
if ($LASTEXITCODE) {throw 'CMake configure failed'}
if (!$ConfigureOnly) {
    cmake --build $build --parallel $Jobs
    if ($LASTEXITCODE) {throw 'Blender build failed'}
    cmake --install $build --prefix "$build\install"
    if ($LASTEXITCODE) {throw 'Blender install failed'}
    & "$build\install\blender.exe" --background --factory-startup --version
    if ($LASTEXITCODE) {throw 'Blender smoke test failed'}
}
