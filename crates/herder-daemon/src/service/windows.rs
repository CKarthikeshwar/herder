//! The herder service on Windows: a scheduled task, without a window, that starts at login.
//! It stands where the systemd module does, with the same functions.
//!
//! The task needs no administrator: it is the user's own, run while they are logged in. What
//! the daemon writes goes to `%LOCALAPPDATA%\herder\logs`.

use std::os::windows::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{Context, Result, bail};

use super::{Service, State};

pub const UNIT: &str = "herder.service";

/// The task's name: the unit's, without systemd's suffix.
fn task(unit: &str) -> &str {
    unit.strip_suffix(".service").unwrap_or(unit)
}

/// Where `service` logs.
pub fn log_path(service: &Service) -> Result<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(local)
        .join("herder")
        .join("logs")
        .join(service.log))
}

/// Runs `script` in PowerShell, which reads its values from the environment `vars`, so that no
/// path or name is ever read as part of the script.
fn powershell(script: &str, vars: &[(&str, &str)]) -> Result<String> {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("$ErrorActionPreference = 'Stop'\n{script}"))
        .envs(vars.iter().copied())
        .stdin(Stdio::null())
        .output()
        .context("running powershell")?;
    if !output.status.success() {
        bail!(
            "Task Scheduler refused: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// The script the task runs for `service`, next to its logs.
fn script_path(service: &Service) -> Result<PathBuf> {
    let log = log_path(service)?;
    let dir = log.parent().and_then(Path::parent);
    Ok(dir
        .context("the log has no folder")?
        .join(format!("{}.cmd", task(service.unit))))
}

/// The script that runs `exe` with `args`, appending what it writes to `log`. A script,
/// since `conhost` drops the quotes of a command line given to it in parts.
fn script(exe: &Path, args: &[String], log: &Path) -> Result<String> {
    let exe = exe.display().to_string();
    let log = log.display().to_string();
    for text in args.iter().chain([&exe, &log]) {
        // `cmd` reads these even between quotes, or they end the quotes.
        if text.contains(['"', '%']) {
            bail!("{text} cannot be passed to a scheduled task: it holds a `\"` or a `%`");
        }
    }
    let args: String = args.iter().map(|arg| format!(" \"{arg}\"")).collect();
    // Windows leaves `HOME` unset, which the daemon and what it starts look for.
    // Paths are written as UTF-8, whatever the console's code page is.
    Ok(format!(
        "@echo off\r\nchcp 65001 >nul\r\n\
         if not defined HOME set \"HOME=%USERPROFILE%\"\r\n\"{exe}\"{args} >> \"{log}\" 2>&1\r\n"
    ))
}

pub fn install(service: &Service) -> Result<()> {
    if !service.env_files.is_empty() {
        bail!("Windows cannot run a {} as a service yet", service.name);
    }
    let exe = service.program()?;
    let log = log_path(service)?;
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    let command = script(&exe, &service.args, &log)?;
    let path = script_path(service)?;
    let arguments = format!("--headless \"{}\"", path.display());
    let name = task(service.unit);
    stop(service)?;
    std::fs::write(&path, command).with_context(|| format!("writing {}", path.display()))?;
    // A laptop on battery keeps the daemon, and nothing ends it for running long.
    powershell(
        r#"$user = "$env:USERDOMAIN\$env:USERNAME"
$action = New-ScheduledTaskAction -Execute 'conhost.exe' -Argument $env:HERDER_TASK_ARGS -WorkingDirectory $env:USERPROFILE
$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user
$principal = New-ScheduledTaskPrincipal -UserId $user -LogonType Interactive -RunLevel Limited
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName $env:HERDER_TASK -Description $env:HERDER_TASK_ABOUT -Action $action -Trigger $trigger -Principal $principal -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $env:HERDER_TASK"#,
        &[
            ("HERDER_TASK", name),
            ("HERDER_TASK_ABOUT", service.description),
            ("HERDER_TASK_ARGS", &arguments),
        ],
    )?;
    println!(
        "{} installed: it starts at login, and logs to {}",
        service.name,
        log.display()
    );
    Ok(())
}

/// Ends the task and the daemon it started, which ending the task alone may leave running.
fn stop(service: &Service) -> Result<()> {
    let script = script_path(service)?.display().to_string();
    powershell(
        r#"if (Get-ScheduledTask -TaskName $env:HERDER_TASK -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $env:HERDER_TASK
}
# The shell running this service's script, with everything it started.
Get-CimInstance Win32_Process -Filter "Name='cmd.exe'" |
    Where-Object { $_.CommandLine -and $_.CommandLine.Contains($env:HERDER_SCRIPT) } |
    ForEach-Object { taskkill.exe /T /F /PID $_.ProcessId | Out-Null }"#,
        &[
            ("HERDER_TASK", task(service.unit)),
            ("HERDER_SCRIPT", &script),
        ],
    )?;
    Ok(())
}

pub fn uninstall(service: &Service) -> Result<()> {
    if !is_installed(service) {
        println!("{} is not installed", service.name);
        return Ok(());
    }
    stop(service)?;
    powershell(
        "Unregister-ScheduledTask -TaskName $env:HERDER_TASK -Confirm:$false",
        &[("HERDER_TASK", task(service.unit))],
    )?;
    let script = script_path(service)?;
    std::fs::remove_file(&script).with_context(|| format!("removing {}", script.display()))?;
    println!("{} uninstalled", service.name);
    Ok(())
}

pub fn restart(service: &Service) -> Result<()> {
    if !is_installed(service) {
        bail!(
            "{} is not installed: run {}",
            service.name,
            service.installer
        );
    }
    stop(service)?;
    powershell(
        "Start-ScheduledTask -TaskName $env:HERDER_TASK",
        &[("HERDER_TASK", task(service.unit))],
    )?;
    println!("{} restarted", service.name);
    Ok(())
}

/// The task's state as Task Scheduler names it: `Ready`, `Running` or `Disabled`; `None`
/// when there is no task.
fn task_state(unit: &str) -> Option<String> {
    powershell(
        "(Get-ScheduledTask -TaskName $env:HERDER_TASK -ErrorAction SilentlyContinue).State",
        &[("HERDER_TASK", task(unit))],
    )
    .ok()
    .filter(|state| !state.is_empty())
}

/// Prints the task's state; exits 0 when it runs and 3 when it does not, as `systemctl`.
pub fn status() -> Result<ExitStatus> {
    let state = task_state(UNIT);
    println!(
        "herder service: {}",
        state.as_deref().unwrap_or("not installed")
    );
    let code = if state.as_deref() == Some("Running") {
        0
    } else {
        3
    };
    Ok(ExitStatus::from_raw(code))
}

pub fn is_installed(service: &Service) -> bool {
    task_state(service.unit).is_some()
}

/// A restart goes through [`restart`]; the daemon never needs to know it is the task's.
pub fn runs_this_process(_: &Service) -> bool {
    false
}

pub fn is_active() -> bool {
    task_state(UNIT).as_deref() == Some("Running")
}

pub fn state() -> Option<State> {
    let state = task_state(UNIT);
    Some(State {
        installed: state.is_some(),
        enabled: state.as_deref().is_some_and(|state| state != "Disabled"),
        active: state.as_deref() == Some("Running"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_quotes_paths_with_spaces() {
        let script = script(
            Path::new(r"C:\Program Files\herder.exe"),
            &["daemon".to_owned()],
            Path::new(r"C:\a b\daemon.log"),
        )
        .unwrap();
        assert!(script.ends_with(
            "\"C:\\Program Files\\herder.exe\" \"daemon\" >> \"C:\\a b\\daemon.log\" 2>&1\r\n"
        ));
    }
}
