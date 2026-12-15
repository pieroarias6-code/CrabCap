param([string]$Compiler, [switch]$Offline)
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    if (-not $Compiler) {
        $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        $Compiler = @(
            $command.Source
            "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe"
            "$PWD\target\crabcap-tools\compiler\ISCC.exe"
        ) | Where-Object { $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) } | Select-Object -First 1
    }
    if (-not $Compiler) { throw 'Falta Inno Setup. Indica su ISCC.exe con -Compiler.' }
    $options = @('build','--release','--locked')
    if ($Offline) { $options += '--offline' }
    & cargo @options
    if ($LASTEXITCODE -ne 0) { throw 'Error al compilar CrabCap.' }
    & $Compiler '/Qp' 'installer\CrabCap.iss'
    if ($LASTEXITCODE -ne 0) { throw 'Error al crear el instalador.' }
    $version = (Get-Item -LiteralPath 'target\release\crabcap.exe').VersionInfo.ProductVersion
    $setup = "outputs\CrabCap-$version-Windows-x64-Setup.exe"
    $file = Get-Item -LiteralPath $setup
    $digest = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    "$digest  $($file.Name)" | Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
    Write-Output $file.FullName
} finally {
    Pop-Location
}
