//! Clipboards (T2.28; spec GED-024, GED-009): the element clipboard, or with the user setting
//! several of them with a description each and a chooser on paste; and the system clipboard,
//! through which texts go to and come from other programs and table cells go as an HTML
//! table with their column headers.

use std::cell::RefCell;

use seized_core::adoption::Snapshot;
use seized_core::object::{Object, ObjectId};

use crate::i18n::I18n;
use crate::state::AppState;

/// The user setting for several clipboards (GED-024).
pub const MULTIPLE_SETTING: &str = "user.graphics.multiple_clipboards";
/// "Do not show description dialog" (MAC-025): several clipboards without asking.
pub const NO_DESCRIPTION_SETTING: &str = "user.graphics.no_clipboard_description";

/// How many clipboards are kept; the oldest goes first.
const KEEP: usize = 20;

/// Copied elements (GED-024).
#[derive(Debug, Clone)]
pub struct Elements {
    pub objects: Vec<Object>,
    /// The copied components' DTs as displayed where they were (ADR-0022).
    pub dts: Snapshot,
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

/// What was copied, with the description it was copied under.
#[derive(Clone)]
pub struct Clip<T> {
    pub description: String,
    pub content: T,
    /// When it was copied (MAC-025: the paste chooser's Date/time), seconds since 1970.
    pub at: i64,
    /// Its picture (PNG) for the paste chooser; made only with several clipboards.
    pub preview: Option<Vec<u8>>,
    /// The picture loaded for display.
    texture: Option<egui::TextureHandle>,
}

impl<T> Clip<T> {
    pub fn new(description: String, content: T, at: i64, preview: Option<Vec<u8>>) -> Clip<T> {
        Clip {
            description,
            content,
            at,
            preview,
            texture: None,
        }
    }
}

/// The clipboards of one kind (elements or pages) and the one pasted.
#[derive(Clone)]
pub struct Clipboards<T> {
    clips: Vec<Clip<T>>,
    chosen: usize,
}

impl<T> Default for Clipboards<T> {
    fn default() -> Self {
        Clipboards {
            clips: Vec::new(),
            chosen: 0,
        }
    }
}

impl<T> Clipboards<T> {
    /// `clip` becomes the clipboard pasted next: a new one when `several`, else the only one.
    pub fn put(&mut self, several: bool, clip: Clip<T>) {
        if !several {
            self.clips.clear();
        }
        self.clips.push(clip);
        if self.clips.len() > KEEP {
            self.clips.remove(0);
        }
        self.chosen = self.clips.len() - 1;
    }

    /// What is pasted.
    pub fn current(&self) -> Option<&T> {
        self.clips.get(self.chosen).map(|c| &c.content)
    }

    pub fn current_mut(&mut self) -> Option<&mut T> {
        self.clips.get_mut(self.chosen).map(|c| &mut c.content)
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

    /// The picture of clipboard `n`, loaded the first time.
    fn picture(&mut self, ctx: &egui::Context, n: usize) -> Option<egui::TextureId> {
        let clip = self.clips.get_mut(n)?;
        if clip.texture.is_none() {
            clip.texture =
                crate::image_ui::png_texture(ctx, "paste_chooser", clip.preview.as_deref()?);
        }
        clip.texture.as_ref().map(egui::TextureHandle::id)
    }

    pub fn list(&self) -> &[Clip<T>] {
        &self.clips
    }

    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }
}

/// The description asked for before copying or cutting (GED-024).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DescribeClip {
    /// Pages, not elements.
    pub pages: bool,
    pub cut: bool,
    pub text: String,
}

/// The paste chooser (GED-024, MAC-025).
#[derive(Debug, Clone, PartialEq)]
pub struct ChooseClip {
    /// Pages, not elements.
    pub pages: bool,
    pub chosen: usize,
    pub preview: bool,
}

impl ChooseClip {
    pub fn new(pages: bool, chosen: usize) -> Self {
        ChooseClip {
            pages,
            chosen,
            preview: true,
        }
    }
}

/// The operating system's clipboard.
pub trait SystemClipboard {
    /// Plain text (texts for other programs, GED-009).
    fn set_text(&self, text: &str) -> Result<(), String>;
    /// HTML with a plain-text alternative (table cells, GED-024).
    fn set_html(&self, html: &str, text: &str) -> Result<(), String>;
    /// The text on it, if there is any.
    fn text(&self) -> Option<String>;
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

