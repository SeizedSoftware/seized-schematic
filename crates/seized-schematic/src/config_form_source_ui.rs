//! The XML editor for form UI documents (T11.42, ADR-0177 amendment; spec ECC-029, ECU-001,
//! ECU-004): a class's form UI in an editor tab with a source view (syntax colouring, content
//! assist on Ctrl+Space from the catalogue's nesting rules, the problems the rules find) and a
//! design view (the document as a tree), saved into the class.

use eframe::egui;
use seized_core::config_assist::{self, Completion};
use seized_core::object::ObjectId;

use crate::config_assist_ui::Fields;
use seized_io::config_form_outline::{self as outline, Edit, NodeKind};
use seized_io::config_form_schema::{self as schema, Assist, Problem};

use crate::dock::{self, Tab};
use crate::state::AppState;

/// Work for after drawing, with the state.
type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// What content assist offers.
#[derive(Debug, Clone, PartialEq)]
pub enum Offer {
    /// Elements, attributes or the values of one.
    Schema(Assist),
    /// What may follow the cursor in a formula.
    Formula(Completion),
}

/// What the design view is asking a text for.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignEdit {
    pub what: DesignField,
    pub text: String,
}

/// What a text entered in the design view becomes; nodes are indexes into the outline.
#[derive(Debug, Clone, PartialEq)]
pub enum DesignField {
    Value(usize),
    Attribute(usize, String),
    /// A new node of the kind in an element.
    New(usize, NodeKind),
}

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
    pub assist: Option<Offer>,
    /// The value being typed in the design view.
    pub editing: Option<DesignEdit>,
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

    /// Content assist at the cursor (Ctrl+Space, ECC-029): what the schema allows there, in a
    /// formula what may follow the cursor (ECC-035), read for the class.
    pub fn form_source_assist(&mut self, class: ObjectId) -> Option<Offer> {
        let s = self.form_source(class)?;
        let (text, cursor) = (s.text.clone(), s.cursor);
        let spot = schema::formula_at(&text, cursor);
        let offer = match schema::assist(&text, cursor) {
            // An attribute with values of its own may hold a formula once one is begun.
            a if a != Assist::Nothing
                && !(matches!(a, Assist::Values(_))
                    && spot.as_ref().is_some_and(|s| !s.before.is_empty())) =>
            {
                Some(Offer::Schema(a))
            }
            _ => spot
                .zip(self.config_doc())
                .map(|(spot, doc)| {
                    let at = config_assist::Place {
                        names: spot.names,
                        ..config_assist::Place::of(class)
                    };
                    config_assist::complete(doc, &at, &spot.before)
                })
                .filter(|c| !c.items.is_empty())
                .map(|mut c| {
                    // The word being typed reads the same in the source, so its length says
                    // where it starts there.
                    let typed = schema::formula_at(&text, cursor).map_or(0, |s| s.before.len());
                    c.start = cursor - (typed - c.start);
                    Offer::Formula(c)
                }),
        };
        self.form_source(class)?.assist = offer.clone();
        offer
    }

    /// Accepts `choice` from content assist: a tag with its closing tag after the `<` the
    /// cursor follows, an attribute, a value, or the word a formula goes on with.
    pub fn accept_form_assist(&mut self, class: ObjectId, choice: &str) {
        let Some(s) = self.form_source(class) else {
            return;
        };
        let at = s.cursor.min(s.text.len());
        // Where the word the choice replaces starts, what is inserted, and how far into it the
        // cursor goes: between an element's tags or an attribute's quotes, else behind it.
        let (start, insert, inside) = match &s.assist {
            Some(Offer::Schema(Assist::Tags(_))) => {
                let full = schema::completion(choice);
                (at, full[1..].to_string(), choice.len() + 1)
            }
            Some(Offer::Schema(Assist::Attributes(_))) => {
                (at, format!("{choice}=\"\""), choice.len() + 2)
            }
            Some(Offer::Schema(Assist::Values(_))) => (at, choice.to_string(), choice.len()),
            Some(Offer::Formula(c)) => (c.start.min(at), choice.to_string(), choice.len()),
            _ => return,
        };
        s.text.replace_range(start..at, &insert);
        s.cursor = start + inside;
        s.goto = Some(s.cursor);
        s.assist = None;
    }

    /// Changes the document in the design view (ECC-029).
    pub fn edit_form_design(&mut self, class: ObjectId, edit: &Edit) -> Result<(), String> {
        let s = self.form_source(class).ok_or("The form UI is not open")?;
        s.text = outline::apply(&s.text, edit)?;
        s.editing = None;
        Ok(())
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

/// The theme's colours, those the preferences set before them.
fn palette(ui: &egui::Ui, own: &[Option<egui::Color32>; 5]) -> Palette {
    let dark = ui.visuals().dark_mode;
    let c = |l: (u8, u8, u8), d: (u8, u8, u8)| {
        let (r, g, b) = if dark { d } else { l };
        egui::Color32::from_rgb(r, g, b)
    };
    Palette {
        tag: own[0].unwrap_or(c((0, 70, 160), (110, 170, 255))),
        attribute: own[1].unwrap_or(c((140, 70, 0), (230, 170, 90))),
        value: own[2].unwrap_or(c((20, 120, 20), (130, 210, 130))),
        comment: own[3].unwrap_or(c((120, 120, 120), (140, 140, 140))),
        text: own[4].unwrap_or(ui.visuals().text_color()),
    }
}

/// The source view's text coloured by element class (ECC-029).
fn highlight(ui: &egui::Ui, text: &str, p: &Palette) -> egui::text::LayoutJob {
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
        let fields = state.config_doc().map(|doc| Fields {
            i: &i,
            doc,
            colours: state.code_colours(),
        });
        design(ui, &i, &mut s, class, fields, &mut asks);
    } else {
        let palette = palette(ui, &state.xml_colours());
        source(ui, &i, &mut s, class, &palette, &mut asks);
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
    palette: &Palette,
    asks: &mut Vec<Ask>,
) {
    let id = ui.make_persistent_id(("config_form_source", class));
    let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let mut job = highlight(ui, text.as_str(), palette);
        job.wrap.max_width = wrap;
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let out = egui::ScrollArea::vertical()
        .max_height(ui.available_height() - 80.0)
        .show(ui, |ui| {
            crate::widgets::code(&mut s.text)
                .id(id)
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
    let offered = s.assist.as_ref().map(|a| {
        let own = |v: &[&'static str]| -> Vec<(String, String)> {
            v.iter().map(|t| (t.to_string(), t.to_string())).collect()
        };
        match a {
            Offer::Schema(Assist::Tags(t)) => (i.tr("Elements allowed here"), own(t)),
            Offer::Schema(Assist::Attributes(a)) => (i.tr("Attributes allowed here"), own(a)),
            Offer::Schema(Assist::Values(v)) => (i.tr("Values"), own(v)),
            Offer::Schema(Assist::Nothing) => (i.tr("Values"), Vec::new()),
            Offer::Formula(c) => (
                i.tr("What may follow in the formula"),
                c.items
                    .iter()
                    .map(|i| (i.label.clone(), i.insert.clone()))
                    .collect(),
            ),
        }
    });
    if let Some((heading, items)) = offered {
        egui::ScrollArea::vertical()
            .id_salt("config_form_assist")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(heading);
                    for (label, insert) in items {
                        if ui.button(label).clicked() {
                            asks.push(Box::new(move |st: &mut AppState| {
                                st.accept_form_assist(class, &insert);
                                Ok(())
                            }));
                        }
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        s.assist = None;
                    }
                });
            });
    }
}

