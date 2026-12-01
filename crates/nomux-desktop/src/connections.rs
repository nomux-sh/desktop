//! The connection of each host: the local host and each remote host have a
//! connection thread of their own.

use std::collections::HashMap;

use nomux_desktop_model::HostId;

use crate::host_connection::{HostConnection, HostRequest};

/// The connections of the window, by host.
#[derive(Debug, Default)]
pub(crate) struct Connections {
    by_host: HashMap<HostId, HostConnection>,
}

impl Connections {
    pub(crate) fn insert(&mut self, host: HostId, connection: HostConnection) {
        self.by_host.insert(host, connection);
    }

    /// Drops the connection of `host`: its thread ends and its attaches
    /// detach. The sessions continue on the host.
    pub(crate) fn remove(&mut self, host: &HostId) {
        self.by_host.remove(host);
    }

    pub(crate) fn get(&self, host: &HostId) -> Option<&HostConnection> {
        self.by_host.get(host)
    }

    /// Sends `request` to the thread of `host`. A request for a host that
    /// has no connection is dropped.
    pub(crate) fn send(&self, host: &HostId, request: HostRequest) {
        if let Some(connection) = self.get(host) {
            connection.send(request);
        }
    }
}
