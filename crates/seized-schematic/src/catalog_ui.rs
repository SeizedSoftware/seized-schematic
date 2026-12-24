//! The parts catalog portal in the desktop client (T9.13, ADR-0151; spec CLD-041 … CLD-050):
//! search with the portal query and filters in pages, the detail view, the download list,
//! importing with the import types, inserting macros, commercial data as CSV, feedback and part
//! requests.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::catalog;
use seized_core::cloud::{
    Answers, CatalogFilters, CatalogPage, CatalogPart, CatalogSearch, DataType, Feedback, Narrowed,
    PartRequest, PortalAccess, Selector, SelectorWay,
};
use seized_core::parts_exchange::{Behaviour, Imported};

use crate::cloud_ui::{Connection, WorkDir, load_connection};
use crate::i18n::I18n;
use crate::state::AppState;

impl AppState {
    /// What the signed-in member may use of the portal (CLD-041); none without a connection.
    pub fn portal_access(&self, c: &Connection) -> Result<PortalAccess, String> {
        self.cloud_client(c)?.portal_access()
    }

    /// Imports catalog parts `ids` into the parts database (CLD-046) with `behaviour` and the
    /// protected-fields scheme `scheme`, through the parts package import.
    pub fn catalog_import(
        &mut self,
        c: &Connection,
        ids: &[String],
        behaviour: Behaviour,
        scheme: &str,
    ) -> Result<Imported, String> {
        let client = self.cloud_client(c)?;
        let work = WorkDir::new()?;
        let mut files = Vec::new();
        for (k, id) in ids.iter().enumerate() {
            let f = work.path().join(format!("part-{k}.xml"));
            client.catalog_package(id, &f)?;
            files.push(f);
        }
        self.import_parts(&files, None, behaviour, scheme, "", false)
    }

    /// Insert part (CLD-046): the part imported as [`AppState::catalog_import`] does and put on
    /// the cursor, with the catalog's macro where it has one.
    pub fn catalog_insert_part(
        &mut self,
        c: &Connection,
        part: &CatalogPart,
        behaviour: Behaviour,
        scheme: &str,
    ) -> Result<(), String> {
        if self.selected_page.is_none() {
            return Err("Open the page the part goes on".into());
        }
        self.catalog_import(c, std::slice::from_ref(&part.id), behaviour, scheme)?;
        if catalog::offers_macro(part) {
            let file = self.fetch_catalog_macro(c, part)?;
            return self.insert_part_macro(&file, None, &part.number, &part.variant);
        }
        self.insert_device(&part.number, &part.variant)
    }

    /// Where downloaded catalog macros are kept: they are placed from there.
    fn catalog_macro_dir(&self) -> PathBuf {
        self.config
            .root
            .join("cloud")
            .join("catalog")
            .join("macros")
    }

    /// Insert macro (CLD-047): the part's logic macro downloaded and placed; refused for parts
    /// without one.
    pub fn catalog_insert_macro(
        &mut self,
        c: &Connection,
        part: &CatalogPart,
    ) -> Result<(), String> {
        let path = self.fetch_catalog_macro(c, part)?;
        self.insert_macro_from(path)
    }

    /// The part's logic macro, downloaded.
    fn fetch_catalog_macro(&self, c: &Connection, part: &CatalogPart) -> Result<PathBuf, String> {
        if !catalog::offers_macro(part) {
            return Err(format!("{} has no logic macro", part.number));
        }
        let dir = self.catalog_macro_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let safe: String = part
            .number
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || "-_.".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let path = dir.join(format!(
            "{safe}.{}",
            seized_core::macros::Kind::Window.extension()
        ));
        self.cloud_client(c)?.catalog_macro(&part.id, &path)?;
        Ok(path)
    }

    /// Commercial data of `parts` written as CSV to `to` (CLD-048).
    pub fn catalog_csv(&self, parts: &[CatalogPart], to: &Path) -> Result<(), String> {
        std::fs::write(to, catalog::commercial_csv(parts))
            .map_err(|e| format!("{}: {e}", to.display()))
    }
}

/// Whether the parts catalog portal is offered in part selection (PART-002, PART-034).
pub const SHOW_PORTAL_SETTING: &str = "user.parts.show_portal";

impl AppState {
    /// Signed in with portal access (DEV-012, CLD-041), as [`AppState::check_services`] found it:
    /// the icons must not reach the network while drawing.
    fn portal_available(&self) -> bool {
        self.portal_allowed == Some(true) && load_connection(&self.config.root).is_some()
    }

    /// Whether parts pre-filtering is active (PART-034).
    pub fn prefiltering(&self) -> bool {
        let name = self.settings.text(crate::parts_editor::PREFILTER_SETTING);
        !name.is_empty() && self.parts_filter.schemes.get(&name).is_some()
    }

