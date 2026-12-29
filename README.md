<div align="center">

<img src="crates/herder-tray/assets/herder-ck-256.png" alt="herder-ck" width="112" height="112">

# herder-ck

**Run Claude Code sessions in the background on Windows, and watch and steer them from one window.**

[Download for Windows](https://github.com/CKarthikeshwar/herder/releases/latest) ·
[Install guide](docs/windows/INSTALL.md) ·
[How to use it](docs/windows/GUIDE.md) ·
[Troubleshooting](docs/windows/TROUBLESHOOTING.md)

</div>

> [!IMPORTANT]
> **herder-ck is a modified version of [herder](https://github.com/herder-sh/herder)**, the app
> created by **Tomas Achmedovas** with the [herder contributors](https://github.com/herder-sh/herder/graphs/contributors)
> ([herder.sh](https://herder.sh)). All of herder's design and nearly all of its code are
> theirs. herder-ck adds Windows support, an installer and a few features, and is maintained by
> C. Karthikeshwar. It is **not** made, endorsed or supported by the herder project: please
> report herder-ck problems [here](https://github.com/CKarthikeshwar/herder/issues), not to
> them. Both are licensed under the [Apache License 2.0](LICENSE); see [NOTICE](NOTICE).

<p align="center">
  <img src="docs/windows/img/board.png" alt="herder-ck's Board: every session at a glance" width="880">
</p>

## What it does

You give Claude Code a task; herder-ck runs it in the background, in its own copy of your
project, and shows you every session in one window.

- **Many agents at once.** Each session works in its own git worktree and branch, so several
  can change the same project without getting in each other's way.
- **Keeps going without you.** Close the window and the sessions carry on; open it again to
  catch up. A Windows notification tells you when one needs you.
- **You stay in control.** Approve or deny each command and file edit (with a line-by-line
  diff), allow one for the rest of a session, or tell the agent to do something else.
- **Never blocked by a usage limit.** Add more than one Claude account, and a session that hits
  a limit moves to the next account with room left.
- **A browser for every agent.** Agents open your app in a browser of their own, click through
  it, take screenshots and read its errors. Watch it live, take over, or point at an element
  to tell the agent what to change.
- **A terminal in every session,** in that session's copy of the project.
- **Light and dark**, search with **Ctrl+K**, and a layout that fits a laptop or a wide screen.

<p align="center">
  <img src="docs/windows/img/session.png" alt="A session: the conversation, a file edit's diff, and an approval" width="880">
</p>

## Install

1. Install [Git](https://git-scm.com/download/win) and
   [Claude Code](https://docs.anthropic.com/en/docs/claude-code/setup), and sign in to Claude
   Code once.
2. Download **herder-ck-setup-&lt;version&gt;.exe** from the
   [latest release](https://github.com/CKarthikeshwar/herder/releases/latest) and run it.
3. Open **herder-ck** from the Start menu.

No administrator rights or programming tools needed. The full walk-through, with what to do when
Windows warns about an unknown app: **[docs/windows/INSTALL.md](docs/windows/INSTALL.md)**.

herder-ck updates itself from this repository's releases: its icon by the clock offers each new
version.

## How it works

herder-ck has three parts:

| Part | What it is |
|---|---|
| **herder** (the daemon) | A program that runs in the background, started when you open herder-ck (or at sign-in, if you tick that while installing). It starts a Claude Code for each session, gives each its own git worktree, keeps every conversation, and asks you before the agent does anything risky. It keeps working when every window is closed. |
| **The window** | herder's web app, shown in an Edge app window. It only shows what herder does and sends your clicks to it, so closing it stops nothing. |
| **The tray icon** (`herder-ck.exe`) | Opens the window (signed in, with a one-time code), shows whether herder runs, restarts it, and installs updates. |

herder never sees your Claude password or tokens: it runs Anthropic's own, unmodified Claude Code,
which keeps its login where it always does.

Everything stays on your computer. herder-ck accepts connections from this computer only; its
data is in `%USERPROFILE%\.local\share\herder`, its settings in `%USERPROFILE%\.config\herder`.

## What herder-ck changes from herder

| | herder | herder-ck |
|---|---|---|
| Platforms | Linux, macOS, iPhone | **Windows 10 and 11** (only) |
| Install | install script, packages, Mac app | **setup.exe**, Start menu, tray icon, updates from GitHub releases |
| First sign-in | a passkey, or a terminal login | **none**: the window signs in with a one-time code from the tray |
| Web app | | new light/dark design, notifications, Ctrl+K search, diffs, *Allow for session*, *Do something else* |
| Agents | | **a browser per session**, with a live view, Point, and screenshots in the chat; Claude Code's *Auto* mode |

The Mac, iPhone and Linux apps, the hub, and the other agents herder supports (Codex, Cursor,
OpenCode) come from herder unchanged; herder-ck is built and tested for Claude Code on Windows
only. For any other platform, use [herder itself](https://github.com/herder-sh/herder).

## Documentation

- [Install](docs/windows/INSTALL.md): requirements, installing, updating, uninstalling
- [Guide](docs/windows/GUIDE.md): sessions, approvals, the agent's browser, the terminal, accounts
- [Troubleshooting](docs/windows/TROUBLESHOOTING.md)
- [Building herder-ck from source](WINDOWS.md), for developers
- [herder's own documentation](https://github.com/herder-sh/herder#readme), for everything
  herder-ck shares with it

## Credits and license

herder is made by Tomas Achmedovas and the herder contributors, under the
[Apache License 2.0](LICENSE). herder-ck keeps that license and herder's full history; the
changes it makes are listed in [NOTICE](NOTICE) and recorded in this repository's commits.
If herder-ck is useful to you, the credit belongs first to
[herder](https://github.com/herder-sh/herder): consider starring it.
