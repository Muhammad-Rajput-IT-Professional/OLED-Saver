param([string]$CompilerPath, [switch]$SkipBuild)
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (-not $CompilerPath) {
        $command = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        $candidates = @(
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 7\ISCC.exe",
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "$env:ProgramFiles\Inno Setup 7\ISCC.exe"
        )
        if ($command) { $CompilerPath = $command.Source }
        else { $CompilerPath = $candidates | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1 }
    }
    if (-not $CompilerPath -or -not (Test-Path -LiteralPath $CompilerPath)) {
        throw 'Inno Setup 6.3 or later is required. Pass its ISCC.exe path with -CompilerPath.'
    }
    if (-not $SkipBuild) {
        & $env:ComSpec /d /c ('call "' + (Join-Path $PSScriptRoot 'build.bat') + '"')
        if ($LASTEXITCODE -ne 0) { throw 'Rust release build failed.' }
    }
    $manifest = Get-Content -LiteralPath Cargo.toml -Raw
    $version = [regex]::Match($manifest, '(?m)^version\s*=\s*"([^"]+)"').Groups[1].Value
    if (-not $version) { throw 'Could not read the package version from Cargo.toml.' }
    foreach ($architecture in @('x64', 'arm64')) {
        & $CompilerPath /Qp "/DAppVersion=$version" "/DArch=$architecture" (Join-Path $PSScriptRoot 'packaging\OLEDSaver.iss')
        if ($LASTEXITCODE -ne 0) { throw "Installer build failed for $architecture." }
    }
    Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot 'dist') -Filter "OLEDSaverRust-Setup-*-$version.exe" |
        Select-Object Name, Length
}
finally { Pop-Location }
