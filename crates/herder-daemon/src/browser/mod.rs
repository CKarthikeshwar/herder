//! A browser for each session's agent: a headless Chromium (Edge on Windows, else Chrome or
//! Chromium) that runs on this machine, beside the agent, so the agent's own `localhost` app
//! opens in it as it is. The agent drives it with the `browser_*` tools herder's MCP server
//! serves every session: open a page, read it, click, type, take a screenshot, see the page's
//! errors.
//!
//! Each session gets its own browser with its own empty profile, started on its first browser
//! tool call: no cookies or logins of the person's own browser, and none shared between
//! sessions. A browser closes when its session's CLI stops, after [`IDLE`] without a call, or
//! when [`MAX_OPEN`] others are open and it is the least recently used.

mod cdp;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use herder_protocol::{BrowserFrame, BrowserInput, CommandResult, ErrorCode, ErrorInfo, SessionId};
use herder_tasktools::{CallToolResult, ImageContent, TextContent};
use serde_json::{Value, json};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex as AsyncMutex, watch};
use tracing::{debug, warn};

use cdp::Cdp;

/// A browser left this long without a call closes.
const IDLE: Duration = Duration::from_secs(10 * 60);

/// At most this many browsers run at once; each takes a few hundred megabytes.
const MAX_OPEN: usize = 3;

/// The page's size until the agent asks for another.
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 800;

/// How much of a page's text a snapshot returns.
const TEXT_LIMIT: usize = 12_000;

/// The errors kept per page, newest last.
const ERRORS_KEPT: usize = 100;

/// Prefix of every browser tool's name.
pub const PREFIX: &str = "browser_";

/// A person watching a browser stops it sending pictures once they stop asking this long.
const WATCH_LAPSE: Duration = Duration::from_secs(20);

/// How long a person's request for a new picture waits for one.
const VIEW_WAIT: Duration = Duration::from_millis(1500);

/// The screenshots kept per session, for its transcript to show; older ones go.
const SHOTS_KEPT: u32 = 30;

/// A session's screenshots go after this long without a new one.
const SHOTS_LAPSE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// Every session's browser on this machine.
pub struct Browsers {
    dir: PathBuf,
    /// The screenshots agents took, a folder per session, numbered from 1.
    shots: PathBuf,
    open: Mutex<HashMap<SessionId, Arc<AsyncMutex<Option<Browser>>>>>,
    /// What a person watching each open browser sees and acts on, apart from the agent's
    /// calls, which may hold its browser for seconds.
    lives: Mutex<HashMap<SessionId, Arc<Live>>>,
}

/// A picture of the page.
#[derive(Clone)]
struct Frame {
    seq: u64,
    data: Vec<u8>,
    width: u32,
    height: u32,
}

/// An open browser as a person watching it reaches it.
struct Live {
    cdp: Arc<Cdp>,
    page: String,
    frames: watch::Receiver<Option<Frame>>,
    /// The page's address and title.
    info: Arc<Mutex<(String, String)>>,
    /// Whether the page sends pictures as it changes.
    casting: AtomicBool,
    /// When a person last asked for a picture.
    watched: Mutex<Instant>,
}

/// One session's running browser.
struct Browser {
    child: Child,
    cdp: Arc<Cdp>,
    /// The page's DevTools session.
    page: String,
    profile: PathBuf,
    used: Instant,
    errors: Arc<Mutex<VecDeque<String>>>,
    live: Arc<Live>,
}

impl Browsers {
    /// Browsers whose profiles go under `data_dir/browser`; closes idle ones in the background.
    pub fn new(data_dir: &Path) -> Arc<Self> {
        let dir = data_dir.join("browser");
        // Profiles a crashed daemon left behind.
        let _ = std::fs::remove_dir_all(&dir);
        let shots = data_dir.join("browser-shots");
        prune_shots(&shots);
        let browsers = Arc::new(Self {
            dir,
            shots,
            open: Mutex::new(HashMap::new()),
            lives: Mutex::new(HashMap::new()),
        });
        let weak = Arc::downgrade(&browsers);
        tokio::spawn(async move {
            let mut ticks = 0u32;
            loop {
                tokio::time::sleep(Duration::from_secs(10)).await;
                let Some(browsers) = weak.upgrade() else { return };
                browsers.stop_unwatched().await;
                ticks += 1;
                if ticks.is_multiple_of(6) {
                    browsers.close_idle().await;
                }
            }
        });
        browsers
    }