    /// Whether the insert center's home view shows the portal icon (DEV-012): signed in, shown
    /// by the scheme, and no parts pre-filtering.
    pub fn insert_center_portal_icon(&self) -> bool {
        self.portal_available() && self.center_scheme().show_portal && !self.prefiltering()
    }

    /// Whether part selection shows the portal icon (PART-034): signed in, the display option
    /// on, and modification allowed during selection.
    pub fn part_selection_portal_icon(&self) -> bool {
        self.portal_available()
            && self.settings.bool(SHOW_PORTAL_SETTING)
            && self.settings.bool("user.parts.modify_during_selection")
    }

    /// Opens the portal on a search for `text`, sent as typed (DEV-012, PART-007: the insert
    /// center's operators, wildcards and properties mean nothing there). Returns the hits.
    pub fn open_portal_search(&mut self, text: &str) -> Result<usize, String> {
        let d = self.portal_on(text)?;
        let total = d.page.total;
        self.portal_dialog = Some(d);
        Ok(total)
    }

    /// Opens the insert center's own portal window on a search for `text` (DEV-012): the one
    /// opened from the ribbon stays as it is.
    pub fn open_center_portal(&mut self, text: &str) -> Result<(), String> {
        self.center_portal = Some(self.portal_on(text)?);
        Ok(())
    }

    /// The portal window on a search for `text`.
    fn portal_on(&self, text: &str) -> Result<PortalDialog, String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        let client = self.cloud_client(&c)?;
        let search = CatalogSearch {
            query: text.trim().to_string(),
            ..Default::default()
        };
        let page = client.search_catalog(&search)?;
        Ok(PortalDialog {
            empty: page.total == 0,
            search,
            page,
            ..PortalDialog::opened(&client)?
        })
    }

    /// The portal's hits for `text`, without opening it (DEV-012: the count in the insert
    /// center's results).
    pub fn portal_hits(&self, text: &str) -> Result<usize, String> {
        let c = load_connection(&self.config.root)
            .ok_or("Connect to the data management server first")?;
        Ok(self
            .cloud_client(&c)?
            .search_catalog(&CatalogSearch {
                query: text.trim().to_string(),
                page_size: 1,
                ..Default::default()
            })?
            .total)
    }
}

/// The portal window (CLD-041).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PortalDialog {
    pub search: CatalogSearch,
    pub page: CatalogPage,
    /// Rows chosen, by id.
    pub chosen: BTreeSet<String>,
    pub list: Vec<CatalogPart>,
    pub detail: Option<CatalogPart>,
    pub behaviour: Behaviour,
    /// The protected-fields scheme for imports.
    pub scheme: String,
    pub feedback: Option<(CatalogPart, Feedback)>,
    pub request: Option<PartRequest>,
    pub message: Option<String>,
    /// The last search found nothing (CLD-050: a request is offered).
    pub empty: bool,
    /// What the filters offer (CLD-042).
    pub filters: CatalogFilters,
    /// The manufacturers' selection aids and configurators (CLD-043).
    pub selectors: Vec<Selector>,
    /// The selection aid in use, whose parts the list shows.
    pub guide: Option<Guide>,
    /// A configurator was opened: what it found is in the download list when the user is back.
    pub away: bool,
}

/// A selection aid in use (CLD-043).
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    pub selector: Selector,
    pub answers: Answers,
    pub state: Narrowed,
}

impl PortalDialog {
    /// The window with what it needs from the server.
    fn opened(client: &seized_cloud::Client) -> Result<PortalDialog, String> {
        Ok(PortalDialog {
            list: client.download_list()?,
            filters: client.catalog_filters()?,
            selectors: client.catalog_selectors()?,
            ..PortalDialog::default()
        })
    }

    /// Select all (CLD-045): the rows of the page shown.
    pub fn select_all(&mut self) {
        self.chosen = self.page.rows.iter().map(|p| p.id.clone()).collect();
    }
}

/// A request from the window, run after it is drawn.
#[derive(Debug, Clone, PartialEq)]
enum Ask {
    Search,
    Page(usize),
    Detail(CatalogPart),
    AddToList(Vec<String>),
    RemoveFromList(String),
    Import(Vec<String>),
    InsertPart(CatalogPart),
    /// Selection aid by its place in the list; none ends it.
    Guide(Option<usize>),
    Narrow(usize),
    ReadList,
    InsertMacro(CatalogPart),
    Csv(Vec<CatalogPart>),
    SendFeedback,
    SendRequest,
}

