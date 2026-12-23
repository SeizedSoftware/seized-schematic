//! The settings of the hose line configurator (T7.14, T14.21, ADR-0109, ADR-0274; spec
//! FLU-048, FLU-049): its schemes, tab by tab, and the format of their type codes.

use eframe::egui;
use seized_core::hose::{self, ElementKind, Scheme};
use seized_core::parts::{self, AddressKind};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::picker::FileKind;
use crate::state::AppState;

/// The settings page that opens these settings.
pub const SETTINGS_PAGE: &str = "Add-ons/Hose line configurator";

/// The tabs of the configurator settings (FLU-048).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    General,
    Diameters,
    Manufacturers,
    Fittings,
    Groups,
    Assignments,
    Free,
}

const TABS: [(Tab, &str); 7] = [
    (Tab::General, "General"),
    (Tab::Diameters, "Nominal diameter"),
    (Tab::Manufacturers, "Manufacturer"),
    (Tab::Fittings, "Fittings"),
    (Tab::Groups, "Hose groups"),
    (Tab::Assignments, "Hose assignments"),
    (Tab::Free, "Further properties"),
];

/// The format elements offered (FLU-049).
const ELEMENTS: [(ElementKind, &str); 8] = [
    (ElementKind::Diameter, "Nominal diameter"),
    (ElementKind::HoseType, "Hose type"),
    (ElementKind::Length, "Hose line length"),
    (ElementKind::PartGroup1, "Part group 1"),
    (ElementKind::PartGroup2, "Part group 2"),
    (ElementKind::TorsionAngle, "Torsion angle"),
    (ElementKind::Separator, "Separator"),
    (ElementKind::Free, "Free property"),
];

/// Whether a format element of `kind` is a separator or a free property: its text is asked for
/// when it is added (FLU-049).
fn takes_text(kind: ElementKind) -> bool {
    matches!(kind, ElementKind::Separator | ElementKind::Free)
}

/// The Type code format dialog (FLU-049): the element selected in the format, and the one
/// whose text is asked for.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FormatEdit {
    pub selected: Option<usize>,
    pub asking: Option<Asking>,
}

/// A separator or free property whose text is asked for: added, or changed at `at`.
#[derive(Debug, Clone, PartialEq)]
pub struct Asking {
    pub kind: ElementKind,
    pub text: String,
    pub at: Option<usize>,
}

/// The field a part is being picked for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum PartFor {
    Template,
    Fitting(usize),
    /// A hose group's index and the hose type's in it.
    Hose(usize, usize),
}

/// The configurator settings dialog (FLU-048).
pub struct HoseSettings {
    pub schemes: seized_core::numbering::Schemes<Scheme>,
    pub current: String,
    pub tab: Tab,
    pub new_name: String,
    pub format: Option<FormatEdit>,
    pub error: Option<String>,
    part_for: PartFor,
    chooser: Option<Box<PartsEditor>>,
}

impl HoseSettings {
    pub(crate) fn scheme(&mut self) -> &mut Scheme {
        let name = self.current.clone();
        &mut self
            .schemes
            .entry(name)
            .or_insert_with(|| seized_core::numbering::Scheme {
                description: String::new(),
                value: Scheme::din_20066(),
            })
            .value
    }

    /// FLU-049: puts format element `kind` at `at`, else at the end; a separator or free
    /// property with `text`.
    pub fn put_element(
        &mut self,
        kind: ElementKind,
        text: &str,
        at: Option<usize>,
    ) -> Result<(), String> {
        if takes_text(kind) && text.is_empty() {
            return Err("Enter the separator, or choose the free property".into());
        }
        if kind == ElementKind::Free && !self.scheme().free.iter().any(|f| f.name == text) {
            return Err(format!("There is no free property {text}"));
        }
        let element = hose::Element {
            kind,
            text: text.into(),
        };
        let format = &mut self.scheme().format;
        match at.and_then(|k| format.get_mut(k)) {
            Some(e) => *e = element,
            None => format.push(element),
        }
        Ok(())
    }

    /// FLU-049: moves format element `k` up or down.
    pub fn move_element(&mut self, k: usize, up: bool) {
        let f = &mut self.scheme().format;
        let j = if up { k.checked_sub(1) } else { Some(k + 1) };
        if let Some(j) = j.filter(|j| *j < f.len())
            && k < f.len()
        {
            f.swap(k, j);
        }
    }

