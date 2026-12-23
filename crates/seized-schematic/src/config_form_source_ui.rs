//! The XML editor for form UI documents (T11.42, ADR-0177 amendment; spec ECC-029, ECU-001,
//! ECU-004): a class's form UI in an editor tab with a source view (syntax colouring, content
//! assist on Ctrl+Space from the catalogue's nesting rules, the problems the rules find) and a
//! design view (the document as a tree), saved into the class.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_io::config_form_schema::{self as schema, Assist, Problem};

use crate::dock::{self, Tab};
use crate::state::AppState;

/// Work for after drawing, with the state.
type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// A form UI document open in the XML editor.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormSource {
    pub text: String,
    /// The text as the class holds it.
    pub saved: String,
    /// The design view instead of the source.
    pub design: bool,
    /// Where the cursor goes when the editor is next drawn (a byte offset).
    pub goto: Option<usize>,
    /// The cursor's byte offset as last drawn.
    pub cursor: usize,
    /// What content assist offers, while it is open.
    pub assist: Option<Assist>,
}

/// The byte offset of the start of 1-based line `line` of `text` (its end past the last).
pub fn line_start(text: &str, line: u32) -> usize {
    if line <= 1 {
        return 0;
    }
    text.match_indices('\n')
        .nth((line - 2) as usize)
        .map_or(text.len(), |(k, _)| k + 1)
}

impl AppState {
    /// Opens class `class`'s form UI in the XML editor (ECC-029), the cursor at 1-based line
    /// `line` when given (ECU-004: from a rendered element), first non-blank character.
    pub fn open_form_source(&mut self, class: ObjectId, line: Option<u32>) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        doc.get(class)
            .filter(|o| o.class == seized_core::config_component::CLASS_CLASS)
            .ok_or("The form UI belongs to a class")?;
        let held = seized_core::config_form::form_ui(doc, class).to_string();
        let w = self.workbench()?;
        let s = w.form_sources.entry(class).or_insert_with(|| FormSource {
            text: held.clone(),
            saved: held,
            ..FormSource::default()
        });
        if let Some(l) = line {
            let start = line_start(&s.text, l);
            let indent = s.text[start..]
                .chars()
                .take_while(|c| *c == ' ' || *c == '\t')
                .count();
            s.goto = Some(start + indent);
            s.cursor = start + indent;
            s.design = false;
        }
        dock::open_editor_tab(&mut self.dock, Tab::ConfigFormSource(class));
        Ok(())
    }

    /// The document open for `class` in the XML editor.
    pub fn form_source(&mut self, class: ObjectId) -> Option<&mut FormSource> {
        self.config_workbench.as_mut()?.form_sources.get_mut(&class)
    }

    /// Content assist at the cursor (Ctrl+Space, ECC-029).
    pub fn form_source_assist(&mut self, class: ObjectId) -> Option<Assist> {
        let s = self.form_source(class)?;
        let a = schema::assist(&s.text, s.cursor);
        s.assist = Some(a.clone()).filter(|a| *a != Assist::Nothing);
        Some(a)
    }

    /// Accepts `choice` from content assist: a tag with its closing tag after the `<` the
    /// cursor follows, or an attribute value.
    pub fn accept_form_assist(&mut self, class: ObjectId, choice: &str) {
        let Some(s) = self.form_source(class) else {
            return;
        };
        let insert = match &s.assist {
            Some(Assist::Tags(_)) => {
                let full = schema::completion(choice);
                full[1..].to_string()
            }
            Some(Assist::Attributes(_)) => format!("{choice}=\"\""),
            Some(Assist::Values(_)) => choice.to_string(),
            _ => return,
        };
        let at = s.cursor.min(s.text.len());
        s.text.insert_str(at, &insert);
        // The cursor goes inside the element: between its tags, or after the value.
        let inside = match &s.assist {
            Some(Assist::Tags(_)) => choice.len() + 1,
            // Between the attribute's quotes.
            Some(Assist::Attributes(_)) => insert.len() - 1,
            _ => insert.len(),
        };
        s.cursor = at + inside;
        s.goto = Some(s.cursor);
        s.assist = None;
    }

    /// Saves the document into its class (ECU-001): refused while the nesting rules find a
    /// problem or the page structure is broken.
    pub fn save_form_source(&mut self, class: ObjectId) -> Result<(), String> {
        let text = self
            .form_source(class)
            .map(|s| s.text.clone())
            .ok_or("The form UI is not open")?;
        if !text.trim().is_empty() {
            seized_io::config_form_ui::parse(&text)?;
        }
        self.config_commit(
            "Form UI",
            vec![seized_core::config_form::set_form_ui(class, &text)],
        )?;
        if let Some(s) = self.form_source(class) {
            s.saved = text;
        }
        Ok(())
    }
}

