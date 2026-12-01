//! The host keys that the client refuses, as `nomux-client` reports them:
//! an unknown key that the user may trust after comparing the fingerprint,
//! and a changed key that nothing in the app accepts.

/// The key of a host that no file of known hosts has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownHostKey {
    /// The type of the key, for example `ssh-ed25519`.
    pub key_type: String,
    /// The SHA-256 fingerprint of the key that the host sent, for example
    /// `SHA256:...`.
    pub fingerprint: String,
    /// The OpenSSH command that shows the key and adds it: the second way
    /// to trust it.
    pub accept_command: String,
}

/// The key of a host that differs from the key in a file of known hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedHostKey {
    /// The type of the key.
    pub key_type: String,
    /// The SHA-256 fingerprint of the key that the host sent now.
    pub fingerprint: String,
    /// The file of known hosts that has the different key.
    pub file: String,
    /// The line of that file.
    pub line: usize,
}

/// Why the client refuses the key of a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKeyProblem {
    /// The key is not known: the user may trust it.
    Unknown(UnknownHostKey),
    /// The key changed: the app never accepts it.
    Changed(ChangedHostKey),
}
