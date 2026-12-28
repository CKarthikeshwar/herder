# Builds herder-ck (herder, its web app and the herder-ck launcher) into its installer and
# installs it for this user, replacing what is installed. With -Update it first merges the latest herder (origin/main) into this branch;
# with -Check it only says how many new herder changes there are, and which of them touch
# files this branch changed too, then stops.
#
#   powershell -ExecutionPolicy Bypass -File scripts\windows-install.ps1 [-Update | -Check]
#
# Needs: rustup, the Visual Studio C++ build tools, LLVM (clang), Python 3, and trunk and
# wasm-bindgen in %LOCALAPPDATA%\Programs\herder-buildtools\bin (see WINDOWS.md).

param([switch]$Update, [switch]$Check)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$tools = Join-Path $env:LOCALAPPDATA 'Programs\herder-buildtools\bin'
$env:PATH = "$env:USERPROFILE\.cargo\bin;C:\Program Files\LLVM\bin;$tools;$env:PATH"
# Fewer parallel jobs: the default runs out of memory on a laptop.
$env:CARGO_BUILD_JOBS = '3'

function Invoke-Step($what, [scriptblock]$run) {
    Write-Host "== $what" -ForegroundColor Cyan
    & $run
    if ($LASTEXITCODE -ne 0) { throw "$what failed (exit $LASTEXITCODE)" }
}

Set-Location $repo

if ($Check -or $Update) {
    Invoke-Step 'Fetching the latest herder' { git fetch --quiet origin main }
    $base = (git merge-base HEAD origin/main).Trim()
    $new = [int](git rev-list --count HEAD..origin/main)
    if ($new -eq 0) {
        Write-Host 'This branch already has every herder change.' -ForegroundColor Green
        if ($Check) { exit 0 }
    } else {
        $theirs = @(git diff --name-only $base origin/main)
        $ours = @(git diff --name-only $base) + @(git ls-files --others --exclude-standard)
        $both = @($theirs | Where-Object { $ours -contains $_ } | Sort-Object -Unique)
        Write-Host "$new new herder changes; $($both.Count) of the files they touch were changed here too."
        if ($Check) {
            $both | ForEach-Object { Write-Host "  $_" }
            exit 0
        }
    }
}

if ($Update -and $new -gt 0) {
    if (git status --porcelain) { throw 'The repository has uncommitted changes: commit them first.' }
    git merge --no-edit origin/main
    if ($LASTEXITCODE -ne 0) {
        $clashes = @(git diff --name-only --diff-filter=U)
        git merge --abort
        Write-Host 'The new herder changes clash with this branch in these files, so nothing was merged:' -ForegroundColor Yellow
        $clashes | ForEach-Object { Write-Host "  $_" }
        Write-Host 'Merge by hand (git merge origin/main), or ask Claude to, then run this script again.'
        exit 1
    }
}

# The same installer herder-ck's releases ship, run silently: it stops herder, replaces it,
# keeps sessions and settings, and starts herder and the tray icon again.
Invoke-Step 'Building the installer' { powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot 'windows-package.ps1') }
$setup = Get-ChildItem (Join-Path $repo 'target\installer\herder-ck-setup-*.exe') | Sort-Object LastWriteTime | Select-Object -Last 1
Write-Host "== Installing $($setup.Name)" -ForegroundColor Cyan
$run = Start-Process -FilePath $setup.FullName -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
if ($run.ExitCode -ne 0) { throw "the installer failed (exit $($run.ExitCode))" }

# An install from before herder-ck, by an older version of this script: no longer used.
$old = Join-Path $env:LOCALAPPDATA 'Programs\herder'
if (Test-Path (Join-Path $old 'herder.exe')) {
    Write-Host "== Removing the old install in $old" -ForegroundColor Cyan
    try { Remove-Item -Recurse -Force $old } catch { Write-Host "  (some files are in use; delete $old later)" }
}
$oldShortcut = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\herder.lnk'
if (Test-Path $oldShortcut) { Remove-Item -Force $oldShortcut }

$exe = Join-Path $env:LOCALAPPDATA 'Programs\herder-ck\herder.exe'
Start-Sleep -Seconds 3
Invoke-Step 'Checking' { & $exe doctor }
Write-Host 'Done. Open herder-ck from the Start menu.' -ForegroundColor Green