    fn lives(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Arc<Live>>> {
        self.lives.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Stops pictures nobody asks for any more.
    async fn stop_unwatched(&self) {
        let lives: Vec<Arc<Live>> = self.lives().values().cloned().collect();
        for live in lives {
            let lapsed = live.watched.lock().unwrap_or_else(PoisonError::into_inner).elapsed() > WATCH_LAPSE;
            if lapsed && live.casting.swap(false, Ordering::SeqCst) {
                let _ = live.cdp.call(Some(&live.page), "Page.stopScreencast", json!({})).await;
            }
        }
    }

    /// The session's browser as it shows now, for a person watching it: its latest picture
    /// when newer than `after`, waiting [`VIEW_WAIT`] for one.
    pub async fn view(&self, session_id: &SessionId, after: u64) -> CommandResult {
        let live = self.lives().get(session_id).cloned();
        let Some(live) = live else {
            return CommandResult::BrowserView {
                open: false,
                seq: 0,
                frame: None,
                url: String::new(),
                title: String::new(),
            };
        };
        *live.watched.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
        if !live.casting.swap(true, Ordering::SeqCst) {
            let started = live
                .cdp
                .call(
                    Some(&live.page),
                    "Page.startScreencast",
                    json!({ "format": "jpeg", "quality": 60, "maxWidth": 1600, "maxHeight": 1600, "everyNthFrame": 1 }),
                )
                .await;
            if started.is_err() {
                live.casting.store(false, Ordering::SeqCst);
            }
        }
        let mut frames = live.frames.clone();
        let newer = |frames: &watch::Receiver<Option<Frame>>| {
            frames.borrow().as_ref().is_some_and(|frame| frame.seq > after)
        };
        if !newer(&frames) {
            let _ = tokio::time::timeout(VIEW_WAIT, async {
                while frames.changed().await.is_ok() {
                    if newer(&frames) {
                        return;
                    }
                }
            })
            .await;
        }
        let latest = frames.borrow().clone();
        let (url, title) = live.info.lock().unwrap_or_else(PoisonError::into_inner).clone();
        CommandResult::BrowserView {
            open: true,
            seq: latest.as_ref().map_or(0, |frame| frame.seq),
            frame: latest.filter(|frame| frame.seq > after).map(|frame| BrowserFrame {
                data: herder_protocol::Bytes(frame.data),
                width: frame.width,
                height: frame.height,
            }),
            url,
            title,
        }
    }

    /// Does what a person did in the session's browser.
    pub async fn input(&self, session_id: &SessionId, input: BrowserInput) -> Result<CommandResult, ErrorInfo> {
        let live = self.lives().get(session_id).cloned().ok_or_else(|| ErrorInfo {
            code: ErrorCode::BadRequest,
            message: "this session's agent has no browser open".to_owned(),
        })?;
        let page = Some(live.page.as_str());
        let done = match input {
            BrowserInput::Click { x, y } => {
                let mut result = Ok(Value::Null);
                for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
                    result = live
                        .cdp
                        .call(page, "Input.dispatchMouseEvent", json!({ "type": kind, "x": x, "y": y, "button": "left", "clickCount": 1 }))
                        .await;
                    if result.is_err() {
                        break;
                    }
                }
                result.map(drop)
            }
            BrowserInput::Type { text } => live.cdp.call(page, "Input.insertText", json!({ "text": text })).await.map(drop),
            BrowserInput::Key { key } => press(&live.cdp, &live.page, &key).await,
            BrowserInput::Scroll { dy } => live
                .cdp
                .call(page, "Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": 100, "y": 100, "deltaX": 0, "deltaY": dy }))
                .await
                .map(drop),
            BrowserInput::Open { url } => {
                let url = if url.contains("://") || url.starts_with("about:") { url } else { format!("http://{url}") };
                live.cdp.call(page, "Page.navigate", json!({ "url": url })).await.map(drop)
            }
            BrowserInput::Back => live
                .cdp
                .call(page, "Runtime.evaluate", json!({ "expression": "history.back()" }))
                .await
                .map(drop),
            BrowserInput::Pick { x, y } => {
                let expression = format!("({PICK})({x}, {y})");
                let picked = live
                    .cdp
                    .call(page, "Runtime.evaluate", json!({ "expression": expression, "returnByValue": true }))
                    .await
                    .map_err(|err| ErrorInfo { code: ErrorCode::Internal, message: format!("{err:#}") })?;
                let description = picked["result"]["value"].as_str().unwrap_or_default().to_owned();
                if description.is_empty() {
                    return Err(ErrorInfo {
                        code: ErrorCode::BadRequest,
                        message: "there is nothing to point at there".to_owned(),
                    });
                }
                let url = live.info.lock().unwrap_or_else(PoisonError::into_inner).0.clone();
                return Ok(CommandResult::BrowserPicked { url, description });
            }
        };
        done.map(|()| CommandResult::Applied).map_err(|err| ErrorInfo {
            code: ErrorCode::Internal,
            message: format!("{err:#}"),
        })
    }

    /// Closes `session_id`'s browser, if it has one.
    pub fn close(self: &Arc<Self>, session_id: &SessionId) {
        self.lives().remove(session_id);
        let slot = self.slots().remove(session_id);
        if let Some(slot) = slot {
            tokio::spawn(async move {
                if let Some(browser) = slot.lock().await.take() {
                    browser.shut().await;
                }
            });
        }
    }

    fn slots(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Arc<AsyncMutex<Option<Browser>>>>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn close_idle(&self) {
        let slots: Vec<_> = self.slots().iter().map(|(id, slot)| (id.clone(), Arc::clone(slot))).collect();
        for (id, slot) in slots {
            let mut browser = slot.lock().await;
            if browser.as_ref().is_some_and(|b| b.used.elapsed() > IDLE) {
                debug!("closing the idle browser of {id}");
                if let Some(browser) = browser.take() {
                    browser.shut().await;
                }
                self.slots().remove(&id);
                self.lives().remove(&id);
            }
        }
    }

    /// Makes room for one more browser: closes the least recently used while too many run.
    async fn make_room(&self, keep: &SessionId) {
        loop {
            let slots: Vec<_> = self
                .slots()
                .iter()
                .filter(|(id, _)| *id != keep)
                .map(|(id, slot)| (id.clone(), Arc::clone(slot)))
                .collect();
            if slots.len() < MAX_OPEN {
                return;
            }
            let mut oldest: Option<(SessionId, Instant)> = None;
            for (id, slot) in &slots {
                if let Ok(browser) = slot.try_lock()
                    && let Some(browser) = browser.as_ref()
                    && oldest.as_ref().is_none_or(|(_, at)| browser.used < *at)
                {
                    oldest = Some((id.clone(), browser.used));
                }
            }
            let Some((id, _)) = oldest else { return };
            self.lives().remove(&id);
            let slot = self.slots().remove(&id);
            if let Some(slot) = slot
                && let Some(browser) = slot.lock().await.take()
            {
                browser.shut().await;
            }
        }
    }

    /// Runs the browser tool `name` with `arguments` for `session_id`.
    pub async fn call(&self, session_id: SessionId, name: &str, arguments: Value) -> CallToolResult {
        match self.run(&session_id, name, &arguments).await {
            Ok(result) => result,
            Err(err) => failure(&format!("{err:#}")),
        }
    }

    async fn run(&self, session_id: &SessionId, name: &str, args: &Value) -> Result<CallToolResult> {
        if name == "browser_close" {
            self.lives().remove(session_id);
            let slot = self.slots().remove(session_id);
            if let Some(slot) = slot
                && let Some(browser) = slot.lock().await.take()
            {
                browser.shut().await;
            }
            return Ok(text("Closed the browser."));
        }
        let slot = {
            let existing = self.slots().get(session_id).cloned();
            match existing {
                Some(slot) => slot,
                None => {
                    self.make_room(session_id).await;
                    let slot = Arc::new(AsyncMutex::new(None));
                    self.slots().insert(session_id.clone(), Arc::clone(&slot));
                    slot
                }
            }
        };
        let mut guard = slot.lock().await;
        if guard.as_mut().is_some_and(|b| matches!(b.child.try_wait(), Ok(Some(_)))) {
            // The browser died: start a new one.
            if let Some(browser) = guard.take() {
                browser.shut().await;
            }
        }
        if guard.is_none() {
            let browser = Browser::start(&self.dir, session_id).await?;
            self.lives().insert(session_id.clone(), Arc::clone(&browser.live));
            *guard = Some(browser);
        }
        let browser = guard.as_mut().context("no browser")?;
        browser.used = Instant::now();
        let mut result = browser.tool(name, args).await?;
        if name == "browser_screenshot"
            && let Some(image) = result.images.first()
            && let Some(number) = self.keep_shot(session_id, &image.data)
            && let Some(first) = result.content.first_mut()
        {
            // The number the transcript shows the picture by.
            first.text = first.text.replacen("Screenshot", &format!("Screenshot {number}"), 1);
        }
        Ok(result)
    }

    /// Keeps a screenshot, base64 PNG, for the session's transcript: its number, or `None`
    /// when it could not be written.
    fn keep_shot(&self, session_id: &SessionId, base64_png: &str) -> Option<u32> {
        let bytes = base64::engine::general_purpose::STANDARD.decode(base64_png).ok()?;
        let dir = self.shots.join(session_id.to_string());
        std::fs::create_dir_all(&dir).ok()?;
        let numbers = shot_numbers(&dir);
        let number = numbers.iter().max().map_or(1, |n| n + 1);
        std::fs::write(dir.join(format!("{number}.png")), bytes).ok()?;
        for old in numbers.into_iter().filter(|n| *n + SHOTS_KEPT <= number) {
            let _ = std::fs::remove_file(dir.join(format!("{old}.png")));
        }
        Some(number)
    }

    /// The screenshot numbered `number` the session's agent took, for a person to see.
    pub fn shot(&self, session_id: &SessionId, number: u32) -> CommandResult {
        let path = self.shots.join(session_id.to_string()).join(format!("{number}.png"));
        let frame = std::fs::read(path).ok().map(|data| {
            let (width, height) = png_size(&data).unwrap_or((WIDTH, HEIGHT));
            BrowserFrame { data: herder_protocol::Bytes(data), width, height }
        });
        CommandResult::BrowserShot { frame }
    }
}

