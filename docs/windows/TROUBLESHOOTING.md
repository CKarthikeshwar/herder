# herder-ck troubleshooting

First, right-click the herder-ck icon by the clock: its top line says whether herder is
running. Many problems go away with **Restart herder**.

To see what herder itself thinks, open PowerShell and run:

```powershell
& "$env:LOCALAPPDATA\Programs\herder-ck\herder.exe" doctor
```

Every line should start with ✓; a line with ✗ or ! says what to fix.

## The window says "Could not sign in to this computer"

Close the window and open herder-ck from the Start menu again: each start gives the window a
new one-time sign-in code, good for two minutes. If it keeps failing, click **Restart herder**
on the tray icon, wait ten seconds, and try again.

## The window is blank, or says it cannot connect

herder is not running. Click **Restart herder** on the tray icon. If the tray says *herder is
not running* a minute later, open the logs (**Open the logs folder** on the tray icon) and look
at the end of `daemon.log`.

## "claude CLI not found" or sessions fail to start

herder cannot find Claude Code.

1. Open a new PowerShell and run `claude --version`. If that fails, install Claude Code
   ([guide](https://docs.anthropic.com/en/docs/claude-code/setup)).
2. Run `claude` once and sign in.
3. Click **Restart herder** on the tray icon: herder looks for programs when it starts.

## "git not found", or a project cannot be added

Install Git (`winget install Git.Git`), then **Restart herder**. A project folder must be a git
repository: in it, `git status` should work. To make a folder one, run `git init` in it.

## The agent's browser does not work

herder-ck uses Microsoft Edge, or Chrome if Edge is missing, in the background. Check one is
installed. To use another Chromium browser, set the environment variable `HERDER_BROWSER` to its
`.exe`, then **Restart herder**.

## The tray icon is gone

Open herder-ck from the Start menu: it opens the window and puts the icon back. If you hid it,
herder kept running all along.

## An update failed

Download the newest `herder-ck-setup-<version>.exe` from the
[releases](https://github.com/CKarthikeshwar/herder/releases) and run it: installing over
herder-ck keeps your sessions and settings.

## Windows Defender or SmartScreen warns about herder-ck

herder-ck is not code-signed, so new versions are unknown to SmartScreen at first. Check the
download's SHA-256 against the `.sha256` file on the release page, then choose **More info →
Run anyway**.

## Starting over

To reset herder-ck completely (this deletes every session and setting):

1. Uninstall herder-ck (**Settings → Apps**).
2. Delete `%USERPROFILE%\.local\share\herder` and `%USERPROFILE%\.config\herder`.
3. Install it again.

## Still stuck?

[Open an issue](https://github.com/CKarthikeshwar/herder/issues) with what you did, what
happened, and the output of `herder.exe doctor`. Please report herder-ck problems there, not to
the original herder project.