/// The tab's title: the class, `*` while edited.
pub fn title(state: &mut AppState, class: ObjectId) -> Option<String> {
    let name = {
        let doc = state.config_doc()?;
        seized_core::config_model::name(doc.get(class)?).to_string()
    };
    let s = state.form_source(class)?;
    Some(format!(
        "{name} – form UI{}",
        if s.text != s.saved { " *" } else { "" }
    ))
}

/// The colours of the source view (ECC-029): tag names, attribute names, values, comments.
struct Palette {
    tag: egui::Color32,
    attribute: egui::Color32,
    value: egui::Color32,
    comment: egui::Color32,
    text: egui::Color32,
}

fn palette(ui: &egui::Ui) -> Palette {
    let dark = ui.visuals().dark_mode;
    let c = |l: (u8, u8, u8), d: (u8, u8, u8)| {
        let (r, g, b) = if dark { d } else { l };
        egui::Color32::from_rgb(r, g, b)
    };
    Palette {
        tag: c((0, 70, 160), (110, 170, 255)),
        attribute: c((140, 70, 0), (230, 170, 90)),
        value: c((20, 120, 20), (130, 210, 130)),
        comment: c((120, 120, 120), (140, 140, 140)),
        text: ui.visuals().text_color(),
    }
}

/// The source view's text coloured by element class (ECC-029).
fn highlight(ui: &egui::Ui, text: &str) -> egui::text::LayoutJob {
    let p = palette(ui);
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let mut job = egui::text::LayoutJob::default();
    let mut push = |s: &str, c: egui::Color32| {
        if !s.is_empty() {
            job.append(s, 0.0, egui::TextFormat::simple(font.clone(), c));
        }
    };
    let mut rest = text;
    while let Some(k) = rest.find('<') {
        push(&rest[..k], p.text);
        rest = &rest[k..];
        if rest.starts_with("<!--") {
            let end = rest.find("-->").map_or(rest.len(), |e| e + 3);
            push(&rest[..end], p.comment);
            rest = &rest[end..];
            continue;
        }
        let end = rest.find('>').map_or(rest.len(), |e| e + 1);
        let tag = &rest[..end];
        // `<name`, then attributes and their quoted values.
        let name_end = tag[1..]
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .map_or(tag.len(), |n| n + 1);
        push(&tag[..name_end], p.tag);
        let mut t = &tag[name_end..];
        while !t.is_empty() {
            if let Some(q) = t.find(['"', '\'']) {
                let quote = &t[q..q + 1];
                push(&t[..q], p.attribute);
                let close = t[q + 1..].find(quote).map_or(t.len(), |c| q + 1 + c + 1);
                push(&t[q..close], p.value);
                t = &t[close..];
            } else {
                push(t, p.tag);
                t = "";
            }
        }
        rest = &rest[end..];
    }
    push(rest, p.text);
    job
}

