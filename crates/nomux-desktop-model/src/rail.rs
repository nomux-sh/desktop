//! The content of the project rail: one tile for each Project and each
//! Group, in the sequence of the user. An open Group holds its children.
//! When the user added a remote host, each host has a tile one level above
//! the Projects. The tile of the selected host is open: it holds the tiles
//! of the Projects of the host. The rail has no word: a tile shows two
//! characters, and its tooltip has the full name.

use nomux_client::NodeKind;

use crate::connection::Link;
use crate::glyph_state::GlyphState;
use crate::hosts::{HostEntry, HostId, Hosts};
use crate::rail_labels::{host_labels, project_labels};
use crate::selection::{ProjectView, Selection};

/// The number of children that the mini grid of a closed Group shows.
pub const MINI_GRID_CELLS: usize = 4;

/// One tile of the rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RailTile {
    /// What the tile selects or opens.
    pub target: TileTarget,
    /// The full name, for the tooltip.
    pub name: String,
    /// The face and the corner marks.
    pub kind: TileKind,
    /// `true` for the tile of the selected Project, and for a closed Group
    /// that holds it.
    pub selected: bool,
}

impl RailTile {
    /// `true` if the tile, or a tile in its strip, shows the working
    /// glyph: the glyph turns.
    #[must_use]
    pub fn animates(&self) -> bool {
        match &self.kind {
            TileKind::Project { state, .. } | TileKind::ClosedGroup { state, .. } => {
                *state == Some(GlyphState::Working)
            }
            TileKind::OpenGroup { children, .. } => children.iter().any(Self::animates),
            TileKind::Host {
                state, children, ..
            } => *state == Some(GlyphState::Working) || children.iter().any(Self::animates),
        }
    }
}

/// What a click on a tile does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileTarget {
    /// Shows a Project of a host, or the sessions of the host without one.
    Project(HostId, ProjectView),
    /// Opens or closes the Group of a host with this node identifier.
    Group(HostId, String),
    /// Shows a remote host.
    Host(HostId),
}

/// The face of a tile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TileKind {
    /// A Project: its label and the most urgent state of its sessions.
    Project {
        /// The two characters of the label.
        label: String,
        /// The state mark. `None` for a Project without sessions.
        state: Option<GlyphState>,
    },
    /// A closed Group: the mini grid and the aggregate state.
    ClosedGroup {
        /// One square for each of the first children: `true` for a Project
        /// (filled), `false` for a Group (hollow).
        grid: Vec<bool>,
        /// The number of Projects in the Group and in its Groups.
        project_count: usize,
        /// The most urgent state of each Project in the Group.
        state: Option<GlyphState>,
    },
    /// An open Group: its initial, the open mark, and its children in the
    /// strip.
    OpenGroup {
        /// The first character of the name, in upper case.
        initial: String,
        /// The tiles of the children.
        children: Vec<RailTile>,
    },
    /// A host: its label, the state mark, and when it is open, the tiles of
    /// its Projects.
    Host {
        /// The two characters of the label.
        label: String,
        /// The address of the host, for the tooltip.
        address: String,
        /// The mark: the cross if the connection to the host is lost, else
        /// the most urgent state of the sessions of the host.
        state: Option<GlyphState>,
        /// `true` if the host is the selected host: the strip holds its
        /// tiles.
        open: bool,
        /// The tiles of the Projects of the host, when it is open.
        children: Vec<RailTile>,
    },
}

/// The label of the tile of the sessions without a Project.
pub const UNASSIGNED_LABEL: &str = "~";

/// The tiles of the top level. The tile of the sessions without a Project
/// is last, and only if such sessions exist.
#[must_use]
pub fn rail(hosts: &Hosts, selection: &Selection) -> Vec<RailTile> {
    if !hosts.has_remote() {
        return host_tiles(hosts.local(), selection);
    }
    let labels = host_labels(hosts.iter().map(HostEntry::display_name));
    hosts
        .iter()
        .zip(labels)
        .map(|(entry, label)| host_tile(entry, label, selection))
        .collect()
}

fn host_tile(entry: &HostEntry, label: String, selection: &Selection) -> RailTile {
    let open = selection.host() == &entry.id;
    let lost = matches!(
        entry.link,
        Link::Down { .. } | Link::Blocked { .. } | Link::NeedsInstall(_) | Link::KeyProblem(_)
    );
    let state = if lost {
        Some(GlyphState::Error)
    } else {
        GlyphState::most_urgent(
            entry
                .state
                .shown_sessions()
                .map(|session| GlyphState::of_session(session, entry.state.run(&session.id))),
        )
    };
    RailTile {
        target: TileTarget::Host(entry.id.clone()),
        name: entry.display_name().to_owned(),
        selected: open && selection.project().is_none(),
        kind: TileKind::Host {
            label,
            address: entry.id.destination().unwrap_or_default().to_owned(),
            state,
            open,
            children: if open {
                host_tiles(entry, selection)
            } else {
                Vec::new()
            },
        },
    }
}

