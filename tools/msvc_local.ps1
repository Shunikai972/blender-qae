$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..").Path
$kit = "$root\target\win-build\sdk\c"
$vc = "$root\target\win-build\VC\Tools\MSVC\14.44.35207"
$env:VCToolsInstallDir = "$vc\"
$env:VCToolsRedistDir = "$root\target\win-build\VC\Redist\MSVC\14.44.35112\"
$env:WindowsSdkDir = "$kit\"
$env:WindowsSDKVersion = "10.0.26100.0\"
$inc = "$kit\Include\10.0.26100.0"
$env:INCLUDE = "$vc\include;$inc\ucrt;$inc\shared;$inc\um;$inc\winrt;$inc\cppwinrt"
$env:LIB = "$vc\lib\x64;$kit\um\x64;$kit\ucrt\x64"
$env:PATH = "$vc\bin\Hostx64\x64;$kit\bin\10.0.26100.0\x64;$env:PATH"
$env:TEMP = $env:TMP = "$root\target\tmp"
$env:PYTHONDONTWRITEBYTECODE = '1'
