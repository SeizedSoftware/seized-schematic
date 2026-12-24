//! What a browser may show of a file somebody uploaded (CLD-036, CLD-058): by the ending of its
//! name, from a list. Nothing on it can run a script or ask another address, together with
//! the policy such an answer has.

/// The endings and the types they are sent as.
const SHOWN: [(&str, &str); 14] = [
    ("bmp", "image/bmp"),
    ("csv", "text/plain; charset=utf-8"),
    ("gif", "image/gif"),
    ("jpeg", "image/jpeg"),
    ("jpg", "image/jpeg"),
    ("log", "text/plain; charset=utf-8"),
    ("md", "text/plain; charset=utf-8"),
    ("pdf", "application/pdf"),
    ("png", "image/png"),
    // The pages show it as an image only, which runs nothing; opened by itself, its policy
    // keeps it from that.
    ("svg", "image/svg+xml"),
    ("txt", "text/plain; charset=utf-8"),
    ("webp", "image/webp"),
    ("xml", "text/plain; charset=utf-8"),
    ("json", "text/plain; charset=utf-8"),
];

/// The type file `name` is shown as; none for one to download.
pub(crate) fn kind_of(name: &str) -> Option<&'static str> {
    let (_, ending) = name.rsplit_once('.')?;
    SHOWN
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(ending))
        .map(|(_, kind)| *kind)
}

#[cfg(test)]
mod tests {
    use super::kind_of;

    #[test]
    fn a_page_somebody_uploaded_is_never_shown_as_one() {
        assert_eq!(kind_of("Manual.PDF"), Some("application/pdf"));
        assert_eq!(kind_of("notes.xml"), Some("text/plain; charset=utf-8"));
        for name in [
            "page.html",
            "page.htm",
            "x.xhtml",
            "script.js",
            "pdf",
            "a.pdf.exe",
        ] {
            assert_eq!(kind_of(name), None, "{name}");
        }
    }
}