    /// FLU-048: a new scheme `name`, a copy of the current one.
    pub fn new_scheme(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a name first.".into());
        }
        if self.schemes.contains_key(name) {
            return Err(format!("A scheme {name} exists already"));
        }
        let copy = self.scheme().clone();
        self.schemes.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: copy,
            },
        );
        self.current = name.to_string();
        Ok(())
    }

    /// FLU-048: adds hose group `number`, rejected when it exists.
    pub fn add_group(&mut self, number: u32) -> Result<(), String> {
        if self.scheme().groups.iter().any(|g| g.number == number) {
            return Err(format!("Hose group number {number} exists already"));
        }
        self.scheme().groups.push(hose::HoseGroup {
            number,
            types: Vec::new(),
        });
        Ok(())
    }

    /// The part `number` at the field it was picked for (FLU-048).
    fn take_part(&mut self, number: String) {
        let part_for = self.part_for;
        let sc = self.scheme();
        let field = match part_for {
            PartFor::Template => Some(&mut sc.part_template),
            PartFor::Fitting(k) => sc.fittings.get_mut(k).map(|f| &mut f.part),
            PartFor::Hose(g, t) => sc
                .groups
                .get_mut(g)
                .and_then(|g| g.types.get_mut(t))
                .map(|t| &mut t.part),
        };
        if let Some(f) = field {
            *f = number;
        }
    }
}

impl AppState {
    /// FLU-048: the settings dialog over the schemes, the current one selected.
    pub fn open_hose_settings(&mut self) {
        let (current, _) = hose::scheme(&self.settings);
        self.hose_settings = Some(HoseSettings {
            schemes: hose::schemes(&self.settings),
            current,
            tab: Tab::General,
            new_name: String::new(),
            format: None,
            error: None,
            part_for: PartFor::Template,
            chooser: None,
        });
    }

    /// OK of the settings (FLU-048): every scheme valid, stored with the current one; an
    /// open configurator takes the current scheme.
    pub fn save_hose_settings(&mut self) -> Result<(), String> {
        let d = self
            .hose_settings
            .as_ref()
            .ok_or("The settings are not open")?;
        for (name, s) in &d.schemes {
            hose::validate(&s.value).map_err(|e| format!("{name}: {e}"))?;
        }
        let current = d.current.clone();
        // The built-in scheme is stored only once changed: stored, it would keep the tables of
        // the version that wrote it.
        let mut own = d.schemes.clone();
        own.retain(|name, s| name != hose::DEFAULT_SCHEME || s.value != Scheme::din_20066());
        self.set_setting(
            hose::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&own)),
        )?;
        self.set_setting(hose::CURRENT_SETTING, Value::Text(current))?;
        let (name, scheme) = hose::scheme(&self.settings);
        if let Some(h) = self.hose.as_mut() {
            h.scheme_name = name;
            h.scheme = scheme;
        }
        self.hose_settings = None;
        Ok(())
    }

    /// The manufacturers of the parts database, by short and long name (FLU-048).
    fn manufacturers(&mut self) -> Result<Vec<hose::Manufacturer>, String> {
        use seized_core::format::Choice;
        let doc = &self.parts_database()?.session.doc;
        let mut all: Vec<hose::Manufacturer> = doc
            .of_class(parts::ADDRESS_CLASS)
            .filter(|o| {
                o.get(parts::ADDRESS_KIND_KEY).and_then(Value::as_int)
                    == Some(AddressKind::ManufacturerSupplier.code())
            })
            .map(|o| hose::Manufacturer {
                short: o.text(parts::SHORT_NAME_KEY).to_string(),
                long: o.text(parts::LONG_NAME_KEY).to_string(),
            })
            .collect();
        all.sort_by(|a, b| a.short.cmp(&b.short));
        Ok(all)
    }
}

/// What a click in a tab asks of the dialog, done after the tab is drawn.
enum Ask {
    Part(PartFor),
    /// An image file for the fitting of this index.
    Image(usize),
    Group(u32),
    Format,
    Manufacturers,
}

