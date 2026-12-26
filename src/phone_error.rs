//! Stable machine codes for the errors a phone can get.
//!
//! The English text next to a code stays for apps that do not know the codes. Phones say it in their
//! own language (`mobile/shared` `HostProblem`), so a code is never renamed or reused.

/// This phone may not do that; allowed on the computer only.
pub const NOT_ALLOWED: &str = "not_allowed";
/// The pairing was removed on the computer.
pub const DEVICE_REMOVED: &str = "device_removed";
/// The request is not open any more and nobody knows why.
pub const REQUEST_CLOSED: &str = "request_closed";
/// Somebody answered it already, on the computer or on a phone.
pub const REQUEST_ANSWERED: &str = "request_answered";
/// Its time ran out; it is answered on the computer now.
pub const REQUEST_EXPIRED: &str = "request_expired";
/// The session ended or was removed while the request was open.
pub const AGENT_MOVED_ON: &str = "agent_moved_on";
/// What the agent asks for is no longer what the phone showed.
pub const REQUEST_CHANGED: &str = "request_changed";
pub const REQUEST_NOT_EXTENDABLE: &str = "request_not_extendable";
pub const SESSION_NOT_FOUND: &str = "session_not_found";
/// The agent works again, so a reply to a finished turn is not possible.
pub const SESSION_ACTIVE: &str = "session_active";
pub const AGENT_UNSUPPORTED: &str = "agent_unsupported";
pub const TOO_MANY_NOTES: &str = "too_many_notes";
pub const EMPTY_TEXT: &str = "empty_text";
pub const TEXT_TOO_LONG: &str = "text_too_long";
/// The text begins with a sign that would run it as a command of the agent.
pub const TEXT_IS_COMMAND: &str = "text_is_command";
/// The session is open, but nothing there takes messages from Herdall.
pub const NOT_LISTENING: &str = "not_listening";
/// The agent did not take the message, for example because it was stopped with Esc.
pub const REPLY_REFUSED: &str = "reply_refused";
/// The message went out and nobody said what became of it. Never sent again by itself.
pub const REPLY_UNCONFIRMED: &str = "reply_unconfirmed";
pub const TOO_BUSY: &str = "too_busy";
pub const FOLDER_NOT_ALLOWED: &str = "folder_not_allowed";
pub const FOLDER_MISSING: &str = "folder_missing";
/// The agent's command line tool could not be started.
pub const START_FAILED: &str = "start_failed";
pub const IMAGE_TOO_LARGE: &str = "image_too_large";
pub const IMAGE_UNSUPPORTED: &str = "image_unsupported";
/// The parts of an image did not arrive as one image.
pub const TRANSFER_FAILED: &str = "transfer_failed";
/// The computer does not know this action or an argument is missing or wrong.
pub const BAD_REQUEST: &str = "bad_request";
/// Everything without a better code.
pub const FAILED: &str = "failed";

/// An error with a code. Its text is what it was before there were codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhoneError {
    pub code: &'static str,
    pub message: String,
}

impl PhoneError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for PhoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PhoneError {}

/// `Err(...)` for functions that return `anyhow::Result`.
pub fn fail<T>(code: &'static str, message: impl Into<String>) -> anyhow::Result<T> {
    Err(PhoneError::new(code, message).into())
}

pub fn code_of(error: &anyhow::Error) -> &'static str {
    error
        .downcast_ref::<PhoneError>()
        .map(|e| e.code)
        .unwrap_or(FAILED)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_travels_with_the_old_text() {
        let err = fail::<()>(TOO_BUSY, "too many").unwrap_err();
        assert_eq!(err.to_string(), "too many");
        assert_eq!(code_of(&err), "too_busy");
        assert_eq!(code_of(&anyhow::anyhow!("disk is full")), FAILED);
    }

    #[test]
    fn what_can_go_wrong_with_a_note_a_reply_or_an_image_has_its_code() {
        use crate::handoff::{
            build_plan_mode_command_spec, sanitize_idle_reply_prompt, validate_plan_handoff_repo,
            HandoffConfig,
        };
        use crate::inbox::{decode_b64_flexible, InboxManager, MAX_INBOX_IMAGE_BYTES};
        use crate::paths::HerdallPaths;
        use crate::protocol::AgentKind;
        use crate::steering::{SteeringBroker, SteeringMode, MAX_NOTES_PER_SESSION};

        let tmp = tempfile::TempDir::new().unwrap();
        let paths = HerdallPaths::from_root(tmp.path().join(".herdall"));
        paths.ensure_dirs().unwrap();

        let steering = SteeringBroker::from_paths(paths.clone());
        let note = |text: &str| steering.enqueue("claude:s", SteeringMode::Whisper, text, "t", 1);
        assert_eq!(code_of(&note("  ").unwrap_err()), EMPTY_TEXT);
        for _ in 0..MAX_NOTES_PER_SESSION {
            note("hello").unwrap();
        }
        assert_eq!(code_of(&note("one more").unwrap_err()), TOO_MANY_NOTES);

        let inbox = InboxManager::new(paths);
        let store = |bytes: &[u8]| code_of(&inbox.store_image("claude:s", bytes, None, 1).unwrap_err());
        assert_eq!(store(b"text"), IMAGE_UNSUPPORTED);
        assert_eq!(store(&vec![0; MAX_INBOX_IMAGE_BYTES + 1]), IMAGE_TOO_LARGE);
        assert_eq!(code_of(&decode_b64_flexible("%%").unwrap_err()), TRANSFER_FAILED);

        let cfg = HandoffConfig::default();
        let repo = |path: &str| code_of(&validate_plan_handoff_repo(&cfg, path).unwrap_err());
        assert_eq!(repo(&tmp.path().to_string_lossy()), FOLDER_NOT_ALLOWED);
        assert_eq!(repo("/no/such/folder"), FOLDER_MISSING);
        assert_eq!(code_of(&sanitize_idle_reply_prompt(" ").unwrap_err()), EMPTY_TEXT);
        let spec = build_plan_mode_command_spec(AgentKind::Custom, tmp.path());
        assert_eq!(code_of(&spec.unwrap_err()), AGENT_UNSUPPORTED);
    }
}
