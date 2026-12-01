# Architecture of the desktop client

This document shows the threads of the client, the path of the terminal data from the daemon to a painted frame, and the crates. The daemon side is in [`docs/architecture.md`](https://github.com/nomux-sh/nomux/blob/main/docs/architecture.md) of the `nomux` repository.

## Threads

| Thread | Owner | What it does |
|---|---|---|
| UI thread | GPUI | Events of the window, the views, layout and paint. It never reads a socket and never feeds a terminal. |
| `nomux-client` | `HostConnection` | A single-threaded tokio runtime. It connects to the daemon (and starts it if it does not run, as the CLI does), sends the requests, receives the events of the host, and runs each attach. |
| GPUI platform threads | GPUI | The background executor and the renderer of the platform. |

The two sides talk through channels:

- UI to the connection thread: `HostRequest` (load the state again, create a session, attach) and, for each attach, `TabInput` (bytes, a new size).
- Connection thread to the UI: `HostUpdate` (workspace tree, sessions, Agent runs, events, a failure) and, for each attach, `TabUpdate` (the screen changed, connection lost or back, the end).

The UI side receives on a GPUI task. A tokio channel does not need a tokio runtime to receive, thus the UI thread runs no runtime.

## From the daemon to a painted frame

```
daemon ──frames──▶ TerminalOutput::next  (connection thread)
                      │ Snapshot bytes / Output bytes
                      ▼
                   SharedScreen::feed ── Mutex<nomux_term::Terminal> (with 5000 history rows)
                      │ sets `changed`; only if it was false:
                      ▼
                   TabUpdate::Changed ──channel──▶ TerminalTab (UI thread): cx.notify()
                                                      │ render(): one snapshot for each frame
                                                      ▼
                                                   TerminalSnapshot::capture (the rows of the view)
                                                      ▼
                                                   TerminalElement::paint
                                                      PaintPlan::build → quads, glyphs, lines, cursor
```

- The first content of an attach is the redraw sequence of the daemon (`TerminalEvent::Snapshot`): the terminal goes to its initial state and applies it. The output then continues from the position of the snapshot.
- The connection thread wakes the UI only when the `changed` flag goes from false to true. The UI clears the flag when it takes the snapshot in `render`. Thus a flood of output makes at most one wake and one snapshot for each frame, and the frames that the UI does not paint are dropped.
- The snapshot copies only the rows that the view shows: the screen, or history rows above it after a scroll of the wheel.
- The paint plan merges cells of one background colour into one quad for each run. Each cell paints the glyphs of its symbol at its own column, from the glyph cache. The cache key is the symbol and its style; the colour comes at paint time. Thus a frame shapes no line and a symbol is shaped one time.

## From a key to the daemon

```
key down ─▶ TerminalTab::on_key_down ─▶ input::key_bytes(keystroke, modes)
              │ a named key or Ctrl/Alt: bytes            │ plain text: no bytes
              ▼                                           ▼
        TerminalTab::write ◀──────────── EntityInputHandler::replace_text_in_range (IME, text)
              │
              ▼
        TabInput::Bytes ──channel──▶ TerminalInput::send (connection thread) ─▶ daemon
```

- Each input goes through `TerminalTab::write`: keys, text, paste, mouse reports, focus reports.
- The modes of the program (application cursor, bracketed paste, mouse tracking and encoding, focus reporting, alternate scroll) come from the last snapshot.
- A new size waits 100 ms without a further change, then goes to the attach: the attach resizes its terminal and sends the size to the daemon on a second connection, as the CLI does.
- The attach ends when the tab drops its input sender: that is the detach. Closing the window ends the process; the sessions continue in the daemon.

## Tabs

The main area has one terminal tab for each open session. `Tabs` in the model holds the sequence and the active tab; `TerminalTabs` in `nomux-desktop` holds one `TerminalTab` for each of them, the tab bar and the state file. The `Workbench` routes the clicks and the key actions to them.

- A row that has an open tab shows a small mark.
- A click on a Session row shows the session in the active tab. With the platform modifier (Cmd on macOS, Ctrl on Linux) the click opens the session in a new tab after the active one, as in a web browser. A session is in one tab at most: a click on a session that has a tab activates that tab.
- Closing a tab drops its `TerminalTab`, which detaches. The session continues. The tab at the right becomes active, else the one at the left.
- Only the active tab is visible. A hidden tab keeps its attach: the connection thread feeds its terminal, and the tab asks for no frame. Its `changed` flag stays set, thus its attach wakes the UI one time until the tab is shown again, and the first frame after the switch takes one snapshot. A hidden tab that was never shown attaches with the grid size of the active tab.
- The sidebar follows the active tab: a tab that becomes active selects its Project and its row. A click on a Project tile activates the first tab of a session of that Project; it closes no tab.

| Action | macOS | Linux |
|---|---|---|
| New session in a new tab, in the directory of the shown Project | Cmd-T | Ctrl-Shift-T |
| Close the active tab (the session continues) | Cmd-W | Ctrl-Shift-W |
| Next tab, previous tab | Cmd-Shift-], Cmd-Shift-[ | Ctrl-PageDown, Ctrl-PageUp |
| Move the active tab to the left, to the right | Cmd-Shift-Left, Cmd-Shift-Right | Ctrl-Shift-PageUp, Ctrl-Shift-PageDown |
| Tab 1 to 8, the last tab | Cmd-1 to Cmd-8, Cmd-9 | Alt-1 to Alt-8, Alt-9 |
| Open a session in a new tab | Cmd-click on its row | Ctrl-click on its row |
| Close a tab | the close mark, which takes the place of the state glyph below the pointer, or a middle click | the same |
| Close a tab, or each other tab | right click on the tab | the same |

On Linux, Alt-1 to Alt-9 go to the tabs, not to the program in the terminal, as in GNOME Terminal.

The client writes the open tabs after each change, on a background thread, and opens them again at the next start: the tabs of sessions that ended are left out. The file has one session identifier for each line, the active one with the prefix `* `:

- macOS: `~/Library/Application Support/sh.nomux.desktop/tabs`
- Linux: `$XDG_STATE_HOME/nomux-desktop/tabs`, by default `~/.local/state/nomux-desktop/tabs`

## An older daemon

A daemon that runs from an earlier install can be older than the client needs. The connection thread asks the daemon for its version before it loads anything (`HostInfo`). `nomux-desktop-model::daemon_support` compares it with `MINIMUM_DAEMON_VERSION` (0.5.0, the first release that has the workspace request). An older daemon gives `HostUpdate::DaemonOutdated`: the client loads nothing, and the main area shows a card with the version, the version that it needs, and the button "Restart the daemon". A version that the client cannot read is supported.

The button sends `HostRequest::ReplaceDaemon`. The connection thread stops the daemon (`Client::stop_daemon`), starts the `nomuxd` of this app (`Host::client` starts the daemon that is next to the client binary), and loads the host. No session ends: each session runs in its own holder, and the new daemon finds the holders again. The smoke test `a_replaced_daemon_keeps_the_sessions_and_their_processes` checks that the session list and the process identifiers are the same after the replacement.

## A lost connection

`DaemonLink` (`host_link.rs`) owns the control connection of the connection thread. A failed control call, the end of the event connection, or a failed test after a wake of the system makes the link down: the thread sends `HostUpdate::ConnectionLost` with the reason. The link tries again after 1, 2 and 5 seconds, then every 10 seconds (`RetryBackoff`); each try starts the daemon if none runs, as at the start. A successful try sends `HostUpdate::Connected`. The button "Connect again now" sends `HostRequest::ConnectNow`.

The wake of the system is found by the clock: the thread checks it each second, and a gap longer than `WAKE_GAP` (5 seconds) tests the connection at once (`slept`).

While the link is down, the window keeps the last screen under a dimming, and the card of `card.rs` says the reason and that keys are not sent. The terminals drop the attach and the keys (`TerminalTab::set_link`). After `Connected`, each terminal attaches again, and shows the current screen from the redraw of the daemon. The tabs and the selection stay.

## Remote hosts

The user adds a host with "Add Host..." (File menu, Cmd-Shift-O on macOS, Ctrl-Alt-O on Linux). The dialog asks for an SSH destination, as `ssh` takes it: `user@host`, a `Host` name of `~/.ssh/config`, or `ssh://user@host:port`. The button "Check the host" connects through SSH and probes the host (`PendingHost::connect` and `PendingHost::probe` of `nomux-client`): nothing is written on the host. If the host has the programs of this app (the folder `~/.nomux/bin/<version>`, `BinarySource::label`), the thread installs nothing (`PendingHost::install` finds them) and starts the daemon. If not, the thread sends `HostUpdate::NeedsInstall` and the main area shows a card: "nomux is not on this host", or "nomux X is on this host, this app has Y", what the button copies and where (`~/.nomux/bin`, about 5 MB), and the sentence of `session_effect` about the sessions. Only the button ("Install nomux on this host", or "Update this host") sends `HostRequest::Install`, which installs. A saved host that became older after an update of the app gets the same card at its next connect. A saved host connects again at each start without a question.

- **One thread for each host.** `HostConnection::start_remote` starts a connection thread with its own `DaemonLink` (`host_link.rs`), the same type as the local host uses. A host that does not answer delays no other host. `Connections` maps a `HostId` to its thread.
- **Model.** `Hosts` (`nomux-desktop-model`) holds one `HostEntry` for each host: its `HostState` and its `Link`. `HostId` is `Local` or the SSH destination. A session, a tab and an attention entry are a `SessionRef` (host and session identifier), a Project is a `ProjectRef`. The attention list orders the sessions of all hosts together.
- **Retries.** A failure of the network or of the daemon makes the link `Down`, and the retries of [A lost connection](#a-lost-connection) apply. A refused key and an SSH configuration that nomux does not support make the link `Blocked`, and a host key that is not trusted makes it `KeyProblem`: the same attempt gives the same result, thus the client tries again only after the button "Try again". The card for a lost link shows the reason of the client library. `nomux-client` reports a host key as `ClientError::UnknownHostKey` (key type, fingerprint, the `ssh` command) or `ClientError::ChangedHostKey` (key type, fingerprint, the file and the line with the other key). For an unknown key the card shows the key type, the fingerprint and the command, each with a Copy button, and the button "Trust this key". That button opens a dialog of the system that repeats the fingerprint. Only its answer "Trust key" sends `HostRequest::TrustKey`, and the thread calls `accept_host_key` with that fingerprint: the library adds one line to the file of known hosts, and the link connects. The command stays visible as the second way. For a changed key the card names the file and the line and has no button that accepts: the app never accepts a changed key. nomux stores no password and never enables agent forwarding.
- **Rail.** The rail has no words. When a remote host exists, each host is a tile one level above the Projects: two characters of its name, a tooltip with the full name and the address, and a mark for its state (the cross for a lost link, else the most urgent state of its sessions). The tile of the selected host is open: its Project tiles are in a strip below it, like the tiles of an open Group. The local computer has a tile only when a remote host exists. A right click on the tile of a remote host offers "Rename host..." and "Remove host...", which asks first. No session ends.
- **Host names.** The window shows the display name of a host, never its address, except in the tooltip of the host tile and in the rename dialog. The default name is the host name of the destination, without the scheme, the user and the port; an alias of the SSH configuration and an IP address stay as typed. "Rename host..." in the context menu of the host tile changes the name.
- **State file.** `hosts` in the state directory of the tabs has one host for each line: the SSH destination, and after a tab character the name that the user gave, if any. An earlier file with only destinations stays valid. A line of `tabs` for a session of a remote host has the destination, a tab character and the session identifier. A line without a destination is a local session, thus an earlier file stays valid.
- **Not built yet.** A Project on a remote host is not added from the window: the dialog of the system shows the folders of this computer. The sessions of a remote host without a Project show in "No project".

## Menus and dialogs

- **Menu bar.** `app_menu.rs` installs the menus of macOS with `App::set_menus`: nomux (About, Settings..., Hide, Quit), File, Edit, View, Window and Help. Each item is an action. The menu shows the keys of the bindings that exist when it is installed, thus `bind_keys` runs first. GPUI disables an item when no element in the focus path handles its action: Copy and Select All are active when a terminal has the focus. Linux has the same actions and keys (Ctrl-Shift-Q quits), and no menu bar.
- **Quit.** Cmd-Q (Ctrl-Shift-Q on Linux) and "Quit nomux" end the application. The close button of the last window ends it too. No session ends: each one runs in the daemon.
- **Settings...** (Cmd-,) opens the settings window ([Settings window](#settings-window)). It has the button "Show the configuration file", which shows `config.toml` of nomux in the file manager, at the place that `nomux_core::configuration::default_configuration_path` gives (`~/Library/Application Support/nomux/config.toml` on macOS). If the file does not exist, it shows the closest folder that exists.
- **Add Project.** Cmd-O (Ctrl-Shift-O), the `+` at the bottom of the rail and the button of the empty state ask for a folder with the dialog of the system (`App::prompt_for_paths`). A folder that is a Project is shown. Else `HostRequest::AddProject` sends `Workspace.AddProject` to the daemon (the Project gets the name of the folder, at the end of the top level). The connection thread loads the tree again and tells the window the node identifier, and the window selects the Project.
- **New Session in Project...** lists the Projects in a menu below the tab bar. Without a Project it asks for a folder.
- **Context menus.** A right click on a Session row, a tab or a Project tile sets `Workbench::context_menu`. `nomux_desktop_model::menu` decides which choices exist and which one is destructive; `nomux_sidebar::context_menu` paints them in a `deferred` and `anchored` element at the pointer. A click outside closes the menu. The choice runs in `workbench/commands.rs`.
- **Kill session...** asks `Kill session "name"?` in a dialog of the system. The default button is "Cancel". Only "Kill session" sends `HostRequest::KillSession`, after the tab of the session closed.
- **Rename...** opens a line of text in a modal dialog (`rename_dialog.rs`; the rules of the line are `LineEditor` in the model). The setup dialogs use the same modal frame, buttons and check box (`modal.rs`, `check_box.rs`). Enter gives the name and an empty name clears it. The daemon checks the name.
- **Failures.** Before the first list of the sessions a failure is the text of the empty state. After it, a dialog of the system shows it, because the main area shows a terminal.
- **The name of a row.** The name of the session, else the name of its directory (`~` for the home directory), else its program. A shell row shows, after the name, the tool that the daemon reports for the session, else the program of its command. The protocol has no foreground program of the terminal: `AgentStatus.tool` is the only program name that a client gets.

## Worktrees

`HostState` holds the worktrees of each Project, from the request `Worktree.List` of the daemon. The client loads them with the list of the sessions, when a session comes or goes, and when a Project is added: the daemon has no worktree event for the client yet. A daemon that does not know the request gives no worktree, and the sidebar then shows no worktree row. The client runs no git command.

- `nomux_desktop_model::tree` places a session in the worktree whose path contains its working directory (the longest path if two do). A session in no worktree stays directly under the Project. A session in a worktree outside the directory of the Project still belongs to the Project.
- `nomux_desktop_model::sidebar` gives the sidebar the worktree rows and the session rows. A Project with less than two worktrees has no worktree row, and its sessions are at level 1 as before.
- `Selection` holds the closed worktrees. A click on a worktree row closes or opens it: only the sequence of the rows changes. A row that moves paints again, a row that does not move comes from the cache, and no terminal tab is touched.

## Attention list

The list at the top of the sidebar shows the sessions of all Projects that need the user. `nomux-desktop-model::attention` builds it from the Agent runs of `HostState`; the sidebar view paints it below the header as rows of the same anatomy as a Session row, under the label "Attention".

- Order: needs you, then done and not seen, then working. In each group the oldest state (`since_ms`) comes first, thus the session that waits longest is first; the session identifier breaks a tie. A session in another state (error, idle, no process) is not in the list. The list is hidden when it is empty.
- The jump key opens the tab of the next session that needs you, after the active session in the list, and wraps around. When the active session is not one of them, it goes to the first. The tab gets the focus. The jump has no target when no session needs you.
- A session in the list has a row in the list and a row in the tree of its Project. Both are cached views and render again only when their values change, from the same events of the daemon. No clock and no timer: the list changes only with an event.
- The daemon marks a result as seen when a client attaches to the session, and when an attach ends. It has no request that marks a session as seen without an attach (open item of `spec/control.md` of the proto repository). A session without a tab gets seen when the user opens it: the new tab attaches. A done session that has a hidden tab stays "done, not seen" until its tab closes, because the tab is attached since before the result came. The client does not work around this with a detach and an attach.

| Action | macOS | Linux |
|---|---|---|
| Open the next session that needs you | Cmd-J | Ctrl-Shift-J |

Ctrl-J is a line feed for the program in a terminal, thus Linux uses Ctrl-Shift-J.

## Onboarding

There are two setups: the status of an agent tool, and the worktrees of the Projects. They share one model (`Onboarding`), one set of saved choices (`Choices`), one set of steps (`Flow`: introduction, work, review of the change, failure), one dialog and one thread.

### Agent status

`nomux-desktop-model::onboarding` has the list of agent tools (`AGENT_TOOLS`, one entry for each tool), what the client found about each (`ToolFacts`), the saved "Not now" (`Choices`) and the steps (`Flow`). The window shows a quiet line "Show Claude Code status" for a tool that is found and not set up; the sidebar model gives a row the hint `status_off` when its session runs the program of such a tool without a status report.

`nomux-desktop/src/onboarding` has the view and a thread of its own, with its own connection to the daemon: `HostConnection` does not know the setup. The thread:

- finds the program in the `PATH` and in a short list of usual directories (a window started from the desktop has a short `PATH`), asks the host for the extensions and for the plan of the hooks, and reports `ToolFacts`;
- installs the adapter from the package in the app (`extensions/<package>` next to the binary, or `Contents/Resources/extensions` in `nomux.app`) with the permissions of its manifest, and refuses a package that asks for a directory, a program or the network;
- asks the adapter for the install plan and builds the change with `plan_hook_install`. It keeps the change and shows its diff. Apply writes that change, thus the file gets what the user read. Nothing is written to the settings file of the tool before Apply.

### Worktrees

The daemon lists the worktrees of a Project only if the `nomux.git` extension is there (0.3.0 or later, the first version with the number of changed files; an older one is offered the update in the same step) and the folder of the Project and the folder of each linked worktree are in its granted folders. The window shows a quiet line "Show worktrees" for a Project whose folder has a `.git` entry (the client runs no `git`) when the host has no such extension, and "Show worktrees of <name>" for a Project with a folder outside the granted folders. The client finds the linked worktrees from the `gitdir` files in `.git/worktrees`. "Not now" is saved: one key for the first line, one key for each folder of the second.

- The introduction says what is installed. The review shows each permission that the extension gets: each folder, the programs, the network and the host services. The folders are the folders that the host granted before, the folders of the Projects, and the folders of their linked worktrees that are outside them. Each new folder has its own line. Apply grants these folders and no other.
- Apply removes an installed extension and installs the package of the app with exactly these permissions: the host has no call that changes the grants of an installed extension. Thus a new folder and a new version are one step. The removal and the installation are two calls: if the installation fails, the host has no git extension, and the dialog says the reason.
- The review has "Also for Projects that I add later, and their worktrees". If the user ticks it, the folder of a Project that the user adds later, and the folder of a worktree that appears later, is granted at once, with no dialog, and the choice is saved with Apply. If not, the line "Show worktrees of <name>" shows for that Project.
- After Apply the window loads the worktrees again: the rows show with no restart.

`tools/package/bundled-extensions.txt` pins the extension archives by version and SHA-256; `tools/package/fetch-extensions.sh` downloads and checks them when the app or the Linux archive is built.

## Notifications

`nomux-desktop-model::notification::Notifier` decides for each event of the host if a system notification shows. It is a pure function of the event, the state of the host, what the user looks at, and the last state that it saw for each session. The `Workbench` calls it for each event and posts the result with GPUI.

- Kinds: a session that needs you, and a result that is done and not seen. A status that a program or an adapter reported counts. A guess from the prompt marks or from the foreground program, and the state that a session gets when it loses its process (`SessionRestore`), do not.
- No notification while the window is active and its active tab shows the session.
- The tag of a notification is the session identifier: one notification for each session, and a new one replaces the old one.
- No notification for a state that began before the start of the client (`since_ms` is before the floor). The daemon sends an event for each change of the message, and a state that was there at the start must not notify at such an event. The floor is the start time of the client.
- No repeat: the pair (kind, `since_ms`) of the last state is kept for each session. An event with the same pair, for example a new message, does not notify again. A new state has a new `since_ms`.
- A click on a notification brings the window to the front and opens the tab of the session.
- A file turns a kind off: `notify.needs-you = off` or `notify.done = off`, in `~/Library/Application Support/sh.nomux.desktop/settings` on macOS and in `$XDG_CONFIG_HOME/nomux-desktop/settings` (by default `~/.config/nomux-desktop/settings`) on Linux. The client reads it at the start, and the settings window changes it ([Settings window](#settings-window)).
- Platform: `App::show_system_notification` of GPUI 0.3.14. On macOS it uses `UNUserNotificationCenter` and works from an app bundle only (GPUI skips it in a binary without a bundle). On Linux it uses the XDG notification service over D-Bus with `notify-rust`. Both are already in the dependencies of GPUI: the client adds no dependency and the lock file does not change.

## Settings window

"Settings..." opens a second window. A click on a choice writes the settings file at once: there is no Save button. `settings::set` reads the file, changes the last line of the key (or adds the line at the end) with `nomux_desktop_model::settings_file::with_entry`, and writes the text to a temporary file that replaces the old file. Each other line stays as it is: a comment, a blank line and a key that the client does not know. The same function of the model reads the lines for the notification and the update settings.

| Section | Key | Values | Read by |
|---|---|---|---|
| Appearance | `appearance` | `system` (the default), `light`, `dark` | `Workbench`, at the start and at each change. The option `--appearance` wins over the key. |
| Notifications | `notify.needs-you`, `notify.done` | `on` (the default), `off` | `Notifier` |
| Updates | `updates.check` | `on` (the default), `off` | `UpdateNotice` |

- After a write, the window tells the `Workbench` with the event `Changed`. The `Workbench` reads the file again and gives each part its value: the theme of all views, the settings of the `Notifier`, and the timer of the check, which starts or stops.
- **Check now** and **Set up...** are requests to the `Workbench`: the dialogs of the update and of the agent setup show over the main window, and the window comes to the front.
- **Agents** shows the status of each tool: set up, not set up, or not set up with the choice "Not now". **Offer again** removes the choice from the file `agent-onboarding` (the file that "Not now" writes), and the offer line comes back at once.
- The window has no color or length of its own: all of them are tokens of the theme.

## Updates

The app learns about a newer release and replaces itself. `nomux-desktop-model::update` has the rules and no I/O: which release is newer (`newest`), when to check (`CheckSchedule`), the lines of `SHA256SUMS` (`expected_checksum`) and the text about the sessions (`session_effect`). `nomux-desktop/src/update/` does the I/O.

- **Check.** `UpdateNotice` (a view that the `Workbench` holds) starts one task at the start of the app. The task asks for the releases, then sleeps on one timer until 24 hours have passed since the last check, and asks again. It makes no request while it sleeps. The request is one HTTPS `GET` of `https://api.github.com/repos/nomux-sh/desktop/releases` with `curl`. curl is on macOS and on Linux, uses the certificates of the system, and spares the client an HTTP stack. The request has the standard curl headers, `Accept` and `User-Agent: nomux-desktop/<version>`. No identifier and no cookie. The list has the pre-releases: they count while the app is a 0.x version.
- **Switch.** `updates.check = off` in the settings file (the file of the notifications) stops the check: the app starts no task and makes no request. The settings window turns the switch with no restart. The menu item "Check for Updates..." is a request of the user and works also when the switch is off. It tells the result in a dialog.
- **Notice.** A newer version shows one line below the main area: the version, a link to the release notes and the button "Update". It is not a modal.
- **Before the update.** On macOS the button asks in a dialog: "All N sessions keep running." with the choices "Update now" and "Later". The number comes from one request to the daemon when the dialog opens. If the daemon does not answer, the dialog says that the number is not known. The update and the replacement of the daemon end no session. The holder level of the update (sessions that restart) does not exist yet: no release needs it.
- **Update (macOS).** The app downloads `nomux-<version>-macos-<arm64|x86_64>.dmg` and `SHA256SUMS` of the release with curl, and compares the SHA-256 of the image with its line in `SHA256SUMS`. A mismatch deletes the file and stops with a message. Then `update/install.rs` copies `nomux.app` from the mounted image to a folder next to the installed app, verifies its signature, renames the installed app to a backup, renames the new app to its place, and starts the new app with `--update-started <file>`. The new app writes its version to the file when its window has painted. The old app then ends. If the new app ends, shows another version or says nothing in 30 seconds, the old app stops it and puts the backup back. The sessions are in the daemon: the new app attaches to them again, and its tabs come from the state file. If the new app finds a daemon that is older than its `MINIMUM_DAEMON_VERSION`, the card of the older daemon asks to restart it.
- **Update (Linux).** The button opens the release page. There is no self-replace.
- **Gatekeeper.** The app does not set, copy or remove `com.apple.quarantine`. A file that curl downloads has no quarantine attribute, and `ditto` from the mounted image copies none. Gatekeeper checks quarantined files only, thus the new app starts with no prompt.
- **Test overrides.** `NOMUX_UPDATE_RUNNING_VERSION` sets the version that the app compares with the releases. `NOMUX_UPDATE_RELEASES_URL` sets the address of the list of releases (a file in the format of the GitHub API; `http://` and `file://` are allowed only with this variable). They are not set in a normal run.

## The frame budget

The client does no work when nothing changes. A frame costs a wake-up of the UI thread, a layout and a paint, thus each rule below removes frames, not only paint time.

### Rules

- **No frame without a change.** A view renders again only when what it shows changes: the tiles of the rail, the header and the sequence of the sidebar rows, the values of one row, the session and the title of the main area, the screen of the terminal. No view calls `request_animation_frame`.
- **Output in batches.** The connection thread feeds the terminal and wakes the UI only when the `changed` flag goes from false to true. The tab takes one snapshot for each frame and clears the flag. Thus a flood of output makes one notify for each frame, not one for each read.
- **A clock runs only while something that animates is visible.** There are two clocks, and each one stops by itself:
  - The working glyph turns at a constant speed, one turn in `motion.indicator`. The clock of the `Workbench` wakes the window 4 times for each turn (`WORKING_STEPS_PER_TURN`): the glyph turns in quarter turns, thus a working agent costs 4 frames each second, not the display rate, and only while a working glyph is in the rail or the sidebar, the window is visible and the user did not ask for reduced motion. A tick renders only the rows and the rail that show the glyph.
  - The cursor blinks only when the program asks for a blinking cursor (`DECSCUSR`), the tab has the focus, the window is visible and the user did not ask for reduced motion. One cycle is `motion.indicator`: half shown, half hidden. The blink ends with the cursor shown 10 cycles (`BLINK_CYCLES`) after the last change of the screen or of the focus.
- **Reduced motion.** GPUI does not read the setting of the system (`App::reduce_motion` changes only with `set_reduce_motion`). The client reads it one time at the start on a background thread (`defaults read com.apple.universalaccess reduceMotion` on macOS, `gsettings get org.gnome.desktop.interface enable-animations` on Linux), and `--reduce-motion` fixes it. The window has motion until the answer arrives. With reduced motion the working glyph is the static arc and the cursor does not blink.
- **The ages** of the sidebar are computed again one time each minute. Only a row whose age text changed renders again.
- **Hidden tabs** paint nothing and run no clock ("Tabs" above).
- **Caches.** The rail, each Session row, the tab bar and the active terminal tab are cached views (`AnyView::cached`): a frame paints them from the last frame while they were not notified and their bounds are the same. The sidebar and the `Workbench` are not cached views, because of two rules of GPUI 0.3.14: a notify marks each view above the notified one dirty (`Window::mark_view_dirty`), and a cached view that renders again renders each cached view in it again (`prepaint_view` in `view.rs` sets `refreshing`). Thus a change of one row renders the `Workbench` and the sidebar, which are small, and that row; the other rows, the rail and the terminal come from the cache.

### What each platform backend does when nothing changes

The rules above make a frame without a change unnecessary. Whether the UI thread still wakes depends on the frame source of the GPUI backend (`gpui-pre-linux`, `gpui-pre-macos` 0.3.14):

| Backend | Frame source | Wake-ups of an idle window |
|---|---|---|
| X11 | A timer at the refresh rate for each visible window: `update_refresh_loop` and `start_refresh_loop` in `src/linux/x11/client.rs` (lines 1969 and 2050). It starts when the window becomes visible and stops only when it is hidden or covered. Each tick calls the frame callback of GPUI, which draws nothing when no view is dirty (`window.rs`, `on_request_frame`). | One for each refresh. The client cannot stop the timer: GPUI has no option for it. The frames are not drawn. |
| Wayland | Frame callbacks of the compositor. After a frame without a draw the frame loop parks (`complete_frame` in `src/linux/wayland/window.rs`) and waits until a view is dirty. | None. |
| macOS 14 and later | A `CAMetalDisplayLink` that pauses after an update that did not draw and did not ask for a frame (`MetalFrames::end_frame` in `src/display_link.rs`). | None. |
| macOS 12 and 13 | The shared `CVDisplayLink` while the window is visible. | One for each refresh, as on X11. |

### Key to paint

A key goes to the daemon at once, and the echo wakes the UI at once. The frame waits for the next update of the frame source: on macOS 14 and later GPUI draws only inside an update of the `CAMetalDisplayLink` (`MetalRenderer::draw` skips a frame drawn outside it). Thus the time from a key to its paint is the work of the client (about 2 ms) plus the wait for the next frame of the display (from 0 to one frame period, half of it on average). The client has no batch clock that delays a frame.

### Memory

The footprint of the client on macOS has three parts:

- The drawables of the toolkit: `CAMetalLayer` keeps up to 3 drawables and one is on the screen, each the size of the window in device pixels at 4 bytes for each pixel (64 MB for a window of 1280 × 800 pt on a Retina display, 48 MB for 1100 × 700 pt).
- While frames draw, the Metal driver keeps about 52 MB more of GPU memory. It gives it back 10 to 15 s after the last frame. Any animation that draws a frame more often than that keeps it: the working glyph, a blinking cursor, output.
- The heap: about 17 MB for a window with one tab, and the terminal grid of each tab. The grid of a tab grows in steps of 1000 rows when the output scrolls, to 5000 history rows: about 2.8 MB for each step at 119 columns.

The budget of the desktop client is an idle footprint of at most 110 MB for a window of 1280 × 800 pt on a Retina display with 3 tabs, of which 48 to 64 MB are the drawables of the toolkit, and at most 3 MB of heap for each tab above an empty window.

### Tests

- `nomux-sidebar/tests/row_paints.rs` counts the paints of each Session row for a sequence of events of the host: only the row whose values changed paints, a tick of the clock paints only the working row, and a frame without a change paints nothing. Closing and opening a worktree paints its row, and not the rows that do not move.
- The smoke test checks that the window asks for no frame in 2 seconds without a change, after it showed the screen of a session.
- `nomux-desktop-model/tests/motion.rs` has the rules of the clocks.

## Crates

| Crate | Depends on | Responsibility |
|---|---|---|
| `nomux-desktop` | all crates below, `gpui`, `gpui_platform`, `nomux-client`, `nomux-core`, `nomux-term`, `tokio` | The binary and the window: `Workbench` (the root view), `HostConnection` and the attach, `TerminalTab`, the fonts, the measurement mode. |
| `nomux-desktop-model` | `nomux-client` (types only) | The state without GPUI: `HostState` (applies events, says what to load again), `Selection`, the content of the rail and of the sidebar, the label rule of a project tile, the state glyph and its priority. |
| `nomux-term-view` | `gpui`, `nomux-term` | The terminal element: `TerminalSnapshot`, `PaintPlan`, `GlyphCache`, `TerminalElement`, the input encoding, the selection. No I/O. |
| `nomux-sidebar` | `gpui`, `nomux-desktop-model`, `nomux-desktop-theme` | The views of the rail and of the sidebar, and the state glyphs. No state of their own. |
| `nomux-desktop-theme` | `gpui`, `nomux-theme` | The shipped nomux themes as GPUI values: colours, lengths, fonts, density. |

The split keeps the parts that change for different reasons apart, and it keeps the slow-to-compile GPUI out of the model: the model tests build without a window. The terminal element has no dependency on the connection, thus a later pane or a second tab uses it without change.

## The theme

The client uses `nomux Dark` and `nomux Light` from `nomux-theme` and follows the appearance of the system (`--appearance dark|light` fixes one). The density is comfortable. The fonts of the `font.ui` and `font.mono` tokens (Inter, JetBrains Mono) are in the binary.

The reference picture is the preview page of the themes (`nomux-theme preview`): the window follows its "Workspace" figure. The tab bar, the line `line.divider` between the sidebar and the pane, the terminal padding `space.3`, and the terminal row height come from it. The row height of the terminal is 1.5 × `font.code.size`, the value of the terminal of the preview page; `nomux-theme` 0.3.1 has no token for it, thus it is one function of the theme crate (`terminal_line_height`).

On macOS the window has a transparent title bar (`title_bar.rs`): the surfaces of the theme reach the top edge of the window. The window buttons sit at the top of the project rail, at the left edge of the rail tiles, centred on the line of the tab bar. The rail starts below that line, and the sidebar header text starts after the window buttons (they are 60 pt wide on macOS 26, wider than the rail). Where the line has no control (the top of the rail, the sidebar header, the tab bar after the last Tab) it is the title bar: a drag moves the window, and a double click does the action of the system setting (zoom, minimize or nothing). In full screen the window buttons are hidden, and the rail and the sidebar header go back to the positions of the specification. Linux keeps the title bar of the system.