/// The symbol a node of the design view shows, by its kind (ECC-029).
fn symbol(kind: NodeKind) -> &'static str {
    match kind {
        NodeKind::Element => "<>",
        NodeKind::Text => "T",
        NodeKind::Cdata => "[ ]",
        NodeKind::Comment => "!",
        NodeKind::Instruction => "?",
    }
}

/// The design view (ECC-029): the document as a tree table, each node with its symbol and
/// value; the popup menu of a node adds, changes, moves and removes, and shows it in the
/// source.
fn design(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    s: &mut FormSource,
    class: ObjectId,
    fields: Option<Fields<'_>>,
    asks: &mut Vec<Ask>,
) {
    if s.text.trim().is_empty() {
        if ui.button(i.tr("Start a document")).clicked() {
            s.text = "<uis>\n</uis>\n".into();
        }
        return;
    }
    let nodes = match outline::outline(&s.text) {
        Ok(n) => n,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e);
            return;
        }
    };
    let mut goto: Option<usize> = None;
    let mut edits: Vec<Edit> = Vec::new();
    let mut editing = s.editing.clone();
    // The field of the value being typed: Enter or leaving it accepts, Esc drops it.
    let field = |ui: &mut egui::Ui, e: &mut DesignEdit| -> Option<bool> {
        let formula = matches!(e.what, DesignField::Attribute(..));
        let r = match (fields, formula) {
            (Some(f), true) => f.formula(
                ui,
                "config_form_design_value",
                &mut e.text,
                320.0,
                true,
                &config_assist::Place::of(class),
            ),
            _ => ui.add(
                egui::TextEdit::singleline(&mut e.text)
                    .id_salt("config_form_design_value")
                    .desired_width(320.0),
            ),
        };
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, i.tr("Value")));
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            return Some(false);
        }
        if r.lost_focus() {
            return Some(true);
        }
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        None
    };
    let mut done = None;
    egui::ScrollArea::both().show(ui, |ui| {
        egui::Grid::new("config_form_design")
            .striped(true)
            .num_columns(2)
            .show(ui, |ui| {
                for (k, n) in nodes.iter().enumerate() {
                    let indent = "    ".repeat(n.depth);
                    let name = match n.kind {
                        NodeKind::Element | NodeKind::Instruction => n.name.clone(),
                        NodeKind::Text => i.tr("Text").to_string(),
                        NodeKind::Cdata => "CDATA".to_string(),
                        NodeKind::Comment => i.tr("Comment").to_string(),
                    };
                    let caption = format!("{indent}{} {name}", symbol(n.kind));
                    let r = ui.add(egui::Label::new(caption).sense(egui::Sense::click()));
                    r.context_menu(|ui| {
                        node_menu(ui, i, &nodes, k, &mut editing, &mut edits, &mut goto)
                    });
                    match editing.as_mut().filter(|e| e.what == DesignField::Value(k)) {
                        Some(e) => done = field(ui, e).or(done),
                        None => {
                            ui.label(n.value.trim());
                        }
                    }
                    ui.end_row();
                    for a in &n.attributes {
                        let caption = format!("{indent}    @ {}", a.name);
                        let r = ui.add(egui::Label::new(caption).sense(egui::Sense::click()));
                        r.context_menu(|ui| {
                            if ui.button(i.tr("Edit value")).clicked() {
                                editing = Some(DesignEdit {
                                    what: DesignField::Attribute(k, a.name.clone()),
                                    text: a.value.clone(),
                                });
                                ui.close();
                            }
                            if ui.button(i.tr("Delete")).clicked() {
                                edits.push(Edit::RemoveAttribute(k, a.name.clone()));
                                ui.close();
                            }
                            if ui.button(i.tr("Show in source")).clicked() {
                                goto = Some(a.value_range.start);
                                ui.close();
                            }
                        });
                        let this = |e: &&mut DesignEdit| {
                            matches!(&e.what, DesignField::Attribute(n, name)
                                if *n == k && *name == a.name)
                        };
                        match editing.as_mut().filter(this) {
                            Some(e) => done = field(ui, e).or(done),
                            None => {
                                ui.label(&a.value);
                            }
                        }
                        ui.end_row();
                    }
                    // What is new stands below its element while it is typed.
                    let below = |e: &&mut DesignEdit| match &e.what {
                        DesignField::New(n, _) => *n == k,
                        DesignField::Attribute(m, name) => {
                            *m == k && !n.attributes.iter().any(|a| a.name == *name)
                        }
                        DesignField::Value(_) => false,
                    };
                    if let Some(e) = editing.as_mut().filter(below) {
                        let caption = match &e.what {
                            DesignField::Attribute(_, name) => format!("@ {name}"),
                            DesignField::New(_, kind) => symbol(*kind).to_string(),
                            DesignField::Value(_) => String::new(),
                        };
                        ui.label(format!("{indent}    {caption}"));
                        done = field(ui, e).or(done);
                        ui.end_row();
                    }
                }
            });
    });
    match done {
        Some(true) => {
            if let Some(e) = editing.take() {
                edits.push(match e.what {
                    DesignField::Value(k) => Edit::SetValue(k, e.text),
                    DesignField::Attribute(k, name) => Edit::SetAttribute(k, name, e.text),
                    DesignField::New(k, kind) => Edit::Add(k, kind, e.text),
                });
            }
        }
        Some(false) => editing = None,
        None => {}
    }
    s.editing = editing;
    for e in edits {
        asks.push(Box::new(move |st: &mut AppState| {
            st.edit_form_design(class, &e)
        }));
    }
    if let Some(at) = goto {
        s.goto = Some(at);
        s.cursor = at;
        s.design = false;
    }
}

