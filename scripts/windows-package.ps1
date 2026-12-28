# Builds herder-ck's installer, target\installer\herder-ck-setup-<version>.exe, with its
# .sha256 beside it: herder.exe and the web app, herder-ck.exe (window, tray icon and updates),
# then Inno Setup. The version is herder-tray's, in crates\herder-tray\Cargo.toml.
#
#   powershell -ExecutionPolicy Bypass -File scripts\windows-package.ps1
#
# Needs what WINDOWS.md lists for building, plus Inno Setup 6 (winget install JRSoftware.InnoSetup).
# GitHub Actions runs this for each release (.github/workflows/windows-release.yml).

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $env:LOCALAPPDATA 'Programs\herder-buildtools\bin'
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$tools;$env:PATH"
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = '3' }

function Invoke-Step($what, [scriptblock]$run) {
    Write-Host "== $what" -ForegroundColor Cyan
    & $run
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit $LASTEXITCODE)" }
}

Set-Location $repo
$manifest = Get-Content (Join-Path $repo 'crates\herder-tray\Cargo.toml') -Raw
if ($manifest -notmatch '(?m)^version = "([^"]+)"') { throw 'crates\herder-tray\Cargo.toml has no version' }
$version = $Matches[1]

Invoke-Step 'Building herder and herder-ck' { cargo build --release --locked -p herder -p herder-tray }
Push-Location (Join-Path $repo 'crates\herder-web')
try {
    Invoke-Step 'Building the web app' { trunk build --release --locked }
} finally {
    Pop-Location
}

Write-Host '== Gathering the files' -ForegroundColor Cyan
$stage = Join-Path $repo 'target\herder-ck-stage'
if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item (Join-Path $repo 'target\release\herder.exe') $stage
Copy-Item (Join-Path $repo 'target\release\herder-ck.exe') $stage
Copy-Item -Recurse (Join-Path $repo 'crates\herder-web\dist') (Join-Path $stage 'web')

$iscc = @(
    (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
    (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
    (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed: winget install JRSoftware.InnoSetup' }
Invoke-Step "Making the installer, version $version" {
    & $iscc /Q "/DAppVersion=$version" "/DStage=$stage" (Join-Path $repo 'installer\herder-ck.iss')
}

$setup = Join-Path $repo "target\installer\herder-ck-setup-$version.exe"
$hash = (Get-FileHash -Algorithm SHA256 $setup).Hash.ToLower()
Set-Content -Encoding ascii -NoNewline -Path "$setup.sha256" -Value "$hash  herder-ck-setup-$version.exe`n"
Write-Host "Done: $setup" -ForegroundColor Green
Write-Host "sha256 $hash"