/// The tiles of the Projects of one host. The tile of the sessions without
/// a Project is last, and only if such sessions exist.
fn host_tiles(entry: &HostEntry, selection: &Selection) -> Vec<RailTile> {
    let host = &entry.state;
    let labels = project_labels(&host.workspace().tree);
    let builder = RailBuilder {
        entry,
        selection,
        labels: &labels,
    };
    let mut tiles = builder.tiles(None);
    if host.has_unassigned_sessions() {
        let view = ProjectView::Unassigned;
        tiles.push(RailTile {
            selected: selection.is_project_selected(&entry.id, &view),
            name: crate::sidebar::UNASSIGNED_TITLE.to_owned(),
            kind: TileKind::Project {
                label: UNASSIGNED_LABEL.to_owned(),
                state: builder.project_state(&view),
            },
            target: TileTarget::Project(entry.id.clone(), view),
        });
    }
    tiles
}

struct RailBuilder<'a> {
    entry: &'a HostEntry,
    selection: &'a Selection,
    labels: &'a std::collections::HashMap<String, String>,
}

impl RailBuilder<'_> {
    fn tiles(&self, parent: Option<&str>) -> Vec<RailTile> {
        let tree = &self.entry.state.workspace().tree;
        tree.children(parent)
            .iter()
            .filter_map(|id| tree.get(id))
            .map(|node| match node.kind {
                NodeKind::Project { .. } => {
                    let view = ProjectView::Project(node.id.clone());
                    RailTile {
                        selected: self.selection.is_project_selected(&self.entry.id, &view),
                        name: node.name.clone(),
                        kind: TileKind::Project {
                            label: self.labels.get(&node.id).cloned().unwrap_or_default(),
                            state: self.project_state(&view),
                        },
                        target: TileTarget::Project(self.entry.id.clone(), view),
                    }
                }
                NodeKind::Group => self.group_tile(&node.id, &node.name),
            })
            .collect()
    }

    fn group_tile(&self, id: &str, name: &str) -> RailTile {
        let target = TileTarget::Group(self.entry.id.clone(), id.to_owned());
        if self.selection.is_open(&self.entry.id, id) {
            return RailTile {
                target,
                name: name.to_owned(),
                selected: false,
                kind: TileKind::OpenGroup {
                    initial: name
                        .chars()
                        .next()
                        .map(char::to_uppercase)
                        .into_iter()
                        .flatten()
                        .collect(),
                    children: self.tiles(Some(id)),
                },
            };
        }
        let tree = &self.entry.state.workspace().tree;
        let grid = tree
            .children(Some(id))
            .iter()
            .take(MINI_GRID_CELLS)
            .filter_map(|child| tree.get(child))
            .map(|child| !child.is_group())
            .collect();
        let projects = self.projects_below(id);
        let selected = self.selection.host() == &self.entry.id
            && self
                .selection
                .project()
                .and_then(ProjectView::project_id)
                .is_some_and(|selected| projects.iter().any(|project| project == selected));
        let state = GlyphState::most_urgent(
            projects
                .iter()
                .filter_map(|project| self.project_state(&ProjectView::Project(project.clone()))),
        );
        RailTile {
            target,
            name: name.to_owned(),
            selected,
            kind: TileKind::ClosedGroup {
                grid,
                project_count: projects.len(),
                state,
            },
        }
    }

    /// The node identifiers of the Projects in the Group and in its Groups.
    fn projects_below(&self, group_id: &str) -> Vec<String> {
        let tree = &self.entry.state.workspace().tree;
        let mut projects = Vec::new();
        let mut stack = vec![group_id.to_owned()];
        while let Some(id) = stack.pop() {
            for child in tree.children(Some(&id)) {
                match tree.get(child).map(|node| node.is_group()) {
                    Some(true) => stack.push(child.clone()),
                    Some(false) => projects.push(child.clone()),
                    None => {}
                }
            }
        }
        projects
    }

    fn project_state(&self, view: &ProjectView) -> Option<GlyphState> {
        let host = &self.entry.state;
        GlyphState::most_urgent(
            host.sessions_of(view)
                .map(|session| GlyphState::of_session(session, host.run(&session.id))),
        )
    }
}