/// A text field `width` wide, named `label` for screen readers.
fn field(ui: &mut egui::Ui, i: &I18n, label: &str, text: &mut String, width: f32) {
    let shown = text.clone();
    // Within a grid a field gets no wider than its column's heading, unless it takes a size.
    let size = egui::vec2(width, ui.spacing().interact_size.y);
    ui.add_sized(size, egui::TextEdit::singleline(text))
        .widget_info(|| egui::WidgetInfo::text_edit(true, "", &shown, i.tr(label)));
}

/// A part number typed, or picked with the button beside it.
fn part_field(ui: &mut egui::Ui, i: &I18n, text: &mut String) -> bool {
    ui.horizontal(|ui| {
        field(ui, i, "Part number", text, 110.0);
        ui.button("…")
            .on_hover_text(i.tr("Part selection"))
            .clicked()
    })
    .inner
}

fn general_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) -> Option<Ask> {
    let mut ask = None;
    egui::Grid::new("hose_general")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Prefix"));
            ui.text_edit_singleline(&mut sc.prefix).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Part template"));
            if part_field(ui, i, &mut sc.part_template) {
                ask = Some(Ask::Part(PartFor::Template));
            }
            ui.end_row();
            let l = ui.label(i.tr("Measuring unit for hose line length"));
            crate::widgets::choice(ui, "hose_unit", &sc.length_unit.clone(), |ui| {
                for u in seized_core::cable::LENGTH_UNITS {
                    ui.selectable_value(&mut sc.length_unit, u.to_string(), u);
                }
            })
            .labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Format type code"));
            ui.horizontal(|ui| {
                if ui
                    .button("…")
                    .on_hover_text(i.tr("Format type code"))
                    .clicked()
                {
                    ask = Some(Ask::Format);
                }
                let code = egui::RichText::new(hose::preview(sc)).monospace();
                ui.add(egui::Label::new(code).truncate());
            });
            ui.end_row();
        });
    ask
}

fn diameters_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) {
    let mut gone = None;
    for (k, dn) in sc.diameters.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(dn).range(0.0..=1000.0));
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
        });
    }
    if let Some(k) = gone {
        sc.diameters.remove(k);
    }
    if ui.button(i.tr("Add")).clicked() {
        sc.diameters
            .push(sc.diameters.last().copied().unwrap_or(0.0) + 1.0);
    }
}

fn manufacturers_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) -> Option<Ask> {
    let mut gone = None;
    egui::Grid::new("hose_mfrs").striped(true).show(ui, |ui| {
        ui.strong(i.tr("Short name"));
        ui.strong(i.tr("Name"));
        ui.end_row();
        for (k, m) in sc.manufacturers.iter_mut().enumerate() {
            field(ui, i, "Short name", &mut m.short, 120.0);
            field(ui, i, "Name", &mut m.long, 220.0);
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = gone {
        sc.manufacturers.remove(k);
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Add")).clicked() {
            sc.manufacturers.push(hose::Manufacturer::default());
        }
        ui.button(i.tr("Add from parts management"))
            .on_hover_text(i.tr("Adds the manufacturers of the parts database the scheme lacks"))
            .clicked()
            .then_some(Ask::Manufacturers)
    })
    .inner
}

fn fittings_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) -> Option<Ask> {
    let mut ask = None;
    let mut gone = None;
    egui::Grid::new("hose_fit").striped(true).show(ui, |ui| {
        for h in ["Construction type", "Series", "Part number", "Image file"] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for (k, f) in sc.fittings.iter_mut().enumerate() {
            field(ui, i, "Construction type", &mut f.construction_type, 70.0);
            field(ui, i, "Series", &mut f.series, 40.0);
            if part_field(ui, i, &mut f.part) {
                ask = Some(Ask::Part(PartFor::Fitting(k)));
            }
            ui.horizontal(|ui| {
                field(ui, i, "Image file", &mut f.image, 130.0);
                if ui.button("…").on_hover_text(i.tr("Image file")).clicked() {
                    ask = Some(Ask::Image(k));
                }
            });
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = gone {
        sc.fittings.remove(k);
    }
    if ui.button(i.tr("Add")).clicked() {
        sc.fittings.push(hose::Fitting::default());
    }
    ask
}

fn groups_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) -> Option<Ask> {
    let mut ask = None;
    let mut gone = None;
    for (k, g) in sc.groups.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.strong(format!("{} {}", i.tr("Hose group"), g.number));
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
        });
        let mut type_gone = None;
        egui::Grid::new(("hose_group", k)).show(ui, |ui| {
            for h in ["Hose type", "Standard", "Part number"] {
                ui.label(i.tr(h));
            }
            ui.end_row();
            for (j, t) in g.types.iter_mut().enumerate() {
                field(ui, i, "Hose type", &mut t.hose_type, 90.0);
                field(ui, i, "Standard", &mut t.standard, 90.0);
                if part_field(ui, i, &mut t.part) {
                    ask = Some(Ask::Part(PartFor::Hose(k, j)));
                }
                if ui.button(i.tr("Delete")).clicked() {
                    type_gone = Some(j);
                }
                ui.end_row();
            }
        });
        if let Some(j) = type_gone {
            g.types.remove(j);
        }
        if ui.button(i.tr("Add hose type")).clicked() {
            g.types.push(hose::HoseType::default());
        }
        ui.separator();
    }
    if let Some(k) = gone {
        sc.groups.remove(k);
    }
    if ui.button(i.tr("Add hose group")).clicked() {
        let next = sc.groups.iter().map(|g| g.number).max().unwrap_or(0) + 1;
        ask = Some(Ask::Group(next));
    }
    ask
}

