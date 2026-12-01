//! The state of the nomux desktop client, without GPUI.
//!
//! - [`HostState`]: the copy of the client of what the daemon of a host
//!   has: the workspace tree, the sessions and the Agent runs. It applies the
//!   events of the host and says what to load again ([`Reload`]).
//! - [`Hosts`]: the local host and the remote hosts, each with its
//!   [`HostState`] and its link. [`HostId`], [`SessionRef`] and
//!   [`ProjectRef`] name a host and what is on it.
//! - [`Selection`]: what the user selected: a host, a Project (or the
//!   sessions without a Project), a session, and the open Groups of the
//!   rail.
//! - [`rail`] and [`sidebar`]: the content of the project rail and of the
//!   sidebar, as plain data for a view.
//! - [`tree`]: which worktree holds a session.
//! - [`Tabs`]: the open terminal tabs, the active one, and their saved
//!   state.
//! - [`menu`]: the choices of the context menus.
//! - [`connection`]: whether the connection to the daemon is up, and when to
//!   try again.
//! - [`daemon_support`]: whether the running daemon has what the client
//!   needs.
//! - [`attention`]: the sessions that need the user, across all Projects.
//! - [`notification`]: when a session earns a system notification.
//! - [`update`]: which release is an update, when to check, and what the
//!   update does to the sessions.
//! - [`onboarding`]: what the client offers to set up (the status of the
//!   agent tools, the worktrees of the Projects), and the steps of the
//!   setup.
//! - [`appearance`] and [`settings_file`]: the choice of the theme, and the
//!   lines of the settings file.
//! - [`GlyphState`]: the state that a glyph shows, and its priority.
//! - [`motion`]: when an animation may run, and the phase of a blinking
//!   cursor.

mod age;
pub mod appearance;
pub mod attention;
pub mod connection;
mod daemon_support;
mod glyph_state;
mod host_finding;
mod host_key;
mod host_state;
mod hosts;
mod line_editor;
pub mod menu;
pub mod motion;
pub mod notification;
pub mod onboarding;
pub mod rail;
mod rail_labels;
mod selection;
pub mod settings_file;
pub mod sidebar;
mod tabs;
pub mod tree;
pub mod update;
mod version;

pub use age::format_age;
pub use daemon_support::{DaemonSupport, MINIMUM_DAEMON_VERSION, daemon_support};
pub use glyph_state::GlyphState;
pub use host_finding::{HostFinding, INSTALL_PLACE, INSTALL_SIZE};
pub use host_key::{ChangedHostKey, HostKeyProblem, UnknownHostKey};
pub use host_state::{HostState, Reload, project_name, shown_count};
pub use hosts::{HostEntry, HostId, Hosts, ProjectRef, SavedHost, SessionRef};
pub use line_editor::LineEditor;
pub use selection::{ProjectView, Selection};
pub use tabs::{TabItem, Tabs};
pub use version::Version;
