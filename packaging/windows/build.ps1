param(
    [string] $OutputDirectory
)

$ErrorActionPreference = 'Stop'
$scriptDirectory = Split-Path -Parent $MyInvocation.MyCommand.Path
$repositoryRoot = (Resolve-Path (Join-Path $scriptDirectory '..\..')).Path
if ([string]::IsNullOrWhiteSpace($OutputDirectory)) {
    $OutputDirectory = Join-Path $repositoryRoot 'dist'
}
$OutputDirectory = [System.IO.Path]::GetFullPath($OutputDirectory)

$hostTriple = (& rustc -vV | Where-Object { $_ -like 'host: *' }) -replace '^host: ', ''
if ($LASTEXITCODE -ne 0 -or $hostTriple -ne 'x86_64-pc-windows-msvc') {
    throw "Run this script from an x64 Windows MSVC Rust environment (detected: $hostTriple)."
}

$iscc = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
if ($iscc) {
    $isccPath = $iscc.Source
}
if (-not $isccPath) {
    $compilerCandidates = @(
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe')
    )
    foreach ($compilerCandidate in $compilerCandidates) {
        if (Test-Path -LiteralPath $compilerCandidate) {
            $isccPath = $compilerCandidate
            break
        }
    }
}
if (-not $isccPath) {
    throw 'Inno Setup 6 was not found. Install it and make ISCC.exe available on PATH.'
}

$versionLine = Select-String -Path (Join-Path $repositoryRoot 'Cargo.toml') -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $versionLine -or $versionLine.Matches[0].Groups[1].Value -notmatch '^\d+\.\d+\.\d+$') {
    throw 'Cargo.toml must define a three-part package version.'
}
$version = $versionLine.Matches[0].Groups[1].Value
$binaryPath = Join-Path $repositoryRoot 'target\release\openvivi.exe'

Push-Location $repositoryRoot
try {
    & cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE." }
} finally {
    Pop-Location
}
if (-not (Test-Path -LiteralPath $binaryPath)) {
    throw "Release executable was not produced: $binaryPath"
}

New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
$compilerArguments = @(
    "/DAppVersion=$version",
    "/DSourceDir=$repositoryRoot\target\release",
    "/DOutputDir=$OutputDirectory",
    (Join-Path $scriptDirectory 'openvivi.iss')
)
& $isccPath @compilerArguments
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed with exit code $LASTEXITCODE." }

$installerPath = Join-Path $OutputDirectory "OpenViVi-$version-windows-x64-setup.exe"
Write-Output "Built $installerPath"