fn row_ui(ui: &mut egui::Ui, i: &I18n, d: &mut PortalDialog, p: &CatalogPart, asks: &mut Vec<Ask>) {
    let mut on = d.chosen.contains(&p.id);
    if ui.checkbox(&mut on, "").changed() {
        if on {
            d.chosen.insert(p.id.clone());
        } else {
            d.chosen.remove(&p.id);
        }
    }
    if ui.link(&p.number).clicked() {
        asks.push(Ask::Detail(p.clone()));
    }
    ui.label(&p.type_number);
    ui.label(&p.manufacturer);
    ui.label(&p.designation);
    ui.horizontal(|ui| {
        if ui.small_button(i.tr("Import")).clicked() {
            asks.push(Ask::Import(vec![p.id.clone()]));
        }
        if ui
            .small_button(i.tr("Insert part"))
            .on_hover_text(i.tr("Import the part and place it on the page"))
            .clicked()
        {
            asks.push(Ask::InsertPart(p.clone()));
        }
        if catalog::offers_macro(p) && ui.small_button(i.tr("Insert macro")).clicked() {
            asks.push(Ask::InsertMacro(p.clone()));
        }
        if ui.small_button(i.tr("Add to download list")).clicked() {
            asks.push(Ask::AddToList(vec![p.id.clone()]));
        }
        if ui.small_button(i.tr("Feedback…")).clicked() {
            let feedback = Feedback {
                kind: catalog::FEEDBACK_KINDS[0].into(),
                ..Default::default()
            };
            d.feedback = Some((p.clone(), feedback));
        }
        if let Some(url) = &p.data_sheet {
            ui.hyperlink_to(i.tr("Data sheet"), url);
        }
    });
    ui.end_row();
}

/// The portal windows: the ribbon's and the insert center's (DEV-012).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    if let Some(d) = state.portal_dialog.take() {
        state.portal_dialog = portal(state, ctx, d, false);
    }
    if let Some(d) = state.center_portal.take() {
        state.center_portal = portal(state, ctx, d, true);
    }
}

/// A combo box of `values` with an entry for all; what is typed nowhere cannot be wrong.
fn filter_box(ui: &mut egui::Ui, i: &I18n, label: &str, chosen: &mut String, values: &[String]) {
    ui.label(i.tr(label));
    let shown = if chosen.is_empty() {
        i.tr("All").to_string()
    } else {
        chosen.clone()
    };
    egui::ComboBox::from_id_salt(label)
        .selected_text(shown)
        .width(260.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, String::new(), i.tr("All"));
            for v in values {
                ui.selectable_value(chosen, v.clone(), v);
            }
        });
    ui.end_row();
}

/// The manufacturers' selection aids and configurators (CLD-043).
fn selectors(ui: &mut egui::Ui, i: &I18n, d: &mut PortalDialog, server: &str, asks: &mut Vec<Ask>) {
    if d.selectors.is_empty() {
        ui.label(i.tr("There are none."));
    }
    // What is configured: the part chosen last, else nothing (the configurator asks).
    let part = d.detail.as_ref().map_or("", |p| p.number.as_str());
    for (k, s) in d.selectors.iter().enumerate() {
        let name = format!("{} {}", s.manufacturer, s.name);
        match &s.way {
            SelectorWay::Guide(_) => {
                if ui.button(name).on_hover_text(&s.description).clicked() {
                    asks.push(Ask::Guide(Some(k)));
                }
            }
            SelectorWay::Configurator(url) => {
                let hint = if part.is_empty() {
                    i.tr("Opens the manufacturer's configurator in the browser")
                        .to_string()
                } else {
                    format!(
                        "{} {part}",
                        i.tr("Opens the manufacturer's configurator in the browser with")
                    )
                };
                if ui.button(format!("{name} ↗")).on_hover_text(hint).clicked() {
                    let back = format!("{server}/catalog/#configured=");
                    let to = catalog::configurator_address(url, part, &back);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(to));
                    d.away = true;
                }
            }
        }
    }
    let Some(g) = d.guide.as_mut() else {
        return;
    };
    ui.separator();
    ui.strong(&g.selector.name);
    let mut changed = false;
    egui::Grid::new("portal_guide").show(ui, |ui| {
        for q in &g.state.questions {
            let answer = g.answers.values.entry(q.property.clone()).or_default();
            let before = answer.clone();
            filter_box(ui, i, &q.name, answer, &q.values);
            changed |= *answer != before;
        }
    });
    if changed {
        asks.push(Ask::Narrow(0));
    }
    if ui.button(i.tr("End the selection")).clicked() {
        asks.push(Ask::Guide(None));
    }
}

