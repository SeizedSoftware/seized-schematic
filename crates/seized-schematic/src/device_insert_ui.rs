//! Inserting devices from parts (T5.9; spec FUN-019, FUN-025…027, PART-022, PART-023): a
//! part's device generated unplaced and its functions hung on the cursor one after another,
//! each with the symbol of its definition. N passes to the next function, Space starts the
//! same part's next device, Esc ends with the rest unplaced; after the last function the
//! next device follows.

use seized_core::device_insert;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::part_reference::{self as pr, Row};
use seized_core::part_structure as ps;
use seized_core::parts;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// A part dragged from parts management or the insert center (UI-022): dropped on a page,
/// its device is inserted there (FUN-027).
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedPart(pub String, pub String);

/// Makes `r` drag part `number` (`variant`) (UI-022).
pub fn drag_part(ui: &egui::Ui, r: &egui::Response, number: &str, variant: &str) {
    if r.drag_started() {
        r.dnd_set_drag_payload(DraggedPart(number.to_string(), variant.to_string()));
    }
    if r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
}

/// New device in the device navigator (FUN-014, FUN-027): the part chooser, and the
/// structure the device is sorted into.
#[derive(Debug, Clone, PartialEq)]
pub struct NewDevice {
    pub structure: Vec<(Block, String)>,
    pub chooser: PartsEditor,
    /// The device gets its topology function too (CAB-058: New device in the topology
    /// navigator).
    pub topology: bool,
    /// Placed with the next click in the 3D view (P3D-006).
    pub place_3d: bool,
    pub error: Option<String>,
}

/// The project setting adding required accessories on insertion (FUN-025, PART-022).
pub const ACCESSORIES_SETTING: &str = "project.device_insertion.required_accessories";
/// The project setting giving a device generated in a navigator every function of its
/// part's schematic macro (DEV-060).
pub const CONSIDER_MACRO_SETTING: &str = "project.device_insertion.consider_macro";
/// The project setting opening device selection on insertion when the part offers
/// accessories to choose (DEV-060).
pub const SELECT_ACCESSORIES_SETTING: &str = "project.device_insertion.select_accessories";

/// What inserting a part puts on the cursor, shown before (NEWS-007).
#[derive(Debug, Clone, PartialEq)]
pub enum DevicePreview {
    /// The section of its schematic macro: the file and variant inserted.
    Macro(std::path::PathBuf, char),
    /// Its functions one by one: the DT the device gets, and each function's symbol
    /// (library and number) and label with the connection point designations.
    Functions {
        dt: String,
        functions: Vec<(Option<(String, u32)>, String)>,
    },
}

impl AppState {
    /// What inserting part `number` (`variant`) would put on the cursor now (NEWS-007).
    pub fn device_preview(&self, number: &str, variant: &str) -> Option<DevicePreview> {
        if let Some((file, letter)) = self.part_macro(number, variant)
            && file.is_file()
        {
            let letter = *self.fitting_letters(&file, letter).ok()?.first()?;
            return Some(DevicePreview::Macro(file, letter));
        }
        let central = &self.parts.as_ref()?.session.doc;
        let part = parts::find(central, number, variant)?;
        let project = &self.session()?.doc;
        let c = self.completion();
        let g = device_insert::generate(project, central, part, &[], true, None, &c).ok()?;
        let made: Vec<&seized_core::object::Object> = g
            .changes
            .iter()
            .filter_map(|ch| match ch {
                seized_core::command::Change::Insert(o) => Some(o),
                _ => None,
            })
            .collect();
        Some(DevicePreview::Functions {
            dt: seized_core::device_tag::shown(project, made.first()?, &c),
            functions: made
                .iter()
                .map(|o| {
                    let definition = seized_core::function::Function(o).definition_key();
                    (
                        self.symbol_for_definition(definition),
                        seized_core::device_tree::function_label(o),
                    )
                })
                .collect(),
        })
    }