    fn text(&self) -> Option<String> {
        None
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

    fn text(&self) -> Option<String> {
        let mut out = None;
        // No text on it is no failure: something else was copied.
        let _ = self.with(|c| {
            out = Some(c.get_text()?);
            Ok(())
        });
        out
    }
}

impl AppState {
    /// Whether copying asks for a description first: with several clipboards, unless the
    /// user wants none (GED-024, MAC-025).
    pub(crate) fn describes_clips(&self) -> bool {
        self.settings.bool(MULTIPLE_SETTING) && !self.settings.bool(NO_DESCRIPTION_SETTING)
    }

    /// Puts copied `elements` of `page` (none: unplaced functions) on the element clipboard.
    pub(crate) fn put_elements(
        &mut self,
        description: String,
        elements: Elements,
        page: Option<ObjectId>,
    ) {
        let several = self.settings.bool(MULTIPLE_SETTING);
        let preview = page.filter(|_| several).and_then(|p| {
            let only = elements.objects.iter().map(|o| o.id).collect();
            self.preview_png(p, Some(&only)).ok()
        });
        // The texts, else the DTs, for other programs.
        let lines = |f: &dyn Fn(&Object) -> String| -> Vec<String> {
            let all = elements.objects.iter().map(f);
            all.filter(|t| !t.is_empty()).collect()
        };
        let mut text = lines(&|o| {
            if o.class == seized_core::props::class::TEXT {
                seized_core::text::content_of(o, &self.lang)
            } else {
                String::new()
            }
        });
        if text.is_empty() {
            text = lines(&|o| {
                o.text(seized_core::identifier::Block::Device.key())
                    .to_string()
            });
            text.dedup();
        }
        self.own_system_clipboard(text.join("\n"));
        let clip = Clip::new(description, elements, self.env.now(), preview);
        self.clipboards.put(several, clip);
    }

    /// Puts copied `pages` on the page clipboard; `first` is the page its picture shows.
    pub(crate) fn put_pages(
        &mut self,
        description: String,
        pages: crate::page_copy_ui::PageClipboard,
        first: Option<ObjectId>,
    ) {
        let several = self.settings.bool(MULTIPLE_SETTING);
        let preview = first
            .filter(|_| several)
            .and_then(|p| self.preview_png(p, None).ok());
        let names: Vec<String> = pages
            .copies
            .iter()
            .map(|c| c.page().full_name(&pages.structure))
            .collect();
        self.own_system_clipboard(names.join("\n"));
        let clip = Clip::new(description, pages, self.env.now(), preview);
        self.page_clipboards.put(several, clip);
    }

