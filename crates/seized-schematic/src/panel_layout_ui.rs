//! The 2D panel layout in the editor (T7.1, T7.3, ADR-0106; spec GED-072, GED-074,
//! GED-075, GED-079, GED-081, GED-084, GED-086): drawing free mounting panels and locked
//! areas; placing parts on a panel, one or several abutting, from the parts database, turned
//! and by the handle the settings give, with the Extension and distance dialog for manual
//! input; the placement check; updating main elements and part dimensions.

use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::command::Change;
use seized_core::function::Representation;
use seized_core::identifier::DEVICE_BLOCKS;
use seized_core::object::ObjectId;
use seized_core::page::{PageRef, PageType};
use seized_core::panel_layout::{self as pl, Apply, Direction, Item, Placing};
use seized_geom::{Point, Shape};

use crate::state::AppState;

/// One part to place: number, variant and the DT of the device it belongs to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ToPlace {
    pub number: String,
    pub variant: String,
    pub tag: String,
    /// GED-086: the extension and distances entered in the Extension and distance dialog.
    pub manual: Option<pl::Footprint>,
    /// GED-081: a new device, taking the panel's structure where its DT names none.
    pub inherit: bool,
    /// The graphic of its macro, when parts are drawn by theirs (GED-072).
    pub graphic: Option<seized_core::symbol::Variant>,
}

/// The Extension and distance dialog (GED-086): asked before each placement of manual
/// input, for the part pointed to `at` on `page`, along `rail` or free.
#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    pub page: ObjectId,
    pub at: Point,
    pub rail: Option<ObjectId>,
    pub part: ToPlace,
    pub width: f64,
    pub height: f64,
    /// Distance to the neighbour on the right.
    pub horizontal: f64,
    /// Distance to the neighbour below.
    pub vertical: f64,
}

/// A placement waiting for its click (GED-076): a part, or a whole terminal strip.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Part(Box<ToPlace>),
    Strip {
        tag: String,
        footprint: pl::Footprint,
    },
}

/// Why placing rows needs the user first.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// GED-076: none of strip DT is placed: place it as a whole?
    WholeStrip(String),
    Failed(String),
}

fn parse_tag(
    syntax: &seized_core::identifier::Syntax,
    tag: &str,
) -> Result<Vec<(seized_core::identifier::Block, String)>, String> {
    if tag.trim().is_empty() {
        return Ok(Vec::new());
    }
    Ok(syntax
        .parse_tag(tag.trim(), &DEVICE_BLOCKS)
        .map_err(|e| e.to_string())?
        .blocks)
}

/// A whole terminal strip of footprint `fp` with its handle at `at`.
fn strip_body(fp: &pl::Footprint, at: Point, how: &Placing) -> pl::Body {
    pl::Body::new(*fp, how.handle.on(fp), how.angle, at)
}

/// The marks of the handle a part hangs on, here the origin, and of its insertion point at
/// `corner`, when they differ (GED-074): a cross and a small square.
fn marks(corner: Point) -> Vec<Shape> {
    const ARM: f64 = 2.0;
    if corner.approx_eq(Point::ORIGIN) {
        return Vec::new();
    }
    let line = |dx: f64, dy: f64| Shape::Line {
        a: Point::new(-dx, -dy),
        b: Point::new(dx, dy),
    };
    let half = ARM / 2.0;
    vec![
        line(ARM, ARM),
        line(ARM, -ARM),
        Shape::Rectangle {
            corner: Point::new(corner.x - half, corner.y - half),
            width: ARM,
            height: ARM,
            angle: 0.0,
        },
    ]
}

/// The placements whose parts Update main elements copies.
#[derive(Debug, Clone, PartialEq)]
pub enum PartsFrom {
    /// Placements on panel layout pages (GED-084).
    Placements(Vec<ObjectId>),
    /// The 3D placements of layout spaces (P3D-041).
    LayoutSpaces(Vec<ObjectId>),
}

impl AppState {
    /// Whether the selected page is a panel layout page: panels, locked areas and
    /// placements go there only (GED-072).
    pub fn on_panel_layout(&self) -> bool {
        self.panel_layout_page().is_some()
    }

    pub(crate) fn panel_layout_page(&self) -> Option<ObjectId> {
        let page = self.selected_page?;
        let o = self.session()?.doc.get(page)?;
        (PageRef(o).page_type() == PageType::PanelLayout).then_some(page)
    }