/// The browser to run: `HERDER_BROWSER`, else Edge or Chrome where they install, else one on
/// the PATH.
fn executable() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("HERDER_BROWSER") {
        return Some(PathBuf::from(path));
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for base in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(base) = std::env::var_os(base) {
                let base = PathBuf::from(base);
                candidates.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
                candidates.push(base.join(r"Google\Chrome\Application\chrome.exe"));
            }
        }
    } else if cfg!(target_os = "macos") {
        candidates.push("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into());
        candidates.push("/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into());
        candidates.push("/Applications/Chromium.app/Contents/MacOS/Chromium".into());
    }
    if let Some(found) = candidates.into_iter().find(|path| path.is_file()) {
        return Some(found);
    }
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser", "microsoft-edge"];
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
            .find(|path| path.is_file())
    })
}

impl Browser {
    async fn start(dir: &Path, session_id: &SessionId) -> Result<Self> {
        let exe = executable().context(
            "no browser found on this machine: install Microsoft Edge, Google Chrome or Chromium, \
             or set HERDER_BROWSER to one",
        )?;
        let id = session_id.as_str();
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            bail!("invalid session id");
        }
        let profile = dir.join(id);
        let _ = std::fs::remove_dir_all(&profile);
        std::fs::create_dir_all(&profile).with_context(|| format!("creating {}", profile.display()))?;
        let mut command = Command::new(&exe);
        command
            .arg("--headless=new")
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!("--window-size={WIDTH},{HEIGHT}"))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-component-update",
                "--mute-audio",
                "about:blank",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            // No console window for the browser.
            command.creation_flags(0x0800_0000);
        }
        let child = command.spawn().with_context(|| format!("starting {}", exe.display()))?;
        // The browser writes its DevTools port and path once it listens.
        let port_file = profile.join("DevToolsActivePort");
        let started = Instant::now();
        let (port, path) = loop {
            if let Ok(text) = std::fs::read_to_string(&port_file) {
                let mut lines = text.lines();
                if let (Some(port), Some(path)) = (lines.next(), lines.next())
                    && let Ok(port) = port.trim().parse::<u16>()
                {
                    break (port, path.trim().to_owned());
                }
            }
            if started.elapsed() > Duration::from_secs(20) {
                bail!("the browser did not start in time");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        };
        let cdp = Cdp::connect(port, &path).await?;
        let targets = cdp.call(None, "Target.getTargets", json!({})).await?;
        let target = targets["targetInfos"]
            .as_array()
            .and_then(|targets| targets.iter().find(|t| t["type"] == "page"))
            .and_then(|t| t["targetId"].as_str())
            .map(str::to_owned);
        let target = match target {
            Some(target) => target,
            None => cdp
                .call(None, "Target.createTarget", json!({ "url": "about:blank" }))
                .await?["targetId"]
                .as_str()
                .context("the browser made no page")?
                .to_owned(),
        };
        let attached = cdp
            .call(None, "Target.attachToTarget", json!({ "targetId": target, "flatten": true }))
            .await?;
        let page = attached["sessionId"].as_str().context("no page session")?.to_owned();
        let errors = Arc::new(Mutex::new(VecDeque::new()));
        collect_errors(&cdp, &page, Arc::clone(&errors));
        let info = Arc::new(Mutex::new((String::from("about:blank"), String::new())));
        let (frames_tx, frames) = watch::channel(None);
        follow_page(&cdp, &page, &target, frames_tx, Arc::clone(&info));
        cdp.call(None, "Target.setDiscoverTargets", json!({ "discover": true })).await?;
        let live = Arc::new(Live {
            cdp: Arc::clone(&cdp),
            page: page.clone(),
            frames,
            info,
            casting: AtomicBool::new(false),
            watched: Mutex::new(Instant::now()),
        });
        for method in ["Page.enable", "Runtime.enable", "Log.enable", "Network.enable"] {
            cdp.call(Some(&page), method, json!({})).await?;
        }
        cdp.call(
            Some(&page),
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false }),
        )
        .await?;
        Ok(Self {
            child,
            cdp,
            page,
            profile,
            used: Instant::now(),
            errors,
            live,
        })
    }

    async fn shut(mut self) {
        let _ = self.cdp.call(None, "Browser.close", json!({})).await;
        if tokio::time::timeout(Duration::from_secs(3), self.child.wait()).await.is_err() {
            let _ = self.child.kill().await;
        }
        // The browser may hold its files a moment after it exits.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        warn!("cannot remove the browser profile {}", self.profile.display());
    }

    async fn page(&self, method: &str, params: Value) -> Result<Value> {
        self.cdp.call(Some(&self.page), method, params).await
    }

    /// Runs `expression` in the page and returns its value.
    async fn eval(&self, expression: &str) -> Result<Value> {
        let result = self
            .page(
                "Runtime.evaluate",
                json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
            )
            .await?;
        if let Some(exception) = result.get("exceptionDetails") {
            let message = exception["exception"]["description"]
                .as_str()
                .or_else(|| exception["text"].as_str())
                .unwrap_or("the script failed");
            bail!("{message}");
        }
        Ok(result["result"]["value"].clone())
    }

    /// Waits until the page has loaded, at most `limit`.
    async fn settle(&self, mut events: tokio::sync::broadcast::Receiver<Value>, limit: Duration) {
        let page = self.page.clone();
        let _ = tokio::time::timeout(limit, async move {
            while let Ok(event) = events.recv().await {
                if event["sessionId"] == page.as_str() && event["method"] == "Page.loadEventFired" {
                    return;
                }
            }
        })
        .await;
        // Scripts that run on load get a moment.
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    async fn tool(&mut self, name: &str, args: &Value) -> Result<CallToolResult> {
        let str_arg = |key: &str| args.get(key).and_then(Value::as_str);
        match name {
            "browser_open" => {
                let url = str_arg("url").context("`url` is required")?;
                let url = if url.contains("://") || url.starts_with("about:") {
                    url.to_owned()
                } else {
                    format!("http://{url}")
                };
                if let (Some(width), Some(height)) = (
                    args.get("width").and_then(Value::as_u64),
                    args.get("height").and_then(Value::as_u64),
                ) {
                    self.page(
                        "Emulation.setDeviceMetricsOverride",
                        json!({ "width": width.clamp(200, 4000), "height": height.clamp(200, 4000),
                                "deviceScaleFactor": 1, "mobile": width < 600 }),
                    )
                    .await?;
                }
                self.errors.lock().unwrap_or_else(PoisonError::into_inner).clear();
                let events = self.cdp.events();
                let navigated = self.page("Page.navigate", json!({ "url": url })).await?;
                if let Some(error) = navigated["errorText"].as_str().filter(|e| !e.is_empty()) {
                    bail!("could not open {url}: {error}");
                }
                self.settle(events, Duration::from_secs(15)).await;
                self.snapshot().await
            }
            "browser_snapshot" => self.snapshot().await,
            "browser_click" => {
                let target = self.find(args).await?;
                let events = self.cdp.events();
                for kind in ["mouseMoved", "mousePressed", "mouseReleased"] {
                    self.page(
                        "Input.dispatchMouseEvent",
                        json!({ "type": kind, "x": target.0, "y": target.1, "button": "left", "clickCount": 1 }),
                    )
                    .await?;
                }
                self.settle(events, Duration::from_millis(1500)).await;
                self.snapshot().await
            }
            "browser_type" => {
                let text_in = str_arg("text").context("`text` is required")?.to_owned();
                if args.get("ref").is_some() || args.get("text_of").is_some() {
                    let target = self.find(args).await?;
                    for kind in ["mousePressed", "mouseReleased"] {
                        self.page(
                            "Input.dispatchMouseEvent",
                            json!({ "type": kind, "x": target.0, "y": target.1, "button": "left", "clickCount": 1 }),
                        )
                        .await?;
                    }
                }
                if args.get("clear").and_then(Value::as_bool).unwrap_or(true) {
                    self.eval(
                        "(() => { const e = document.activeElement; if (e && 'value' in e) { e.select && e.select(); } \
                         else if (e && e.isContentEditable) { document.execCommand('selectAll'); } })()",
                    )
                    .await?;
                }
                self.page("Input.insertText", json!({ "text": text_in })).await?;
                if args.get("submit").and_then(Value::as_bool).unwrap_or(false) {
                    let events = self.cdp.events();
                    self.key("Enter").await?;
                    self.settle(events, Duration::from_millis(2000)).await;
                }
                self.snapshot().await
            }
            "browser_press" => {
                let key = str_arg("key").context("`key` is required")?;
                let events = self.cdp.events();
                self.key(key).await?;
                self.settle(events, Duration::from_millis(1000)).await;
                self.snapshot().await
            }
            "browser_scroll" => {
                let dy = args.get("pixels").and_then(Value::as_i64).unwrap_or(600);
                self.eval(&format!("window.scrollBy(0, {dy})")).await?;
                tokio::time::sleep(Duration::from_millis(200)).await;
                self.snapshot().await
            }
            "browser_screenshot" => {
                let full = args.get("full_page").and_then(Value::as_bool).unwrap_or(false);
                let shot = self
                    .page(
                        "Page.captureScreenshot",
                        json!({ "format": "png", "captureBeyondViewport": full }),
                    )
                    .await?;
                let data = shot["data"].as_str().context("no screenshot")?.to_owned();
                let mut result = text("Screenshot of the page.");
                if let Some(path) = str_arg("save_to") {
                    let bytes = base64::engine::general_purpose::STANDARD
                        .decode(&data)
                        .context("decoding the screenshot")?;
                    std::fs::write(path, bytes).with_context(|| format!("writing {path}"))?;
                    result = text(&format!("Screenshot of the page, saved to {path}."));
                }
                result.images.push(ImageContent {
                    data,
                    mime_type: "image/png".to_owned(),
                });
                Ok(result)
            }
            "browser_errors" => {
                let errors: Vec<String> = self
                    .errors
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .cloned()
                    .collect();
                Ok(text(&if errors.is_empty() {
                    "No errors since the page opened.".to_owned()
                } else {
                    errors.join("\n")
                }))
            }
            "browser_eval" => {
                let script = str_arg("script").context("`script` is required")?;
                let value = self.eval(script).await?;
                Ok(text(&match value {
                    Value::String(s) => s,
                    Value::Null => "undefined".to_owned(),
                    other => other.to_string(),
                }))
            }
            "browser_back" => {
                let events = self.cdp.events();
                self.eval("history.back()").await?;
                self.settle(events, Duration::from_secs(5)).await;
                self.snapshot().await
            }
            other => Err(anyhow!("unknown browser tool {other}")),
        }
    }

    async fn key(&self, key: &str) -> Result<()> {
        press(&self.cdp, &self.page, key).await
    }

    /// The point to click for the element `args` names by `ref`, or by its visible text.
    async fn find(&self, args: &Value) -> Result<(f64, f64)> {
        let selector = if let Some(r) = args.get("ref").and_then(Value::as_u64) {
            format!("document.querySelector('[data-herder-ref=\"{r}\"]')")
        } else if let Some(t) = args.get("text_of").and_then(Value::as_str) {
            let t = serde_json::to_string(t)?;
            format!(
                "[...document.querySelectorAll('a,button,input,textarea,select,summary,label,[role],[onclick],[tabindex]')]\
                 .find(e => (e.innerText || e.value || e.getAttribute('aria-label') || '').trim().toLowerCase().includes({t}.toLowerCase()))"
            )
        } else {
            bail!("give `ref`, a number from the latest snapshot, or `text_of`, the element's visible text");
        };
        let point = self
            .eval(&format!(
                "(() => {{ const e = {selector}; if (!e) return null; e.scrollIntoView({{block: 'center', inline: 'center'}}); \
                 const r = e.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; }})()"
            ))
            .await?;
        match point.as_array().map(Vec::as_slice) {
            Some([x, y]) => Ok((x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0))),
            _ => bail!("no such element on the page: take a new snapshot, the page may have changed"),
        }
    }

    /// The page as the agent reads it: its address and title, the elements it can act on, each
    /// with a ref to click or type into, and its text.
    async fn snapshot(&self) -> Result<CallToolResult> {
        let page = self.eval(SNAPSHOT).await?;
        let mut out = format!(
            "URL: {}\nTitle: {}\n",
            page["url"].as_str().unwrap_or(""),
            page["title"].as_str().unwrap_or("")
        );
        let errors = self.errors.lock().unwrap_or_else(PoisonError::into_inner).len();
        if errors > 0 {
            out.push_str(&format!("Errors on the page: {errors} (browser_errors lists them)\n"));
        }
        out.push_str("\nElements (ref, kind, label):\n");
        out.push_str(page["elements"].as_str().unwrap_or(""));
        out.push_str("\n\nText:\n");
        let body = page["text"].as_str().unwrap_or("");
        if body.chars().count() > TEXT_LIMIT {
            out.extend(body.chars().take(TEXT_LIMIT));
            out.push_str("\n… (cut; scroll or use browser_eval for more)");
        } else {
            out.push_str(body);
        }
        Ok(text(&out))
    }
}

