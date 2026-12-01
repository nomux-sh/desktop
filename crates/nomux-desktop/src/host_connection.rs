//! The connection to the daemon of one host, on a thread of its own. Each
//! host has its own thread: a host that does not answer delays no other
//! host.
//!
//! The thread runs a single-threaded tokio runtime: `nomux-client` is
//! async. The UI thread sends [`HostRequest`] values and gets
//! [`HostUpdate`] values. The terminal of an attach is fed on this thread,
//! never on the UI thread.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use nomux_client::{
    AgentTree, Client, ClientError, ClientKind, HostEvent, NewSession, ProjectWorktrees, Session,
    Workspace,
};
use nomux_desktop_model::{HostFinding, HostKeyProblem, Reload, shown_count};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::oneshot;
use tokio::time::{interval, sleep_until};

use crate::attach::AttachRequest;
use crate::host_link::{DaemonLink, LinkTarget};

/// The interval of the check of the clock, which finds a wake of the system.
const WAKE_CHECK_INTERVAL: Duration = Duration::from_secs(1);

/// The kind of client that the daemon sees.
pub(crate) const KIND: ClientKind = ClientKind::Desktop;

/// What the UI asks the connection thread to do.
#[derive(Debug)]
pub enum HostRequest {
    /// Load parts of the state of the host again.
    Load(Reload),
    /// Start a session with the shell of the user in `directory`, or in the
    /// home directory for `None`.
    CreateSession {
        /// The working directory.
        directory: Option<PathBuf>,
    },
    /// Add a Project with `directory`, named `name`, at the end of the top
    /// level of the workspace tree.
    AddProject {
        /// The absolute path of the directory on the host.
        directory: PathBuf,
        /// The name of the Project.
        name: String,
    },
    /// Remove the Project with the node identifier `id` from the workspace
    /// tree. No file and no session changes.
    RemoveProject {
        /// The node identifier.
        id: String,
    },
    /// Give a session a name, or no name for `None`.
    RenameSession {
        /// The session identifier.
        id: String,
        /// The new name.
        name: Option<String>,
    },
    /// End a session.
    KillSession {
        /// The session identifier.
        id: String,
    },
    /// Attach to the terminal of a session.
    Attach(AttachRequest),
    /// Stop the running daemon and start the daemon that belongs to this
    /// client. The sessions continue: their holders do not end with the
    /// daemon.
    ReplaceDaemon,
    /// Connect now, without the wait of the retry.
    ConnectNow,
    /// The user compared the fingerprint of an unknown host key and trusts
    /// it: add the key to the file of known hosts, then connect.
    TrustKey {
        /// The fingerprint that the user saw.
        fingerprint: String,
    },
    /// The user agreed to install or update the nomux programs on the host:
    /// connect and do it. Only a remote host that asked for it needs this.
    Install,
    /// Ask the daemon for the number of sessions that run. The reply is
    /// `None` if the daemon does not answer.
    CountSessions(oneshot::Sender<Option<usize>>),
}

/// What the connection thread tells the UI.
#[derive(Debug)]
pub enum HostUpdate {
    /// The workspace tree.
    Workspace(Workspace),
    /// The sessions.
    Sessions(Vec<Session>),
    /// The Agent runs.
    AgentTree(AgentTree),
    /// The worktrees of each Project. Empty if the daemon cannot list them.
    Worktrees(Vec<ProjectWorktrees>),
    /// An event of the host.
    Event(HostEvent),
    /// The session that a [`HostRequest::CreateSession`] started.
    SessionCreated(Box<Session>),
    /// The node identifier of the Project that a [`HostRequest::AddProject`]
    /// added. The workspace tree that has it came before.
    ProjectAdded(String),
    /// The running daemon lacks a request that the client needs. The client
    /// loaded nothing. [`HostRequest::ReplaceDaemon`] replaces the daemon.
    DaemonOutdated {
        /// The version of the running daemon.
        running: String,
    },
    /// The connection to the daemon dropped, or cannot be made. The reason is
    /// in English for the user. The client tries again by itself.
    ConnectionLost(String),
    /// The connection to the daemon is up again, with the state loaded.
    Connected,
    /// The connection cannot be made, and the same attempt gives the same
    /// result: an unknown host key, a refused key, an SSH configuration that
    /// nomux does not support. The client tries again only after
    /// [`HostRequest::ConnectNow`]. The reason is the text of the client
    /// library.
    Blocked(String),
    /// The probe of a remote host found that its nomux programs are missing
    /// or older. The host has no change. [`HostRequest::Install`] makes it.
    NeedsInstall(HostFinding),
    /// The host sent a key that the client does not trust.
    /// [`HostRequest::TrustKey`] trusts an unknown key. A changed key stays
    /// refused. The client tries again only after
    /// [`HostRequest::ConnectNow`].
    KeyProblem(HostKeyProblem),
    /// A request failed, in English for the user.
    Failed(String),
}

