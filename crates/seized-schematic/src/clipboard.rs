//! Clipboards (T2.28; spec GED-024, GED-009): the element clipboard, or with the user setting
//! several of them with a description each and a chooser on paste; and the system clipboard,
//! through which texts go to and come from other programs and table cells go as an HTML
//! table with their column headers.

use std::cell::RefCell;

use seized_core::adoption::Snapshot;
use seized_core::object::{Object, ObjectId};

/// The user setting for several clipboards (GED-024).
pub const MULTIPLE_SETTING: &str = "user.graphics.multiple_clipboards";
/// "Do not show description dialog" (MAC-025): several clipboards without asking.
pub const NO_DESCRIPTION_SETTING: &str = "user.graphics.no_clipboard_description";

/// How many clipboards are kept; the oldest goes first.
const KEEP: usize = 20;

/// Copied elements, with the description they were copied under.
#[derive(Debug, Clone)]
pub struct Clip {
    pub description: String,
    pub objects: Vec<Object>,
    /// The copied components' DTs as displayed where they were (ADR-0022).
    pub dts: Snapshot,
    /// When it was copied (MAC-025: the paste chooser's Date/time), seconds since 1970.
    pub at: i64,
    /// What smart connect cut (ADR-0104): pasted once in the same project, the cut points
    /// get their interruption points.
    pub smart: Option<SmartCut>,
}

/// The connection points a smart connect cut separated (ADR-0104): each inside end (the
/// copied object and its point) with the name of the interruption point left at the source.
#[derive(Debug, Clone, PartialEq)]
pub struct SmartCut {
    pub project: std::path::PathBuf,
    pub ends: Vec<(ObjectId, usize, String)>,
}

/// The element clipboards and the one pasted.
#[derive(Debug, Clone, Default)]
pub struct Clipboards {
    clips: Vec<Clip>,
    chosen: usize,
}

impl Clipboards {
    /// Copied `objects`, with their components' DTs `dts`, become the clipboard pasted
    /// next: a new one when `several`, else the only one.
    pub fn put(
        &mut self,
        several: bool,
        description: String,
        objects: Vec<Object>,
        dts: Snapshot,
        at: i64,
    ) {
        if !several {
            self.clips.clear();
        }
        self.clips.push(Clip {
            description,
            objects,
            dts,
            at,
            smart: None,
        });
        if self.clips.len() > KEEP {
            self.clips.remove(0);
        }
        self.chosen = self.clips.len() - 1;
    }

    /// The elements to paste.
    pub fn current(&self) -> Option<&Vec<Object>> {
        self.clips.get(self.chosen).map(|c| &c.objects)
    }

    /// Notes smart connect's cut ends on the clipboard pasted next (ADR-0104).
    pub fn set_smart(&mut self, cut: SmartCut) {
        if let Some(c) = self.clips.get_mut(self.chosen) {
            c.smart = Some(cut);
        }
    }

    /// The pasted clipboard's smart connect ends, taken: they are used by one paste only.
    pub fn take_smart(&mut self) -> Option<SmartCut> {
        self.clips.get_mut(self.chosen).and_then(|c| c.smart.take())
    }

    /// The DTs noted with the elements to paste.
    pub fn current_dts(&self) -> Option<&Snapshot> {
        self.clips.get(self.chosen).map(|c| &c.dts)
    }

    /// Pastes clipboard `n` from now on (the chooser, GED-024).
    pub fn choose(&mut self, n: usize) {
        if n < self.clips.len() {
            self.chosen = n;
        }
    }

    /// Clipboard `n` goes (MAC-025: the paste chooser's delete button).
    pub fn remove(&mut self, n: usize) {
        if n < self.clips.len() {
            self.clips.remove(n);
            self.chosen = self.clips.len().saturating_sub(1);
        }
    }

    pub fn list(&self) -> &[Clip] {
        &self.clips
    }

    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }
}

/// The operating system's clipboard.
pub trait SystemClipboard {
    /// Plain text (texts for other programs, GED-009).
    fn set_text(&self, text: &str) -> Result<(), String>;
    /// HTML with a plain-text alternative (table cells, GED-024).
    fn set_html(&self, html: &str, text: &str) -> Result<(), String>;
}

/// No system clipboard (until the real one is installed at startup; tests).
pub struct NoClipboard;