/// Presses `key` on the page `page`.
async fn press(cdp: &Cdp, page: &str, key: &str) -> Result<()> {
    let (code, vk, text_of) = match key {
        "Enter" => ("Enter", 13, "\r"),
        "Tab" => ("Tab", 9, ""),
        "Escape" => ("Escape", 27, ""),
        "Backspace" => ("Backspace", 8, ""),
        "Delete" => ("Delete", 46, ""),
        "ArrowDown" => ("ArrowDown", 40, ""),
        "ArrowUp" => ("ArrowUp", 38, ""),
        "ArrowLeft" => ("ArrowLeft", 37, ""),
        "ArrowRight" => ("ArrowRight", 39, ""),
        "PageDown" => ("PageDown", 34, ""),
        "PageUp" => ("PageUp", 33, ""),
        "Home" => ("Home", 36, ""),
        "End" => ("End", 35, ""),
        other => bail!("unknown key {other}: use Enter, Tab, Escape, Backspace, Delete, an arrow, Home, End, PageUp or PageDown"),
    };
    let mut down = json!({ "type": "keyDown", "key": key, "code": code, "windowsVirtualKeyCode": vk });
    if !text_of.is_empty() {
        down["text"] = text_of.into();
    }
    cdp.call(Some(page), "Input.dispatchKeyEvent", down).await?;
    cdp.call(
        Some(page),
        "Input.dispatchKeyEvent",
        json!({ "type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk }),
    )
    .await?;
    Ok(())
}

/// Follows the page for a person watching it: keeps its latest picture, numbered, and its
/// address and title.
fn follow_page(
    cdp: &Arc<Cdp>,
    page: &str,
    target: &str,
    frames: watch::Sender<Option<Frame>>,
    info: Arc<Mutex<(String, String)>>,
) {
    let mut events = cdp.events();
    let (cdp, page, target) = (Arc::clone(cdp), page.to_owned(), target.to_owned());
    tokio::spawn(async move {
        let mut seq = 0u64;
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            let p = &event["params"];
            match event["method"].as_str().unwrap_or("") {
                "Page.screencastFrame" if event["sessionId"] == page.as_str() => {
                    // The page sends the next picture once this one is acknowledged.
                    let ack = p["sessionId"].clone();
                    let (cdp, page_id) = (Arc::clone(&cdp), page.clone());
                    tokio::spawn(async move {
                        let _ = cdp.call(Some(&page_id), "Page.screencastFrameAck", json!({ "sessionId": ack })).await;
                    });
                    let Some(data) = p["data"].as_str() else { continue };
                    let Ok(data) = base64::engine::general_purpose::STANDARD.decode(data) else { continue };
                    seq += 1;
                    let width = p["metadata"]["deviceWidth"].as_f64().unwrap_or(f64::from(WIDTH)) as u32;
                    let height = p["metadata"]["deviceHeight"].as_f64().unwrap_or(f64::from(HEIGHT)) as u32;
                    frames.send_replace(Some(Frame { seq, data, width, height }));
                }
                "Target.targetInfoChanged" if p["targetInfo"]["targetId"] == target.as_str() => {
                    let url = p["targetInfo"]["url"].as_str().unwrap_or("").to_owned();
                    let title = p["targetInfo"]["title"].as_str().unwrap_or("").to_owned();
                    *info.lock().unwrap_or_else(PoisonError::into_inner) = (url, title);
                }
                _ => {}
            }
        }
    });
}

/// Keeps the page's errors: exceptions, console errors, failed requests and error statuses.
fn collect_errors(cdp: &Arc<Cdp>, page: &str, errors: Arc<Mutex<VecDeque<String>>>) {
    let mut events = cdp.events();
    let page = page.to_owned();
    tokio::spawn(async move {
        loop {
            let event = match events.recv().await {
                Ok(event) => event,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(_) => return,
            };
            if event["sessionId"] != page.as_str() {
                continue;
            }
            let p = &event["params"];
            let line = match event["method"].as_str().unwrap_or("") {
                "Runtime.exceptionThrown" => Some(format!(
                    "Exception: {}",
                    p["exceptionDetails"]["exception"]["description"]
                        .as_str()
                        .or_else(|| p["exceptionDetails"]["text"].as_str())
                        .unwrap_or("")
                )),
                "Runtime.consoleAPICalled" if p["type"] == "error" => Some(format!(
                    "Console error: {}",
                    p["args"]
                        .as_array()
                        .map(|args| args
                            .iter()
                            .map(|a| a["value"].as_str().map(str::to_owned).unwrap_or_else(|| a["description"].as_str().unwrap_or("").to_owned()))
                            .collect::<Vec<_>>()
                            .join(" "))
                        .unwrap_or_default()
                )),
                "Log.entryAdded" if p["entry"]["level"] == "error" => Some(format!(
                    "Browser: {} {}",
                    p["entry"]["text"].as_str().unwrap_or(""),
                    p["entry"]["url"].as_str().unwrap_or("")
                )),
                "Network.loadingFailed" if p["canceled"] != true => Some(format!(
                    "Request failed: {} ({})",
                    p["requestId"].as_str().unwrap_or(""),
                    p["errorText"].as_str().unwrap_or("")
                )),
                "Network.responseReceived" => {
                    let status = p["response"]["status"].as_u64().unwrap_or(0);
                    (status >= 400).then(|| {
                        format!("HTTP {status}: {}", p["response"]["url"].as_str().unwrap_or(""))
                    })
                }
                _ => None,
            };
            // The browser asks every site for a favicon by itself; its 404 is noise.
            let line = line.filter(|line| !line.contains("/favicon.ico"));
            if let Some(line) = line {
                let mut errors = errors.lock().unwrap_or_else(PoisonError::into_inner);
                errors.push_back(line);
                while errors.len() > ERRORS_KEPT {
                    errors.pop_front();
                }
            }
        }
    });
}

/// Run in the page: numbers the elements a person can act on, and returns them with the
/// page's text.
const SNAPSHOT: &str = r#"(() => {
  const visible = e => { const r = e.getBoundingClientRect(); const s = getComputedStyle(e);
    return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none'; };
  document.querySelectorAll('[data-herder-ref]').forEach(e => e.removeAttribute('data-herder-ref'));
  const picks = document.querySelectorAll('a[href],button,input,textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=switch],[contenteditable=true],[onclick]');
  const lines = []; let n = 0;
  for (const e of picks) {
    if (!visible(e) || n >= 300) continue;
    n += 1; e.setAttribute('data-herder-ref', String(n));
    const tag = e.tagName.toLowerCase();
    let kind = e.getAttribute('role') || (tag === 'input' ? 'input:' + (e.type || 'text') : tag);
    let label = (e.getAttribute('aria-label') || e.innerText || e.value || e.placeholder || e.title || e.name || e.getAttribute('href') || '').trim().replace(/\s+/g, ' ').slice(0, 90);
    let extra = '';
    if (tag === 'input' || tag === 'textarea') { if (e.value && e.type !== 'password') extra = ' value="' + String(e.value).slice(0, 60) + '"'; if (e.checked) extra += ' checked'; }
    if (e.disabled) extra += ' disabled';
    lines.push('[' + n + '] ' + kind + ' "' + label + '"' + extra);
  }
  return { url: location.href, title: document.title, elements: lines.join('\n') || '(none)', text: (document.body ? document.body.innerText : '').trim() };
})()"#;