    /// The device of part `number` (`variant`) generated in the project (FUN-025): unplaced
    /// functions from its templates, the part (broken up when it says so, PART-023) and,
    /// with the setting on, its required accessories at the main function, the parts
    /// stored in the project; one step. Returns its functions, the main one first.
    pub fn generate_device(
        &mut self,
        number: &str,
        variant: &str,
        structure: &[(Block, String)],
        all: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let mut c = self.completion();
        let accessories = self.settings.bool(ACCESSORIES_SETTING);
        self.parts_database()?;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let part = parts::find(central, number, variant)
            .ok_or_else(|| format!("Part {number} is not in the parts database"))?;
        // FLU-016: a part of one fluid trade gives its device that trade.
        let trades: Vec<seized_core::trade::Trade> = seized_core::trade::of_part(part)
            .into_iter()
            .filter(|t| seized_core::trade::FLUID.contains(t))
            .collect();
        if let [only] = trades[..] {
            c.online.trade = Some(only);
        }
        // DEV-060, PLC-016: the device its macro defines.
        let from_macro = self.generating_macro(part, all)?;
        let project = &self.session().ok_or("no project is open")?.doc;
        let g = device_insert::generate(
            project,
            central,
            part,
            structure,
            from_macro.as_ref().map_or(all, |(_, a)| *a),
            from_macro.as_ref().map(|(t, _)| t.as_slice()),
            &c,
        )?;
        // TRM-024: terminals with enough designated points go in as distributed terminals.
        let from = seized_core::distributed::placing_from(
            &self
                .settings
                .text(seized_core::distributed::PLACING_FROM_SETTING),
        );
        let (functions, generated) =
            seized_core::distributed::split_for_placing(g.functions, g.changes, from);
        let main = functions[0];
        let mut wanted: Vec<(String, String, i64)> = ps::for_selection(central, part);
        if accessories {
            for (n, v) in ps::preselected(&ps::offers(central, part)) {
                if !wanted.iter().any(|(x, y, _)| *x == n && *y == v) {
                    wanted.push((n, v, 1));
                }
            }
        }
        let rows: Vec<Row> = wanted
            .iter()
            .map(|(n, v, q)| {
                let mut r = Row::new(n, v);
                r.count = *q;
                r
            })
            .collect();
        let wanted: Vec<(String, String)> = wanted.into_iter().map(|(n, v, _)| (n, v)).collect();
        let mut changes = generated;
        changes.extend(self.store_missing_parts(&wanted)?);
        // The rows go at the main function, which the step inserts: set on a scratch copy.
        let mut scratch = seized_core::object::Document::new();
        for ch in &changes {
            if let seized_core::command::Change::Insert(o) = ch
                && o.id == main
            {
                scratch.insert(o.clone());
            }
        }
        changes.extend(pr::set_rows(&scratch, main, &rows)?);
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit("Insert device", changes)
            .map_err(|e| e.to_string())?;
        Ok(functions)
    }

    /// The device part variant `part` generates from its schematic macro instead of its
    /// templates, as templates, and whether all of them become functions. In a navigator
    /// (not `all`) the templates of a PLC card (PLC-016) and, with "Consider macro when
    /// generating devices" on, of any part (FUN-026) are overlaid by the macro's variants
    /// ([`ft::overlay_macro`]). A part without templates takes the functions of every variant
    /// with the setting on (DEV-060, [`ft::of_macro`]), else its macro's preset (else first)
    /// variant. None without a macro file, or when the templates serve.
    fn generating_macro(
        &self,
        part: &seized_core::object::Object,
        all: bool,
    ) -> Result<Option<(Vec<seized_core::object::Object>, bool)>, String> {
        use seized_core::function_template as ft;
        use seized_store::macro_file;
        let Some(db) = self.parts.as_ref() else {
            return Ok(None);
        };
        let templates = ft::templates(&db.session.doc, part.id);
        let card = seized_core::device_insert::main_template(&templates).is_some_and(|t| {
            seized_core::function_definitions::library()
                .get(t.text(ft::DEFINITION_KEY))
                .is_some_and(|d| d.report == seized_core::function_definitions::ReportRole::PlcBox)
        });
        let card = card && !all;
        let consider = !all && self.settings.bool(CONSIDER_MACRO_SETTING);
        if !templates.is_empty() && !consider && !card {
            return Ok(None);
        }
        let Some((file, letter)) = self.macro_of_part(part).filter(|(f, _)| f.is_file()) else {
            return Ok(None);
        };
        let mut variants = macro_file::variants(&file)?;
        if consider {
            // FUN-026: the search begins with the multi-line variants.
            let ml = seized_core::function::Representation::MultiLine.code();
            variants.sort_by_key(|v| v.representation != Some(ml));
        }
        let mut letters: Vec<char> = variants.iter().map(|v| v.letter).collect();
        if !consider && !card {
            letters = letter.or(letters.first().copied()).into_iter().collect();
        }
        let loaded = letters
            .into_iter()
            .map(|l| macro_file::load(&file, l).map(|v| v.objects))
            .collect::<Result<Vec<_>, _>>()?;
        let variants: Vec<&[seized_core::object::Object]> =
            loaded.iter().map(Vec::as_slice).collect();
        if card || (consider && !templates.is_empty()) {
            return ft::overlay_macro(&templates, &variants, card).map(|t| Some((t, true)));
        }
        ft::of_macro(&variants).map(|t| Some((t, all || consider)))
    }

