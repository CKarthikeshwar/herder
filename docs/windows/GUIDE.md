# Using herder-ck

A guide to everyday use. If herder-ck is not installed yet, start with [INSTALL.md](INSTALL.md).

herder-ck is a Windows version of [herder](https://github.com/herder-sh/herder) by Tomas
Achmedovas, modified by C. Karthikeshwar. See [NOTICE](../../NOTICE).

## The idea in one minute

herder-ck runs **Claude Code** for you in the background and gives you one window to watch
and steer it.

- A **session** is one piece of work: "add a login page", "find why the tests fail". Each
  session runs its own Claude Code.
- Every session in a project works in its **own copy of the project** (a git *worktree*, on
  its own branch), so several sessions can work at once without overwriting each other.
- herder-ck keeps running when you close its window. Sessions carry on; open the window again
  to catch up. The icon by the clock shows it is running. Unless you ticked **Start herder-ck
  when I sign in to Windows** while installing, it starts when you open herder-ck after
  signing in, not before.

## Parts of the window

| Part | What it is for |
|---|---|
| **Sidebar** (left) | Board, Chats, projects, machines, settings. Click **Search** or press **Ctrl+K** to jump anywhere. |
| **Board** | Every session at a glance, grouped by what it needs: *needs you*, *working*, *done*. |
| **Session** (middle) | The conversation with one agent: its messages, the tools it ran, what it asks. |
| **Inspector** (right, on wide screens) | The session's activity, files, branch and pull requests. |

On a laptop screen you see two panels; on a wide screen, three. Switch light and dark from the
theme button in the sidebar.

## Start a session

1. Click **New session**.
2. Pick the project (the folder with your code). The first time, click **Add project** and
   choose its folder; it must be a git repository.
3. Type what you want done, for example *"Add a dark mode toggle to the settings page"*.
4. Choose the **permission mode** (below), then press **Enter**.

For a quick question that needs no project, start a **Chat** instead.

### Permission modes

| Mode | What the agent may do without asking |
|---|---|
| **Read only** | Read files and search. It asks before changing anything. |
| **Ask** (default) | Read freely; asks before each edit or command. |
| **Auto edit** | Edit files in its copy of the project; asks before commands. |
| **Auto** | Claude decides what is safe to do without asking; still asks for risky actions. |
| **Full access** | Everything, without asking. Use only in projects you can afford to break. |

You can change the mode of a running session from the menu next to the model name.

## When the agent asks you

When the agent wants to run a command or edit a file and needs your OK, the session shows a
card, the Board shows it under *needs you*, and Windows shows a notification. You can:

- **Allow**: just this once.
- **Allow for session**: this same action, for the rest of this session.
- **Deny**: refuse it.
- **Do something else…**: refuse and tell the agent what to do instead.

File edits show what changes, line by line (added lines green, removed red), before and after
you allow them.

## Talk to a running session

Type in the box at the bottom and press **Enter**; a message sent while the agent is busy waits
its turn. To point at part of an answer, select the text: a **Comment** button appears, and
the quoted part goes into your message.

Attach a screenshot or file with **+** or by pasting it.

## The agent's browser

Each session's agent can open web pages in a browser of its own: a hidden Microsoft Edge that
runs on your computer. Ask it, for example:

> Start the app, open http://localhost:3000 in the browser and check the sign-up form works.

- Screenshots it takes show in the conversation; click one to see it full size.
- Click **Browser** at the top of the session to watch the page live. Click and type in it to
  take over, for example to sign in for the agent; then tell the agent to carry on.
- Click **Point**, then an element on the page: a description of it goes into your message.
  Add what you want changed (*"make this button green"*) and send.

The agent's browser starts empty: it has none of your own bookmarks, cookies or logins. It
closes after 10 minutes unused; at most 3 run at once.

## The terminal

Click **Terminal** at the top of a session for a PowerShell in that session's copy of the
project: run the app, look at files, use git. It stays with the session.

## Accounts

herder-ck runs Claude Code with your Claude login. To add a Claude account, for example a work
and a personal one, open **Workspace → Hub → Providers** in the sidebar and click **Add
account**. A sign-in panel opens: follow its link to sign in to Claude in your browser, paste
the code it gives you back into the panel, and press Enter. When a session reaches an account's
usage limit, herder-ck moves it to another account with room left.

## Finished work

When a session is done:

- **Look at the changes** in the Inspector's Files tab, or in the Terminal with `git diff`.
- **Open a pull request**: ask the agent to, if the project is on GitHub (needs the GitHub CLI,
  `gh`, signed in).
- **Archive** the session (its menu, **⋯ → Archive**) to tidy the Board. Its copy of the
  project goes after 3 days; its branch stays.

## Keyboard

| Keys | Does |
|---|---|
| **Ctrl+K** | Search sessions, projects and pages |
| **Enter** | Send the message |
| **Shift+Enter** | New line in the message |
| **Esc** | Close a panel or menu |

## Updates

herder-ck checks for a new version once a day. When there is one, the tray icon offers it:
click **Update** and it installs and restarts by itself. Your sessions are kept.

## Where your things are

| What | Where |
|---|---|
| Sessions, chats, screenshots | `%USERPROFILE%\.local\share\herder` |
| Settings | `%USERPROFILE%\.config\herder` |
| Logs | `%LOCALAPPDATA%\herder\logs` |
| The program | `%LOCALAPPDATA%\Programs\herder-ck` |

Uninstalling keeps your sessions and settings; delete these folders to remove them too.

Something not working? See [TROUBLESHOOTING.md](TROUBLESHOOTING.md).
