//! Mails without a mail transport (T11.57, ADR-0152 amendment; spec ECS-038, ECA-031,
//! ECU-080): a mail's parts and their checks, the MIME message an operator's relay command
//! receives, and the job mail templates. Nothing here talks to a mail server: the program and
//! the job server hand finished messages to a relay the operator configures.

use std::path::PathBuf;

use base64::Engine as _;

/// A mail (ECU-080): HTML content, file attachments and attachments held in memory (a
/// comment's screenshot, BLD-033).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mail {
    pub from: String,
    /// Where answers go, when that is not the sender.
    pub reply_to: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub subject: String,
    pub html: String,
    pub attachments: Vec<PathBuf>,
    pub files: Vec<MailFile>,
}

/// An attachment held in memory: its file name and content.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct MailFile {
    pub name: String,
    /// The content, base64 in JSON.
    #[serde(with = "base64_bytes")]
    pub data: Vec<u8>,
}

/// Bytes as base64 text in JSON.
pub mod base64_bytes {
    use base64::Engine as _;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&base64::engine::general_purpose::STANDARD.encode(b))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        base64::engine::general_purpose::STANDARD
            .decode(text.as_bytes())
            .map_err(serde::de::Error::custom)
    }
}

/// The addresses of a comma- or semicolon-separated list (ECS-038), blanks left out.
pub fn recipients(text: &str) -> Vec<String> {
    text.split([',', ';'])
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_string)
        .collect()
}

impl Mail {
    /// Checks the mail before anything is sent (ECU-080): a sender, at least one recipient,
    /// and every attachment an existing file (a folder or a missing file is an error).
    pub fn check(&self) -> Result<(), String> {
        if self.from.trim().is_empty() {
            return Err("A mail needs a sender".into());
        }
        if self.to.is_empty() && self.cc.is_empty() && self.bcc.is_empty() {
            return Err("A mail needs a recipient (to, cc or bcc)".into());
        }
        for a in &self.attachments {
            if a.is_dir() {
                return Err(format!("{}: a folder cannot be attached", a.display()));
            }
            if !a.is_file() {
                return Err(format!("{}: the attachment does not exist", a.display()));
            }
        }
        Ok(())
    }

    /// The MIME message (RFC 5322 with a multipart/mixed body): the headers, `Date: date`,
    /// the HTML part and each attachment in base64, parts separated by `boundary`. The
    /// `Bcc` header is kept for the relay to read (as `sendmail -t` does) and leaves the
    /// message there. The mail is checked first.
    pub fn mime(&self, date: &str, boundary: &str) -> Result<String, String> {
        self.check()?;
        let mut out = String::new();
        let mut header = |k: &str, v: &str| {
            if !v.is_empty() {
                out.push_str(&format!("{k}: {}\r\n", header_text(v)));
            }
        };
        header("From", &self.from);
        header("Reply-To", &self.reply_to);
        header("To", &self.to.join(", "));
        header("Cc", &self.cc.join(", "));
        header("Bcc", &self.bcc.join(", "));
        header("Subject", &self.subject);
        header("Date", date);
        out.push_str("MIME-Version: 1.0\r\n");
        out.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"
        ));
        out.push_str(&format!("--{boundary}\r\n"));
        out.push_str("Content-Type: text/html; charset=utf-8\r\n");
        out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
        out.push_str(&wrapped(self.html.as_bytes()));
        let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
        for a in &self.attachments {
            let bytes = std::fs::read(a).map_err(|e| format!("{}: {e}", a.display()))?;
            let name = a
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            parts.push((name, bytes));
        }
        parts.extend(self.files.iter().map(|f| (f.name.clone(), f.data.clone())));
        for (name, bytes) in parts {
            let name = name.replace('"', "'").replace(['\r', '\n'], " ");
            out.push_str(&format!("--{boundary}\r\n"));
            out.push_str(&format!(
                "Content-Type: application/octet-stream; name=\"{name}\"\r\n"
            ));
            out.push_str(&format!(
                "Content-Disposition: attachment; filename=\"{name}\"\r\n"
            ));
            out.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
            out.push_str(&wrapped(&bytes));
        }
        out.push_str(&format!("--{boundary}--\r\n"));
        Ok(out)
    }
}

