// SPDX-License-Identifier: MIT OR Apache-2.0

//! The prefilled GitHub issue for a crash report (issue #67).
//!
//! FluutCAM sends nothing. The window's Send button copies the report to
//! the clipboard and opens a new-issue page in the user's browser; the user
//! reads it there, pastes the report and submits it from their own account
//! (D17 §2.5: crash reports go through GitHub, by the user). The address
//! holds only what the dialog has already shown and nothing private: the
//! program, its version, the operating system and the kind of crash. The
//! report itself, with its panic message and log lines, never goes in the
//! address.

/// The page that opens a new issue in the FluutCAM repository.
pub const NEW_ISSUE_URL: &str = "https://github.com/martinlong1978/fluutcam/issues/new";

/// The value of the line `name: value` in a report.
pub fn field<'a>(report: &'a str, name: &str) -> Option<&'a str> {
    report.lines().find_map(|l| {
        l.strip_prefix(name)
            .and_then(|r| r.strip_prefix(": "))
            .map(str::trim)
    })
}

/// The fields of a report that may go in the address.
const PUBLIC_FIELDS: [&str; 4] = ["Application", "Version", "Operating system", "Crash"];

/// The issue's title.
pub fn title(report: &str) -> String {
    let f = |n| field(report, n).unwrap_or("unknown");
    format!(
        "Crash ({}) in {} {}",
        f("Crash"),
        f("Application"),
        f("Version")
    )
}

/// The issue's text before the user adds to it.
pub fn body(report: &str) -> String {
    let mut b = String::from(
        "**What were you doing when FluutCAM crashed?**\n\n\n\n\
         **Crash report**\n\n\
         FluutCAM copied the crash report to the clipboard. Paste it below, \
         after reading it: remove anything you do not want to share.\n\n",
    );
    for name in PUBLIC_FIELDS {
        b.push_str(&format!(
            "- {name}: {}\n",
            field(report, name).unwrap_or("unknown")
        ));
    }
    b.push_str("\n```text\n(paste the report here)\n```\n");
    b
}

/// The new-issue address for `report`: title, text and the `bug` label.
pub fn url(report: &str) -> String {
    format!(
        "{NEW_ISSUE_URL}?labels=bug&title={}&body={}",
        encode(&title(report)),
        encode(&body(report))
    )
}

/// Percent-encodes everything but the unreserved characters (RFC 3986).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash::{Crash, LogTail, PanicFacts, format_report};

    /// A report with private things in the panic message and the log.
    fn report() -> String {
        format_report(
            "fluutcam",
            1,
            &Crash::Panic(PanicFacts {
                message: "cannot read C:\\Users\\someone\\secret-part.fluut".into(),
                location: Some("a.rs:1:2".into()),
                thread: Some("main".into()),
                backtrace: "frame 0\n".into(),
            }),
            Some(&LogTail {
                file: "fluutcam.log".into(),
                lines: "opened /home/someone/secret-part.fluut\n".into(),
            }),
        )
    }

    #[test]
    fn fields_are_read_from_their_lines() {
        let r = report();
        assert_eq!(field(&r, "Application"), Some("fluutcam"));
        assert_eq!(field(&r, "Crash"), Some("panic"));
        assert_eq!(field(&r, "Missing"), None);
    }

    #[test]
    fn the_address_holds_the_public_fields_only() {
        let r = report();
        let u = url(&r);
        assert!(u.starts_with(
            "https://github.com/martinlong1978/fluutcam/issues/new?labels=bug&title=Crash%20%28panic%29%20in%20fluutcam%20"
        ));
        assert!(!u.contains("secret"), "{u}");
        assert!(!u.contains("someone"), "{u}");
        assert!(!u.contains("frame"), "{u}");
        let b = body(&r);
        assert!(b.contains("- Application: fluutcam\n"));
        assert!(b.contains("- Crash: panic\n"));
        assert!(b.contains(&format!(
            "- Operating system: {} {}\n",
            std::env::consts::OS,
            std::env::consts::ARCH
        )));
        assert!(b.contains("Paste it below"));
        // Short enough for any browser.
        assert!(u.len() < 2000, "{}", u.len());
    }

    #[test]
    fn encoding_keeps_unreserved_characters_only() {
        assert_eq!(encode("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(encode("a b&c=d\n"), "a%20b%26c%3Dd%0A");
        assert_eq!(encode("é"), "%C3%A9");
    }

    #[test]
    fn a_report_without_fields_still_gives_an_address() {
        assert_eq!(title("garbage"), "Crash (unknown) in unknown unknown");
        assert!(url("garbage").contains("body="));
    }
}