    /// The New device dialog for `structure` (FUN-014): the part chooser over the parts
    /// database.
    pub fn new_device_dialog(
        &mut self,
        structure: Vec<(Block, String)>,
    ) -> Result<NewDevice, String> {
        self.session().ok_or("no project is open")?;
        self.parts_database()?;
        Ok(NewDevice {
            structure,
            chooser: PartsEditor::chooser(),
            topology: false,
            place_3d: false,
            error: None,
        })
    }

    /// Insert device (FUN-027): the part's device generated, its main function on the
    /// cursor with the symbol of its definition, the others following.
    pub fn insert_device(&mut self, number: &str, variant: &str) -> Result<(), String> {
        // CAB-012: a cable part goes in as its definition, connections and shields.
        let is_cable = {
            let db = self.parts_database()?;
            parts::find(&db.session.doc, number, variant)
                .is_some_and(|p| p.text(parts::GROUP_KEY) == seized_core::cable_parts::GROUP)
        };
        if is_cable {
            return self.insert_cable_part(number, variant);
        }
        // CAB-044: on a topology page the device goes in by its topology macro, else as
        // the topology function of its main function.
        if self.on_topology_page() {
            return self.insert_topology_device(number, variant);
        }
        // GED-074: on a panel layout page a mounting panel's part becomes a panel.
        if self.on_panel_layout()
            && self
                .master_part(number, variant)
                .is_some_and(seized_core::panel_layout::is_panel_part)
        {
            return self.place_new_device(&crate::panel_layout_nav::NewDevice {
                number: number.into(),
                variant: variant.into(),
                ..Default::default()
            });
        }
        // MAC-012, PART-014: a part with a schematic macro goes in as that macro.
        if let Some((file, letter)) = self.part_macro(number, variant)
            && file.is_file()
        {
            return self.insert_part_macro(&file, letter, number, variant);
        }
        self.insert_device_functions(number, variant)
    }

    /// The part's device generated and its functions placed one by one (FUN-027), also where
    /// the part has a macro (FUN-029, "Individual functions").
    pub fn insert_device_functions(&mut self, number: &str, variant: &str) -> Result<(), String> {
        // Without a symbol for the main function there is nothing to place, so nothing is
        // generated either.
        let main = {
            let db = self.parts_database()?;
            let doc = &db.session.doc;
            parts::find(doc, number, variant).and_then(|p| {
                device_insert::main_template(&seized_core::function_template::templates(doc, p.id))
                    .map(|t| {
                        t.text(seized_core::function_template::DEFINITION_KEY)
                            .to_string()
                    })
            })
        };
        if let Some(main) = main
            && self.symbol_for_definition(&main).is_none()
        {
            return Err(self.no_symbol(&main));
        }
        let functions = self.generate_device(number, variant, &[], true)?;
        let main = functions[0];
        self.place_device_functions(functions)?;
        self.inserting_device = Some((number.to_string(), variant.to_string()));
        // PART-037: a part of several fluid trades asks which one applies.
        self.ask_trade_for_part(main, number, variant);
        self.inserting_functions = true;
        // DEV-060: with accessories to choose, device selection opens with the part
        // highlighted (required accessories and complete lists are in already).
        if self.settings.bool(ACCESSORIES_SETTING)
            && self.settings.bool(SELECT_ACCESSORIES_SETTING)
            && self.offers_choice(number, variant)
        {
            let mut d = self.device_selection_for(main, Vec::new())?;
            let part = self
                .parts
                .as_ref()
                .and_then(|db| parts::find(&db.session.doc, number, variant))
                .map(|o| o.id);
            d.highlighted = d.fits.iter().position(|f| Some(f.part) == part);
            self.dialog = Some(crate::state::Dialog::DeviceSelection(Box::new(d)));
        }
        Ok(())
    }