/// `secs` (since 1970) as an RFC 2822 date in UTC, as mail headers carry it.
pub fn rfc2822(secs: i64) -> String {
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|d| d.format("%a, %d %b %Y %H:%M:%S +0000").to_string())
        .unwrap_or_default()
}

/// Now as a mail date.
pub fn rfc2822_now() -> String {
    rfc2822(chrono::Utc::now().timestamp())
}

/// A header value: plain ASCII as it is, else an RFC 2047 encoded word.
fn header_text(v: &str) -> String {
    let v = v.replace(['\r', '\n'], " ");
    if v.is_ascii() {
        v
    } else {
        format!(
            "=?utf-8?B?{}?=",
            base64::engine::general_purpose::STANDARD.encode(v.as_bytes())
        )
    }
}

/// `bytes` in base64, 76 characters a line.
fn wrapped(bytes: &[u8]) -> String {
    let text = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mut out = String::new();
    for chunk in text.as_bytes().chunks(76) {
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
        out.push_str("\r\n");
    }
    out
}

/// A job mail's template filled in (ECA-031): `{{name}}`, `{{state}}`, `{{folder}}` and
/// `{{log}}` replaced; `html` escapes the values for an HTML body.
pub fn fill(
    template: &str,
    name: &str,
    state: &str,
    folder: &str,
    log: &str,
    html: bool,
) -> String {
    let v = |s: &str| {
        if html {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        } else {
            s.to_string()
        }
    };
    template
        .replace("{{name}}", &v(name))
        .replace("{{state}}", &v(state))
        .replace("{{folder}}", &v(folder))
        .replace("{{log}}", &v(log))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mails_are_checked_and_written_as_mime() {
        let dir = std::env::temp_dir().join(format!("seized-mail-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("report.pdf");
        std::fs::write(&file, b"%PDF").unwrap();
        let mut m = Mail {
            from: "jobs@example.com".into(),
            to: recipients("a@example.com; b@example.com,"),
            subject: "Done: Feed".into(),
            html: "<p>ok</p>".into(),
            attachments: vec![file.clone()],
            ..Mail::default()
        };
        assert_eq!(m.to, ["a@example.com", "b@example.com"]);
        let text = m.mime("Wed, 2 Dec 2026 10:00:00 +0000", "B1").unwrap();
        assert!(text.starts_with("From: jobs@example.com\r\nTo: a@example.com, b@example.com\r\n"));
        assert!(text.contains("Content-Disposition: attachment; filename=\"report.pdf\""));
        assert!(text.contains("JVBERg==")); // %PDF
        assert!(text.ends_with("--B1--\r\n"));
        // A file's name brings no lines of its own into the message.
        m.files.push(MailFile {
            name: "a\r\nX-Own: 1\r\n\r\n.pdf".into(),
            data: Vec::new(),
        });
        let text = m.mime("d", "B").unwrap();
        assert!(!text.contains("\r\nX-Own"), "{text}");
        m.files.clear();
        // ECU-080 AC: a missing attachment is an error before anything is written.
        m.attachments.push(dir.join("missing.xml"));
        assert!(m.mime("d", "B").unwrap_err().contains("does not exist"));
        m.attachments = vec![dir.clone()];
        assert!(m.check().unwrap_err().contains("folder"));
        m.attachments.clear();
        m.to.clear();
        assert!(m.check().unwrap_err().contains("recipient"));
        assert_eq!(header_text("Grüße"), "=?utf-8?B?R3LDvMOfZQ==?=");
        assert_eq!(rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(
            fill(
                "{{name}} {{state}}: {{log}}",
                "J<1>",
                "failed",
                "",
                "x",
                true
            ),
            "J&lt;1&gt; failed: x"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