impl SystemClipboard for NoClipboard {
    fn set_text(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_html(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// The real one. The handle is kept: on X11 the contents live only while it does.
#[derive(Default)]
pub struct OsClipboard(RefCell<Option<arboard::Clipboard>>);

impl OsClipboard {
    fn with(
        &self,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>,
    ) -> Result<(), String> {
        let mut slot = self.0.borrow_mut();
        if slot.is_none() {
            *slot = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        f(slot.as_mut().expect("just made")).map_err(|e| e.to_string())
    }
}

impl SystemClipboard for OsClipboard {
    fn set_text(&self, text: &str) -> Result<(), String> {
        self.with(|c| c.set_text(text))
    }

    fn set_html(&self, html: &str, text: &str) -> Result<(), String> {
        self.with(|c| c.set_html(html, Some(text)))
    }
}

impl crate::state::AppState {
    /// Copies the selected rows of the page list (GED-024): an HTML table with the column
    /// headers for spreadsheets, and plain text without them.
    pub fn copy_page_cells(&mut self) -> Result<(), String> {
        let (titles, rows) = crate::navigator::selected_cells(self).ok_or("no project is open")?;
        if rows.is_empty() {
            return Err("no pages are selected".into());
        }
        let text = cells_text(&rows);
        self.system_clipboard
            .set_html(&cells_html(&titles, &rows), &text)?;
        self.copied_text = Some(text);
        self.status = format!("{} {}", rows.len(), self.i18n.tr("row(s) copied"));
        Ok(())
    }

    /// Text another program copied becomes a text placed with the mouse, its line breaks
    /// kept (GED-009).
    pub fn place_pasted_text(&mut self, text: String) {
        let text = text.replace("\r\n", "\n");
        let content = seized_core::value::MlText::single(self.lang.clone(), text);
        self.start_tool(crate::tools::Tool::PlaceText {
            props: vec![(
                seized_core::text::CONTENT_KEY,
                seized_core::value::Value::MlText(content),
            )],
        });
    }
}

/// Table cells as an HTML table with the column headers, for spreadsheets (GED-024).
pub fn cells_html(titles: &[String], rows: &[Vec<String>]) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut out = String::from("<table><tr>");
    for t in titles {
        out.push_str(&format!("<th>{}</th>", esc(t)));
    }
    out.push_str("</tr>");
    for r in rows {
        out.push_str("<tr>");
        for c in r {
            out.push_str(&format!("<td>{}</td>", esc(c)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</table>");
    out
}

/// The same cells as plain text, without the headers: tab between cells, a line per row.
pub fn cells_text(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|r| r.join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// Remembers what was put on the system clipboard.
    #[derive(Default)]
    pub struct Recording {
        pub text: RefCell<Option<String>>,
        pub html: RefCell<Option<String>>,
    }

    impl SystemClipboard for Recording {
        fn set_text(&self, text: &str) -> Result<(), String> {
            *self.text.borrow_mut() = Some(text.to_string());
            Ok(())
        }

        fn set_html(&self, html: &str, text: &str) -> Result<(), String> {
            *self.html.borrow_mut() = Some(html.to_string());
            *self.text.borrow_mut() = Some(text.to_string());
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_clipboard_is_overwritten_several_are_kept() {
        let o = |n: usize| vec![Object::new("x"); n];
        let mut c = Clipboards::default();
        c.put(false, String::new(), o(1), Snapshot::default(), 0);
        c.put(false, String::new(), o(2), Snapshot::default(), 0);
        assert_eq!(c.list().len(), 1);
        assert_eq!(c.current().unwrap().len(), 2);
        c.put(true, "pumps".into(), o(3), Snapshot::default(), 0);
        assert_eq!(c.list().len(), 2);
        c.choose(0);
        assert_eq!(c.current().unwrap().len(), 2);
    }

    #[test]
    fn cells_go_as_html_with_headers_and_as_text_without() {
        let titles = vec!["Page".to_string(), "Description <x>".to_string()];
        let rows = vec![
            vec!["=A1/1".to_string(), "Power & supply".to_string()],
            vec!["=A1/2".to_string(), "Motor".to_string()],
        ];
        let html = cells_html(&titles, &rows);
        assert!(html.contains("<th>Description &lt;x&gt;</th>"));
        assert!(html.contains("<td>Power &amp; supply</td>"));
        assert_eq!(cells_text(&rows), "=A1/1\tPower & supply\n=A1/2\tMotor");
    }
}