fn assignments_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) {
    // A hose group by its number and the types in it.
    let groups: Vec<(u32, String)> = sc
        .groups
        .iter()
        .map(|g| {
            let types: Vec<&str> = g.types.iter().map(|t| t.hose_type.as_str()).collect();
            (g.number, format!("{}: {}", g.number, types.join(", ")))
        })
        .collect();
    let mut gone = None;
    for (k, a) in sc.assignments.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.strong(i.tr("Working pressure"));
            ui.add(egui::DragValue::new(&mut a.pressure).suffix(" bar"));
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
        });
        let mut range_gone = None;
        for (j, r) in a.groups.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Hose group"));
                let shown = groups
                    .iter()
                    .find(|(n, _)| *n == r.group)
                    .map_or_else(|| r.group.to_string(), |(_, t)| t.clone());
                crate::widgets::choice(ui, format!("hose_range_{k}_{j}"), &shown, |ui| {
                    for (n, t) in &groups {
                        ui.selectable_value(&mut r.group, *n, t);
                    }
                })
                .labelled_by(l.id);
                ui.label(i.tr("Nominal diameter"));
                ui.add(egui::DragValue::new(&mut r.min));
                ui.label("–");
                ui.add(egui::DragValue::new(&mut r.max));
                if ui.button(i.tr("Delete")).clicked() {
                    range_gone = Some(j);
                }
            });
        }
        if let Some(j) = range_gone {
            a.groups.remove(j);
        }
        if ui.button(i.tr("Add hose group")).clicked() {
            a.groups.push(hose::GroupRange {
                group: groups.first().map_or(0, |(n, _)| *n),
                ..Default::default()
            });
        }
        ui.separator();
    }
    if let Some(k) = gone {
        sc.assignments.remove(k);
    }
    if ui.button(i.tr("Add working pressure")).clicked() {
        sc.assignments.push(hose::Assignment::default());
    }
}

