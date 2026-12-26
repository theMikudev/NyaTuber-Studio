$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    function Invoke-StudioBuildStep([string] $Tool, [string[]] $Arguments) {
        & $Tool @Arguments
        if ($LASTEXITCODE -ne 0) { throw "Fehler beim Aufruf von $Tool ($LASTEXITCODE)" }
    }
    Invoke-StudioBuildStep 'npm.cmd' @('ci','--no-audit','--no-fund')
    Invoke-StudioBuildStep 'npm.cmd' @('run','build')
    Invoke-StudioBuildStep 'cargo' @('test','--lib','--locked')
    Invoke-StudioBuildStep 'cargo' @('build','--target','x86_64-pc-windows-msvc','--release','--locked')
    $exe = 'target\x86_64-pc-windows-msvc\release\NyaTuber-Studio.exe'
    Get-FileHash -Algorithm SHA256 $exe
} finally {
    Pop-Location
}
