//! `herder open`: the herder app, signed in, in a window of its own. On a machine whose
//! daemon serves the web app (on Windows, herder-ck), it asks the daemon through its control
//! socket for a one-time code that makes the window this machine's owner, then opens the web
//! app with it: no passkey, terminal or approval. A window that is signed in already ignores
//! the code, which stops working two minutes later.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use herder_daemon::auth::control::{self, Request, Response};

#[derive(clap::Args)]
pub struct Args {
    /// Print the address to open instead of opening it.
    #[arg(long)]
    print: bool,
    /// Daemon config file [default: $XDG_CONFIG_HOME/herder/daemon.toml].
    #[arg(long, value_name = "PATH", env = "HERDER_CONFIG")]
    config: Option<PathBuf>,
}

pub fn run(args: Args) -> Result<()> {
    let config = herder_daemon::Config::load(args.config.as_deref())?;
    let tunnel = config.tunnel.context(
        "the daemon serves no web app connection: add `tunnel = \"127.0.0.1:7448\"` to its \
         daemon.toml, then run `herder service restart`",
    )?;
    let info = match control::request(&config.data_dir, &Request::PairLocal)? {
        Response::Paired(info) => info,
        Response::Error { message } => bail!("{message}"),
        _ => bail!("the daemon sent an unexpected answer"),
    };
    let url = format!(
        "http://{}/#pair={}&fp={}&addr=ws://{tunnel}",
        herder_daemon::web_app::ADDRESS,
        info.code,
        info.fingerprint
    );
    if args.print {
        println!("{url}");
        return Ok(());
    }
    window(&url)
}

/// Opens `url` as an app: in a window of Microsoft Edge or Chrome with no tabs or address bar
/// where one is installed, else in the default browser.
fn window(url: &str) -> Result<()> {
    let app = format!("--app={url}");
    for browser in browsers() {
        if std::process::Command::new(&browser).arg(&app).spawn().is_ok() {
            return Ok(());
        }
    }
    #[cfg(windows)]
    let opened = std::process::Command::new("explorer.exe").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let opened = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let opened = std::process::Command::new("xdg-open").arg(url).spawn();
    opened.map(drop).context("cannot open a browser")
}

/// Chromium browsers that open an app window, most likely first.
fn browsers() -> Vec<PathBuf> {
    let mut found = Vec::new();
    #[cfg(windows)]
    {
        let roots = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"];
        let apps = [
            r"Microsoft\Edge\Application\msedge.exe",
            r"Google\Chrome\Application\chrome.exe",
        ];
        for app in apps {
            for root in roots {
                if let Some(root) = std::env::var_os(root) {
                    let path = PathBuf::from(root).join(app);
                    if path.is_file() {
                        found.push(path);
                    }
                }
            }
        }
    }
    found
}