fn free_tab(ui: &mut egui::Ui, i: &I18n, sc: &mut Scheme) {
    let mut gone = None;
    egui::Grid::new("hose_free_rows").show(ui, |ui| {
        ui.strong(i.tr("Name"));
        ui.strong(i.tr("Values, separated by semicolons"));
        ui.end_row();
        for (k, f) in sc.free.iter_mut().enumerate() {
            field(ui, i, "Name", &mut f.name, 140.0);
            // Typed as text and kept so: joined from the values, a semicolon just typed or a
            // blank would vanish under the cursor.
            let id = ui.scope_id().with(("hose_free_values", k));
            let joined = f.values.join("; ");
            let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
            let split = |t: &str| -> Vec<String> {
                t.split(';')
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                    .collect()
            };
            if split(&text) != f.values {
                text = joined;
            }
            field(ui, i, "Values, separated by semicolons", &mut text, 240.0);
            f.values = split(&text);
            ui.data_mut(|d| d.insert_temp(id, text));
            if ui.button(i.tr("Delete")).clicked() {
                gone = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = gone {
        sc.free.remove(k);
    }
    if sc.free.len() < hose::MAX_FREE && ui.button(i.tr("Add")).clicked() {
        sc.free.push(hose::FreeProperty::default());
    }
    ui.weak(i.tr("They reach the type code once its format has them."));
}

/// The configurator settings window (FLU-048) and what it opens: the type code format
/// (FLU-049) and the part selection.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.hose_settings.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    let mut ask = None;
    egui::Window::new(i.tr("Hose line configurator"))
        .default_size([640.0, 520.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("hose_settings_buttons").show(ui, |ui| {
                if let Some(e) = &d.error {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                }
                // Enter and Escape are the open format's or chooser's, not this window's.
                let front = d.format.is_none() && d.chooser.is_none();
                answer = ui
                    .add_enabled_ui(front, |ui| crate::app::ok_cancel(ui, &i, "OK"))
                    .inner
                    .filter(|_| front);
            });
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Scheme"));
                crate::widgets::choice(ui, "hose_scheme", &d.current.clone(), |ui| {
                    for name in d.schemes.keys().cloned().collect::<Vec<_>>() {
                        ui.selectable_value(&mut d.current, name.clone(), name);
                    }
                })
                .labelled_by(l.id);
                if ui
                    .add_enabled(
                        d.current != hose::DEFAULT_SCHEME,
                        egui::Button::new(i.tr("Delete")),
                    )
                    .on_hover_text(i.tr("Delete this scheme"))
                    .clicked()
                {
                    d.schemes.remove(&d.current);
                    d.current = hose::DEFAULT_SCHEME.into();
                }
                field(ui, &i, "New scheme", &mut d.new_name, 120.0);
                if ui
                    .button(i.tr("Copy"))
                    .on_hover_text(i.tr("Copy this scheme under a new name"))
                    .clicked()
                {
                    let name = d.new_name.clone();
                    d.error = d.new_scheme(&name).err();
                    if d.error.is_none() {
                        d.new_name.clear();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (t, label) in TABS {
                    ui.selectable_value(&mut d.tab, t, i.tr(label));
                }
            });
            ui.separator();
            egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
                let tab = d.tab;
                let sc = d.scheme();
                ask = match tab {
                    Tab::General => general_tab(ui, &i, sc),
                    Tab::Manufacturers => manufacturers_tab(ui, &i, sc),
                    Tab::Fittings => fittings_tab(ui, &i, sc),
                    Tab::Groups => groups_tab(ui, &i, sc),
                    Tab::Diameters => {
                        diameters_tab(ui, &i, sc);
                        None
                    }
                    Tab::Assignments => {
                        assignments_tab(ui, &i, sc);
                        None
                    }
                    Tab::Free => {
                        free_tab(ui, &i, sc);
                        None
                    }
                };
            });
        });
    match ask {
        Some(Ask::Format) => d.format = Some(FormatEdit::default()),
        Some(Ask::Group(n)) => d.error = d.add_group(n).err(),
        Some(Ask::Part(which)) => {
            d.part_for = which;
            match state.parts_database() {
                Ok(_) => {
                    d.error = None;
                    d.chooser = Some(Box::new(crate::parts_editor::PartsEditor::chooser()));
                }
                Err(e) => d.error = Some(e),
            }
        }
        Some(Ask::Image(k)) => {
            if let Some(file) = state.picker.open_file(&state.projects_dir, FileKind::Image)
                && let Some(f) = d.scheme().fittings.get_mut(k)
            {
                f.image = file.to_string_lossy().into_owned();
            }
        }
        Some(Ask::Manufacturers) => match state.manufacturers() {
            Ok(all) => {
                d.error = None;
                let own = &mut d.scheme().manufacturers;
                for m in all {
                    if !own.iter().any(|o| o.short == m.short) {
                        own.push(m);
                    }
                }
            }
            Err(e) => d.error = Some(e),
        },
        None => {}
    }
    if let Some((number, _)) =
        crate::parts_editor::choose_part(state, ctx, &i, "hose_part_chooser", &mut d.chooser)
    {
        d.take_part(number);
    }
    format_window(&mut d, &i, ctx);
    if answer == Some(false) {
        return;
    }
    state.hose_settings = Some(d);
    if answer == Some(true)
        && let Err(e) = state.save_hose_settings()
        && let Some(d) = state.hose_settings.as_mut()
    {
        d.error = Some(e);
    }
}

/// What a click in the format dialog does.
enum FormatDo {
    Add(ElementKind),
    Edit(usize),
    Move(usize, bool),
    Delete(usize),
}

/// The Type code format window (FLU-049).
fn format_window(d: &mut HoseSettings, i: &I18n, ctx: &egui::Context) {
    let Some(mut f) = d.format.take() else {
        return;
    };
    let mut close = false;
    let mut act: Option<FormatDo> = None;
    let format = d.scheme().format.clone();
    let preview = hose::preview(d.scheme());
    egui::Window::new(i.tr("Format type code"))
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.strong(i.tr("Available format elements"));
                    for (kind, label) in ELEMENTS {
                        let more = if takes_text(kind) { "…" } else { "" };
                        if ui.button(format!("{}{more}", i.tr(label))).clicked() {
                            act = Some(FormatDo::Add(kind));
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.strong(i.tr("Selected format elements"));
                    for (k, e) in format.iter().enumerate() {
                        let text = match e.kind {
                            ElementKind::Separator => format!("\"{}\"", e.text),
                            ElementKind::Free => e.text.clone(),
                            kind => ELEMENTS
                                .iter()
                                .find(|(x, _)| *x == kind)
                                .map_or("", |(_, l)| i.tr(l))
                                .to_string(),
                        };
                        let r = ui.selectable_label(f.selected == Some(k), text);
                        if r.clicked() {
                            f.selected = Some(k);
                        }
                        if r.double_clicked() && takes_text(e.kind) {
                            act = Some(FormatDo::Edit(k));
                        }
                    }
                    ui.horizontal(|ui| {
                        let k = f.selected.filter(|k| *k < format.len());
                        let editable = k.is_some_and(|k| takes_text(format[k].kind));
                        for (label, on, what) in [
                            ("Edit…", editable, k.map(FormatDo::Edit)),
                            ("Move up", k.is_some(), k.map(|k| FormatDo::Move(k, true))),
                            (
                                "Move down",
                                k.is_some(),
                                k.map(|k| FormatDo::Move(k, false)),
                            ),
                            ("Delete", k.is_some(), k.map(FormatDo::Delete)),
                        ] {
                            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                                act = what;
                            }
                        }
                    });
                });
            });
            ui.separator();
            ui.label(format!("{}: {preview}", i.tr("Preview")));
            if ui.button(i.tr("Close")).clicked() {
                close = true;
            }
        });
    match act {
        Some(FormatDo::Add(kind)) if takes_text(kind) => {
            f.asking = Some(Asking {
                kind,
                text: String::new(),
                at: None,
            });
        }
        Some(FormatDo::Add(kind)) => d.error = d.put_element(kind, "", None).err(),
        Some(FormatDo::Edit(k)) => {
            f.asking = Some(Asking {
                kind: format[k].kind,
                text: format[k].text.clone(),
                at: Some(k),
            });
        }
        Some(FormatDo::Move(k, up)) => {
            d.move_element(k, up);
            f.selected = Some(if up {
                k.saturating_sub(1)
            } else {
                (k + 1).min(format.len() - 1)
            });
        }
        Some(FormatDo::Delete(k)) => {
            d.scheme().format.remove(k);
            f.selected = None;
        }
        None => {}
    }
    ask_element(d, &mut f, i, ctx);
    if !close {
        d.format = Some(f);
    }
}

