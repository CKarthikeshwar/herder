# Building herder-ck (herder on Windows) from source

For developers. To *use* herder-ck, download the installer instead: see
[docs/windows/INSTALL.md](docs/windows/INSTALL.md).

herder-ck is a modified version of [herder](https://github.com/herder-sh/herder) by Tomas
Achmedovas and contributors (Apache-2.0); see [NOTICE](NOTICE). This branch, `windows-port`,
is herder's `main` plus the Windows port, merged with herder's newest `main` from time to time.

## What gets installed

In `%LOCALAPPDATA%\Programs\herder-ck`:

- `herder.exe`: herder itself, the daemon, the terminal UI and the CLI.
- `herder-ck.exe` (`crates/herder-tray`): the Start menu entry and tray icon. It runs
  `herder open`, which asks the daemon through its control pipe for a one-time owner pairing
  code (`Request::PairLocal`) and opens the web app in an Edge `--app` window at
  `http://127.0.0.1:7449/#pair=CODE&fp=…&addr=ws://127.0.0.1:7448`; the web app pairs with it
  (`Client::pair_with_code`) and takes it out of the address. It also restarts herder and
  installs updates from this fork's GitHub releases.
- `web\`: the web app, served by the daemon at <http://127.0.0.1:7449/>.

Also: a Task Scheduler task named `herder` that runs the daemon hidden and
restarts it if it stops; its sign-in trigger is turned off unless the installer's
**Start herder-ck when I sign in** option is ticked, and herder-ck starts the task when opened (logs in `%LOCALAPPDATA%\herder\logs`); the Start menu entry and, with that
option, the sign-in shortcut; and, when missing, `%USERPROFILE%\.config\herder\daemon.toml` with
`tunnel = "127.0.0.1:7448"` (the web app's connection) and `listen = "127.0.0.1:7447"` (this
computer only).

## Build tools (once)

- Rust: `winget install Rustlang.Rustup`, then in this folder
  `rustup target add wasm32-unknown-unknown`
- Visual Studio 2022 Build Tools with the C++ workload
- LLVM, for `clang` (the web app's crypto needs it): `winget install LLVM.LLVM`
- Python 3 (`python3` on PATH)
- `trunk` 0.22 and `wasm-bindgen` matching `Cargo.lock`, in
  `%LOCALAPPDATA%\Programs\herder-buildtools\bin`
- Inno Setup 6: `winget install JRSoftware.InnoSetup`

## Build the installer

    powershell -ExecutionPolicy Bypass -File scripts\windows-package.ps1

builds herder, the web app and herder-ck in release mode and makes
`target\installer\herder-ck-setup-<version>.exe` with its `.sha256`. The version is
`crates/herder-tray/Cargo.toml`'s (herder-ck's own; herder's is the workspace's). A full build
takes 20 to 40 minutes.

## Build and install here, or update

    powershell -ExecutionPolicy Bypass -File scripts\windows-install.ps1

builds the installer as above, runs it silently, and runs `herder doctor`.

To get the latest herder from GitHub:

- `-Check` says how many new herder changes there are and which files both they and this
  branch changed, then stops without building.
- `-Update` merges them into this branch, then builds and installs. Commit your own changes
  first. If the merge clashes, the script undoes it, lists the files, and stops: merge by hand
  (`git merge origin/main`), commit, and run the script again without `-Update`.

Keep files in Unix line endings (LF), as herder's are: a file converted to CRLF conflicts as a
whole with every herder change to it.

## Release

1. Raise `version` in `crates/herder-tray/Cargo.toml`, commit, and push.
2. Tag it `ck-v<version>` and push the tag: `windows-release.yml` builds the installer on
   GitHub's Windows machines and publishes it, with its `.sha256`, as a release.
3. Installed herder-ck offers the update from its tray icon within a day.

## Uninstall

From **Settings → Apps**, or `scripts\windows-uninstall.ps1 [-Purge]`, which runs the same
uninstaller; `-Purge` then deletes sessions and settings too, after asking.

## Signing in without herder-ck

`herder open` works from a terminal too (`--print` only prints the address). The original
flows still work: `herder claim`, then `herder login "<the herder://own link>"`, and approving a
browser's code with `:approve CODE` in the terminal UI. Passkeys work only on herder.sh.

## The agent's browser

Every session's agent can drive a headless Edge (or Chrome) through herder's `browser_*` tools
(`crates/herder-daemon/src/browser`): open a page, read it, click, type, take screenshots, read
its errors. Each session gets its own empty profile; a browser closes after 10 idle minutes,
and at most 3 run at once. The Browser button in a session (shown once its agent used the
browser) shows the page live: clicks and typing there go to that browser, and Point puts the
element you click into your message. Screenshots show in the chat and are kept, 30 per session,
in `%USERPROFILE%\.local\share\herder\browser-shots`. Set `HERDER_BROWSER` to use another
Chromium-based browser.

## How it differs from macOS and Linux

- Local sockets are named pipes; terminals use ConPTY and open PowerShell
  (`crates/herder-daemon/src/sys/windows.rs`, `terminal/mod.rs`).
- Paths reach the web app as `/d/Work/...` (Git Bash style) and are mapped back to `D:\Work\...`.
- Stopping a session's leftover processes asks with `taskkill` first and force-kills them after
  3 seconds; console programs without a window cannot be asked, so they are force-killed.
- Renames retry for up to a second while another program has the file open.
- herder's own self-update, resource limits, and memory and load admission are off; herder-ck
  updates through its installer instead. Installing provider CLIs from herder does not work:
  install them yourself. Setup scripts run with Git's `sh` if found, else `cmd`.

## Test status

Working: installing and updating with the installer, the service, signing in from herder-ck,
adding Claude accounts, the terminal UI, the web app, real Claude sessions, the agent's browser.
`windows-ci.yml` lints herder, the daemon, herder-ck and the web app, and runs the protocol,
herder-ck and web app tests.
Failing on Windows: the `hub_wireguard` tests, some slow-link timing tests in `bad_network`,
and tests that run `/bin/sh`. Many of the daemon's own tests are Unix-only and do not compile.
Not checked: that Linux and macOS still build with these changes.