    /// Inserts a free mounting panel with outline `shape` on `page` (GED-075); its
    /// properties open for its DT.
    pub fn insert_mounting_panel(&mut self, page: ObjectId, shape: &Shape) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let r = shape.bounds();
        let tag = self.panel_tag(page, Point::new(r.min.x, r.max.y))?;
        let (id, changes) = pl::new_panel(doc, page, r, &tag, &c)?;
        let label = self.i18n.tr("Insert mounting panel").to_string();
        self.commit_on_page(page, label, changes)?;
        self.open_component(id);
        Ok(())
    }

    /// The DT online numbering suggests for a mounting panel at `at` of `page` (GED-080).
    fn panel_tag(
        &self,
        page: ObjectId,
        at: Point,
    ) -> Result<Vec<(seized_core::identifier::Block, String)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        seized_core::boxes::suggested_tag(doc, page, pl::MOUNTING_PANEL, "MP", at, &c)
    }

    /// Inserts a locked area with outline `shape` on `page` (GED-079).
    pub fn insert_locked_area(&mut self, page: ObjectId, shape: &Shape) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, change) = pl::new_locked_area(doc, page, shape.bounds())?;
        let label = self.i18n.tr("Insert locked area").to_string();
        self.commit_on_page(page, label, vec![change])
    }

    /// Places `parts` on the panel layout `page`, the first with its handle at `at`, the
    /// others abutting it (GED-074, GED-086). The parts come from the parts database and are
    /// copied into the project. Returns how many were placed and why the rest were not, if
    /// any were left; nothing placed is an error. A placement on a panel it does not belong
    /// to is kept, and its message shown (GED-081).
    pub fn place_parts_on_panel(
        &mut self,
        page: ObjectId,
        at: Point,
        parts: &[ToPlace],
        how: &Placing,
    ) -> Result<(usize, Option<String>), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let items = self.panel_items(parts)?;
        let (ids, placed, stop) =
            pl::place_multiple(doc, page, at, &items, how, &self.completion());
        if ids.is_empty() {
            return Err(stop.unwrap_or_else(|| "Nothing to place".into()));
        }
        self.commit_placed(page, &ids, placed, parts)?;
        Ok((ids.len(), stop))
    }

    /// The items placing `parts` makes, each part the project's copy, else the parts
    /// database's.
    fn panel_items(&self, parts: &[ToPlace]) -> Result<Vec<Item<'_>>, String> {
        let syntax = self.completion().syntax.clone();
        let macro_size = Apply::from_settings(&self.settings) == Apply::Macro;
        parts
            .iter()
            .map(|p| {
                let part = self
                    .master_part(&p.number, &p.variant)
                    .ok_or_else(|| format!("Part {} is not in the parts database", p.number))?;
                Ok(Item {
                    manual: p.manual,
                    inherit: p.inherit,
                    graphic: p.graphic.clone(),
                    macro_size,
                    ..Item::new(part, parse_tag(&syntax, &p.tag)?)
                })
            })
            .collect()
    }

    /// Commits what placed `ids` for `parts`, the parts new to the project copied into it.
    fn commit_placed(
        &mut self,
        page: ObjectId,
        ids: &[ObjectId],
        placed: Vec<Change>,
        parts: &[ToPlace],
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut wanted: Vec<(String, String)> = Vec::new();
        for p in parts {
            let part = (p.number.clone(), p.variant.clone());
            if !wanted.contains(&part)
                && seized_core::part_reference::stored(doc, &p.number, &p.variant).is_none()
            {
                wanted.push(part);
            }
        }
        let mut changes = match &self.parts {
            Some(central) if !wanted.is_empty() => {
                seized_core::part_reference::store_parts(doc, &central.session.doc, &wanted)?
            }
            _ => Vec::new(),
        };
        changes.extend(placed);
        let label = self.i18n.tr("Place on mounting panel").to_string();
        self.commit_on_page(page, label, changes)?;
        self.report_locations(ids);
        Ok(())
    }

    /// GED-081: the message of the first of `ids` placed on a panel it does not belong to,
    /// as the project's check scheme gives it; none when the scheme leaves that check out.
    fn report_locations(&mut self, ids: &[ObjectId]) {
        use seized_core::check;
        let Some(rule) = check::rule(check::numbers::PLACEMENT_WRONG_PANEL) else {
            return;
        };
        let scheme = self.check_scheme();
        let values = self
            .check_schemes
            .get(&scheme)
            .map(|s| s.values.clone())
            .unwrap_or_default();
        let setting = check::settings_of(&values, rule);
        if setting.check_type == check::CheckType::No {
            return;
        }
        let Some(s) = self.session() else { return };
        let completion = self.completion();
        let found = rule.check(&check::CheckContext {
            doc: &s.doc,
            completion: &completion,
            settings: &self.settings,
            pages: None,
            objects: None,
        });
        let issue = found
            .iter()
            .find(|f| f.object.is_some_and(|o| ids.contains(&o)));
        if let Some(issue) = issue {
            let text = check::render(self.i18n.tr(rule.text()), &issue.args);
            let category = self
                .i18n
                .tr(seized_core::format::Choice::name(setting.category))
                .to_string();
            self.status = format!("{category}: {text}");
        }
    }

    /// The 2D graphic of part `part` for the panel layout (GED-072): its graphical macro's
    /// preset variant, else that macro's variant for panel layouts, else its schematic
    /// macro's; none when neither draws anything in 2D.
    pub(crate) fn part_graphic(
        &mut self,
        number: &str,
        variant: &str,
    ) -> Option<seized_core::symbol::Variant> {
        let part = self.master_part(number, variant)?;
        let graphical =
            seized_core::part_macro::graphical(part).map(|m| (self.macro_location(&m), true));
        let schematic = self.macro_of_part(part).map(|m| (m, false));
        for ((file, preset), graphical) in graphical.into_iter().chain(schematic) {
            let Ok(variants) = seized_store::macro_file::variants(&file) else {
                continue;
            };
            let code = Representation::PanelLayout.code();
            let letter = preset
                .filter(|l| graphical && variants.iter().any(|v| v.letter == *l))
                .or_else(|| {
                    variants
                        .iter()
                        .find(|v| v.representation == Some(code))
                        .map(|v| v.letter)
                });
            if let Some(v) = letter.and_then(|l| self.macro_drawing(&file, l).ok()) {
                return Some(v);
            }
        }
        None
    }

    /// Gives `parts` the graphics of their macros when the settings draw parts by them;
    /// mounting panels always (GED-074).
    fn draw_parts<'a>(&mut self, parts: impl IntoIterator<Item = &'a mut ToPlace>) {
        let macros = Apply::from_settings(&self.settings).draws_macro();
        let mut known = std::collections::HashMap::new();
        for p in parts {
            if !macros && !self.is_panel_part(p) {
                continue;
            }
            p.graphic = known
                .entry((p.number.clone(), p.variant.clone()))
                .or_insert_with(|| self.part_graphic(&p.number, &p.variant))
                .clone();
        }
    }

    /// What hangs on the cursor while parts are placed: the next one, about its handle.
    pub(crate) fn panel_outline(&self) -> Vec<Shape> {
        let crate::tools::Tool::PlacePart { queue, rail } = &self.tools.active else {
            return Vec::new();
        };
        if *rail == Some(None) {
            return Vec::new();
        }
        let how = self.panel_placing();
        match queue.first() {
            Some(Pending::Part(p)) => self
                .panel_items(std::slice::from_ref(&**p))
                .and_then(|items| {
                    let graphic = p.graphic.as_ref();
                    let body = if pl::is_panel_part(items[0].part) {
                        // A panel hangs by its lower left corner.
                        pl::panel_body(items[0].part, graphic, Point::ORIGIN)?
                    } else {
                        items[0].body(Point::ORIGIN, &how)?
                    };
                    let mut shapes = pl::outline_of(&body, graphic);
                    if self.settings.bool("user.graphics.show_insertion_points") {
                        shapes.extend(marks(body.corner));
                    }
                    Ok(shapes)
                })
                .unwrap_or_default(),
            Some(Pending::Strip { footprint, .. }) => {
                vec![strip_body(footprint, Point::ORIGIN, &how).shape()]
            }
            None => Vec::new(),
        }
    }

    /// While parts are placed: `p` of `page` from the lower left corner of the mounting panel
    /// it lies on (GED-074).
    pub(crate) fn position_on_panel(&self, page: ObjectId, p: Point) -> Option<Point> {
        if !matches!(self.tools.active, crate::tools::Tool::PlacePart { .. }) {
            return None;
        }
        let doc = &self.session()?.doc;
        doc.children(page)
            .filter(|o| pl::is_panel(o))
            .filter_map(|o| Some(seized_core::graphics::shape_of(o)?.bounds()))
            .find(|r| (r.min.x..=r.max.x).contains(&p.x) && (r.min.y..=r.max.y).contains(&p.y))
            .map(|r| Point::new(p.x - r.min.x, p.y - r.min.y))
    }

    /// The placing defaults of the user settings (GED-086).
    pub fn panel_placing(&self) -> Placing {
        Placing::from_settings(&self.settings)
    }

    /// Starts placing `queue` one per click (GED-076), along a rail picked first with
    /// `rail` (GED-078).
    pub fn start_placing_parts(&mut self, mut queue: Vec<Pending>, rail: bool) {
        if queue.is_empty() {
            return;
        }
        self.draw_parts(queue.iter_mut().filter_map(|p| match p {
            Pending::Part(p) => Some(&mut **p),
            Pending::Strip { .. } => None,
        }));
        // GED-074: a mounting panel is its macro, else its part's dimensions if the user
        // wants them; without either it cannot be placed.
        let bare: Vec<&ToPlace> = queue
            .iter()
            .filter_map(|p| match p {
                Pending::Part(p) => Some(&**p),
                Pending::Strip { .. } => None,
            })
            .filter(|p| p.graphic.is_none() && self.is_panel_part(p))
            .collect();
        if let Some(p) = bare.iter().find(|p| {
            self.master_part(&p.number, &p.variant)
                .and_then(pl::Footprint::of_part)
                .is_none()
        }) {
            self.status = format!(
                "Mounting panel {} has no macro, and no width and height: it cannot be placed",
                p.number
            );
        } else if bare.is_empty() {
            self.hang_parts(queue, rail);
        } else {
            self.panel_layout_nav.panel_dimensions = Some((queue, rail));
        }
    }

    /// Hangs the first of `queue` on the cursor.
    pub(crate) fn hang_parts(&mut self, queue: Vec<Pending>, rail: bool) {
        self.start_tool(crate::tools::Tool::PlacePart {
            queue,
            rail: rail.then_some(None),
        });
    }

    fn is_panel_part(&self, p: &ToPlace) -> bool {
        self.master_part(&p.number, &p.variant)
            .is_some_and(pl::is_panel_part)
    }

    /// A click of the placing tool on `page` (GED-076, GED-078): picks the rail first when
    /// one is wanted, else places the next pending part with its handle there, or at the
    /// rail's next free section near it.
    pub(crate) fn place_part_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Result<(), String> {
        let crate::tools::Tool::PlacePart { queue, rail } = &self.tools.active else {
            return Ok(());
        };
        let (queue, rail) = (queue.clone(), *rail);
        let Some(next) = queue.first().cloned() else {
            self.tools.cancel();
            return Ok(());
        };
        if rail == Some(None) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let picked = self
                .page_content(page)
                .and_then(|c| c.hit(p, tol).map(|h| h.id))
                .filter(|id| {
                    doc.get(*id)
                        .and_then(seized_core::graphics::shape_of)
                        .and_then(pl::rail_runs)
                        .is_some()
                })
                .ok_or("Pick a line, polyline, polygon, rectangle or spline")?;
            if let crate::tools::Tool::PlacePart { rail, .. } = &mut self.tools.active {
                *rail = Some(Some(picked));
            }
            return Ok(());
        }
        let rail = rail.flatten();
        match &next {
            // GED-086: manual input asks the extension and distances first.
            Pending::Part(part)
                if part.manual.is_none() && Apply::from_settings(&self.settings).is_manual() =>
            {
                // Defaults from master data where it has them.
                let fp = self
                    .master_part(&part.number, &part.variant)
                    .and_then(pl::Footprint::of_part)
                    .unwrap_or_default();
                self.panel_layout_nav.extension = Some(Extension {
                    page,
                    at: p,
                    rail,
                    part: (**part).clone(),
                    width: fp.width,
                    height: fp.height,
                    horizontal: fp.right,
                    vertical: fp.below,
                });
                return Ok(());
            }
            Pending::Part(part) => self.place_part_at(page, p, rail, part)?,
            Pending::Strip { tag, footprint } => {
                let how = self.panel_placing();
                let body = match rail {
                    Some(r) => self.on_rail(page, r, p, footprint, &how)?,
                    None => strip_body(footprint, p, &how),
                };
                let doc = &self.session().ok_or("no project is open")?.doc;
                let c = self.completion();
                let (id, changes) =
                    pl::place_strip(doc, page, &body, &parse_tag(&c.syntax, tag)?, &c)?;
                self.commit_placed(page, &[id], changes, &[])?;
            }
        }
        self.next_pending();
        Ok(())
    }

    /// Where footprint `fp` goes on rail element `rail` when the user points at `p`
    /// (GED-078).
    fn on_rail(
        &self,
        page: ObjectId,
        rail: ObjectId,
        p: Point,
        fp: &pl::Footprint,
        how: &Placing,
    ) -> Result<pl::Body, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let shape = doc
            .get(rail)
            .and_then(seized_core::graphics::shape_of)
            .ok_or("The rail is gone")?;
        pl::rail_position(doc, page, shape, p, fp, how.angle)
    }

    /// Places `part` with its handle at `p`, or on `rail` near it. A mounting panel's part
    /// becomes a panel with its lower left corner there (GED-074, GED-075).
    fn place_part_at(
        &mut self,
        page: ObjectId,
        p: Point,
        rail: Option<ObjectId>,
        part: &ToPlace,
    ) -> Result<(), String> {
        let how = self.panel_placing();
        let parts = std::slice::from_ref(part);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let mut item = self.panel_items(parts)?.remove(0);
        if pl::is_panel_part(item.part) {
            let graphic = part.graphic.as_ref();
            if item.tag.is_empty() {
                item.tag = self.panel_tag(page, p)?;
            }
            let (id, changes) =
                pl::new_panel_of_part(doc, page, p, item.part, graphic, &item.tag, &c)?;
            self.commit_placed(page, &[id], changes, parts)?;
            self.open_component(id);
            return Ok(());
        }
        item.rail = rail;
        let body = match rail {
            Some(rail) => self.on_rail(page, rail, p, &item.footprint()?, &how)?,
            None => item.body(p, &how)?,
        };
        let (id, changes) = pl::place_body(doc, page, &item, &body, &c)?;
        self.commit_placed(page, &[id], changes, parts)?;
        // GED-077: a new device's tag and other properties are given at once.
        if part.inherit {
            self.open_component(id);
        }
        Ok(())
    }

    /// The placing tool's queue after a placement: the next part, or the tool ends.
    fn next_pending(&mut self) {
        if let crate::tools::Tool::PlacePart { queue, .. } = &mut self.tools.active {
            if !queue.is_empty() {
                queue.remove(0);
            }
            if queue.is_empty() {
                self.tools.cancel();
            }
        }
    }

    /// OK of the Extension and distance dialog (GED-086): places its part with the entered
    /// extension and distances, then goes on with the queue.
    pub fn confirm_extension(&mut self) -> Result<(), String> {
        let e = self
            .panel_layout_nav
            .extension
            .clone()
            .ok_or("No placement waits for its extension")?;
        if e.width <= 0.0 || e.height <= 0.0 {
            return Err("Enter a width and a height greater than 0".into());
        }
        if e.horizontal < 0.0 || e.vertical < 0.0 {
            return Err("Distances are 0 or more".into());
        }
        let part = ToPlace {
            manual: Some(pl::Footprint {
                width: e.width,
                height: e.height,
                right: e.horizontal,
                below: e.vertical,
                ..pl::Footprint::default()
            }),
            ..e.part.clone()
        };
        self.place_part_at(e.page, e.at, e.rail, &part)?;
        self.panel_layout_nav.extension = None;
        self.next_pending();
        Ok(())
    }

    /// Cancel of the Extension and distance dialog: the part is not placed, and the
    /// placing ends.
    pub fn cancel_extension(&mut self) {
        self.panel_layout_nav.extension = None;
        if matches!(self.tools.active, crate::tools::Tool::PlacePart { .. }) {
            self.tools.cancel();
        }
    }

    /// The master data of part `t`: the project's copy, else the parts database's.
    pub(crate) fn master_part(
        &self,
        number: &str,
        variant: &str,
    ) -> Option<&seized_core::object::Object> {
        let doc = &self.session()?.doc;
        seized_core::part_reference::stored(doc, number, variant).or_else(|| {
            self.parts
                .as_ref()
                .and_then(|db| seized_core::parts::find(&db.session.doc, number, variant))
        })
    }

    /// Update main elements (GED-084, P3D-041) from placements `from`: asks first, as the main
    /// functions' parts are replaced.
    pub fn ask_update_main_elements(&mut self, from: PartsFrom) {
        self.panel_layout_nav.confirm_main_elements = Some(from);
    }

    /// GED-084 Update main elements, confirmed: each device's main function takes the
    /// parts of its placements.
    pub fn update_main_elements(&mut self, from: &PartsFrom) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = match from {
            PartsFrom::Placements(ids) => pl::update_main_elements(doc, &self.completion(), ids)?,
            PartsFrom::LayoutSpaces(ids) => seized_core::devices3d::update_main_elements(doc, ids)?,
        };
        if changes.is_empty() {
            return Err("No selected device has a main function".into());
        }
        let label = self.i18n.tr("Update main elements").to_string();
        self.commit_project(label, changes)
    }

    /// GED-084 Update part dimensions: queues every part whose master dimensions changed,
    /// each asked in turn; none changed is said so.
    pub fn start_dimension_update(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        // Master data: the parts database, else the project's copy.
        let updates = pl::dimension_updates(doc, |n, v| {
            central
                .and_then(|c| seized_core::parts::find(c, n, v))
                .or_else(|| seized_core::part_reference::stored(doc, n, v))
        });
        if updates.is_empty() {
            return Err("The placements have their parts' dimensions".into());
        }
        self.panel_layout_nav.dimension_updates = updates;
        Ok(())
    }

    /// The answer to the first queued dimension update: accepted, its values are written
    /// into its placements.
    pub fn answer_dimension_update(&mut self, accept: bool) -> Result<(), String> {
        if self.panel_layout_nav.dimension_updates.is_empty() {
            return Ok(());
        }
        let u = self.panel_layout_nav.dimension_updates.remove(0);
        if !accept {
            return Ok(());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pl::apply_dimensions(doc, &u);
        let label = self.i18n.tr("Update part dimensions").to_string();
        self.commit_project(label, changes)
    }

    /// Commits `changes` to the project as one undoable step.
    pub(crate) fn commit_project(
        &mut self,
        label: String,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// What placing navigator rows `rows` queues (GED-076): one placement per unplaced part.
    /// A row of a terminal strip none of which is placed asks, through `whole_strip`,
    /// whether the strip goes as a whole: `None` leaves the question open (the result is
    /// then `Err(Ask)`); yes places one strip as wide as its terminals' parts together.
    pub fn pending_for(
        &self,
        rows: &[pl::PartRow],
        whole_strip: Option<bool>,
    ) -> Result<Vec<Pending>, Ask> {
        let Some(s) = self.session() else {
            return Ok(Vec::new());
        };
        let doc = &s.doc;
        let c = self.completion();
        let mut out = Vec::new();
        let mut strips_done: Vec<String> = Vec::new();
        for r in rows {
            let strip = seized_core::terminal::strip_of(doc, r.function, &c)
                .filter(|st| !st.terminals.is_empty());
            if let Some(st) = strip {
                let all = pl::part_rows(doc, &c);
                let of_strip: Vec<&pl::PartRow> = all
                    .iter()
                    .filter(|x| st.terminals.contains(&x.function))
                    .collect();
                if of_strip.iter().all(|x| x.placed == 0) {
                    match whole_strip {
                        None => return Err(Ask::WholeStrip(r.dt.clone())),
                        Some(true) => {
                            if strips_done.contains(&r.dt) {
                                continue;
                            }
                            strips_done.push(r.dt.clone());
                            // In strip order, one part per terminal.
                            let parts: Vec<&seized_core::object::Object> = st
                                .terminals
                                .iter()
                                .filter_map(|t| of_strip.iter().find(|x| x.function == *t))
                                .filter_map(|x| {
                                    seized_core::part_reference::stored(doc, &x.number, &x.variant)
                                })
                                .collect();
                            let Some(footprint) = pl::strip_footprint(&parts) else {
                                return Err(Ask::Failed(format!(
                                    "A terminal part of {} has no width and height",
                                    r.dt
                                )));
                            };
                            out.push(Pending::Strip {
                                tag: r.dt.clone(),
                                footprint,
                            });
                            continue;
                        }
                        Some(false) => {}
                    }
                }
            }
            for _ in 0..r.unplaced() {
                out.push(Pending::Part(Box::new(ToPlace {
                    number: r.number.clone(),
                    variant: r.variant.clone(),
                    tag: r.dt.clone(),
                    ..ToPlace::default()
                })));
            }
        }
        Ok(out)
    }

    /// PlacePartsOnPanel: `Parts` is `number[/variant]=DT` entries separated by `;`.
    fn place_parts_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let invalid = |m: &str| ActionError::InvalidArgument(m.into());
        let page = self.panel_layout_page().ok_or_else(|| {
            ActionError::Failed("The selected page is no panel layout page".into())
        })?;
        let coord = |k: &str| -> Result<f64, ActionError> {
            c.get(k)
                .unwrap_or("0")
                .trim()
                .parse()
                .map_err(|_| invalid(&format!("{k} is a number")))
        };
        let at = Point::new(coord("X")?, coord("Y")?);
        let mut how = self.panel_placing();
        match c.get("Direction").unwrap_or_default() {
            "vertical" => how.direction = Direction::Vertical,
            "horizontal" => how.direction = Direction::Horizontal,
            _ => {}
        }
        let mut parts: Vec<ToPlace> = c
            .get("Parts")
            .unwrap_or_default()
            .split(';')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(|e| {
                let (part, tag) = e.split_once('=').unwrap_or((e, ""));
                let (number, variant) = part.split_once('/').unwrap_or((part, ""));
                ToPlace {
                    number: number.trim().into(),
                    variant: variant.trim().into(),
                    tag: tag.trim().into(),
                    ..ToPlace::default()
                }
            })
            .collect();
        if parts.is_empty() {
            return Err(invalid("Parts is needed"));
        }
        self.draw_parts(&mut parts);
        let (placed, stop) = self
            .place_parts_on_panel(page, at, &parts, &how)
            .map_err(ActionError::Failed)?;
        c.set("Placed", placed.to_string());
        if let Some(stop) = stop {
            c.set("Stopped", stop);
        }
        Ok(())
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const PARAMS: &[Param] = &[
        Param::required(
            "Parts",
            "The parts, number[/variant]=DT, separated by semicolons",
        ),
        Param::optional("X", "Where the first part's handle goes, mm", "0"),
        Param::optional("Y", "Where the first part's handle goes, mm", "0"),
        Param::optional(
            "Direction",
            "horizontal or vertical; empty: the 2D panel layout setting",
            "",
        ),
    ];
    r.register(
        seized_core::action::ActionDef::new(
            "PlacePartsOnPanel",
            "Place on mounting panel",
            "Place parts on the selected panel layout page's mounting panel, each next one abutting the previous",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.place_parts_action(c),
    );
    // GED-082…084: the navigator's commands for what is selected in the editor.
    for (id, name, tip, run) in [
        (
            "edit.update_main_elements",
            "Update main elements",
            "Give the main functions of the selected part placements' devices the parts of their placements",
            (|s| {
                let ids = s.selected_placements();
                if ids.is_empty() {
                    return Err("Select part placements first".into());
                }
                s.ask_update_main_elements(PartsFrom::Placements(ids));
                Ok(())
            }) as fn(&mut AppState) -> Result<(), String>,
        ),
        (
            "edit.legend_items",
            "Edit legend item…",
            "Order and number the legend items of the selected mounting panel",
            AppState::edit_selected_legend,
        ),
        (
            "insert.window_legends",
            "Generate window legends",
            "Place the legend of each mounting panel of the page, one after the other",
            AppState::start_window_legends,
        ),
    ] {
        r.register(
            seized_core::action::ActionDef::new(id, name, tip),
            move |s: &mut AppState, _| run(s).map_err(crate::action_params::failed),
        );
        r.enabled_when(id, |s| s.can_edit() && s.on_panel_layout());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::value::Value;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x0, y0),
            width: x1 - x0,
            height: y1 - y0,
            angle: 0.0,
        }
    }

    #[test]
    fn panels_locked_areas_and_placements_on_a_panel_layout_page() {
        // GED-072, GED-074, GED-075, GED-079 acceptance in the editor.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        assert!(s.on_panel_layout());
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        let panel = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| pl::is_panel(o))
            .unwrap()
            .id;
        s.dialog = None;
        s.insert_locked_area(page, &rect(200.0, 0.0, 300.0, 300.0))
            .unwrap();
        // A part of 45 × 80 mm in the parts database.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (id, c) = seized_core::parts::new_part(&db.session.doc, db.root, "ACME.K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for (k, v) in [
            (seized_core::part_data::WIDTH_KEY, 45.0),
            (seized_core::part_data::HEIGHT_KEY, 80.0),
        ] {
            db.session
                .commit(
                    "d",
                    vec![seized_core::command::Change::set(id, k, Value::Dec(v))],
                )
                .unwrap();
        }
        let mut c = ActionContext::from([
            (
                "Parts",
                "ACME.K=-K1;ACME.K=-K2;ACME.K=-K3;ACME.K=-K4;ACME.K=-K5",
            ),
            ("X", "10"),
            ("Y", "100"),
        ]);
        s.run_action(Some(Channel::Script), "PlacePartsOnPanel", &mut c)
            .unwrap();
        // 45 mm each from 10: four fit before the locked area at 200.
        assert_eq!(c.get("Placed"), Some("4"));
        assert!(c.get("Stopped").unwrap().contains("locked area"));
        let doc = &s.session().unwrap().doc;
        let placements: Vec<_> = doc.children(page).filter(|o| pl::is_placement(o)).collect();
        assert_eq!(placements.len(), 4);
        assert!(seized_core::part_reference::stored(doc, "ACME.K", "").is_some());
        assert!(doc.get(panel).is_some());
        // Outside a panel: refused.
        let mut c = ActionContext::from([("Parts", "ACME.K=-K9"), ("X", "500"), ("Y", "100")]);
        assert!(
            s.run_action(Some(Channel::Script), "PlacePartsOnPanel", &mut c)
                .is_err()
        );
    }

    #[test]
    fn placement_checks_manual_input_and_dimension_updates() {
        // GED-081, GED-084, GED-086 acceptance in the editor.
        use seized_core::command::Change;
        use seized_core::identifier::Block;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 0.0, 400.0, 300.0))
            .unwrap();
        s.dialog = None;
        let panel = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| pl::is_panel(o))
            .unwrap()
            .id;
        let blocks = [
            (Block::FunctionDesignation, "A1"),
            (Block::LocationDesignation, "O1"),
            (Block::Device, "MP1"),
        ];
        let set: Vec<Change> = blocks
            .iter()
            .map(|(b, v)| Change::set(panel, b.key(), Value::Text((*v).into())))
            .collect();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("t", set)
            .unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) =
            seized_core::parts::new_part(&db.session.doc, db.root, "ACME.K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let dims = |w: f64| {
            vec![
                Change::set(part, seized_core::part_data::WIDTH_KEY, Value::Dec(w)),
                Change::set(part, seized_core::part_data::HEIGHT_KEY, Value::Dec(80.0)),
            ]
        };
        db.session.commit("d", dims(45.0)).unwrap();
        // GED-081: a device of location O2 on the panel of O1 gives the error message.
        let mut c = ActionContext::from([("Parts", "ACME.K==A1+O2-K1"), ("X", "10"), ("Y", "100")]);
        s.run_action(Some(Channel::Script), "PlacePartsOnPanel", &mut c)
            .unwrap();
        assert!(
            s.status.starts_with("Error: ") && s.status.contains("does not belong"),
            "{}",
            s.status
        );
        s.status.clear();
        let mut c =
            ActionContext::from([("Parts", "ACME.K==A1+O1-K2"), ("X", "100"), ("Y", "100")]);
        s.run_action(Some(Channel::Script), "PlacePartsOnPanel", &mut c)
            .unwrap();
        assert!(s.status.is_empty(), "{}", s.status);
        // GED-086: manual input shows the dialog before each placement.
        s.settings
            .set(pl::APPLY_SETTING, Value::Text("manual".into()))
            .unwrap();
        let one = |dt: &str| {
            Pending::Part(Box::new(ToPlace {
                number: "ACME.K".into(),
                tag: dt.into(),
                ..ToPlace::default()
            }))
        };
        s.start_placing_parts(vec![one("=A1+O1-K3"), one("=A1+O1-K4")], false);
        let count = |s: &AppState| {
            s.session()
                .unwrap()
                .doc
                .children(page)
                .filter(|o| pl::is_placement(o))
                .count()
        };
        s.place_part_pick(page, Point::new(200.0, 100.0), 1.0)
            .unwrap();
        assert_eq!(count(&s), 2, "nothing placed before the dialog");
        let e = s.panel_layout_nav.extension.as_mut().unwrap();
        assert_eq!(e.width, 45.0, "the master data's as default");
        e.width = 30.0;
        s.confirm_extension().unwrap();
        assert_eq!(count(&s), 3);
        s.place_part_pick(page, Point::new(300.0, 100.0), 1.0)
            .unwrap();
        assert!(s.panel_layout_nav.extension.is_some(), "asked again");
        s.cancel_extension();
        assert!(!matches!(
            s.tools.active,
            crate::tools::Tool::PlacePart { .. }
        ));
        // GED-084: a part width changed in master data changes the placements after the
        // update; the manual one stays.
        let db = s.parts.as_mut().unwrap();
        db.session.commit("d", dims(60.0)).unwrap();
        s.start_dimension_update().unwrap();
        assert_eq!(s.panel_layout_nav.dimension_updates.len(), 1);
        assert_eq!(s.panel_layout_nav.dimension_updates[0].placements.len(), 2);
        s.answer_dimension_update(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let mut widths: Vec<f64> = doc
            .children(page)
            .filter(|o| pl::is_placement(o))
            .map(|o| pl::Body::of(o).unwrap().footprint.width)
            .collect();
        widths.sort_by(f64::total_cmp);
        assert_eq!(widths, [30.0, 60.0, 60.0]);
        assert!(
            s.start_dimension_update().is_err(),
            "nothing left to update"
        );
    }
}