    /// Puts `text` on the system clipboard for what was just copied, whatever it is: Ctrl+V
    /// only reaches the program while the system clipboard holds something, and text another
    /// program put there before would be pasted instead of the copy.
    fn own_system_clipboard(&mut self, text: String) {
        let text = if text.is_empty() {
            "Seized Schematic".to_string()
        } else {
            text
        };
        if let Err(e) = self.system_clipboard.set_text(&text) {
            self.report_error(format!("The system clipboard refused the text: {e}"));
        }
        self.copied_text = Some(text);
    }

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

/// The dialog asking for a clipboard's description; true when it closes.
pub fn describe_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DescribeClip,
) -> bool {
    let l = ui.label(i.tr("Description"));
    ui.text_edit_singleline(&mut d.text)
        .labelled_by(l.id)
        .request_focus();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let text = d.text.trim().to_string();
            let done = if d.pages {
                state.store_page_clip(d.cut, text)
            } else {
                state.store_clip(d.cut, text)
            };
            if let Err(e) = done {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The paste chooser; true when it closes. Description, type, date and time, a delete button
/// and the picture of the chosen one (MAC-025); the newest first, as the last copied is the
/// likeliest.
pub fn choose_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ChooseClip) -> bool {
    ui.label(i.tr("Choose the clipboard to paste"));
    let fmt = state.display_format();
    let row = |description: &str, kind: &str, n: usize, at: i64| {
        (
            description.to_string(),
            format!("{} ({n})", i.tr(kind)),
            seized_core::value::Value::DateTime(at).display(&fmt),
        )
    };
    let clips: Vec<(String, String, String)> = if d.pages {
        let list = state.page_clipboards.list().iter();
        list.map(|c| row(&c.description, "Pages", c.content.copies.len(), c.at))
            .collect()
    } else {
        let list = state.clipboards.list().iter();
        list.map(|c| row(&c.description, "Elements", c.content.objects.len(), c.at))
            .collect()
    };
    let mut remove = None;
    egui::ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            egui::Grid::new("paste_chooser")
                .num_columns(4)
                .striped(true)
                .show(ui, |ui| {
                    for h in ["Description", "Type", "Date/time", ""] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, (description, kind, at)) in clips.iter().enumerate().rev() {
                        let shown = if description.is_empty() {
                            "–"
                        } else {
                            description.as_str()
                        };
                        ui.selectable_value(&mut d.chosen, k, shown);
                        ui.label(kind);
                        ui.label(at);
                        if ui.small_button("×").on_hover_text(i.tr("Delete")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some(k) = remove {
        let left = if d.pages {
            state.page_clipboards.remove(k);
            state.page_clipboards.list().len()
        } else {
            state.clipboards.remove(k);
            state.clipboards.list().len()
        };
        d.chosen = left.saturating_sub(1);
        if left == 0 {
            return true;
        }
    }
    ui.checkbox(&mut d.preview, i.tr("Preview"));
    if d.preview {
        let picture = if d.pages {
            state.page_clipboards.picture(ui.ctx(), d.chosen)
        } else {
            state.clipboards.picture(ui.ctx(), d.chosen)
        };
        match picture {
            Some(t) => {
                ui.add(egui::Image::from_texture((t, egui::vec2(280.0, 198.0))));
            }
            None => {
                ui.weak(i.tr("No preview"));
            }
        }
    }
    match crate::app::ok_cancel(ui, i, "Paste") {
        Some(true) => {
            let done = if d.pages {
                state.page_clipboards.choose(d.chosen);
                // The structure dialog takes this one's place.
                match state.paste_chosen_pages() {
                    Ok(()) => return false,
                    Err(e) => Err(e),
                }
            } else {
                state.clipboards.choose(d.chosen);
                state.place_chosen_clip()
            };
            if let Err(e) = done {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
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

        fn text(&self) -> Option<String> {
            self.text.borrow().clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_clipboard_is_overwritten_several_are_kept() {
        let clip = |content: u8| Clip::new(String::new(), content, 0, None);
        let mut c = Clipboards::default();
        c.put(false, clip(1));
        c.put(false, clip(2));
        assert_eq!(c.list().len(), 1);
        assert_eq!(c.current(), Some(&2));
        c.put(true, clip(3));
        assert_eq!(c.list().len(), 2);
        c.choose(0);
        assert_eq!(c.current(), Some(&2));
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

    #[test]
    fn pages_copied_twice_are_both_offered_with_a_picture() {
        // MAC-025 AC for pages: with several clipboards, copy twice with descriptions;
        // Paste shows both rows, and the chosen one goes on to the structure dialog. The
        // element clipboards are others.
        use crate::state::Dialog;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(MULTIPLE_SETTING, seized_core::value::Value::Bool(true))
            .unwrap();
        for (page, name) in [("1", "motors"), ("2", "supply")] {
            let t = seized_core::PageType::SchematicMultiLine;
            let id = s.create_page(page, t, "", "", "").unwrap();
            s.selected_page = Some(id);
            s.copy_pages(false).unwrap();
            let Some(Dialog::ClipDescription(d)) = s.dialog.take() else {
                panic!("a description is asked for");
            };
            assert!(d.pages);
            s.store_page_clip(d.cut, name.into()).unwrap();
        }
        let list = s.page_clipboards.list();
        let names: Vec<&str> = list.iter().map(|c| c.description.as_str()).collect();
        assert_eq!(names, ["motors", "supply"]);
        assert!(list.iter().all(|c| c.preview.is_some()));
        assert!(s.clipboards.is_empty());
        s.open_paste_dialog().unwrap();
        let Some(Dialog::ChooseClip(d)) = s.dialog.take() else {
            panic!("the chooser opens");
        };
        assert!(d.pages && d.chosen == 1);
        s.page_clipboards.choose(0);
        s.paste_chosen_pages().unwrap();
        let Some(Dialog::PastePages(d)) = s.dialog.take() else {
            panic!("the structure dialog opens");
        };
        assert_eq!(d.rows[0].name, "1");
    }
}