/// One portal window; gives it back while it stays open.
fn portal(
    state: &mut AppState,
    ctx: &egui::Context,
    mut d: PortalDialog,
    center: bool,
) -> Option<PortalDialog> {
    let server = load_connection(&state.config.root)
        .map(|c| c.url.trim_end_matches('/').to_string())
        .unwrap_or_default();
    let i = state.i18n.clone();
    let mut open = true;
    let mut asks = Vec::new();
    // Back from a configurator, the download list has what it found.
    if d.away && ctx.input(|k| k.events.contains(&egui::Event::WindowFocused(true))) {
        d.away = false;
        asks.push(Ask::ReadList);
    }
    let (id, title) = if center {
        (
            "center_catalog_portal",
            i.tr("Parts catalog portal of the insert center"),
        )
    } else {
        ("catalog_portal", i.tr("Parts catalog portal"))
    };
    let window = egui::Id::unique(id);
    crate::help::name_dialog(ctx, window, "catalog_portal");
    egui::Window::new(title)
        .id(window)
        .open(&mut open)
        .default_size([900.0, 560.0])
        // NEWS-031: small enough to stay beside the page, whatever the display's scale is.
        .min_size([240.0, 160.0])
        .scroll([true, true])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut d.search.query)
                        .hint_text(i.tr("Part number, type number, text; +must -not \"phrase\""))
                        .desired_width(360.0),
                );
                if ui.button(i.tr("Search")).clicked()
                    || (r.lost_focus() && ui.input(|k| k.key_pressed(egui::Key::Enter)))
                {
                    asks.push(Ask::Search);
                }
                crate::assistant_ui::button(state, ui);
            });
            egui::CollapsingHeader::new(i.tr("Filter")).show(ui, |ui| {
                egui::Grid::new("portal_filter").show(ui, |ui| {
                    let (f, s) = (&d.filters, &mut d.search);
                    for (label, chosen, values) in [
                        ("Manufacturer", &mut s.manufacturer, &f.manufacturers),
                        ("Product group", &mut s.product_group, &f.product_groups),
                        ("Manufacturer catalog", &mut s.catalog, &f.catalogs),
                        ("Standard classification", &mut s.class, &f.classes),
                    ] {
                        filter_box(ui, &i, label, chosen, values);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for t in DataType::ALL {
                        let mut on = d.search.data_types.contains(&t);
                        if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                            if on {
                                d.search.data_types.push(t);
                            } else {
                                d.search.data_types.retain(|x| *x != t);
                            }
                        }
                    }
                });
                ui.checkbox(
                    &mut d.search.conformant_only,
                    i.tr("Open data standard only"),
                );
            });
            egui::CollapsingHeader::new(i.tr("Selectors"))
                .open(d.guide.is_some().then_some(true))
                .show(ui, |ui| selectors(ui, &i, &mut d, &server, &mut asks));
            if let Some(m) = &d.message {
                ui.label(m);
            }
            if d.empty && d.request.is_none() && ui.button(i.tr("Request this part…")).clicked() {
                // CLD-050: the search's term filled in.
                d.request = Some(catalog::request_from_search(&d.search.query));
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("{} {}", d.page.total, i.tr("parts")));
                if ui.button(i.tr("Select all")).clicked() {
                    d.select_all();
                }
                let chosen: Vec<String> = d.chosen.iter().cloned().collect();
                if ui
                    .add_enabled(
                        !chosen.is_empty(),
                        egui::Button::new(i.tr("Add to download list")),
                    )
                    .clicked()
                {
                    asks.push(Ask::AddToList(chosen));
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("portal_rows")
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("portal_rows").striped(true).show(ui, |ui| {
                        for p in d.page.rows.clone() {
                            row_ui(ui, &i, &mut d, &p, &mut asks);
                        }
                    });
                });
            let size = if d.search.page_size == 0 {
                20
            } else {
                d.search.page_size
            };
            let pages = d.page.total.div_ceil(size).max(1);
            ui.horizontal(|ui| {
                if d.search.page > 0 && ui.button("<").clicked() {
                    asks.push(Ask::Page(d.search.page - 1));
                }
                ui.label(format!("{}/{pages}", d.search.page + 1));
                if d.search.page + 1 < pages && ui.button(">").clicked() {
                    asks.push(Ask::Page(d.search.page + 1));
                }
            });
            ui.separator();
            egui::CollapsingHeader::new(format!("{} ({})", i.tr("Download list"), d.list.len()))
                .show(ui, |ui| {
                    for p in d.list.clone() {
                        ui.horizontal(|ui| {
                            if ui.link(&p.number).clicked() {
                                asks.push(Ask::Detail(p.clone()));
                            }
                            ui.label(&p.type_number);
                            if ui.small_button("✖").clicked() {
                                asks.push(Ask::RemoveFromList(p.id.clone()));
                            }
                        });
                    }
                    if ui.button(i.tr("Read again")).clicked() {
                        asks.push(Ask::ReadList);
                    }
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("portal_behaviour")
                            .selected_text(i.tr(d.behaviour.label()))
                            .show_ui(ui, |ui| {
                                for b in Behaviour::ALL {
                                    ui.selectable_value(&mut d.behaviour, b, i.tr(b.label()));
                                }
                            });
                        let ids: Vec<String> = d.list.iter().map(|p| p.id.clone()).collect();
                        if ui
                            .add_enabled(!ids.is_empty(), egui::Button::new(i.tr("Import")))
                            .clicked()
                        {
                            asks.push(Ask::Import(ids));
                        }
                        if ui
                            .add_enabled(
                                !d.list.is_empty(),
                                egui::Button::new(i.tr("Commercial data (CSV)…")),
                            )
                            .clicked()
                        {
                            asks.push(Ask::Csv(d.list.clone()));
                        }
                    });
                });
            if let Some(p) = d.detail.clone() {
                ui.separator();
                ui.heading(format!("{} ({})", p.number, p.variant));
                // CLD-044 AC: not offered for parts without graphics.
                if catalog::offers_viewer(&p)
                    && ui
                        .button(i.tr("Show the 2D and 3D graphics"))
                        .on_hover_text(i.tr("Opens the part in the browser"))
                        .clicked()
                {
                    let to = format!("{server}/catalog/#tab=parts&part={}", p.id);
                    ui.ctx().open_url(egui::OpenUrl::new_tab(to));
                }
                egui::Grid::new("portal_detail").show(ui, |ui| {
                    for (k, v) in [
                        ("Manufacturer", &p.manufacturer),
                        ("Type number", &p.type_number),
                        ("Order number", &p.order_number),
                        ("Product group", &p.product_group),
                        ("Designation", &p.designation),
                    ] {
                        ui.label(i.tr(k));
                        ui.label(v);
                        ui.end_row();
                    }
                });
                if !p.accessories.is_empty() {
                    ui.label(format!(
                        "{}: {}",
                        i.tr("Accessories"),
                        p.accessories.join(", ")
                    ));
                }
                if p.conformant {
                    ui.label(i.tr("Follows the open data standard"));
                }
            }
        });
    dialogs(ctx, &i, &mut d, center, &mut asks);
    for a in asks {
        if let Err(e) = run(state, &mut d, a) {
            d.message = Some(e);
        }
    }
    open.then_some(d)
}