/// The UI side of the connection.
#[derive(Debug, Clone)]
pub struct HostConnection {
    requests: UnboundedSender<HostRequest>,
}

impl HostConnection {
    /// Starts the connection thread of the local host. It connects to the
    /// daemon of this user and starts the daemon if it does not run, then
    /// loads the state of the host.
    ///
    /// # Errors
    ///
    /// Returns an error if the thread cannot start.
    pub fn start() -> std::io::Result<(Self, UnboundedReceiver<HostUpdate>)> {
        Self::start_thread(LinkTarget::Local, "nomux-client")
    }

    /// Starts the connection thread of a remote host. The thread connects
    /// through SSH to `destination` and probes the host. If it has the nomux
    /// binaries of this version, the thread starts the daemon of the host if
    /// it does not run, then loads the state of the host. Otherwise the
    /// thread writes nothing and sends [`HostUpdate::NeedsInstall`]: the
    /// install starts with [`HostRequest::Install`].
    ///
    /// # Errors
    ///
    /// Returns an error if the thread cannot start.
    pub fn start_remote(
        destination: &str,
    ) -> std::io::Result<(Self, UnboundedReceiver<HostUpdate>)> {
        let name = format!("nomux-client {destination}");
        Self::start_thread(LinkTarget::Ssh(destination.to_owned()), &name)
    }

    fn start_thread(
        target: LinkTarget,
        name: &str,
    ) -> std::io::Result<(Self, UnboundedReceiver<HostUpdate>)> {
        let (requests, request_receiver) = unbounded_channel();
        let (update_sender, updates) = unbounded_channel();
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = update_sender.send(HostUpdate::Failed(error.to_string()));
                        return;
                    }
                };
                runtime.block_on(serve(target, request_receiver, update_sender));
            })?;
        Ok((Self { requests }, updates))
    }

    /// Sends a request. A request after the end of the thread is dropped: the
    /// thread reported why it ended.
    pub fn send(&self, request: HostRequest) {
        let _ = self.requests.send(request);
    }
}

async fn serve(
    target: LinkTarget,
    mut requests: UnboundedReceiver<HostRequest>,
    updates: UnboundedSender<HostUpdate>,
) {
    let (mut link, mut losses) = match DaemonLink::new(target, updates.clone()) {
        Ok(link) => link,
        Err(error) => {
            let _ = updates.send(HostUpdate::Failed(failure_text(&error)));
            return;
        }
    };
    let mut wake_checks = interval(WAKE_CHECK_INTERVAL);
    loop {
        tokio::select! {
            request = requests.recv() => match request {
                Some(request) => link.handle(request).await,
                None => return,
            },
            Some(loss) = losses.recv() => link.lost(loss),
            () = sleep_until(link.retry_at()), if link.is_down() => link.try_connect().await,
            _ = wake_checks.tick() => link.check_wake().await,
        }
    }
}

/// Runs a request that needs the control connection of a connected link.
pub(crate) async fn control_request(
    control: &mut Client,
    request: HostRequest,
    updates: &UnboundedSender<HostUpdate>,
) -> Result<(), ClientError> {
    match request {
        HostRequest::Load(reload) => load(control, reload, updates).await,
        HostRequest::CreateSession { directory } => {
            create_session(control, directory, updates).await
        }
        HostRequest::AddProject { directory, name } => {
            add_project(control, &directory, &name, updates).await
        }
        HostRequest::RemoveProject { id } => {
            let removed = control.remove_project(&id).await;
            reload_after_change(control, removed.map(drop), updates).await
        }
        HostRequest::RenameSession { id, name } => {
            let renamed = control.rename_session(&id, name.as_deref()).await;
            reload_after_change(control, renamed.map(drop), updates).await
        }
        HostRequest::KillSession { id } => {
            let killed = control.kill_session(&id).await;
            reload_after_change(control, killed, updates).await
        }
        HostRequest::CountSessions(reply) => {
            let sessions = control.list_sessions(false).await;
            let _ = reply.send(sessions.as_deref().ok().map(shown_count));
            sessions.map(drop)
        }
        HostRequest::Attach(_)
        | HostRequest::ReplaceDaemon
        | HostRequest::ConnectNow
        | HostRequest::TrustKey { .. }
        | HostRequest::Install => Ok(()),
    }
}

