//! What the CLI and the tray share: asking the root helper to act.
//!
//! On a desktop the helper runs through pkexec, which shows the polkit password
//! dialog for `grant`. On a server it runs through sudo, which asks in the
//! terminal. It prints the new state as JSON on success, or
//! `{"error": {"code": ...}}` on a refusal.

use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::UacError;
use crate::config::Auth;
use crate::paths::LIBEXEC;
use crate::state::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Grant(u32),
    Revoke,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Done(State),
    /// The password prompt was dismissed or authentication failed.
    Cancelled,
    /// The helper refused, with a reason the caller can translate.
    Refused(UacError),
    /// Anything else: pkexec or sudo missing, the helper crashed, unreadable output.
    Failed(String),
}

/// What the helper prints on stdout when it refuses.
#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorReply {
    pub error: UacError,
}

/// pkexec's exit status when the dialog is dismissed or the password is wrong.
const PKEXEC_DISMISSED: i32 = 126;

pub fn run(action: Action, auth: Auth) -> Outcome {
    let (entry, args) = match action {
        Action::Grant(hours) => ("grant", vec![hours.to_string()]),
        Action::Revoke => ("revoke", Vec::new()),
    };
    let (program, mut command) = match auth {
        Auth::Polkit => ("pkexec", Command::new("pkexec")),
        Auth::Sudo => ("sudo", sudo_command(action)),
    };
    let output = match command.arg(format!("{LIBEXEC}/{entry}")).args(args).output() {
        Ok(output) => output,
        Err(err) => return Outcome::Failed(format!("{program}: {err}")),
    };
    match auth {
        Auth::Polkit => parse(output.status.code(), &output.stdout, &output.stderr),
        Auth::Sudo => parse_sudo(output.status.code(), &output.stdout),
    }
}

/// `-k` ignores a cached password, so a new grant asks for it every time.
/// While a grant is active sudo asks for nothing, so extending it is free.
fn sudo_command(action: Action) -> Command {
    let mut command = Command::new("/usr/bin/sudo");
    if matches!(action, Action::Grant(_)) {
        command.arg("-k");
    }
    // sudo prompts and explains itself on the terminal.
    command.arg("--").stdin(Stdio::inherit()).stderr(Stdio::inherit());
    command
}

/// sudo exits with 1 when the password is not accepted, and so does the
/// helper when it refuses. Only the helper prints a reply.
fn parse_sudo(code: Option<i32>, stdout: &[u8]) -> Outcome {
    if code == Some(1) && stdout.trim_ascii().is_empty() {
        return Outcome::Cancelled;
    }
    parse(code, stdout, b"")
}

fn parse(code: Option<i32>, stdout: &[u8], stderr: &[u8]) -> Outcome {
    let stdout = String::from_utf8_lossy(stdout);
    match code {
        Some(0) => serde_json::from_str(stdout.trim())
            .map(Outcome::Done)
            .unwrap_or_else(|e| Outcome::Failed(format!("unreadable helper output: {e}"))),
        Some(PKEXEC_DISMISSED) => Outcome::Cancelled,
        _ => match serde_json::from_str::<ErrorReply>(stdout.trim()) {
            Ok(reply) => Outcome::Refused(reply.error),
            Err(_) => {
                let text = String::from_utf8_lossy(stderr).trim().to_string();
                Outcome::Failed(if text.is_empty() {
                    format!("helper failed ({code:?})")
                } else {
                    text
                })
            }
        },
    }
}

/// Whether some sudoers rule lets sudo run without a password right now.
/// `-k` leaves out a password sudo merely remembers from a moment ago.
pub fn sudo_passwordless_now() -> bool {
    sudo_succeeds(&["-k", "-n", "true"])
}

/// Whether `sudo -n -v` works right now. Tools such as topgrade run
/// `sudo -v` first; it follows `verifypw`, not the NOPASSWD of one entry.
pub fn sudo_validate_passwordless_now() -> bool {
    sudo_succeeds(&["-n", "-v"])
}

fn sudo_succeeds(args: &[&str]) -> bool {
    Command::new("sudo")
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_helper_replies() {
        assert_eq!(
            parse(Some(0), br#"{"active": false}"#, b""),
            Outcome::Done(State::default())
        );
        assert_eq!(parse(Some(126), b"", b""), Outcome::Cancelled);
        let refused = parse(
            Some(1),
            br#"{"error": {"code": "hours_out_of_range", "min": 1, "max": 4}}"#,
            b"x",
        );
        assert_eq!(refused, Outcome::Refused(UacError::HoursOutOfRange { min: 1, max: 4 }));
        assert_eq!(
            parse(Some(127), b"", b"Not authorized"),
            Outcome::Failed("Not authorized".into())
        );
    }

    #[test]
    fn sudo_refusal_and_helper_refusal_differ() {
        assert_eq!(parse_sudo(Some(1), b"\n"), Outcome::Cancelled);
        assert_eq!(
            parse_sudo(Some(1), br#"{"error": {"code": "hours_not_number"}}"#),
            Outcome::Refused(UacError::HoursNotNumber)
        );
        assert_eq!(
            parse_sudo(Some(0), br#"{"active": false}"#),
            Outcome::Done(State::default())
        );
    }

    #[test]
    fn only_a_grant_ignores_the_cached_password() {
        let args = |action| {
            let command = sudo_command(action);
            command
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(args(Action::Grant(2)), ["-k", "--"]);
        assert_eq!(args(Action::Revoke), ["--"]);
    }
}
