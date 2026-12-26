[CmdletBinding()]
param(
    [ValidateSet("stdio", "http")][string]$Transport = "stdio",
    [ValidateRange(1024, 65535)][int]$Port = 8787,
    [string]$Executable = ""
)
$ErrorActionPreference = 'Stop'
$Root = Split-Path -Parent $PSScriptRoot
Set-Location -LiteralPath $Root
if ($Executable) { $Exe = (Resolve-Path -LiteralPath $Executable).Path }
else { $Exe = Join-Path $Root 'target\debug\aether.exe' }
if (-not (Test-Path -LiteralPath $Exe -PathType Leaf)) {
    throw 'Build the CLI first: cargo build --locked --bin aether (or supply -Executable).'
}
if ($Transport -eq 'stdio') { & $Exe mcp-stdio }
else { & $Exe mcp-http "127.0.0.1:$Port" }
exit $LASTEXITCODE