/// `true` if the error means that the connection to the daemon is gone: the
/// link drops and tries again.
pub(crate) fn requires_connection(error: &ClientError) -> bool {
    matches!(
        error,
        ClientError::Connection(_) | ClientError::DaemonNotRunning
    )
}

/// `true` if a new attempt to connect can have another result: the network
/// or the daemon failed. A refused key, an unknown host key and an SSH
/// configuration that nomux does not support do not change by themselves.
pub(crate) fn can_succeed_later(error: &ClientError) -> bool {
    requires_connection(error)
        || matches!(error, ClientError::DaemonStart(_) | ClientError::Timeout(_))
}

/// The text of a failure for the user. A daemon of an other version gets the
/// command that stops it: the sessions continue without the daemon, and the
/// next start of the client starts its own daemon.
pub(crate) fn failure_text(error: &ClientError) -> String {
    match error {
        ClientError::VersionIncompatible(_) => format!(
            "A daemon of an other nomux version runs: {error}. Stop it with `nomux daemon stop` \
             (the sessions continue), then open nomux again."
        ),
        _ => error.to_string(),
    }
}

pub(crate) async fn load(
    control: &mut Client,
    reload: Reload,
    updates: &UnboundedSender<HostUpdate>,
) -> Result<(), ClientError> {
    if reload.workspace {
        let _ = updates.send(HostUpdate::Workspace(control.workspace().await?));
    }
    if reload.sessions {
        let _ = updates.send(HostUpdate::Sessions(control.list_sessions(false).await?));
    }
    if reload.agent_tree {
        let _ = updates.send(HostUpdate::AgentTree(control.agent_tree(true).await?));
    }
    if reload.worktrees {
        let _ = updates.send(HostUpdate::Worktrees(worktrees(control).await?));
    }
    Ok(())
}

/// The worktrees of each Project. A daemon that has no worktree request
/// answers with a failure: the sidebar then shows no worktree row.
async fn worktrees(control: &mut Client) -> Result<Vec<ProjectWorktrees>, ClientError> {
    match control.worktrees(None, false).await {
        Err(ClientError::Failed(_)) => Ok(Vec::new()),
        result => result,
    }
}

async fn create_session(
    control: &mut Client,
    directory: Option<PathBuf>,
    updates: &UnboundedSender<HostUpdate>,
) -> Result<(), ClientError> {
    let session = control
        .create_session(NewSession {
            command: Vec::new(),
            working_directory: directory,
            name: None,
            reuse_existing: false,
            sandbox: None,
        })
        .await?;
    let _ = updates.send(HostUpdate::SessionCreated(Box::new(session)));
    load(
        control,
        Reload {
            sessions: true,
            agent_tree: true,
            workspace: false,
            worktrees: true,
        },
        updates,
    )
    .await
}

async fn add_project(
    control: &mut Client,
    directory: &Path,
    name: &str,
    updates: &UnboundedSender<HostUpdate>,
) -> Result<(), ClientError> {
    let (_, node) = control.add_project(directory, name, None, None).await?;
    load(
        control,
        Reload {
            sessions: false,
            agent_tree: false,
            workspace: true,
            worktrees: true,
        },
        updates,
    )
    .await?;
    let _ = updates.send(HostUpdate::ProjectAdded(node.id));
    Ok(())
}

/// Loads the state again after a change that the user made, also when the
/// change failed: the failure is the result.
async fn reload_after_change(
    control: &mut Client,
    result: Result<(), ClientError>,
    updates: &UnboundedSender<HostUpdate>,
) -> Result<(), ClientError> {
    load(control, Reload::ALL, updates).await?;
    result
}