/// Asks for the separator, or the free property, of the format element being added or edited
/// (FLU-049).
fn ask_element(d: &mut HoseSettings, f: &mut FormatEdit, i: &I18n, ctx: &egui::Context) {
    let Some(mut a) = f.asking.take() else {
        return;
    };
    let mut answer = None;
    let free: Vec<String> = d.scheme().free.iter().map(|p| p.name.clone()).collect();
    let title = if a.kind == ElementKind::Free {
        "Select free property"
    } else {
        "Separator"
    };
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("hose_format_element"))
        .collapsible(false)
        .show(ctx, |ui| {
            if a.kind == ElementKind::Free {
                if free.is_empty() {
                    ui.weak(i.tr("Add free properties on the Further properties tab first."));
                }
                for name in &free {
                    let r = ui.selectable_label(a.text == *name, name);
                    if r.clicked() {
                        a.text.clone_from(name);
                    }
                    if r.double_clicked() {
                        answer = Some(true);
                    }
                }
            } else {
                let l = ui.label(i.tr("Separator"));
                ui.text_edit_singleline(&mut a.text).labelled_by(l.id);
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = answer.or(crate::app::ok_cancel(ui, i, "OK"));
        });
    match answer {
        Some(true) => {
            d.error = d.put_element(a.kind, &a.text, a.at).err();
            if d.error.is_some() {
                f.asking = Some(a);
            }
        }
        Some(false) => {}
        None => f.asking = Some(a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn settings_reject_a_duplicate_group_and_show_the_format() {
        // FLU-048 acceptance: a duplicate group number is rejected; FLU-049 acceptance: the
        // preview shows an added separator and free property.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.open_hose_settings();
        let d = s.hose_settings.as_mut().unwrap();
        d.new_scheme("Mine").unwrap();
        assert!(d.new_scheme("Mine").is_err(), "the name is taken");
        assert_eq!(
            d.add_group(2).unwrap_err(),
            "Hose group number 2 exists already"
        );
        d.add_group(99).unwrap();
        d.scheme().free.push(hose::FreeProperty {
            name: "Protection".into(),
            values: vec!["SG".into()],
        });
        d.put_element(ElementKind::Separator, "+", None).unwrap();
        assert!(d.put_element(ElementKind::Free, "Nope", None).is_err());
        d.put_element(ElementKind::Free, "Protection", None)
            .unwrap();
        assert!(hose::preview(d.scheme()).ends_with("+<Protection>"));
        let last = d.scheme().format.len() - 2;
        d.put_element(ElementKind::Separator, "-", Some(last))
            .unwrap();
        assert!(hose::preview(d.scheme()).ends_with("-<Protection>"));
        s.save_hose_settings().unwrap();
        let (name, scheme) = hose::scheme(&s.settings);
        assert_eq!(name, "Mine");
        assert!(scheme.groups.iter().any(|g| g.number == 99));
        let stored = s.settings.text(hose::SCHEMES_SETTING);
        assert!(
            !stored.contains(hose::DEFAULT_SCHEME),
            "the built-in scheme is not frozen: {stored}"
        );
        // A scheme with a duplicate typed in another way does not save.
        s.open_hose_settings();
        let d = s.hose_settings.as_mut().unwrap();
        d.scheme().groups.push(hose::HoseGroup {
            number: 99,
            types: Vec::new(),
        });
        assert!(
            s.save_hose_settings()
                .unwrap_err()
                .contains("exists already")
        );
    }

    #[test]
    fn manufacturers_and_parts_come_from_parts_management() {
        // FLU-048: manufacturers taken from parts management, part numbers picked there.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        for (kind, short, long) in [
            (AddressKind::ManufacturerSupplier, "ACME", "Acme Hoses"),
            (AddressKind::Customer, "BUYER", "A buyer"),
        ] {
            let (_, ch) = parts::new_address(&db.session.doc, db.root, kind, short, long).unwrap();
            db.session.commit("address", vec![ch]).unwrap();
        }
        let found = s.manufacturers().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].short.as_str(), found[0].long.as_str()),
            ("ACME", "Acme Hoses")
        );
        s.open_hose_settings();
        let d = s.hose_settings.as_mut().unwrap();
        for (which, number) in [
            (PartFor::Template, "T"),
            (PartFor::Fitting(1), "F"),
            (PartFor::Hose(2, 0), "H"),
        ] {
            d.part_for = which;
            d.take_part(number.into());
        }
        let sc = d.scheme();
        assert_eq!(sc.part_template, "T");
        assert_eq!(sc.fittings[1].part, "F");
        assert_eq!(sc.groups[2].types[0].part, "H");
    }
}
