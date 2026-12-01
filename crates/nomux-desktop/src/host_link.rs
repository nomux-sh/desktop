//! The connection of the client to the daemon of one host, the local host or
//! a remote host: the control connection, the events, the retries with a
//! backoff, and the test of the connection after a wake of the system.
//!
//! The connection thread of a host owns one [`DaemonLink`]. It tells the UI
//! when the link drops ([`HostUpdate::ConnectionLost`]) and when it is up
//! again ([`HostUpdate::Connected`]).

use std::mem;
use std::time::SystemTime;

use nomux_client::{
    BinarySource, Client, ClientError, Host, PendingHost, SshEnvironment, accept_host_key,
};
use nomux_desktop_model::connection::{RetryBackoff, slept};
use nomux_desktop_model::{
    ChangedHostKey, DaemonSupport, HostFinding, HostKeyProblem, Reload, UnknownHostKey,
    daemon_support,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;

use crate::attach;
use crate::host_connection::{
    HostRequest, HostUpdate, KIND, can_succeed_later, control_request, failure_text, load,
    requires_connection,
};

/// The loss of the event connection of one generation of the link. An old
/// generation reports a loss after a new connection, which is ignored.
#[derive(Debug)]
pub(crate) struct Loss {
    generation: u64,
    reason: String,
}

/// What the link has.
enum State {
    /// The control connection is up.
    Up(Client),
    /// The daemon is too old: the client loads nothing until the user
    /// replaces it.
    Outdated,
    /// No connection: the link tries again at `retry_at`.
    Down,
    /// No connection, and a new attempt gives the same result: the link
    /// waits for the user.
    Blocked,
}

/// The host that a link serves.
#[derive(Debug, Clone)]
pub(crate) enum LinkTarget {
    /// The computer of the user.
    Local,
    /// A host that the link reaches through SSH: the destination as the user
    /// typed it.
    Ssh(String),
}

/// How the link gets its [`Host`].
enum Place {
    Local(Host),
    Ssh(Box<SshPlace>),
}

/// A remote host. The SSH connection is made first. The probe reads what
/// the host has. The binaries are installed only after the host has them
/// of this version, or after the consent of the user.
struct SshPlace {
    destination: String,
    stage: Stage,
    /// The user pressed the button that installs or updates the host.
    consent: bool,
}

enum Stage {
    /// No connection yet.
    Fresh,
    /// Connected, probed, nothing written: the host waits for the user.
    Waiting(Box<PendingHost>),
    Ready(Host),
}

/// What the link got from its place.
enum Found {
    Host(Host),
    /// The host needs a change, and the user did not ask for it yet.
    NeedsInstall(HostFinding),
}

impl SshPlace {
    async fn host(&mut self) -> Result<Found, ClientError> {
        if let Stage::Ready(host) = &self.stage {
            return Ok(Found::Host(host.clone()));
        }
        let pending = match mem::replace(&mut self.stage, Stage::Fresh) {
            Stage::Waiting(pending) => *pending,
            Stage::Fresh | Stage::Ready(_) => {
                PendingHost::connect(&self.destination, &SshEnvironment::of_process()?).await?
            }
        };
        let source = BinarySource::from_environment();
        if !self.consent {
            let label = source.label()?;
            let probe = pending.probe(KIND).await?;
            if !probe.nomux.has_label(&label) {
                self.stage = Stage::Waiting(Box::new(pending));
                return Ok(Found::NeedsInstall(HostFinding::new(probe, label)));
            }
        }
        let (host, _) = pending.install(&source, &|_| {}).await?;
        self.consent = false;
        self.stage = Stage::Ready(host.clone());
        Ok(Found::Host(host))
    }
}

impl Place {
    /// The host, connecting to it through SSH if the link has not yet.
    async fn host(&mut self) -> Result<Found, ClientError> {
        match self {
            Self::Local(host) => Ok(Found::Host(host.clone())),
            Self::Ssh(place) => place.host().await,
        }
    }

    /// The host of a link that is set up: a host that needs the install
    /// first is an error.
    async fn ready_host(&mut self) -> Result<Host, ClientError> {
        match self.host().await? {
            Found::Host(host) => Ok(host),
            Found::NeedsInstall(_) => Err(ClientError::Failed(
                "the programs of nomux are not on the host yet".to_owned(),
            )),
        }
    }

    /// The host if the link has it already.
    fn known_host(&self) -> Option<Host> {
        match self {
            Self::Local(host) => Some(host.clone()),
            Self::Ssh(place) => match &place.stage {
                Stage::Ready(host) => Some(host.clone()),
                Stage::Fresh | Stage::Waiting(_) => None,
            },
        }
    }

    /// `true` for a host that can need the user to change something that a
    /// new attempt does not change.
    fn is_remote(&self) -> bool {
        matches!(self, Self::Ssh(_))
    }

    /// Adds the key with `fingerprint` to the known hosts of the user. The
    /// library connects as far as the key and checks the fingerprint.
    async fn trust_key(&self, fingerprint: &str) -> Result<(), ClientError> {
        match self {
            Self::Local(_) => Ok(()),
            Self::Ssh(place) => {
                accept_host_key(
                    &place.destination,
                    &SshEnvironment::of_process()?,
                    fingerprint,
                )
                .await
            }
        }
    }

    /// The user agreed to the install or the update of the host.
    fn consent_to_install(&mut self) {
        if let Self::Ssh(place) = self {
            place.consent = true;
        }
    }
}

/// The link of the client to the daemon of a host.
pub(crate) struct DaemonLink {
    place: Place,
    updates: UnboundedSender<HostUpdate>,
    losses: UnboundedSender<Loss>,
    generation: u64,
    state: State,
    backoff: RetryBackoff,
    retry_at: Instant,
    last_check: SystemTime,
}

impl DaemonLink {
    /// A link that is down: it connects at once.
    ///
    /// # Errors
    ///
    /// Returns an error if the local host has no home directory.
    pub(crate) fn new(
        target: LinkTarget,
        updates: UnboundedSender<HostUpdate>,
    ) -> Result<(Self, UnboundedReceiver<Loss>), ClientError> {
        let place = match target {
            LinkTarget::Local => Place::Local(Host::local()?),
            LinkTarget::Ssh(destination) => Place::Ssh(Box::new(SshPlace {
                destination,
                stage: Stage::Fresh,
                consent: false,
            })),
        };
        let (losses, received) = unbounded_channel();
        let link = Self {
            place,
            updates,
            losses,
            generation: 0,
            state: State::Down,
            backoff: RetryBackoff::default(),
            retry_at: Instant::now(),
            last_check: SystemTime::now(),
        };
        Ok((link, received))
    }

    /// The instant of the next attempt to connect, while the link is down.
    pub(crate) fn retry_at(&self) -> Instant {
        self.retry_at
    }

    pub(crate) fn is_down(&self) -> bool {
        matches!(self.state, State::Down)
    }

    pub(crate) fn is_up(&self) -> bool {
        matches!(self.state, State::Up(_))
    }

    /// Runs a request of the UI. A request that needs the connection is
    /// dropped while the link is down: the UI attaches again after the
    /// reconnect.
    pub(crate) async fn handle(&mut self, request: HostRequest) {
        let result = match request {
            HostRequest::TrustKey { fingerprint } => {
                let trusted = self.place.trust_key(&fingerprint).await;
                if trusted.is_ok() {
                    self.connect_now();
                }
                trusted
            }
            HostRequest::Install => {
                self.place.consent_to_install();
                self.connect_now();
                Ok(())
            }
            HostRequest::ConnectNow => {
                self.connect_now();
                Ok(())
            }
            HostRequest::Attach(request) => {
                if let Some(host) = self.place.known_host().filter(|_| self.is_up()) {
                    tokio::spawn(attach::run(host, request));
                }
                Ok(())
            }
            HostRequest::ReplaceDaemon => self.replace_daemon().await,
            request => match &mut self.state {
                State::Up(control) => control_request(control, request, &self.updates).await,
                State::Outdated | State::Down | State::Blocked => Ok(()),
            },
        };
        if let Err(error) = result {
            self.report(&error);
        }
    }

    /// Leaves the wait of the retry, or of the user: the next attempt is
    /// now.
    fn connect_now(&mut self) {
        if matches!(self.state, State::Blocked) {
            self.state = State::Down;
        }
        self.retry_at = Instant::now();
    }

    /// Connects, as the first attempt or as a retry.
    pub(crate) async fn try_connect(&mut self) {
        if let Err(error) = self.connect().await {
            if let Some(problem) = host_key_problem(&error) {
                self.state = State::Blocked;
                let _ = self.updates.send(HostUpdate::KeyProblem(problem));
            } else if self.place.is_remote() && !can_succeed_later(&error) {
                self.block(failure_text(&error));
            } else {
                self.lose(failure_text(&error));
            }
        }
    }

    /// A loss of the event connection of the current generation drops the
    /// link.
    pub(crate) fn lost(&mut self, loss: Loss) {
        if loss.generation == self.generation && self.is_up() {
            self.lose(loss.reason);
        }
    }

    /// Tests the connection at once after a wake of the system: a dead
    /// connection drops the link, and a down link tries at once.
    pub(crate) async fn check_wake(&mut self) {
        let now = SystemTime::now();
        let woke = slept(self.last_check, now);
        self.last_check = now;
        if !woke {
            return;
        }
        if self.is_down() {
            self.retry_at = Instant::now();
            return;
        }
        let probe = match &mut self.state {
            State::Up(control) => control.host_info().await.err(),
            State::Outdated | State::Down | State::Blocked => None,
        };
        if let Some(error) = probe {
            self.lose(failure_text(&error));
        }
    }

    /// Reports a failed request: a lost connection drops the link, another
    /// failure is shown to the user.
    fn report(&mut self, error: &ClientError) {
        if requires_connection(error) {
            self.lose(failure_text(error));
        } else {
            let _ = self.updates.send(HostUpdate::Failed(failure_text(error)));
        }
    }

    /// Drops the link with `reason`, and schedules the next attempt.
    fn lose(&mut self, reason: String) {
        self.state = State::Down;
        self.retry_at = Instant::now() + self.backoff.next_pause();
        let _ = self.updates.send(HostUpdate::ConnectionLost(reason));
    }

    /// Stops the attempts: the user must change something first, then ask
    /// for a new attempt.
    fn block(&mut self, reason: String) {
        self.state = State::Blocked;
        let _ = self.updates.send(HostUpdate::Blocked(reason));
    }

    /// Connects to the daemon, starts it if none runs, and loads the state
    /// of the host. A daemon that is too old leaves the link outdated.
    async fn connect(&mut self) -> Result<(), ClientError> {
        let host = match self.place.host().await? {
            Found::Host(host) => host,
            Found::NeedsInstall(finding) => {
                self.state = State::Blocked;
                let _ = self.updates.send(HostUpdate::NeedsInstall(finding));
                return Ok(());
            }
        };
        let mut control = host.client(KIND).await?;
        if let DaemonSupport::Outdated { running } =
            daemon_support(&control.host_info().await?.daemon_version)
        {
            self.state = State::Outdated;
            let _ = self.updates.send(HostUpdate::DaemonOutdated { running });
            let _ = self.updates.send(HostUpdate::Connected);
            return Ok(());
        }
        load(&mut control, Reload::ALL, &self.updates).await?;
        let events = host.client(KIND).await?;
        self.generation += 1;
        tokio::spawn(forward_events(
            events,
            self.updates.clone(),
            self.losses.clone(),
            self.generation,
        ));
        self.state = State::Up(control);
        self.backoff.reset();
        let _ = self.updates.send(HostUpdate::Connected);
        Ok(())
    }

    /// Stops the running daemon and connects to a new one, which the client
    /// starts from its own `nomuxd`. No session ends: each session runs in
    /// its own holder, and the new daemon finds the holders again.
    async fn replace_daemon(&mut self) -> Result<(), ClientError> {
        let stopped = match mem::replace(&mut self.state, State::Down) {
            State::Up(client) => client,
            State::Outdated | State::Down | State::Blocked => {
                self.place.ready_host().await?.client(KIND).await?
            }
        };
        stopped.stop_daemon().await?;
        self.retry_at = Instant::now();
        Ok(())
    }
}

/// Sends each event of the host to the UI until the daemon closes the
/// connection. The end of the connection is a loss of the link.
async fn forward_events(
    client: Client,
    updates: UnboundedSender<HostUpdate>,
    losses: UnboundedSender<Loss>,
    generation: u64,
) {
    let types = [
        nomux_client::EventType::AgentRunChanged,
        nomux_client::EventType::AgentRunRemoved,
        nomux_client::EventType::WorkspaceChanged,
    ];
    let mut events = match client.subscribe_events(0, &types).await {
        Ok(events) => events,
        Err(error) => return lose(&losses, generation, failure_text(&error)),
    };
    loop {
        match events.next().await {
            Ok(Some(event)) => {
                if updates.send(HostUpdate::Event(event)).is_err() {
                    return;
                }
            }
            Ok(None) => {
                return lose(
                    &losses,
                    generation,
                    "the daemon closed the connection".to_owned(),
                );
            }
            Err(error) => return lose(&losses, generation, failure_text(&error)),
        }
    }
}

fn lose(losses: &UnboundedSender<Loss>, generation: u64, reason: String) {
    let _ = losses.send(Loss { generation, reason });
}

/// The refused host key that `error` reports, with the parts that the card
/// shows.
fn host_key_problem(error: &ClientError) -> Option<HostKeyProblem> {
    match error {
        ClientError::UnknownHostKey {
            key_type,
            fingerprint,
            accept_command,
            ..
        } => Some(HostKeyProblem::Unknown(UnknownHostKey {
            key_type: key_type.clone(),
            fingerprint: fingerprint.clone(),
            accept_command: accept_command.clone(),
        })),
        ClientError::ChangedHostKey {
            key_type,
            fingerprint,
            file,
            line,
            ..
        } => Some(HostKeyProblem::Changed(ChangedHostKey {
            key_type: key_type.clone(),
            fingerprint: fingerprint.clone(),
            file: file.display().to_string(),
            line: *line,
        })),
        _ => None,
    }
}
