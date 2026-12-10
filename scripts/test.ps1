param(
    [string]$ToolRoot = $env:HORIZON_TOOLCHAIN,
    [Parameter(ValueFromRemainingArguments = $true)][string[]]$TestArgs
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'toolchain.ps1')
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    if ($ToolRoot -like '-*') {
        $TestArgs = @($ToolRoot) + $TestArgs
        $ToolRoot = $env:HORIZON_TOOLCHAIN
    }
    $cargo = Initialize-HorizonBuild -ToolRoot $ToolRoot
    & $cargo test --locked @TestArgs
    if ($LASTEXITCODE) { throw 'Cargo test failed.' }
} finally { Pop-Location }
