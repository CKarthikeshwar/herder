# Installing herder-ck on Windows

herder-ck is a Windows version of [herder](https://github.com/herder-sh/herder), the app by
Tomas Achmedovas for running coding agents, modified by C. Karthikeshwar. See
[NOTICE](../../NOTICE) for credits.

Takes about 10 minutes. You need no administrator rights and no programming tools.

## What you need first

| | Why | How to get it |
|---|---|---|
| **Windows 10 (version 1809 or later) or Windows 11**, 64-bit | | |
| **A Claude subscription** (Pro or Max) or an Anthropic API key | herder-ck runs Claude Code, which needs one | [claude.ai](https://claude.ai) |
| **Git** | Each session works in its own git copy of your project | [git-scm.com/download/win](https://git-scm.com/download/win), or in PowerShell: `winget install Git.Git` |
| **Claude Code** | The AI agent herder-ck runs | Follow [Anthropic's install guide](https://docs.anthropic.com/en/docs/claude-code/setup), then run `claude` once in a terminal and sign in |
| **Microsoft Edge** | herder-ck's window, and the agent's browser | Already part of Windows |
| GitHub CLI (`gh`), optional | Lets agents open pull requests | `winget install GitHub.cli`, then `gh auth login` |

If you install Git or Claude Code after herder-ck, click **Restart herder** on the herder-ck
icon by the clock afterwards, so herder finds them.

## 1. Download

Open the [latest release](https://github.com/CKarthikeshwar/herder/releases/latest) and download
**`herder-ck-setup-<version>.exe`**.

## 2. Install

Double-click the downloaded file.

> **"Windows protected your PC"?** herder-ck is not signed with a paid code-signing certificate,
> so Windows SmartScreen does not know it yet. Click **More info**, then **Run anyway**. If you
> want to check the download first, compare its SHA-256 (in PowerShell:
> `Get-FileHash .\herder-ck-setup-<version>.exe`) with the `.sha256` file on the release page.

Click through the installer. It:

- installs herder-ck for your Windows user only, in `%LOCALAPPDATA%\Programs\herder-ck`;
- adds **herder-ck** to the Start menu (and, if you tick them, a desktop shortcut and
  **Start herder-ck when I sign in to Windows**; both are off unless you tick them);
- sets up herder's background service, which keeps your sessions running when the window is
  closed. Opening herder-ck starts it; with the sign-in option ticked, it is also ready as soon
  as you sign in.

Changed your mind about starting at sign-in? Run the installer again and tick or untick the
option: your sessions and settings are kept.

At the end it tells you if Git or Claude Code is missing.

## 3. Open herder-ck

Leave **Open herder-ck now** ticked, or open **herder-ck** from the Start menu. herder-ck opens in
its own window and signs in by itself; there is nothing to type.

## 4. First steps

1. **Check your Claude account.** In the sidebar, open **Workspace → Hub → Providers**. If
   Claude has no account, click **Add account** and sign in (the panel shows a link; sign in in
   your browser and paste the code back).
2. **Add a project.** Click **New session**, then **Add project**, and pick the folder of a git
   repository on your computer.
3. **Start your first session.** Type what you want done and press **Enter**.

The [guide](GUIDE.md) explains everything else: approvals, the agent's browser, the terminal,
accounts and more.

## Updating

herder-ck checks for a new version once a day. When there is one, right-click the herder-ck
icon by the clock and click **Update to herder-ck …**. It installs and restarts by itself; your
sessions and settings are kept. You can also download and run a newer installer yourself.

## Uninstalling

**Settings → Apps → Installed apps → herder-ck → Uninstall.** This stops herder and removes the
program. Your sessions and settings stay in `%USERPROFILE%\.local\share\herder` and
`%USERPROFILE%\.config\herder`; delete those folders to remove them too.

Something not working? See [TROUBLESHOOTING.md](TROUBLESHOOTING.md).
