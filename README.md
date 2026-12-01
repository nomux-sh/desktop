# desktop

The desktop client of nomux. It shows the sessions, the agents and the projects of the local host in a native window. It is written in Rust with GPUI and connects to the nomux daemon; it starts no session process of its own.

This repository is a part of [nomux](https://github.com/nomux-sh), a native and lightweight agentic development environment. Sessions stay alive on the host when the client disconnects.

## Status

Versions earlier than 1.0.0 are pre-releases: interfaces can change between minor versions.

### What works

- One window with the project rail, the sidebar of the selected Project, and terminal tabs: a tab for each open session, the platform shortcuts to open, close, switch and move tabs, and the same tabs at the next start ([Tabs](docs/architecture.md#tabs)).
- The client connects to the daemon of the local host and starts it if it does not run.
- The menu bar of macOS: nomux (About, Settings..., Hide, Quit), File (New Session, New Session in Project..., Add Project..., Close Tab), Edit (Copy, Paste, Select All), View (Toggle Sidebar, Next Tab, Previous Tab), Window (Minimize, Zoom) and Help (Documentation). Cmd-Q quits the application, and so does the close button of the last window. The sessions continue in the daemon. Settings... (Cmd-,) opens the settings window: the appearance, the notifications, the check for updates and the status of the agent tools ([Settings window](docs/architecture.md#settings-window)).
- Add Project: a folder dialog of the system (Cmd-O, the `+` at the bottom of the rail, or the button of the empty state) adds the folder as a Project and selects it.
- Context menus (right click): a Session row (open in tab, rename, close tab, kill with a question), a tab (close, close others) and a worktree row (new session) and a Project tile (new session, remove from sidebar). A row with an open tab has a small mark.
- The rail: Projects and Groups in the sequence of the user, Groups that open in place, the label rule of a project tile, the aggregate state of a closed Group, the selection bar.
- The sidebar: the Sessions of the Project with their name (the name of the directory when the session has none) and their program, their state glyphs from the Agent runs and the events of the daemon (needs you first), the closed Child work of an agent ("+N"), the age. The sessions outside each Project have their own tile (`~`).
- Worktree rows: a Project with two worktrees or more shows a row for each worktree (name, branch, and "changes" if the worktree has changes that are not committed). The sessions of a worktree are below its row. A click on the row closes the worktree: its slot then shows the most urgent state of its sessions and the row shows "+N". The context menu of a worktree row has "New session", which starts in the directory of the worktree. A Project with one worktree, or none, has no worktree row. A Project that is a git repository gets a quiet line "Show worktrees" until the host has the `nomux.git` extension: the setup shows each permission and installs nothing before Apply. `nomux ext rm nomux.git` removes it.
- The attention list at the top of the sidebar: the sessions of all Projects that need you, then the ones that are done and not seen, then the ones that work (oldest state first). It is hidden when empty. Cmd-J (macOS) or Ctrl-Shift-J (Linux) opens the tab of the next session that needs you, in any Project ([Attention list](docs/architecture.md#attention-list)).
- When the connection to the daemon is lost, the last screen stays under a card with the reason and the button "Connect again now". The client also tries again by itself.
- Updates: the app checks for a newer release, and on macOS it replaces itself when you press **Update** ([Updates](#updates)).
- Agent status: a setup with a diff and Apply, for the status of Claude Code in the rows ([Show the status of Claude Code](#show-the-status-of-claude-code)).
- Each terminal tab attaches to its session. Keys with modifiers, function keys, the application cursor mode, bracketed paste, text input and IME composition, mouse reports when the program asks for them, the wheel on the alternate screen, the wheel into the history, selection and copy, paste, resize.
- A program that asks the terminal (device attributes, cursor position) gets the answer from the session holder of nomux; a colour query gets a fixed dark palette.
- Closing the window detaches: the sessions continue (`nomux ls`).
- When no session exists, the client creates none: "New session" starts a shell in the directory of the selected Project or in the home directory.
- System notifications for a session that needs you and for a result that is done and not seen, when the window is not active or shows another session. One notification for each session; a click opens the session ([Notifications](docs/architecture.md#notifications)).
- nomux Dark and nomux Light, from the appearance of the system. On macOS the theme reaches the top edge of the window: the window buttons are at the top of the rail, and the line of the sidebar header and the tab bar is the title bar.
- No work without a change: the working glyph turns and the cursor blinks only while they are visible, and not with reduced motion ([the frame budget](docs/architecture.md#the-frame-budget)).

### What is not built yet

- The count of the changed files in a worktree row: the protocol only says that a worktree has changes that are not committed.
- Remote hosts, splits, the agent view, diffs, Linux packages (`.deb`, `.rpm`), a signed and notarised macOS image, Windows.
- The kitty keyboard protocol: keys use the xterm encoding. The application keypad mode: GPUI does not tell a keypad key from the same key of the main block, thus keypad keys send the bytes of the main keys.
- The foreground program of a shell session (the protocol has no such field: a row shows the program of the command, and the tool that an adapter or the daemon reports), the shell chips and the team roster of the tab bar, the hover actions of a row, the tooltips, the expanded rail, the motion of a Group that opens, child rows of an agent, the compact density.
- A session that the CLI starts or ends outside the client appears or goes away only at the next event of the host: the protocol has no event for it (nomux-sh/proto#23).

## Install

Each release has a disk image for macOS on Apple silicon (`nomux-<version>-macos-arm64.dmg`), one for macOS on Intel (`nomux-<version>-macos-x86_64.dmg`), an archive for Linux x86_64 (`nomux-desktop-<version>-x86_64-unknown-linux-gnu.tar.gz`) and `SHA256SUMS`. The releases before 1.0.0 are pre-releases.

### System requirements

- macOS 12 or later, on Apple silicon (`arm64` image) or on Intel (`x86_64` image). Tested on macOS 26 on Apple silicon. The Intel image was not tested on an Intel Mac.
- Linux x86_64 with X11 or Wayland and a Vulkan driver. The archive has no package for a distribution.

### The bundled core and an installed nomux

Each package has the nomux core of the same version: `nomux`, `nomuxd` and `nomux-holder` are next to the client binary (in `nomux.app/Contents/MacOS` on macOS). When no daemon runs, the client starts this `nomuxd`. Do not install the core a second time for the client.

Check the download before you open it:

```sh
shasum -a 256 -c SHA256SUMS --ignore-missing
```

### First run on macOS

The disk image has an ad-hoc signature and is not notarised by Apple. Thus macOS stops the first start. Do these steps one time:

1. Open the disk image and drag `nomux` to `Applications`.
2. Open `nomux` in `Applications`. macOS shows the alert "“nomux” Not Opened": Apple could not verify that the application is free of malware. Click **Done**.
3. Open **System Settings**, then **Privacy & Security**. Scroll down to **Security**. The text says that "nomux" was blocked. Click **Open Anyway**, then give your password or Touch ID.
4. Open `nomux` again and click **Open**. The next starts do not ask again.

On macOS 14 and earlier, step 2 and 3 can also be: Control-click `nomux` in `Applications`, select **Open**, then click **Open**. macOS 15 and later do not accept this path.

As an alternative to steps 2 to 4, remove the quarantine attribute in Terminal. Do this only for a disk image whose checksum you checked:

```sh
xattr -dr com.apple.quarantine /Applications/nomux.app
```

To use the `nomux` CLI in a terminal, make a link to the CLI of the application in a directory of your `PATH`, for example:

```sh
mkdir -p ~/.local/bin
ln -sf /Applications/nomux.app/Contents/MacOS/nomux ~/.local/bin/nomux
```

### Updates

The app asks GitHub for a newer release when it starts, then at most one time in 24 hours. The request is one HTTPS `GET` of the list of releases and sends no other data. A newer version shows a line below the main area with the version, a link to the release notes and the button **Update**. The menu item **nomux > Check for Updates...** asks at once.

- macOS: **Update** tells what happens to your sessions ("All 7 sessions keep running."), then downloads the disk image of your architecture, checks its SHA-256 against `SHA256SUMS` of the release, replaces `nomux.app` where it is installed and starts the new version. If the new version does not start, the old one is put back. The new version starts without the first-run steps above: the app downloads the file, thus the file has no quarantine attribute, and the app never removes one.
- Linux: **Update** opens the release page. Replace the archive by hand.
- To stop the automatic check, turn it off in Settings..., or add this line to the settings file (`~/Library/Application Support/sh.nomux.desktop/settings` on macOS, `~/.config/nomux-desktop/settings` on Linux). The app then makes no request.

```
updates.check = off
```

### Show the status of Claude Code

If the app finds `claude` and the status of Claude Code is not set up, the bottom of the sidebar shows "Show Claude Code status". A session that runs `claude` without a status shows the hint "Status off" on its row. Both open the same steps:

1. The introduction says what nomux adds: the adapter `nomux.agent-claude` (it comes in the app and adds about 0.5 MB). It may read the hook events of Claude Code and report the status of its sessions. It reads no file, starts no program and opens no network connection.
2. Continue installs the adapter, and the app shows the change to `~/.claude/settings.json` as a diff. Nothing is written yet.
3. Apply (or Enter) writes exactly that diff. Cancel (or Escape) writes nothing.

"Not now" hides the line for that tool, also after a restart. The hint on the rows stays, and so does the menu item File > Show Agent Status...

Claude Code starts `nomux` for each hook, thus `nomux` must be in a directory of your `PATH` (see the link above). To remove the setup:

```sh
nomux hooks uninstall claude --apply
nomux ext rm nomux.agent-claude
```

### A daemon of a different version

The client and the daemon agree on a protocol version when they connect. This version has the core of nomux 0.5.0 with the query replies of the holder (a revision of `main` after the tag `v0.5.0`).

- If a daemon of nomux 0.5.0 or later already runs (for example from Homebrew or `cargo install`), the client uses it, and the client and your terminal show the same sessions.
- If the running daemon and the client have no common protocol version, the window shows the message of the daemon and the command that stops it: `nomux daemon stop`. The sessions continue without the daemon. Open the client again: it starts its own `nomuxd`.
- One host has one daemon. Use one `nomux` CLI: the one of the application (see the link above) or the one that you installed. Do not run two daemons of different versions.

## Build and run

The toolchain is in `rust-toolchain.toml`. The client needs the daemon of nomux: `nomuxd`, `nomux-holder` and the `nomux` CLI of the revision in `Cargo.toml`, on `PATH`.

```sh
cargo run --release -p nomux-desktop
```

### Linux

Packages to build and to run (the X11 and Wayland keyboard libraries, the Vulkan loader, FreeType):

| Distribution | Packages |
|---|---|
| Fedora | `gcc gcc-c++ libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel freetype-devel vulkan-loader` |
| Debian, Ubuntu | `build-essential libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev libfreetype-dev libvulkan1` |

The client needs a Vulkan driver. Without a GPU, install the software driver (lavapipe): `mesa-vulkan-drivers` on Fedora, Debian and Ubuntu. fontconfig is loaded at run time (`.cargo/config.toml`), thus its headers are not necessary.

### macOS

Xcode command line tools. The Metal shaders compile at run time, thus the Metal toolchain of Xcode is not necessary.

### Without the system packages: the development container

`tools/dev-container/` has a Fedora container with the packages, the toolchain, Xvfb, lavapipe, xdotool and screenshot tools. It needs `podman` (rootless). The first run builds the image.

```sh
tools/dev-container/run.sh cargo build
tools/dev-container/run.sh cargo nextest run --workspace
```

The repository is at `/work` in the container, and the cargo registry of the user is shared.

## Tests

```sh
cargo nextest run --workspace
```

The smoke test opens the window against a real daemon in a temporary HOME, waits for the text of a session, and saves a screenshot to `target/tmp/smoke.png`. It needs the nomux binaries on `PATH` and a Vulkan driver:

```sh
PATH="<nomux binaries>:$PATH" cargo nextest run -p nomux-desktop --test smoke --run-ignored only
```

## Measurements

`tools/measure.sh` builds the release binary and runs the hidden option `--measure <file>` on Linux under Xvfb: the time to the first frame, the resident memory, the wake-ups and the CPU time after 60 seconds without input, the time from a key to the paint of its echo, and the paint time of each frame of a flood. `crates/nomux-desktop/src/measure.rs` describes the scenario.

```sh
tools/dev-container/run.sh tools/measure.sh
```

## Crates

| Crate | Responsibility |
|---|---|
| `nomux-desktop` | The application: the window, the connection to the daemon, the terminal tabs. |
| `nomux-desktop-model` | The state without GPUI: workspace tree, sessions, Agent runs, selection, events. |
| `nomux-term-view` | The GPUI terminal element: paints a snapshot of `nomux-term`. No I/O. |
| `nomux-sidebar` | The views of the project rail and the sidebar. |
| `nomux-desktop-theme` | The nomux themes as GPUI values. |

Why this split: the model holds the rules of the client and must be testable without a window and without the long build of GPUI; the terminal element must not know the connection, so that later panes and tabs use it as it is; the views of the rail and the sidebar change with the design specification, not with the protocol; the theme crate is the one place where tokens become GPUI values. [docs/architecture.md](docs/architecture.md) describes the threads and the data flow.

### Dependencies

| Dependency | Why |
|---|---|
| `gpui-pre`, `gpui-pre-platform` `=0.3.14` | The UI framework (a weekly snapshot of the GPUI of Zed), and its platform backends. Exact pins: the pair of `gpui-component` 0.11.0. |
| `nomux-client`, `nomux-core`, `nomux-term` (git, exact revision) | The protocol client, the place of the configuration file, and the terminal state. Not on crates.io yet. |
| `nomux-theme` `=0.3.1` | The design tokens and the shipped themes. |
| `tokio` (`rt`, `sync`, `macros`) | The runtime of the connection thread: `nomux-client` is async. |

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option. The fonts in `assets/fonts/` are under the SIL Open Font License 1.1: see [NOTICE](NOTICE).

The security policy is in the [`.github`](https://github.com/nomux-sh/.github/blob/main/SECURITY.md) repository.
