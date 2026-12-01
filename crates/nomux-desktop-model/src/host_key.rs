//! The reason of a host whose key is not known, split into the parts that
//! the window shows on separate lines. The client library gives the reason
//! as one sentence, so the split reads the fixed marks of that sentence. A
//! sentence that does not fit gives `None`: the window shows it unchanged.

/// The parts of the reason of an unknown host key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownHostKey {
    /// The type of the key, for example `ssh-ed25519`.
    pub key_type: String,
    /// The fingerprint of the key, for example `SHA256:...`.
    pub fingerprint: String,
    /// The command that makes the user accept the key.
    pub accept_command: String,
}

const KEY_TYPE_START: &str = " is not known. The host sent the ";
const FINGERPRINT_START: &str = " key with the fingerprint ";
const COMMAND_START: &str = ". If the fingerprint is correct, run `";
const COMMAND_END: &str = "` and answer `yes`";

impl UnknownHostKey {
    /// The parts of `reason`, or `None` if `reason` is not the sentence of an
    /// unknown host key.
    #[must_use]
    pub fn parse(reason: &str) -> Option<Self> {
        let rest = reason.split_once(KEY_TYPE_START)?.1;
        let (key_type, rest) = rest.split_once(FINGERPRINT_START)?;
        let (fingerprint, rest) = rest.split_once(COMMAND_START)?;
        let (accept_command, _) = rest.split_once(COMMAND_END)?;
        let parts = Self {
            key_type: key_type.to_owned(),
            fingerprint: fingerprint.to_owned(),
            accept_command: accept_command.to_owned(),
        };
        let complete = [&parts.key_type, &parts.fingerprint, &parts.accept_command]
            .iter()
            .all(|part| !part.is_empty());
        complete.then_some(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REASON: &str = "the host key of ada@vps is not known. The host sent the ssh-ed25519 \
         key with the fingerprint SHA256:abc/def+ghi. If the fingerprint is correct, run \
         `ssh -o HostKeyAlgorithms=ssh-ed25519 'ada@vps' exit` and answer `yes`, then run \
         nomux again";

    #[test]
    fn the_sentence_of_the_library_gives_three_parts() {
        let parts = UnknownHostKey::parse(REASON).expect("the sentence of an unknown key");

        assert_eq!(parts.key_type, "ssh-ed25519");
        assert_eq!(parts.fingerprint, "SHA256:abc/def+ghi");
        assert_eq!(
            parts.accept_command,
            "ssh -o HostKeyAlgorithms=ssh-ed25519 'ada@vps' exit"
        );
    }

    #[test]
    fn another_sentence_or_a_changed_one_gives_none() {
        assert_eq!(UnknownHostKey::parse("the connection timed out"), None);
        assert_eq!(
            UnknownHostKey::parse(&REASON.replace("fingerprint is correct", "print is fine")),
            None
        );
        assert_eq!(
            UnknownHostKey::parse(&REASON.replace("SHA256:abc/def+ghi", "")),
            None
        );
    }
}