    /// Whether part `number` offers accessories to choose (DEV-060): an optional accessory
    /// or an accessory list not inserted completely.
    fn offers_choice(&self, number: &str, variant: &str) -> bool {
        let Some(db) = self.parts.as_ref() else {
            return false;
        };
        let doc = &db.session.doc;
        parts::find(doc, number, variant).is_some_and(|p| {
            ps::offers(doc, p).iter().any(|o| match o {
                ps::Offer::Part { required, .. } => !required,
                ps::Offer::List { complete, .. } => !complete,
            })
        })
    }

    /// The message that nothing in the project draws `definition`.
    fn no_symbol(&self, definition: &str) -> String {
        let name = seized_core::function_definitions::library()
            .get(definition)
            .map_or(definition, |d| d.name());
        format!(
            "{}: {}",
            self.i18n
                .tr("No symbol of the project's libraries shows this function"),
            self.i18n.tr(name)
        )
    }

    /// Starts placing `functions` with the symbol of the first.
    pub fn place_device_functions(&mut self, functions: Vec<ObjectId>) -> Result<(), String> {
        let first = *functions.first().ok_or("The device has no functions")?;
        let (library, number) = self.symbol_for_function(first).ok_or_else(|| {
            let f = self.session().and_then(|s| s.doc.get(first));
            self.no_symbol(f.map_or("", |o| seized_core::function::Function(o).definition_key()))
        })?;
        let symbol = self
            .session()
            .and_then(|s| seized_core::component::symbol(&s.doc, &library, number))
            .ok_or("The symbol is gone")?;
        let variant = self.variant_for(first, &symbol);
        self.start_tool(crate::tools::Tool::PlaceSymbol {
            library,
            number,
            variant,
            ctrl_travel: 0.0,
            first: None,
            existing: functions,
        });
        Ok(())
    }

    /// The same part's next device (FUN-027: after the last function, or Space): the
    /// functions not placed yet stay unplaced.
    pub fn insert_device_again(&mut self) -> Result<(), String> {
        let (number, variant) = self
            .inserting_device
            .clone()
            .ok_or("No device is being inserted")?;
        if self.inserting_functions {
            self.insert_device_functions(&number, &variant)?;
        } else {
            self.insert_device(&number, &variant)?;
        }
        // The next of the same devices has the trade chosen for the one before it.
        let doc = &self.session().ok_or("no project is open")?.doc;
        let answered = self.select_trade.as_ref().is_some_and(|q| {
            q.functions
                .iter()
                .filter_map(|id| doc.get(*id))
                .map(seized_core::trade::of)
                .any(|t| seized_core::trade::FLUID.contains(&t) && q.choices.contains(&t))
        });
        if answered {
            self.select_trade = None;
        }
        Ok(())
    }

    /// Shift+Tab while inserting a device (FUN-027): the function in hand takes the next
    /// representation type, one step.
    pub fn next_representation(&mut self) -> Result<(), String> {
        use seized_core::function::{REPRESENTATION_KEY, Representation};
        let Some(f) = (match &self.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.first().copied(),
            _ => None,
        }) else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let current = doc
            .get(f)
            .map(|o| seized_core::function::Function(o).representation())
            .ok_or("The function is gone")?;
        let k = Representation::ALL
            .iter()
            .position(|r| *r == current)
            .unwrap_or(0);
        let next = Representation::ALL[(k + 1) % Representation::ALL.len()];
        let label = self.i18n.tr("Representation type").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(
                &label,
                vec![seized_core::command::Change::set(
                    f,
                    REPRESENTATION_KEY,
                    seized_core::value::Value::Int(next.code()),
                )],
            )
            .map_err(|e| e.to_string())?;
        self.status = format!("{}: {}", label, self.i18n.tr(next.label()));
        Ok(())
    }

    /// N while inserting a device (FUN-027): the next function goes to the cursor, the one
    /// in hand to the end.
    pub fn next_device_function(&mut self) {
        let next = match &mut self.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } if existing.len() > 1 => {
                existing.rotate_left(1);
                existing[0]
            }
            _ => return,
        };
        if let Some(s) = self.switch_symbol_for(next) {
            let v = self.variant_for(next, &s);
            if let crate::tools::Tool::PlaceSymbol { variant, .. } = &mut self.tools.active {
                *variant = v;
            }
        }
    }
}