/// The feedback and request dialogs (CLD-049, CLD-050).
fn dialogs(ctx: &egui::Context, i: &I18n, d: &mut PortalDialog, center: bool, asks: &mut Vec<Ask>) {
    if let Some((p, f)) = d.feedback.as_mut() {
        let mut keep = true;
        let id = egui::Id::unique(if center {
            "center_catalog_feedback"
        } else {
            "catalog_feedback"
        });
        crate::help::name_dialog(ctx, id, "catalog_feedback");
        egui::Window::new(format!("{} {}", i.tr("Feedback on"), p.number))
            .id(id)
            .open(&mut keep)
            .show(ctx, |ui| {
                egui::ComboBox::from_label(i.tr("Kind of feedback"))
                    .selected_text(i.tr(&f.kind))
                    .show_ui(ui, |ui| {
                        for k in catalog::FEEDBACK_KINDS {
                            ui.selectable_value(&mut f.kind, k.to_string(), i.tr(k));
                        }
                    });
                ui.add(crate::widgets::multiline(&mut f.text));
                ui.checkbox(&mut f.consent, i.tr("I agree to the data protection terms"));
                // CLD-049 AC: Submit stays off until consent is given.
                if ui
                    .add_enabled(catalog::can_submit(f), egui::Button::new(i.tr("Submit")))
                    .clicked()
                {
                    asks.push(Ask::SendFeedback);
                }
            });
        if !keep {
            d.feedback = None;
        }
    }
    if let Some(r) = d.request.as_mut() {
        let mut keep = true;
        let id = egui::Id::unique(if center {
            "center_catalog_request"
        } else {
            "catalog_request"
        });
        crate::help::name_dialog(ctx, id, "catalog_request");
        egui::Window::new(i.tr("Request a part"))
            .id(id)
            .open(&mut keep)
            .show(ctx, |ui| {
                egui::Grid::new("portal_request").show(ui, |ui| {
                    for (k, v) in [
                        ("Manufacturer *", &mut r.manufacturer),
                        ("Part number", &mut r.part_number),
                        ("Type number", &mut r.type_number),
                        ("Order number", &mut r.order_number),
                    ] {
                        ui.label(i.tr(k));
                        ui.text_edit_singleline(v);
                        ui.end_row();
                    }
                });
                ui.add(crate::widgets::multiline(&mut r.text));
                ui.checkbox(
                    &mut r.consent,
                    i.tr("Forward my contact data to the manufacturer"),
                );
                if ui
                    .add_enabled(r.consent, egui::Button::new(i.tr("Submit")))
                    .clicked()
                {
                    asks.push(Ask::SendRequest);
                }
            });
        if !keep {
            d.request = None;
        }
    }
}

