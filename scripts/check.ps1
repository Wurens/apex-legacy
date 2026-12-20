$ErrorActionPreference = 'Stop'
Set-Location (Split-Path $PSScriptRoot -Parent)
. "$PSScriptRoot/env.ps1"
function Invoke-Check([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program $Arguments failed ($LASTEXITCODE)" }
}
Invoke-Check cargo @('fmt','--all','--check')
Invoke-Check cargo @('check','--workspace','--locked')
Invoke-Check cargo @('clippy','--workspace','--all-targets','--locked','--','-D','warnings')
Invoke-Check cargo @('test','--workspace','--locked')
Invoke-Check npm.cmd @('run','check')
Invoke-Check npm.cmd @('test')
Invoke-Check npm.cmd @('run','build')