/// The New device dialog; true when it closes. OK generates the chosen part's device under
/// the dialog's structure: its main function unplaced, the other templates free (DEV-060).
pub fn new_device_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NewDevice) -> bool {
    crate::parts_editor::toolbar(state, ui, i, &mut d.chooser);
    ui.separator();
    crate::parts_editor::navigation(state, ui, i, &mut d.chooser);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::parts_editor::chooser_ok_cancel(ui, i, &mut d.chooser) {
        Some(true) => {
            let chosen = state.parts_chosen(&d.chooser);
            let Some(part) = chosen
                .first()
                .and_then(|id| state.parts.as_ref()?.session.doc.get(*id))
                .map(|o| {
                    let p = parts::Part(o);
                    (p.number().to_string(), p.variant().to_string())
                })
            else {
                d.error = Some(i.tr("Choose a part").to_string());
                return false;
            };
            let made = state
                .generate_device(&part.0, &part.1, &d.structure, false)
                .and_then(|functions| {
                    if let (true, Some(main)) = (d.topology, functions.first()) {
                        state.new_unplaced_target(*main)?;
                    }
                    Ok(functions)
                });
            match made {
                Ok(functions) => {
                    if d.place_3d
                        && let Err(e) = state.place_generated_3d(&functions)
                    {
                        state.status = e;
                    }
                    true
                }
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// Shows what [`AppState::device_preview`] found.
pub fn device_preview_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, p: &DevicePreview) {
    match p {
        DevicePreview::Macro(file, letter) => {
            match state.macro_preview(ui.ctx(), file, *letter) {
                Some(t) => {
                    ui.add(egui::Image::from_texture((t, egui::vec2(210.0, 148.5))));
                }
                None => {
                    ui.weak(i.tr("No preview"));
                }
            }
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            ui.small(format!("{}: {name} {letter}", i.tr("Schematic macro")));
        }
        DevicePreview::Functions { dt, functions } => {
            ui.label(format!("{}: {dt}", i.tr("Displayed DT")));
            egui::Grid::new("device_preview")
                .num_columns(2)
                .show(ui, |ui| {
                    for (symbol, label) in functions {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                        let drawn = symbol.as_ref().and_then(|(library, number)| {
                            let doc = &state.session()?.doc;
                            seized_core::component::symbol(doc, library, *number)
                        });
                        if let Some(v) = drawn.as_ref().and_then(|s| s.variants.values().next()) {
                            crate::symbol_select_ui::paint_variant(ui, ui.painter(), rect, v);
                        }
                        ui.label(label);
                        ui.end_row();
                    }
                });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::function_template as ft;
    use seized_core::value::Value;

    /// A project with a multi-line page, and a parts database with part K: a main function
    /// and one auxiliary, each with a symbol of the starter library.
    pub(crate) fn contactor(dir: &std::path::Path) -> (crate::actions::tests::Checked, ObjectId) {
        let mut s = test_state(dir);
        s.create_project(dir, "P").unwrap();
        s.create_parts_database(&dir.join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let (coil, contact) = {
            let doc = &s.session().unwrap().doc;
            let mut defs: Vec<String> = Vec::new();
            for lib in seized_core::project_symbols::libraries(doc) {
                for sym in seized_core::project_symbols::symbols(doc, lib.id).unwrap_or_default() {
                    defs.extend(sym.function.clone());
                }
            }
            let lib = seized_core::function_definitions::library();
            let find = |main: bool| {
                defs.iter()
                    .find(|d| lib.get(d).is_some_and(|x| x.main == main && !x.general))
                    .unwrap()
                    .clone()
            };
            (find(true), find(false))
        };
        let db = s.parts.as_mut().unwrap();
        let (p, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for def in [&coil, &contact] {
            let (_, c) = ft::add(&db.session.doc, p, def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
        }
        (s, page)
    }

    #[test]
    fn a_deleted_auxiliary_of_the_device_definition_returns_unplaced() {
        // FUN-030: deleting a placed auxiliary function that exists in the device
        // definition returns it as an unplaced function without its extra data.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, page) = contactor(tmp.path());
        s.insert_device("K", "").unwrap();
        let functions = match &s.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.clone(),
            _ => panic!(),
        };
        for k in 0..2 {
            s.pick_point(
                page,
                seized_geom::Point::new(60.0 + 80.0 * k as f64, 100.0),
                false,
            )
            .unwrap();
        }
        s.tools.cancel();
        let aux = functions[1];
        let text = Value::MlText(seized_core::value::MlText::single(s.lang.clone(), "extra"));
        s.set_property(&[aux], "function_text", 0, Some(text))
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [aux].into_iter().collect();
        s.delete_elements().unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(aux).expect("it returns");
        assert!(device_insert::unplaced(doc, aux));
        assert!(o.get("function_text").is_none(), "its extra data is lost");
        // NUM-020: a device existing only through its part keeps its number: a coil placed
        // next is numbered after it.
        let generated = s.generate_device("K", "", &[], false).unwrap();
        let c = s.completion();
        let doc = &s.session().unwrap().doc;
        let reserved = seized_core::device_tag::shown(doc, doc.get(generated[0]).unwrap(), &c);
        let placed = s
            .place_symbol(
                page,
                seized_geom::Point::new(400.0, 100.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let next = seized_core::device_tag::shown(doc, doc.get(placed).unwrap(), &c);
        assert_ne!(next, reserved, "{reserved} stays the part's device");
        // A placed function outside the definition is deleted as before.
        let extra = s
            .place_symbol(
                page,
                seized_geom::Point::new(300.0, 100.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [extra].into_iter().collect();
        s.delete_elements().unwrap();
        assert!(s.session().unwrap().doc.get(extra).is_none());
    }

    #[test]
    fn new_device_generates_it_unplaced_under_the_structure() {
        // FUN-027: generate in the navigator under location PT1. DEV-060 and FUN-025: by
        // default only the main template becomes an unplaced function, the other templates
        // stay free (FUN-027's example says all functions; DEV-060 states the default
        // explicitly). FUN-014: through the part chooser.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let lib = seized_core::function_definitions::library();
        let def = |main: bool| {
            lib.definitions
                .iter()
                .find(|d| {
                    !d.general
                        && !d.deprecated
                        && d.main == main
                        && d.key.contains("/coil/") == main
                        && (main || d.key.contains("/no_contact/"))
                })
                .unwrap()
                .key
                .clone()
        };
        let db = s.parts.as_mut().unwrap();
        let (p, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for d in [def(true), def(false)] {
            let (_, c) = ft::add(&db.session.doc, p, &d).unwrap();
            db.session.commit("t", vec![c]).unwrap();
        }
        let structure = vec![(Block::LocationDesignation, "PT1".to_string())];
        let d = s.new_device_dialog(structure.clone()).unwrap();
        assert!(d.chooser.choosing);
        let functions = s.generate_device("K", "", &structure, false).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            functions.len(),
            1,
            "DEV-060: the main function; the contact stays a template"
        );
        for f in &functions {
            assert!(device_insert::unplaced(doc, *f));
            assert_eq!(
                doc.get(*f).unwrap().text(Block::LocationDesignation.key()),
                "PT1"
            );
        }
        assert_eq!(pr::rows(doc, functions[0])[0].number, "K");
    }

    #[test]
    fn a_device_is_inserted_function_by_function_and_esc_leaves_the_rest_unplaced() {
        // FUN-027 acceptance: Esc after the third of five functions ends with three placed
        // and the rest unplaced. FUN-025: a required accessory comes along with the setting.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.selected_page = Some(page);
        // A coil and four contacts, with the definitions of the project's symbols.
        let symbol_defs: Vec<String> = {
            let doc = &s.session().unwrap().doc;
            let mut v: Vec<String> = Vec::new();
            for lib in seized_core::project_symbols::libraries(doc) {
                for sym in seized_core::project_symbols::symbols(doc, lib.id).unwrap_or_default() {
                    if let Some(f) = sym.function.clone()
                        && !v.contains(&f)
                    {
                        v.push(f);
                    }
                }
            }
            v
        };
        let lib = seized_core::function_definitions::library();
        let coil = symbol_defs
            .iter()
            .find(|d| lib.get(d).is_some_and(|x| x.main && !x.general))
            .expect("a main definition with a symbol")
            .clone();
        let contact = symbol_defs
            .iter()
            .find(|d| lib.get(d).is_some_and(|x| !x.main && !x.general))
            .expect("an auxiliary definition with a symbol")
            .clone();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let (p, c) = parts::new_part(&db.session.doc, root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for def in [&coil, &contact, &contact, &contact, &contact] {
            let (_, c) = ft::add(&db.session.doc, p, def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
        }
        let (cap, c) = parts::new_part(&db.session.doc, root, "CAP", "").unwrap();
        db.session.commit("cap", vec![c]).unwrap();
        db.session
            .commit(
                "acc",
                vec![Change::set(cap, ps::IS_ACCESSORY_KEY, Value::Bool(true))],
            )
            .unwrap();
        let (_, c) = ps::ACCESSORIES.add(
            &db.session.doc,
            p,
            &[
                (ps::ACC_PART_KEY, Value::Text("CAP".into())),
                (ps::ACC_REQUIRED_KEY, Value::Bool(true)),
            ],
        );
        db.session.commit("row", vec![c]).unwrap();
        s.set_setting(ACCESSORIES_SETTING, Value::Bool(true))
            .unwrap();
        s.set_setting(SELECT_ACCESSORIES_SETTING, Value::Bool(true))
            .unwrap();
        s.insert_device("K", "").unwrap();
        assert!(
            s.dialog.is_none(),
            "only a required accessory: nothing to choose"
        );
        let queue = |s: &AppState| match &s.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.clone(),
            _ => Vec::new(),
        };
        let functions = queue(&s);
        assert_eq!(functions.len(), 5);
        let main = functions[0];
        let doc = &s.session().unwrap().doc;
        let rows = pr::rows(doc, main);
        assert_eq!(
            rows.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(),
            ["K", "CAP"]
        );
        // N: the second function comes first, the main one goes last; N four more times
        // brings the main function back.
        s.next_device_function();
        assert_eq!(queue(&s)[0], functions[1]);
        for _ in 0..4 {
            s.next_device_function();
        }
        assert_eq!(queue(&s)[0], main);
        // CON-022: the Insert device options (Backspace) keep the insertion going.
        let options = crate::device_nav::PlaceDeviceDialog {
            ids: queue(&s),
            insert: s.inserting_device.clone(),
            ..Default::default()
        };
        s.place_device(&options).unwrap();
        assert_eq!(queue(&s), functions);
        assert!(s.inserting_device.is_some());
        // Shift+Tab: the function in hand takes the next representation type.
        let before = {
            let doc = &s.session().unwrap().doc;
            seized_core::function::Function(doc.get(functions[0]).unwrap()).representation()
        };
        s.next_representation().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_ne!(
            seized_core::function::Function(doc.get(functions[0]).unwrap()).representation(),
            before
        );
        // Three clicks place three functions; the symbol switches to the contact's.
        for k in 0..3 {
            s.pick_point(
                page,
                seized_geom::Point::new(60.0 + 40.0 * k as f64, 100.0),
                false,
            )
            .unwrap();
        }
        // Each placed function shows a symbol of its own definition.
        let doc = &s.session().unwrap().doc;
        for f in &functions {
            let o = doc.get(*f).unwrap();
            if device_insert::unplaced(doc, *f) {
                continue;
            }
            let sym = seized_core::component::symbol(
                doc,
                o.text(seized_core::component::LIBRARY_KEY),
                o.get(seized_core::component::NUMBER_KEY)
                    .and_then(Value::as_int)
                    .unwrap() as u32,
            )
            .unwrap();
            assert_eq!(
                sym.function.as_deref(),
                Some(seized_core::function::Function(o).definition_key())
            );
        }
        // Esc.
        s.tools.cancel();
        let doc = &s.session().unwrap().doc;
        let placed = functions
            .iter()
            .filter(|f| !device_insert::unplaced(doc, **f))
            .count();
        assert_eq!(placed, 3);
        assert_eq!(functions.len() - placed, 2, "the rest stay unplaced");
    }

    #[test]
    fn a_device_nothing_draws_is_refused_before_it_is_generated() {
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _) = contactor(tmp.path());
        let pump = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.main && d.key.contains("/pump/") && !d.deprecated)
            .unwrap();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = parts::new_part(&db.session.doc, db.root, "GP", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (_, c) = ft::add(&db.session.doc, p, &pump.key).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        let functions = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            doc.of_class(seized_core::function::CLASS).count()
        };
        let before = functions(&s);
        let e = s.insert_device("GP", "").unwrap_err();
        assert!(e.ends_with(pump.name()), "{e}");
        assert_eq!(functions(&s), before);
    }
}
