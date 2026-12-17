//! The sudoers rule: rendering it and reading its expiry back.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

use crate::VERSION;

/// `NOTAFTER` wants `YYYYMMDDHHMMSSZ` in UTC.
pub fn notafter_stamp(at: Timestamp) -> String {
    at.strftime("%Y%m%d%H%M%SZ").to_string()
}

/// The rule file for one grant.
///
/// `sudo -v` (what topgrade and other tools run first to cache credentials)
/// skips the password only when every sudoers entry of the user is NOPASSWD
/// (`verifypw=all`), and the stock `%sudo` entry never is. `verifypw=any`
/// lets the grant cover `sudo -v` too. It lives in this file, so it goes
/// away with the grant. Between the `NOTAFTER` expiry and the cleanup run
/// (at most a minute) `sudo -v` still exits 0, but it caches nothing: sudo
/// writes no credential timestamp for an entry that needs no password, so
/// the next real command asks for the password again.
pub fn render(user: &str, grant_id: &str, start: Timestamp, expires: Timestamp, hours: u32) -> String {
    format!(
        "# Managed by uac-linux {VERSION}. Do not edit; use 'uac off' to remove.\n\
         # grant {grant_id}: {start} -> {expires} ({hours} h)\n\
         Defaults:{user} verifypw=any\n\
         {user} ALL=(ALL:ALL) NOTAFTER={stamp} NOPASSWD: ALL\n",
        stamp = notafter_stamp(expires),
    )
}

/// `NOTAFTER` of a rule file's text, or `None` when there is none.
pub fn expiry(text: &str) -> Option<Timestamp> {
    let (_, rest) = text.split_once("NOTAFTER=")?;
    let digits = rest.get(..14)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) || rest.as_bytes().get(14) != Some(&b'Z') {
        return None;
    }
    let civil = DateTime::strptime("%Y%m%d%H%M%S", digits).ok()?;
    TimeZone::UTC.to_timestamp(civil).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let start: Timestamp = "2026-11-04T08:00:00Z".parse().unwrap();
        let end: Timestamp = "2026-11-04T14:00:00Z".parse().unwrap();
        let text = render("alice", "abc", start, end, 6);
        assert!(text.contains("alice ALL=(ALL:ALL) NOTAFTER=20261104140000Z NOPASSWD: ALL\n"));
        assert!(text.contains("\nDefaults:alice verifypw=any\n"));
        assert_eq!(expiry(&text), Some(end));
    }

    #[test]
    fn unreadable() {
        for text in [
            "alice ALL=(ALL) NOPASSWD: ALL",
            "NOTAFTER=2026110414000Z",
            "NOTAFTER=20261304140000Z",
        ] {
            assert_eq!(expiry(text), None, "{text}");
        }
    }
}