/// The popup menu of node `k` of the design view.
fn node_menu(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    nodes: &[outline::Node],
    k: usize,
    editing: &mut Option<DesignEdit>,
    edits: &mut Vec<Edit>,
    goto: &mut Option<usize>,
) {
    let n = &nodes[k];
    let mut chosen = false;
    if n.kind == NodeKind::Element {
        let mut list = |ui: &mut egui::Ui, items: Vec<&'static str>, take: &mut dyn FnMut(&str)| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    for t in items {
                        if ui.button(t).clicked() {
                            take(t);
                            chosen = true;
                        }
                    }
                });
        };
        let children = schema::allowed_children(Some(&n.name));
        ui.add_enabled_ui(!children.is_empty(), |ui| {
            ui.menu_button(i.tr("Add element"), |ui| {
                list(ui, children, &mut |t| {
                    edits.push(Edit::Add(k, NodeKind::Element, t.to_string()));
                })
            });
        });
        let free: Vec<&str> = schema::attributes(&n.name)
            .map(|a| a.name)
            .filter(|a| !n.attributes.iter().any(|h| h.name.eq_ignore_ascii_case(a)))
            .collect();
        ui.add_enabled_ui(!free.is_empty(), |ui| {
            ui.menu_button(i.tr("Add attribute"), |ui| {
                list(ui, free, &mut |t| {
                    *editing = Some(DesignEdit {
                        what: DesignField::Attribute(k, t.to_string()),
                        text: String::new(),
                    });
                })
            });
        });
        for (label, kind) in [
            ("Add text", NodeKind::Text),
            ("Add CDATA", NodeKind::Cdata),
            ("Add comment", NodeKind::Comment),
            ("Add processing instruction", NodeKind::Instruction),
        ] {
            if ui.button(i.tr(label)).clicked() {
                *editing = Some(DesignEdit {
                    what: DesignField::New(k, kind),
                    text: String::new(),
                });
                chosen = true;
            }
        }
        ui.separator();
    } else if ui.button(i.tr("Edit value")).clicked() {
        *editing = Some(DesignEdit {
            what: DesignField::Value(k),
            text: n.value.clone(),
        });
        chosen = true;
    }
    for (label, down) in [("Move up", false), ("Move down", true)] {
        let can = outline::neighbour(nodes, k, down).is_some();
        if ui
            .add_enabled(can, egui::Button::new(i.tr(label)))
            .clicked()
        {
            edits.push(Edit::Move { node: k, down });
            chosen = true;
        }
    }
    let can = n.parent.is_some() || n.kind != NodeKind::Element;
    if ui
        .add_enabled(can, egui::Button::new(i.tr("Delete")))
        .clicked()
    {
        edits.push(Edit::Remove(k));
        chosen = true;
    }
    if ui.button(i.tr("Show in source")).clicked() {
        *goto = Some(n.range.start);
        chosen = true;
    }
    if chosen {
        ui.close();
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