fn run(state: &mut AppState, d: &mut PortalDialog, a: Ask) -> Result<(), String> {
    let c =
        load_connection(&state.config.root).ok_or("Connect to the data management server first")?;
    let client = state.cloud_client(&c)?;
    let i = state.i18n.clone();
    match a {
        Ask::Guide(None) => {
            d.guide = None;
            return run(state, d, Ask::Search);
        }
        Ask::Guide(Some(k)) => {
            if let Some(selector) = d.selectors.get(k).cloned() {
                d.guide = Some(Guide {
                    selector,
                    answers: Answers::default(),
                    state: Narrowed::default(),
                });
            }
            return run(state, d, Ask::Narrow(0));
        }
        Ask::Page(n) if d.guide.is_some() => return run(state, d, Ask::Narrow(n)),
        Ask::Narrow(page) => {
            if let Some(g) = d.guide.as_mut() {
                g.answers.page = page;
                g.answers.values.retain(|_, v| !v.is_empty());
                g.state = client.narrow_catalog(&g.selector.id, &g.answers)?;
                d.page = CatalogPage {
                    total: g.state.total,
                    rows: g.state.rows.clone(),
                };
                d.search.page = page;
                d.search.page_size = 0;
                d.chosen.clear();
                d.empty = false;
            }
        }
        Ask::ReadList => d.list = client.download_list()?,
        Ask::InsertPart(p) => {
            state.catalog_insert_part(&c, &p, d.behaviour, &d.scheme.clone())?;
        }
        Ask::Search | Ask::Page(_) => {
            d.guide = None;
            if let Ask::Page(n) = a {
                d.search.page = n;
            } else {
                d.search.page = 0;
            }
            d.page = client.search_catalog(&d.search)?;
            d.chosen.clear();
            d.empty = d.page.total == 0 && !d.search.query.trim().is_empty();
            d.message = None;
        }
        Ask::Detail(p) => d.detail = Some(client.catalog_part(&p.id)?),
        Ask::AddToList(ids) => {
            let mut all: Vec<String> = d.list.iter().map(|p| p.id.clone()).collect();
            for id in ids {
                if !all.contains(&id) {
                    all.push(id);
                }
            }
            client.set_download_list(&all)?;
            d.list = client.download_list()?;
        }
        Ask::RemoveFromList(id) => {
            let all: Vec<String> = d
                .list
                .iter()
                .map(|p| p.id.clone())
                .filter(|x| *x != id)
                .collect();
            client.set_download_list(&all)?;
            d.list = client.download_list()?;
        }
        Ask::Import(ids) => {
            let out = state.catalog_import(&c, &ids, d.behaviour, &d.scheme.clone())?;
            d.message = Some(format!(
                "{} {}, {} {}, {} {}",
                out.added,
                i.tr("added"),
                out.updated,
                i.tr("updated"),
                out.skipped,
                i.tr("left as they were")
            ));
        }
        Ask::InsertMacro(p) => state.catalog_insert_macro(&c, &p)?,
        Ask::Csv(parts) => {
            if let Some(to) = state.picker.save_file(
                &state.projects_dir,
                "parts.csv",
                crate::picker::FileKind::Csv,
            ) {
                state.catalog_csv(&parts, &to)?;
                d.message = Some(format!("{} {}", i.tr("Saved"), to.display()));
            }
        }
        Ask::SendFeedback => {
            if let Some((p, f)) = d.feedback.take() {
                client.send_feedback(&p.id, &f)?;
                d.message = Some(i.tr("Feedback sent").to_string());
            }
        }
        Ask::SendRequest => {
            if let Some(r) = d.request.take() {
                client.request_part(&r)?;
                d.message = Some(i.tr("Part requested").to_string());
            }
        }
    }
    Ok(())
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "parts.catalog",
            "Parts catalog portal…",
            "Search manufacturers' parts and import them, place their macros or request missing ones",
        ),
        |s: &mut AppState, _| {
            let c = load_connection(&s.config.root).ok_or_else(|| {
                ActionError::Failed("Connect to the data management server first".into())
            })?;
            // CLD-041: without the portal role there is no portal.
            let allowed = s.portal_access(&c).map_err(ActionError::Failed)?.portal;
            s.portal_allowed = Some(allowed);
            if !allowed {
                return Err(ActionError::Failed(
                    "Your account has no access to the parts catalog portal".into(),
                ));
            }
            let d = s
                .cloud_client(&c)
                .and_then(|client| PortalDialog::opened(&client))
                .map_err(ActionError::Failed)?;
            s.portal_dialog = Some(d);
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::cloud::Transport;
    use seized_core::command::{Change, Session};
    use seized_core::object::Document;
    use seized_core::parts;
    use seized_core::parts_exchange::{self, LengthUnit};
    use seized_core::props::PropertyRegistry;
    use seized_core::value::Value;

    fn package(rows: &[(&str, &str)]) -> String {
        let mut doc = Document::new();
        let root = parts::new_database("ACME");
        let root_id = root.id;
        doc.insert(root);
        let mut s = Session::new(doc, PropertyRegistry::standard());
        let mut ids = Vec::new();
        for (number, type_number) in rows {
            let (id, insert) = parts::new_part(&s.doc, root_id, number, "1").unwrap();
            s.commit("part", vec![insert]).unwrap();
            s.commit(
                "type",
                vec![Change::set(
                    id,
                    "part.type_number",
                    Value::Text(type_number.to_string()),
                )],
            )
            .unwrap();
            ids.push(id);
        }
        seized_store::parts_xml::to_xml(&parts_exchange::export(
            &s.doc,
            &ids,
            false,
            LengthUnit::Mm,
        ))
    }

    #[test]
    fn imports_keep_or_update_existing_parts_by_the_import_type() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        seized_server::load_catalog(
            &data,
            &package(&[("ACME.V1", "CATALOG-1"), ("ACME.V2", "CATALOG-2")]),
            &[],
            None,
        )
        .unwrap();
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        s.create_parts_database(&tmp.path().join("Local.spdb"))
            .unwrap();
        {
            let db = s.parts_database().unwrap();
            let (id, insert) = parts::new_part(&db.session.doc, db.root, "ACME.V1", "1").unwrap();
            db.session.commit("part", vec![insert]).unwrap();
            db.session
                .commit(
                    "type",
                    vec![Change::set(
                        id,
                        "part.type_number",
                        Value::Text("LOCAL".into()),
                    )],
                )
                .unwrap();
        }
        let client = s.cloud_client(&conn).unwrap();
        let ids: Vec<String> = client
            .search_catalog(&CatalogSearch::default())
            .unwrap()
            .rows
            .into_iter()
            .map(|p| p.id)
            .collect();
        // CLD-046 AC: "Add new only" leaves existing part data untouched.
        let out = s
            .catalog_import(&conn, &ids, Behaviour::AddNew, "")
            .unwrap();
        assert_eq!(out.added, 1);
        let type_of = |s: &mut AppState, n: &str| {
            let db = s.parts_database().unwrap();
            parts::find(&db.session.doc, n, "1")
                .unwrap()
                .text("part.type_number")
                .to_string()
        };
        assert_eq!(type_of(&mut s, "ACME.V1"), "LOCAL");
        assert_eq!(type_of(&mut s, "ACME.V2"), "CATALOG-2");
        // Updating takes the catalog's data.
        s.catalog_import(&conn, &ids, Behaviour::UpdateExisting, "")
            .unwrap();
        assert_eq!(type_of(&mut s, "ACME.V1"), "CATALOG-1");
        // CLD-047 AC: a part without a macro has no Insert macro.
        let part = client.catalog_part(&ids[0]).unwrap();
        assert!(s.catalog_insert_macro(&conn, &part).is_err());
        // CLD-048: commercial data as CSV.
        let csv = tmp.path().join("parts.csv");
        let parts_ = client
            .search_catalog(&CatalogSearch::default())
            .unwrap()
            .rows;
        s.catalog_csv(&parts_, &csv).unwrap();
        assert_eq!(std::fs::read_to_string(&csv).unwrap().lines().count(), 3);
        // CLD-045: select all takes the shown page.
        let mut d = PortalDialog {
            page: client
                .search_catalog(&CatalogSearch {
                    page_size: 1,
                    ..Default::default()
                })
                .unwrap(),
            ..Default::default()
        };
        d.select_all();
        assert_eq!(d.chosen.len(), 1);
        // The portal opens for a member with access.
        s.run_action(
            Some(seized_core::action::Channel::CommandLine),
            "parts.catalog",
            &mut seized_core::action::ActionContext::new(),
        )
        .unwrap();
        assert!(s.portal_dialog.is_some());
    }

    #[test]
    fn the_portal_icons_follow_sign_in_options_and_pre_filtering() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        seized_server::load_catalog(&data, &package(&[("ACME.V1", "CATALOG-1")]), &[], None)
            .unwrap();
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(server.clone());
        // Not signed in: no icon anywhere.
        s.check_services();
        while s.poll_services() {}
        assert!(!s.insert_center_portal_icon() && !s.part_selection_portal_icon());
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        s.check_services();
        while s.poll_services() {}
        assert!(s.insert_center_portal_icon());
        // PART-034: part selection also needs modification during selection.
        s.set_setting("user.parts.modify_during_selection", Value::Bool(false))
            .unwrap();
        assert!(!s.part_selection_portal_icon());
        s.set_setting("user.parts.modify_during_selection", Value::Bool(true))
            .unwrap();
        assert!(s.part_selection_portal_icon());
        // DEV-012 AC: with pre-filtering on, the portal icon is absent.
        s.parts_filter
            .schemes
            .create(
                "Current",
                "",
                seized_core::scheme::SchemeOrigin::User,
                Default::default(),
            )
            .unwrap();
        s.set_setting(
            crate::parts_editor::PREFILTER_SETTING,
            Value::Text("Current".into()),
        )
        .unwrap();
        assert!(s.prefiltering());
        assert!(!s.insert_center_portal_icon());
        s.set_setting(
            crate::parts_editor::PREFILTER_SETTING,
            Value::Text(String::new()),
        )
        .unwrap();
        // DEV-012: the insert center's search reports the portal's hits.
        s.insert_center.find = "ACME.V1".into();
        s.run_insert_center_search();
        assert_eq!(s.insert_center.portal_hits, Some(1));
        // PART-007 AC: a part number missing here sends Find on to the portal.
        s.create_parts_database(&tmp.path().join("Local.spdb"))
            .unwrap();
        let mut ed = crate::parts_editor::PartsEditor::default();
        assert_eq!(s.parts_find(&mut ed, "ACME.V1").unwrap(), Some(1));
        let d = s.portal_dialog.as_ref().unwrap();
        assert_eq!(d.search.query, "ACME.V1");
        assert_eq!(d.page.total, 1);
    }

    #[test]
    fn a_part_goes_from_the_catalog_onto_the_cursor() {
        // CLD-046: insert part imports the part and puts the catalog's macro on the cursor.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let macros = tmp.path().join("delivered");
        crate::delivered_content::install(&crate::delivered_content::Target {
            macros: macros.clone(),
            templates: tmp.path().join("templates"),
            parts: tmp.path().join("samples.spdb"),
        })
        .unwrap();
        let file = crate::config_files_ui::files_below(&macros)
            .unwrap()
            .into_iter()
            .map(|(_, file)| file)
            .find(|f| f.extension().is_some_and(|e| e == "sschwm"))
            .expect("a delivered window macro");
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        seized_server::load_catalog(
            &data,
            &package(&[("ACME.V1", "9 bar"), ("ACME.V2", "10 bar")]),
            &[seized_server::CatalogExtra {
                number: "ACME.V1".into(),
                variant: "1".into(),
                macro_file: Some(file.clone()),
                ..Default::default()
            }],
            None,
        )
        .unwrap();
        s.cloud_transport = Some(Arc::new(seized_server::InProcess::new(&data).unwrap()));
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        s.create_parts_database(&tmp.path().join("Local.spdb"))
            .unwrap();
        s.open_center_portal("ACME.V1").unwrap();
        assert!(s.portal_dialog.is_none(), "DEV-012: a window of its own");
        let mut d = s.center_portal.take().unwrap();
        let part = d.page.rows[0].clone();
        let e = run(&mut s, &mut d, Ask::InsertPart(part.clone())).unwrap_err();
        assert!(e.contains("page"), "{e}");
        s.create_project(tmp.path(), "Plant").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        run(&mut s, &mut d, Ask::InsertPart(part)).unwrap();
        let on_cursor = s.inserting.as_ref().unwrap();
        assert_eq!(on_cursor.part, Some(("ACME.V1".into(), "1".into())));
        let db = s.parts_database().unwrap();
        assert!(parts::find(&db.session.doc, "ACME.V1", "1").is_some());
        // CLD-042: what the portal draws of the macro.
        let form = s.macro_form(&[file]).unwrap();
        assert!(!form.pages.is_empty());
        assert!(form.pages.iter().all(|p| p.svg.contains(" points=\"")));
    }

    #[test]
    fn a_selection_aid_fills_the_portals_list() {
        use seized_core::cloud::Criterion;
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let xml = package(&[("ACME.V1", "9 bar"), ("ACME.V2", "10 bar")])
            .replace(" type_number=", " manufacturer=\"ACME\" type_number=");
        seized_server::load_catalog(&data, &xml, &[], None).unwrap();
        let guide = Selector {
            id: "valves".into(),
            manufacturer: "ACME".into(),
            name: "Valves".into(),
            description: String::new(),
            way: SelectorWay::Guide(vec![Criterion {
                name: "Pressure".into(),
                property: "part.type_number".into(),
            }]),
        };
        seized_server::load_selectors(&data, &[guide]).unwrap();
        let mut s = test_state(tmp.path());
        s.cloud_transport = Some(Arc::new(seized_server::InProcess::new(&data).unwrap()));
        let conn = Connection {
            url: "https://cloud.example.com".into(),
            token,
        };
        crate::cloud_ui::save_connection(&s.config.root, &conn).unwrap();
        s.open_portal_search("").unwrap();
        let mut d = s.portal_dialog.take().unwrap();
        run(&mut s, &mut d, Ask::Guide(Some(0))).unwrap();
        assert_eq!(d.page.total, 2);
        let g = d.guide.as_mut().unwrap();
        assert_eq!(g.state.questions[0].values, ["9 bar", "10 bar"]);
        g.answers
            .values
            .insert("part.type_number".into(), "10 bar".into());
        run(&mut s, &mut d, Ask::Narrow(0)).unwrap();
        assert_eq!(d.page.rows[0].number, "ACME.V2");
        run(&mut s, &mut d, Ask::Guide(None)).unwrap();
        assert!(d.guide.is_none() && d.page.total == 2);
    }
}
