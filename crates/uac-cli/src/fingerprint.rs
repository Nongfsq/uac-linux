//! Whether a fingerprint can approve a grant on this machine.
//!
//! The grant's polkit dialog authenticates through the `polkit-1` PAM
//! service, so a finger works exactly when that stack runs `pam_fprintd` and
//! fprintd has a reader with a print enrolled for this user. Everything here
//! only reads: no PAM file is changed and the reader is never claimed.

use std::path::Path;
use std::process::Command;

/// fprintd's D-Bus activation file; absent when fprintd is not installed.
const FPRINTD_SERVICE: &str = "/usr/share/dbus-1/system-services/net.reactivated.Fprint.service";
/// Local configuration wins over the vendor directory (Linux-PAM 1.6+).
const PAM_DIRS: [&str; 2] = ["/etc/pam.d", "/usr/lib/pam.d"];
/// The PAM service polkit's agent helper authenticates with.
const POLKIT_SERVICE: &str = "polkit-1";
const PAM_FPRINTD: &str = "pam_fprintd.so";
/// Deep enough for Debian's one level of `@include`; stops include loops.
const MAX_INCLUDE_DEPTH: u8 = 4;

#[derive(Debug, PartialEq, Eq)]
pub enum Fingerprint {
    /// A finger approves the grant; the password remains the fallback.
    Available { fingers: usize },
    /// fprintd is not installed or sees no reader.
    NoReader,
    /// A reader exists but this user has no print on it.
    NotEnrolled,
    /// Prints exist, but the polkit PAM stack does not ask for them.
    NotInPam,
    /// fprintd did not answer (for example over SSH, where polkit refuses).
    Unknown(String),
}

pub fn detect(user: &str) -> Fingerprint {
    if !Path::new(FPRINTD_SERVICE).exists() {
        return Fingerprint::NoReader;
    }
    let devices = match busctl(&[
        "/net/reactivated/Fprint/Manager",
        "net.reactivated.Fprint.Manager",
        "GetDevices",
    ]) {
        Ok(out) => object_list(&out),
        Err(e) => return Fingerprint::Unknown(e),
    };
    if devices.is_empty() {
        return Fingerprint::NoReader;
    }
    let mut fingers = 0;
    let mut last_error = None;
    for device in &devices {
        match busctl(&[
            device,
            "net.reactivated.Fprint.Device",
            "ListEnrolledFingers",
            "s",
            user,
        ]) {
            Ok(out) => fingers = fingers.max(object_list(&out).len()),
            Err(e) if e.contains("NoEnrolledPrints") => {}
            Err(e) => last_error = Some(e),
        }
    }
    if fingers == 0 {
        return last_error.map_or(Fingerprint::NotEnrolled, Fingerprint::Unknown);
    }
    let read = |name: &str| {
        PAM_DIRS
            .iter()
            .find_map(|dir| std::fs::read_to_string(format!("{dir}/{name}")).ok())
    };
    if pam_auth_uses(POLKIT_SERVICE, PAM_FPRINTD, &read) {
        Fingerprint::Available { fingers }
    } else {
        Fingerprint::NotInPam
    }
}

/// Calls fprintd on the system bus. A short timeout keeps `uac doctor` quick
/// when fprintd hangs or polkit wants interactive authentication.
fn busctl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("busctl")
        .args(["--system", "--json=short", "--timeout=5", "call"])
        .arg("net.reactivated.Fprint")
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// The strings of a single-array reply such as
/// `{"type":"ao","data":[["/net/reactivated/Fprint/Device/0"]]}`.
fn object_list(json: &str) -> Vec<String> {
    let value: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let items = value["data"][0].as_array().cloned().unwrap_or_default();
    items.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()
}

/// True when the `auth` stack of PAM service `service` names `module`,
/// following `@include` and `include`/`substack` lines. It only checks that
/// the module is in the stack, not the control flags around it.
pub fn pam_auth_uses(service: &str, module: &str, read: &dyn Fn(&str) -> Option<String>) -> bool {
    uses(service, module, read, MAX_INCLUDE_DEPTH)
}

fn uses(service: &str, module: &str, read: &dyn Fn(&str) -> Option<String>, depth: u8) -> bool {
    if depth == 0 || service.contains('/') {
        return false;
    }
    let Some(text) = read(service) else {
        return false;
    };
    text.lines().any(|line| {
        let line = line.split('#').next().unwrap_or_default();
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["@include", other, ..] => uses(other, module, read, depth - 1),
            ["auth" | "-auth", "include" | "substack", other, ..] => uses(other, module, read, depth - 1),
            ["auth" | "-auth", rest @ ..] => rest.iter().any(|w| w.rsplit('/').next() == Some(module)),
            _ => false,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const POLKIT: &str = "#%PAM-1.0\n@include common-auth\n@include common-account\n";
    const WITH_FPRINTD: &str = "\
auth\t[success=3 default=ignore]\tpam_fprintd.so max-tries=3 timeout=15 # debug
auth\t[success=2 default=ignore]\tpam_unix.so nullok try_first_pass
auth\trequisite\t\t\tpam_deny.so
";
    const WITHOUT_FPRINTD: &str = "\
# auth [success=2 default=ignore] pam_fprintd.so
auth\t[success=1 default=ignore]\tpam_unix.so nullok
auth\trequisite\t\t\tpam_deny.so
account\trequired\tpam_fprintd.so
";

    fn files(entries: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| {
            entries
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, text)| (*text).to_string())
        }
    }

    #[test]
    fn follows_include_to_common_auth() {
        let read = files(&[("polkit-1", POLKIT), ("common-auth", WITH_FPRINTD)]);
        assert!(pam_auth_uses("polkit-1", PAM_FPRINTD, &read));
    }

    #[test]
    fn ignores_comments_and_other_stacks() {
        let read = files(&[("polkit-1", POLKIT), ("common-auth", WITHOUT_FPRINTD)]);
        assert!(!pam_auth_uses("polkit-1", PAM_FPRINTD, &read));
    }

    #[test]
    fn follows_substack_and_full_module_paths() {
        let read = files(&[
            ("polkit-1", "auth substack system-auth\n"),
            ("system-auth", "auth sufficient /usr/lib/security/pam_fprintd.so\n"),
        ]);
        assert!(pam_auth_uses("polkit-1", PAM_FPRINTD, &read));
    }

    #[test]
    fn missing_service_and_include_loops_are_false() {
        assert!(!pam_auth_uses("polkit-1", PAM_FPRINTD, &files(&[])));
        let read = files(&[("polkit-1", "@include a\n"), ("a", "@include polkit-1\n")]);
        assert!(!pam_auth_uses("polkit-1", PAM_FPRINTD, &read));
    }

    #[test]
    fn parses_busctl_arrays() {
        let devices = r#"{"type":"ao","data":[["/net/reactivated/Fprint/Device/0"]]}"#;
        assert_eq!(object_list(devices), ["/net/reactivated/Fprint/Device/0"]);
        let fingers = r#"{"type":"as","data":[["right-index-finger","left-thumb"]]}"#;
        assert_eq!(object_list(fingers).len(), 2);
        assert!(object_list(r#"{"type":"ao","data":[[]]}"#).is_empty());
        assert!(object_list("not json").is_empty());
    }
}
