# Removes herder-ck from this Windows user with its own uninstaller, as Settings > Apps does:
# its background service, program, Start menu entry and tray icon. Sessions, settings and
# sign-ins stay, so installing again picks up where it left off; with -Purge they go too.
#
#   powershell -ExecutionPolicy Bypass -File scripts\windows-uninstall.ps1 [-Purge]
#
# -Purge deletes %USERPROFILE%\.local\share\herder (sessions, chats, transcripts) and
# %USERPROFILE%\.config\herder (settings, paired machines). It never touches the source
# folder, the build tools, or the Claude account folders (%USERPROFILE%\.claude-*).

param([switch]$Purge)

$ErrorActionPreference = 'Stop'
$install = Join-Path $env:LOCALAPPDATA 'Programs\herder-ck'
$data = Join-Path $env:USERPROFILE '.local\share\herder'
$config = Join-Path $env:USERPROFILE '.config\herder'

if ($Purge) {
    Write-Host "This also deletes every herder session and setting:" -ForegroundColor Yellow
    Write-Host "  $data"
    Write-Host "  $config"
    $answer = Read-Host 'Type DELETE to go on'
    if ($answer -ne 'DELETE') { Write-Host 'Nothing removed.'; exit 1 }
}

$uninstaller = Get-ChildItem (Join-Path $install 'unins*.exe') -ErrorAction SilentlyContinue | Select-Object -First 1
if ($uninstaller) {
    Write-Host '== Uninstalling herder-ck' -ForegroundColor Cyan
    $run = Start-Process -FilePath $uninstaller.FullName -ArgumentList '/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait -PassThru
    if ($run.ExitCode -ne 0) { throw "the uninstaller failed (exit $($run.ExitCode))" }
} else {
    Write-Host 'herder-ck is not installed.'
}

if ($Purge) {
    Write-Host '== Removing sessions and settings' -ForegroundColor Cyan
    Get-Process herder -ErrorAction SilentlyContinue | Stop-Process -Force
    foreach ($dir in @($data, $config)) {
        if (Test-Path $dir) { Remove-Item -Recurse -Force $dir }
    }
}

Write-Host 'Done.' -ForegroundColor Green
if (-not $Purge) {
    Write-Host "Sessions and settings are kept in $data and $config; run again with -Purge to delete them."
}