fn text(text: &str) -> CallToolResult {
    CallToolResult {
        content: vec![TextContent { text: text.to_owned() }],
        structured_content: None,
        is_error: false,
        images: Vec::new(),
    }
}

fn failure(message: &str) -> CallToolResult {
    let mut result = text(message);
    result.is_error = true;
    result
}

/// The browser tools, as MCP `tools/list` entries.
pub fn tools() -> Vec<Value> {
    let tool = |name: &str, description: &str, properties: Value, required: &[&str]| {
        json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object", "properties": properties, "required": required, "additionalProperties": false },
        })
    };
    let target = json!({
        "ref": { "type": "integer", "description": "The element's number from the latest snapshot." },
        "text_of": { "type": "string", "description": "Instead of ref: text the element shows, to find it by." },
    });
    let mut type_props = target.clone();
    type_props["text"] = json!({ "type": "string", "description": "What to type." });
    type_props["clear"] = json!({ "type": "boolean", "description": "Replace what the field holds (default true)." });
    type_props["submit"] = json!({ "type": "boolean", "description": "Press Enter after typing." });
    vec![
        tool(
            "browser_open",
            "Open a web page in your own browser, which runs on this machine: your app at \
             http://localhost:PORT opens as it is. Use it to check your work in a real browser: \
             open the page, read it, click through it, look at it with browser_screenshot, and \
             check browser_errors. Returns the page's snapshot: its elements, each numbered with a \
             ref for browser_click and browser_type, and its text. The browser is yours alone, \
             with an empty profile: no logins of the person's own browser. Pass width and height \
             to see the page at another size, e.g. 390 by 844 for a phone.",
            json!({
                "url": { "type": "string", "description": "The address to open." },
                "width": { "type": "integer" },
                "height": { "type": "integer" },
            }),
            &["url"],
        ),
        tool("browser_snapshot", "The open page again: its address, numbered elements and text.", json!({}), &[]),
        tool(
            "browser_click",
            "Click an element of the open page, by its ref from the latest snapshot or by its text, as a person would. Returns the new snapshot.",
            target,
            &[],
        ),
        tool(
            "browser_type",
            "Type into a field of the open page: clicks it first when ref or text_of is given, else types where the focus is. Returns the new snapshot.",
            type_props,
            &["text"],
        ),
        tool(
            "browser_press",
            "Press a key on the open page: Enter, Tab, Escape, Backspace, an arrow, PageUp or PageDown.",
            json!({ "key": { "type": "string" } }),
            &["key"],
        ),
        tool(
            "browser_scroll",
            "Scroll the open page by pixels (negative scrolls up; default 600).",
            json!({ "pixels": { "type": "integer" } }),
            &[],
        ),
        tool(
            "browser_screenshot",
            "Look at the open page: a PNG screenshot of what shows, or of the whole page with full_page. Pass save_to, an absolute path, to also keep it as a file, e.g. to publish it as proof of your work.",
            json!({
                "full_page": { "type": "boolean" },
                "save_to": { "type": "string" },
            }),
            &[],
        ),
        tool(
            "browser_errors",
            "The open page's errors since it opened: exceptions, console errors, failed requests and HTTP error statuses.",
            json!({}),
            &[],
        ),
        tool(
            "browser_eval",
            "Run JavaScript in the open page and get its value, e.g. to read something the snapshot does not show.",
            json!({ "script": { "type": "string" } }),
            &["script"],
        ),
        tool("browser_back", "Go back to the previous page.", json!({}), &[]),
        tool("browser_close", "Close your browser; the next browser tool starts a fresh one.", json!({}), &[]),
    ]
}