/// Draws the XML editor for `class` (ECC-029).
pub fn show(state: &mut AppState, ui: &mut egui::Ui, class: ObjectId) {
    let i = state.i18n.clone();
    let Some(mut s) = state.form_source(class).cloned() else {
        ui.label(i.tr("The form UI is not open"));
        return;
    };
    let problems: Vec<Problem> = if s.text.trim().is_empty() {
        Vec::new()
    } else {
        schema::check(&s.text)
    };
    let mut asks: Vec<Ask> = Vec::new();
    ui.horizontal(|ui| {
        ui.selectable_value(&mut s.design, false, i.tr("Source"));
        ui.selectable_value(&mut s.design, true, i.tr("Design"));
        ui.separator();
        if ui
            .add_enabled(s.text != s.saved, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(move |st: &mut AppState| {
                st.save_form_source(class)
            }));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |st: &mut AppState| {
                if let Some(p) = st.dock.find_tab(&Tab::ConfigFormSource(class)) {
                    st.dock.remove_tab(p);
                }
                if let Some(w) = st.config_workbench.as_mut() {
                    w.form_sources.remove(&class);
                }
                Ok(())
            }));
        }
    });
    // ECU-001: what the nesting rules find, each with its line.
    for p in &problems {
        let line = p.line;
        if ui
            .link(
                egui::RichText::new(format!("{} {line}: {}", i.tr("Line"), p.message))
                    .color(ui.visuals().error_fg_color),
            )
            .clicked()
        {
            let at = line_start(&s.text, line);
            s.goto = Some(at);
            s.cursor = at;
            s.design = false;
        }
    }
    ui.separator();
    if s.design {
        design(ui, &i, &mut s);
    } else {
        source(ui, &i, &mut s, class, &mut asks);
    }
    if let Some(w) = state.config_workbench.as_mut() {
        w.form_sources.insert(class, s);
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

fn source(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    s: &mut FormSource,
    class: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let id = ui.make_persistent_id(("config_form_source", class));
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = highlight(ui, text.as_str());
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let out = egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 80.0)
        .show(ui, |ui| {
            crate::widgets::multiline(&mut s.text)
                .id(id)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(30)
                .layouter(&mut layouter)
                .show(ui)
        })
        .inner;
    out.response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::TextInput, true, i.tr("Form UI source"))
    });
    if let Some(at) = s.goto.take() {
        let mut st = out.state.clone();
        let c = egui::text::CCursor::new(s.text[..at.min(s.text.len())].chars().count());
        st.cursor
            .set_char_range(Some(egui::text::CCursorRange::one(c)));
        st.store(ui.ctx(), id);
        out.response.request_focus();
    } else if let Some(r) = out.cursor_range {
        let chars = r.primary.index;
        s.cursor = s
            .text
            .char_indices()
            .nth(chars.into())
            .map_or(s.text.len(), |(b, _)| b);
    }
    // Ctrl+Space: content assist at the cursor.
    let wants = out.response.has_focus()
        && ui.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, egui::Key::Space));
    if wants {
        asks.push(Box::new(move |st: &mut AppState| {
            st.form_source_assist(class);
            Ok(())
        }));
    }
    if let Some(a) = &s.assist {
        let (heading, items) = match a {
            Assist::Tags(t) => (i.tr("Elements allowed here").to_string(), t.clone()),
            Assist::Attributes(a) => (i.tr("Attributes allowed here").to_string(), a.clone()),
            Assist::Values(v) => (i.tr("Values").to_string(), v.clone()),
            Assist::Nothing => (String::new(), Vec::new()),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(heading);
            for item in items {
                if ui.button(item).clicked() {
                    asks.push(Box::new(move |st: &mut AppState| {
                        st.accept_form_assist(class, item);
                        Ok(())
                    }));
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                s.assist = None;
            }
        });
    }
}

/// The design view (ECC-029): the document as a tree, each node with its symbol and value;
/// a node's popup menu shows it in the source.
fn design(ui: &mut egui::Ui, i: &crate::i18n::I18n, s: &mut FormSource) {
    let doc = match roxmltree::Document::parse(&s.text) {
        Ok(d) => d,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e.to_string());
            return;
        }
    };
    let mut goto: Option<usize> = None;
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::Grid::new("config_form_design")
            .striped(true)
            .num_columns(2)
            .show(ui, |ui| {
                let mut stack: Vec<(roxmltree::Node, usize)> = vec![(doc.root(), 0)];
                while let Some((n, depth)) = stack.pop() {
                    let indent = "    ".repeat(depth);
                    let (symbol, name, value) = if n.is_element() {
                        ("<>", n.tag_name().name().to_string(), String::new())
                    } else if n.is_comment() {
                        (
                            "!",
                            i.tr("Comment").to_string(),
                            n.text().unwrap_or_default().trim().to_string(),
                        )
                    } else if n.is_pi() {
                        let pi = n.pi().expect("a processing instruction");
                        (
                            "?",
                            pi.target.to_string(),
                            pi.value.unwrap_or_default().to_string(),
                        )
                    } else if n.is_text() {
                        let t = n.text().unwrap_or_default().trim().to_string();
                        if t.is_empty() {
                            continue;
                        }
                        ("T", i.tr("Text").to_string(), t)
                    } else {
                        ("", String::new(), String::new())
                    };
                    if !symbol.is_empty() {
                        let r = ui.label(format!("{indent}{symbol} {name}"));
                        ui.label(value);
                        ui.end_row();
                        let start = n.range().start;
                        r.context_menu(|ui| {
                            if ui.button(i.tr("Show in source")).clicked() {
                                goto = Some(start);
                                ui.close();
                            }
                        });
                        for a in n.attributes() {
                            ui.label(format!("{indent}    @ {}", a.name()));
                            ui.label(a.value());
                            ui.end_row();
                        }
                    }
                    let kids: Vec<roxmltree::Node> = n.children().collect();
                    let d = if symbol.is_empty() { depth } else { depth + 1 };
                    stack.extend(kids.into_iter().rev().map(|k| (k, d)));
                }
            });
    });
    if let Some(at) = goto {
        s.goto = Some(at);
        s.cursor = at;
        s.design = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_starts() {
        assert_eq!(line_start("a\nbc\nd", 1), 0);
        assert_eq!(line_start("a\nbc\nd", 3), 5);
        assert_eq!(line_start("a", 9), 1);
    }
}
