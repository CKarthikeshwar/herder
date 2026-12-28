//! Updates from herder-ck's GitHub releases: the latest release's tag (`ck-v1.2.3`) against
//! this program's version, and its installer, `herder-ck-setup-1.2.3.exe`, checked against
//! the `.sha256` file beside it, run silently. The installer stops herder, replaces it, and
//! starts herder and this tray icon again; sessions and settings stay.

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use semver::Version;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The GitHub repository herder-ck's releases come from; `HERDER_CK_REPO` overrides it.
const REPO: &str = "CKarthikeshwar/herder";

/// The largest installer this downloads.
const MAX_INSTALLER: u64 = 300 * 1024 * 1024;

/// A newer release.
#[derive(Clone, Debug)]
pub struct Release {
    pub version: Version,
    installer: String,
    checksum: Option<String>,
}

/// This program's version.
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).unwrap_or_else(|_| Version::new(0, 0, 0))
}

fn repo() -> String {
    std::env::var("HERDER_CK_REPO").unwrap_or_else(|_| REPO.to_owned())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(concat!("herder-ck-updater/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// The version a release tag names: `ck-v1.2.3`, `v1.2.3` or `1.2.3`.
fn tag_version(tag: &str) -> Option<Version> {
    let bare = tag.trim().trim_start_matches("ck-").trim_start_matches('v');
    Version::parse(bare).ok()
}

/// The latest release, when it is newer than this program; `None` when this is the latest.
pub fn check() -> Result<Option<Release>> {
    let url = format!("https://api.github.com/repos/{}/releases/latest", repo());
    let mut response = agent()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("cannot reach GitHub")?;
    let body = response.body_mut().read_to_string()?;
    let release: Value = serde_json::from_str(&body).context("GitHub sent no release")?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    let Some(version) = tag_version(tag) else {
        bail!("the latest release, {tag}, names no version");
    };
    if version <= current() {
        return Ok(None);
    }
    let assets = release["assets"].as_array().cloned().unwrap_or_default();
    let named = |name: &str| {
        assets
            .iter()
            .find(|asset| asset["name"].as_str() == Some(name))
            .and_then(|asset| asset["browser_download_url"].as_str())
            .map(str::to_owned)
    };
    let name = format!("herder-ck-setup-{version}.exe");
    let installer = named(&name).with_context(|| format!("release {tag} has no {name}"))?;
    Ok(Some(Release {
        checksum: named(&format!("{name}.sha256")),
        version,
        installer,
    }))
}

/// Downloads `release`'s installer, checks it, and starts it silently; herder-ck should exit
/// then, as the installer replaces it.
pub fn install(release: &Release) -> Result<()> {
    let agent = agent();
    let path: PathBuf = crate::herder::own_dir().join(format!("herder-ck-setup-{}.exe", release.version));
    let mut response = agent.get(&release.installer).call().context("cannot download the update")?;
    let mut reader = response.body_mut().with_config().limit(MAX_INSTALLER).reader();
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut reader, &mut bytes).context("cannot download the update")?;
    if let Some(checksum) = &release.checksum {
        let mut answer = agent.get(checksum).call().context("cannot download the update's checksum")?;
        let text = answer.body_mut().read_to_string()?;
        let expected = text.split_whitespace().next().unwrap_or_default().to_ascii_lowercase();
        let actual: String = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect();
        if expected != actual {
            bail!("the downloaded update is damaged (its checksum does not match); try again later");
        }
    }
    let mut file = std::fs::File::create(&path).with_context(|| format!("cannot write {}", path.display()))?;
    file.write_all(&bytes)?;
    drop(file);
    std::process::Command::new(&path)
        .args(["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .spawn()
        .context("cannot start the update")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_tags() {
        assert_eq!(tag_version("ck-v1.2.3"), Some(Version::new(1, 2, 3)));
        assert_eq!(tag_version("v1.0.0"), Some(Version::new(1, 0, 0)));
        assert_eq!(tag_version("2.0.1"), Some(Version::new(2, 0, 1)));
        assert_eq!(tag_version("nightly"), None);
    }
}