/// Describes the element at a point of the page, for a person pointing at it: its tag with
/// its id, name or label, its text, and a selector path to it.
const PICK: &str = r##"(x, y) => {
  const el = document.elementFromPoint(x, y);
  if (!el) return "";
  const clip = (t, n) => { t = (t || "").replace(/\s+/g, " ").trim(); return t.length > n ? t.slice(0, n) + "…" : t; };
  const attrs = ["id", "name", "type", "role", "aria-label", "placeholder", "href", "alt"]
    .filter(a => el.getAttribute(a))
    .map(a => `${a}="${clip(el.getAttribute(a), 60)}"`);
  const tag = el.tagName.toLowerCase();
  const head = `<${[tag, ...attrs].join(" ")}>`;
  const text = clip(el.innerText || el.value || "", 120);
  const step = e => {
    let s = e.tagName.toLowerCase();
    if (e.id) return s + "#" + e.id;
    const cls = [...e.classList].slice(0, 2);
    if (cls.length) s += "." + cls.join(".");
    const p = e.parentElement;
    if (p) {
      const same = [...p.children].filter(c => c.tagName === e.tagName);
      if (same.length > 1) s += `:nth-of-type(${same.indexOf(e) + 1})`;
    }
    return s;
  };
  const path = [];
  for (let e = el; e && e !== document.documentElement && path.length < 6; e = e.parentElement) {
    path.unshift(step(e));
    if (e.id) break;
  }
  return [head + (text ? ` "${text}"` : ""), "at: " + path.join(" > ")].join("\n");
}"##;

/// The numbers of the screenshots kept in `dir`.
fn shot_numbers(dir: &Path) -> Vec<u32> {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".png")?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// Removes the screenshot folders of sessions that took none for [`SHOTS_LAPSE`].
fn prune_shots(shots: &Path) {
    let Ok(entries) = std::fs::read_dir(shots) else { return };
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > SHOTS_LAPSE);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// A PNG's width and height, from its header.
fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    if data.get(..8)? != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let width = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
    Some((width, height))
}
