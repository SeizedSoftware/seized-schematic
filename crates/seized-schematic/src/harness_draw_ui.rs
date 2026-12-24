//! Drawing wires and bundles in harness 3D documents (T10.8, ADR-0156; spec HWS-001,
//! HWS-002, HWS-022 … HWS-024, HPRJ-035, HPRJ-036, HPRJ-093): the drawing window with its
//! start and end pins (members of grouped pins chosen from the list are virtual pins),
//! points by click or typed coordinates, Backspace, Finish (Enter or right-click), Escape,
//! the space bar repeating the last command with its interpolation, and the path
//! properties: interpolation, bending radii, a bundle's diameters and colour, a wire's
//! per-end data with its user-defined flag.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_levels::{self as lv, Level};
use seized_core::harness_library::ItemType;
use seized_core::harness_paths::{self as hpa, Draft, End, EndField, EndSide, PathKind};
use seized_core::harness_trays as ct;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::value::Value;
use seized_geom::harness_path::Interpolation;

use crate::harness_place_ui::Source;
use crate::harness_visibility_ui::Look;
use crate::state::AppState;

/// The drawing in progress.
#[derive(Debug, Clone)]
pub struct Drawing {
    pub draft: Draft,
    /// A wire's or cable's part number and variant in the library.
    pub part: (String, String),
    /// Where that part is read from.
    pub from: Source,
    /// Place an empty cable: its wires latent (HWS-006).
    pub empty: bool,
    /// A surface protection of that part along the points, not a path (HWS-028).
    pub protection: bool,
    /// The pin picker: the placement and its pin.
    pub placement: Option<ObjectId>,
    pub pin: Option<ObjectId>,
    /// Typed coordinates, read as Cartesian or polar, absolute or relative (HPRJ-038).
    pub typed: [String; 3],
    pub coords: seized_core::harness_workdesk::Coords,
    pub measure: seized_core::harness_workdesk::Measure,
    pub message: Option<String>,
    /// The cable whose levels are being connected, one end after the other (HWS-003).
    pub levels: Option<Levels>,
    /// A cable tray's dimensions and placement mode (HWS-026).
    pub tray: ct::Tray,
    pub mode: ct::Mode,
    /// The next point levels the curve out: the one before it was a vertical one.
    pub levelling: bool,
    /// How far off the faces it is clicked on the path runs, mm (HWS-028).
    pub offset: f64,
    /// The angle of the next segment to the one before it, when it is held to one.
    pub angle: Option<f64>,
    /// The object the cable carries at its end B is placed first (HWS-004).
    pub second_first: bool,
    /// The next click places the other object: the cable goes straight there.
    pub last: bool,
}

/// The levels of a cable just placed on their way to pins of their own (HWS-003).
#[derive(Debug, Clone, PartialEq)]
pub struct Levels {
    pub cable: ObjectId,
    /// The end the points belong to now.
    pub now: Level,
    /// Those left where the level above them ends.
    left: Vec<Level>,
}

impl Drawing {
    /// Takes the last point back. Where a cable's level starts is no point of its own.
    fn backspace(&mut self) {
        if self.levels.is_none() || !self.draft.points.is_empty() {
            self.draft.backspace();
        }
    }
}

fn length(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

impl AppState {
    /// Starts drawing a path of `kind` in the open 3D document, with the interpolation the
    /// kind used last (HWS-022).
    pub fn start_harness_path(&mut self, kind: PathKind) -> Result<(), String> {
        self.required_harness_document()?;
        self.harness_clicks_anew();
        let (from, part) = self.harness_part_in_hand(kind);
        self.harness_drawing = Some(Drawing {
            draft: self.harness_remembered.start(kind),
            from,
            part,
            empty: false,
            protection: false,
            placement: None,
            pin: None,
            typed: ["0".into(), "0".into(), "0".into()],
            coords: Default::default(),
            measure: Default::default(),
            message: None,
            levels: None,
            tray: ct::Tray {
                up: self.harness_up(),
                ..Default::default()
            },
            mode: Default::default(),
            levelling: false,
            offset: 0.0,
            angle: None,
            second_first: false,
            last: false,
        });
        Ok(())
    }

    /// The up direction of trays and ducts placed now, from the settings (HWS-026, HWS-027).
    fn harness_up(&self) -> [f64; 3] {
        use seized_core::harness_prefs as prefs;
        if self.settings.text(prefs::UP_AXIS_SETTING) == "y" {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        }
    }

    /// The part chosen in the part navigator, when paths of `kind` are made of such parts.
    fn harness_part_in_hand(&self, kind: PathKind) -> (Source, (String, String)) {
        let chosen = || {
            let nav = self.harness_navigator.as_ref()?;
            let (number, variant) = nav.chosen.clone()?;
            let source = self.harness_part_source(nav.from).ok()?;
            let part = seized_core::parts::find(source, &number, &variant)?;
            let t = seized_core::harness_library::item_type(part)?;
            let fits = match kind {
                PathKind::Wire => t == ItemType::Wire,
                PathKind::Cable => matches!(
                    t,
                    ItemType::Cable | ItemType::PrefabricatedCable | ItemType::RibbonCable
                ),
                PathKind::Duct => t == ItemType::CableDuct,
                _ => false,
            };
            fits.then_some((nav.from, (number, variant)))
        };
        chosen().unwrap_or_default()
    }

    /// Places the surface protection chosen in the part navigator by points (HWS-028,
    /// HPRJ-090): along the bundles between them, or with a bundle of its own.
    pub fn start_harness_protection(&mut self) -> Result<(), String> {
        let part = self.store_navigator_part()?;
        let doc = self.project_doc()?;
        let stored = seized_core::part_reference::stored(doc, &part.0, &part.1)
            .and_then(seized_core::harness_library::item_type);
        if !stored.is_some_and(seized_core::harness_protection::is_protection) {
            return Err(format!("{} is no surface protection", part.0));
        }
        self.start_harness_path(PathKind::Bundle)?;
        if let Some(d) = &mut self.harness_drawing {
            d.protection = true;
            d.part = part;
        }
        Ok(())
    }

    /// Typed values `v` as the next point (HPRJ-038): Cartesian or polar, absolute or from
    /// the previous point; polar points in a workdesk land on its radial grid around their
    /// centre (the previous point, or the origin when absolute).
    pub fn harness_path_typed(&mut self, v: [f64; 3]) -> Result<(), String> {
        use seized_core::harness_workdesk::{self as wd, Coords, Measure};
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let d = self
            .harness_drawing
            .as_ref()
            .ok_or("Nothing is being drawn")?;
        let start = d.draft.start.and_then(|e| hpa::end_position(doc, e));
        let previous = d.draft.points.last().copied().or(start);
        let mut v = v;
        if d.coords == Coords::Polar && wd::is_workdesk(doc, document) {
            let grid = wd::radial(doc, document);
            let spacing = grid.spacing(start.unwrap_or([0.0; 3]), previous.unwrap_or([0.0; 3]));
            (v[0], v[1]) = grid.snap(v[0], v[1], spacing);
        }
        let measure = if previous.is_some() {
            d.measure
        } else {
            Measure::Absolute
        };
        let at = wd::typed_point(previous, d.coords, measure, v);
        self.harness_path_point(at)
    }

    /// A point clicked or typed: the start of a bundle, else the next control point; a
    /// cable tray's held to its placement mode (HWS-026).
    pub fn harness_path_point(&mut self, at: [f64; 3]) -> Result<(), String> {
        let at = self.held_harness_point(at);
        let d = self
            .harness_drawing
            .as_mut()
            .ok_or("Nothing is being drawn")?;
        match d.draft.start {
            None if d.draft.kind == PathKind::Wire => {
                return Err("A wire starts at a pin or an auxiliary pin".into());
            }
            None => d.draft.start = Some(End::Free(at)),
            Some(_) => d.draft.points.push(at),
        }
        d.levelling = false;
        d.angle = None;
        if std::mem::take(&mut d.last) {
            let r = self.finish_harness_path(None);
            if let (Err(_), Some(d)) = (&r, &mut self.harness_drawing) {
                d.draft.points.pop();
            }
            return r.map(drop);
        }
        Ok(())
    }

    /// `at` as the path being drawn takes it: a cable tray's point is held to its placement
    /// mode (HWS-026).
    pub(crate) fn held_harness_point(&self, at: [f64; 3]) -> [f64; 3] {
        match &self.harness_drawing {
            Some(d) if matches!(d.draft.kind, PathKind::Tray | PathKind::Duct) => {
                let mut placed: Vec<[f64; 3]> = d
                    .draft
                    .start
                    .and_then(|e| match e {
                        End::Free(p) => Some(p),
                        _ => None,
                    })
                    .into_iter()
                    .collect();
                placed.extend(&d.draft.points);
                let up = d.tray.up;
                match (d.angle, d.mode) {
                    // A duct goes where it is drawn, a tray's mode holds it.
                    (Some(a), ct::Mode::Horizontal) => ct::at_angle(up, &placed, a, at),
                    _ if d.draft.kind == PathKind::Duct => at,
                    (_, ct::Mode::Horizontal) if d.levelling => ct::level(up, &placed, at),
                    _ => ct::constrain(d.mode, up, &placed, at),
                }
            }
            _ => at,
        }
    }

    /// A pin or auxiliary pin chosen: the start, else the end, which finishes the path.
    pub fn harness_path_end(&mut self, e: End) -> Result<Option<ObjectId>, String> {
        let d = self
            .harness_drawing
            .as_mut()
            .ok_or("Nothing is being drawn")?;
        if d.draft.start.is_none() {
            d.draft.start = Some(e);
            return Ok(None);
        }
        if let Some(at) = self.harness_leads_through(e) {
            self.harness_path_point(at)?;
            return Ok(None);
        }
        self.finish_harness_path(Some(e)).map(Some)
    }

    /// Where a ribbon cable runs through pin `e` (HWS-005): an inline ribbon grouped pin.
    fn harness_leads_through(&self, e: End) -> Option<[f64; 3]> {
        use seized_core::harness_pins as pn;
        let d = self.harness_drawing.as_ref()?;
        let End::Pin { pin, .. } = e else { return None };
        let doc = self.project_doc().ok()?;
        let p = doc.get(pin)?;
        let inline = p.get(pn::INLINE_KEY).and_then(Value::as_bool) == Some(true);
        let through = d.draft.kind == PathKind::Cable
            && d.levels.is_none()
            && pn::kind(p) == pn::PinKind::RibbonGrouped;
        (inline && through)
            .then(|| hpa::end_position(doc, e))
            .flatten()
    }

    /// The names of the objects the cable being drawn carries at its two ends (HWS-004).
    fn carried_harness_objects(&self, d: &Drawing) -> Option<[String; 2]> {
        use seized_core::harness_cable_map::end_object;
        if d.draft.kind != PathKind::Cable || d.levels.is_some() || d.empty {
            return None;
        }
        let lib = self.harness_part_source(d.from).ok()?;
        let c = seized_core::parts::find(lib, d.part.0.trim(), d.part.1.trim())?;
        let name = |side| end_object(c, side).map(|(n, _)| n);
        Some([name(EndSide::A)?, name(EndSide::B)?])
    }

    /// Finish (HWS-022): the path ends at `end`, or for a bundle at its last point.
    pub fn finish_harness_path(&mut self, end: Option<End>) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let mut d = self
            .harness_drawing
            .clone()
            .ok_or("Nothing is being drawn")?;
        if let Some(l) = d.levels.take() {
            return self.finish_harness_level(document, d, l, end);
        }
        if d.draft.kind == PathKind::Duct {
            return self.finish_harness_duct(document, &d);
        }
        let end = match end {
            Some(e) => e,
            None => End::Free(d.draft.points.pop().ok_or("Choose where the path ends")?),
        };
        if d.protection {
            return self.finish_harness_protection(document, d, end);
        }
        let mut changes = Vec::new();
        let part = (!d.part.0.trim().is_empty()).then(|| (d.part.0.trim(), d.part.1.trim()));
        if d.draft.kind == PathKind::Cable && part.is_none() {
            return Err("Choose the cable part".into());
        }
        if let Some((n, v)) = part {
            // The wire or cable part comes into the project's parts copy (ADR-0155), a cable
            // with the objects it carries (HPRT-022).
            let lib = self.harness_part_source(d.from)?;
            let project = &self.session().ok_or("No project is open")?.doc;
            let mut wanted = vec![(n.to_string(), v.to_string())];
            if let Some(c) = seized_core::parts::find(lib, n, v) {
                for side in [EndSide::A, EndSide::B] {
                    wanted.extend(seized_core::harness_cable_map::end_object(c, side));
                }
            }
            changes = seized_core::part_reference::store_parts(project, lib, &wanted)?;
        }
        let id = if d.draft.kind == PathKind::Tray {
            // HWS-026: through its points, joining trays its ends lie on.
            let doc = &self.session().ok_or("No project is open")?.doc;
            let mut points: Vec<[f64; 3]> = match d.draft.start {
                Some(End::Free(p)) => vec![p],
                _ => return Err("Choose where the cable tray starts".into()),
            };
            points.extend(&d.draft.points);
            points.extend(hpa::end_position(doc, end));
            let (id, made) = ct::place(doc, document, d.tray, &points)?;
            self.harness_project_commit("Place cable tray", made)?;
            id
        } else if d.draft.kind == PathKind::Cable {
            // HWS-003: the cable with its content, made from the stored part's tree.
            if !changes.is_empty() {
                self.harness_project_commit("Store part", changes)?;
            }
            let (n, v) = part.expect("checked above");
            let doc = &self.session().ok_or("No project is open")?.doc;
            let start = d.draft.start.ok_or("Choose where the path starts")?;
            let carries = seized_core::part_reference::stored(doc, n, v).is_some_and(|c| {
                [EndSide::A, EndSide::B]
                    .iter()
                    .any(|s| seized_core::harness_cable_map::end_object(c, *s).is_some())
            });
            let (id, made) = if carries && !d.empty {
                // HPRT-022, HWS-004: with its mapped objects at its two ends.
                let way = seized_core::harness_cable_map::Way {
                    start,
                    points: &d.draft.points,
                    end,
                    first: if d.second_first {
                        EndSide::B
                    } else {
                        EndSide::A
                    },
                };
                let (id, _, made) =
                    seized_core::harness_cable_map::place_mapped(doc, document, n, v, &way)?;
                (id, made)
            } else {
                seized_core::harness_cable_place::place(
                    doc,
                    document,
                    n,
                    v,
                    start,
                    &d.draft.points,
                    end,
                    d.empty,
                )?
            };
            self.harness_project_commit("Place cable", made)?;
            id
        } else {
            let doc = &self.session().ok_or("No project is open")?.doc;
            let (id, made) = hpa::finish(doc, document, &d.draft, end, part)?;
            changes.extend(made);
            self.harness_project_commit("Draw path", changes)?;
            id
        };
        self.record_harness_placement(document, d.part.0.trim(), d.part.1.trim());
        self.harness_remembered.finished(&d.draft);
        self.harness_drawing = None;
        self.selection3d = vec![id];
        if d.draft.kind == PathKind::Cable {
            self.connect_harness_levels(id)?;
        }
        Ok(id)
    }

    /// Takes the levels of cable `cable` that end free to pins of their own, the outer ones
    /// first (HWS-003); with none left, Assign wires to pins opens for what is on a grouped
    /// pin.
    pub fn connect_harness_levels(&mut self, cable: ObjectId) -> Result<(), String> {
        self.next_harness_level(cable, Vec::new())
    }

    fn next_harness_level(&mut self, cable: ObjectId, left: Vec<Level>) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let doc = self.project_doc()?;
        let next = lv::open_ends(doc, document, cable)
            .into_iter()
            .find(|l| !left.contains(l));
        let Some((now, at)) = next.and_then(|l| Some((l, lv::start(doc, l)?))) else {
            self.harness_drawing = None;
            self.assign_harness_cable(cable);
            return Ok(());
        };
        self.start_harness_path(PathKind::Cable)?;
        if let Some(d) = &mut self.harness_drawing {
            d.draft.start = Some(End::Free(at));
            d.levels = Some(Levels { cable, now, left });
        }
        Ok(())
    }

    /// The level being connected goes to `end`, or to its last point; without one it stays
    /// where it is, and its turn is over.
    fn finish_harness_level(
        &mut self,
        document: ObjectId,
        mut d: Drawing,
        mut l: Levels,
        end: Option<End>,
    ) -> Result<ObjectId, String> {
        match end.or_else(|| d.draft.points.pop().map(End::Free)) {
            Some(e) => {
                let doc = self.project_doc()?;
                let mut cs = lv::connect(doc, document, l.now, &d.draft.points, e)?;
                let how = hpa::interpolation_key(d.draft.interpolation);
                cs.push(seized_core::command::Change::set(
                    l.now.path,
                    hpa::INTERPOLATION_KEY,
                    Value::Text(how.into()),
                ));
                self.harness_project_commit("Connect cable level", cs)?;
                if matches!(e, End::Free(_)) {
                    l.left.push(l.now);
                }
            }
            None => l.left.push(l.now),
        }
        self.next_harness_level(l.cable, l.left)?;
        Ok(l.cable)
    }

    fn finish_harness_protection(
        &mut self,
        document: ObjectId,
        d: Drawing,
        end: End,
    ) -> Result<ObjectId, String> {
        use seized_core::harness_protection as pr;
        let doc = self.project_doc()?;
        let (n, v) = &d.part;
        let part = seized_core::part_reference::stored(doc, n, v)
            .ok_or("The part is not in the project")?;
        let ends = [d.draft.start.ok_or("Choose where it starts")?, end];
        let [a, b] = ends.map(|e| hpa::end_position(doc, e));
        let points: Vec<[f64; 3]> = a
            .into_iter()
            .chain(d.draft.points.iter().copied())
            .chain(b)
            .collect();
        let (id, _, cs) = pr::place_along(doc, document, part, &points)?;
        self.harness_project_commit("Surface protection", cs)?;
        self.record_harness_placement(document, &d.part.0, &d.part.1);
        self.harness_drawing = None;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// A cable duct (HWS-027) of the drawing's library part from its first point to its
    /// second, or by the part's delivery length along X with one point.
    fn finish_harness_duct(&mut self, document: ObjectId, d: &Drawing) -> Result<ObjectId, String> {
        let Some(End::Free(a)) = d.draft.start else {
            return Err("Choose where the cable duct starts".into());
        };
        let b = d.draft.points.first().copied();
        if d.part.0.trim().is_empty() {
            // No part chosen: a rapid prototype of the size given.
            let doc = self.project_doc()?;
            let size = (d.tray.width, d.tray.height);
            let (n, mut made) = seized_core::harness_prototypes::duct(doc, size.0, size.1)?;
            let mut work = doc.clone();
            seized_core::command::apply_raw(&mut work, made.clone());
            let part = seized_core::part_reference::stored(&work, &n, "")
                .ok_or("The part is not in the project")?;
            let (id, cs) =
                seized_core::harness_ducts::place(&work, document, part, a, b, d.tray.up)?;
            made.extend(cs);
            return self.harness_duct_done(document, d, id, made);
        }
        let (n, v) = (d.part.0.trim(), d.part.1.trim());
        let lib = self.harness_part_source(d.from)?;
        let project = &self.session().ok_or("No project is open")?.doc;
        let stored = seized_core::part_reference::store_parts(
            project,
            lib,
            &[(n.to_string(), v.to_string())],
        )?;
        if !stored.is_empty() {
            self.harness_project_commit("Store part", stored)?;
        }
        let doc = &self.session().ok_or("No project is open")?.doc;
        let part = seized_core::part_reference::stored(doc, n, v)
            .ok_or("The part is not in the project")?;
        let (id, made) = seized_core::harness_ducts::place(doc, document, part, a, b, d.tray.up)?;
        self.harness_duct_done(document, d, id, made)
    }

    fn harness_duct_done(
        &mut self,
        document: ObjectId,
        d: &Drawing,
        id: ObjectId,
        made: Vec<seized_core::command::Change>,
    ) -> Result<ObjectId, String> {
        self.harness_project_commit("Place cable duct", made)?;
        self.record_harness_placement(document, d.part.0.trim(), d.part.1.trim());
        self.harness_remembered.finished(&d.draft);
        self.harness_drawing = None;
        self.selection3d = vec![id];
        Ok(id)
    }

    /// The space bar (HWS-022): the last drawing command again.
    pub fn repeat_harness_path(&mut self) -> Result<(), String> {
        if self.repeat_harness_prototype() {
            return Ok(());
        }
        let kind = self
            .harness_remembered
            .last
            .ok_or("No path was drawn yet")?;
        self.start_harness_path(kind)
    }

    /// Adds an auxiliary pin at `at` (HWS-002).
    pub fn add_harness_aux_pin(&mut self, at: [f64; 3]) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let doc = &self.session().ok_or("No project is open")?.doc;
        let (id, c) = hpa::add_aux_pin(doc, document, at);
        self.harness_project_commit("Auxiliary pin", vec![c])?;
        Ok(id)
    }

    fn harness_path_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(&Document) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let changes = f(&self.session().ok_or("No project is open")?.doc)?;
        self.harness_project_commit(what, changes)
    }

    /// Sets wire `id`'s `field` at end `side` (HWS-001: only with the user-defined flag).
    pub fn set_harness_end_value(
        &mut self,
        id: ObjectId,
        side: EndSide,
        field: EndField,
        text: &str,
    ) -> Result<(), String> {
        let v = length(text).ok_or_else(|| format!("{}: not a number", field.label()))?;
        self.harness_path_commit(field.label(), |doc| {
            let o = doc.get(id).ok_or("No such wire")?;
            hpa::set_end_value(o, side, field, v).map(|c| vec![c])
        })
    }

    /// Strips end `side` of cable level `id` by the length typed (HWS-003); empty as the
    /// document has it.
    pub fn set_harness_level_stripping(
        &mut self,
        id: ObjectId,
        side: EndSide,
        text: &str,
    ) -> Result<(), String> {
        let v = match text.trim() {
            "" => None,
            t => Some(length(t).ok_or("Stripping length: not a number")?),
        };
        self.harness_path_commit("Stripping length", |doc| {
            let o = doc.get(id).ok_or("No such cable")?;
            seized_core::harness_cable_place::set_stripped(o, side, v).map(|c| vec![c])
        })
    }

    /// Sets bundle `id`'s diameter, which the document remembers (HPRJ-035).
    pub fn set_harness_bundle_diameter(&mut self, id: ObjectId, text: &str) -> Result<(), String> {
        let v = length(text).ok_or("Diameter: not a number")?;
        self.harness_path_commit("Diameter", |doc| {
            hpa::set_bundle_diameter(doc.get(id).ok_or("No such bundle")?, v)
        })
    }

    /// Adds a control point to path `id` at `at` (HWS-024).
    pub fn add_harness_control_point(&mut self, id: ObjectId, at: [f64; 3]) -> Result<(), String> {
        self.harness_path_commit("Add control point", |doc| {
            Ok(hpa::add_control_point(
                doc,
                doc.get(id).ok_or("No such path")?,
                at,
            ))
        })
    }

    /// Takes the 3D view's click while drawing: the point aimed at, a wire's ends on the pins
    /// clicked. `true` when the click was taken.
    pub fn take_harness_draw_click(&mut self) -> bool {
        if self.open_harness_document_id().is_none()
            || (self.harness_drawing.is_none() && self.harness_add_point.is_none())
        {
            return false;
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let last = self.harness_last_point();
        let aim = self.harness_aim(&c, last).ok_or("Nothing there to aim at");
        // HWS-024: Add control point takes the next click on its path.
        if let Some(path) = self.harness_add_point.take() {
            let r = aim
                .map_err(String::from)
                .and_then(|a| self.add_harness_control_point(path, a.point()));
            if let (Err(e), Some(panel)) = (r, &mut self.harness_panel) {
                panel.message = Some(e);
            }
            return true;
        }
        let pins = self
            .harness_drawing
            .as_ref()
            .is_some_and(|d| d.draft.kind.ends_on_pins());
        // HWS-026, HWS-027: started on a face, its open side is away from that.
        if let (Ok(a), Some(d)) = (&aim, &mut self.harness_drawing)
            && d.draft.start.is_none()
            && let crate::harness_aim_ui::On::Surface { normal, .. } = a.on
        {
            d.tray.up = [normal.x, normal.y, normal.z];
        }
        let offset = self.harness_drawing.as_ref().map_or(0.0, |d| d.offset);
        let r = aim.map_err(String::from).and_then(|a| match a.on {
            crate::harness_aim_ui::On::Surface { normal, .. } => {
                let p = a.at + normal * offset;
                self.harness_path_point([p.x, p.y, p.z])
            }
            crate::harness_aim_ui::On::Pin(e) if pins => self.harness_path_end(e).map(drop),
            _ => self.harness_path_point(a.point()),
        });
        if let Some(d) = &mut self.harness_drawing {
            d.message = r.err();
        }
        true
    }
}

/// The pins of placement `o` a wire can attach to, with their full names (members of
/// grouped pins too: HWS-002's virtual pins).
fn placement_pins(doc: &Document, o: &seized_core::object::Object) -> Vec<(ObjectId, String)> {
    let t = hd::item_type(o).unwrap_or(ItemType::Connector);
    seized_core::harness_navigator::electrical_pins(doc, o)
        .into_iter()
        .map(|p| {
            (
                p.id,
                seized_core::harness_navigator::placed_pin_name(t, o, p),
            )
        })
        .collect()
}

/// The drawing window and its keys (HWS-022).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(document) = state.open_harness_document_id() else {
        state.harness_drawing = None;
        return;
    };
    let typing = ctx.egui_wants_keyboard_input();
    // The space bar repeats the last command when nothing is being drawn.
    if state.harness_drawing.is_none() {
        if !typing && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
            let _ = state.repeat_harness_path();
        }
        if state.harness_drawing.is_none() {
            return;
        }
    }
    if !typing {
        let (back, enter, escape) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Backspace),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if escape {
            state.harness_drawing = None;
            return;
        }
        if back && let Some(d) = &mut state.harness_drawing {
            d.backspace();
        }
        if enter {
            let r = state.finish_harness_path(None);
            if let (Err(e), Some(d)) = (r, &mut state.harness_drawing) {
                d.message = Some(e);
            }
        }
    }
    let Some(mut d) = state.harness_drawing.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut ask: Option<crate::harness_library_ui::Ask> = None;
    let title = match d.draft.kind {
        _ if d.protection => i.tr("Surface protection"),
        PathKind::Wire => i.tr("Draw wire"),
        PathKind::Bundle => i.tr("Draw bundle"),
        PathKind::Twist => i.tr("Draw twist"),
        PathKind::Cable => i.tr("Place cable"),
        PathKind::Tray => i.tr("Place cable tray"),
        PathKind::Duct => i.tr("Place cable duct"),
    };
    egui::Window::new(title)
        .id(egui::Id::unique("harness_draw_path"))
        .open(&mut open)
        .default_width(320.0)
        .show(ctx, |ui| {
            let Some(s) = state.session() else { return };
            let doc = &s.doc;
            ui.horizontal(|ui| {
                ui.label(i.tr("Interpolation"));
                ui.radio_value(
                    &mut d.draft.interpolation,
                    Interpolation::Spline,
                    i.tr("Spline"),
                );
                ui.radio_value(
                    &mut d.draft.interpolation,
                    Interpolation::RoundedCorners,
                    i.tr("Rounded corners"),
                );
            });
            if d.protection {
                ui.strong(&d.part.0);
                ui.label(i.tr("Click points of the bundles it covers, or points in the open"));
            }
            if matches!(d.draft.kind, PathKind::Bundle | PathKind::Twist) {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Offset from surfaces"));
                    ui.add(egui::DragValue::new(&mut d.offset).suffix(" mm"));
                });
            }
            if matches!(d.draft.kind, PathKind::Tray | PathKind::Duct) {
                crate::harness_trays_ui::draw_bar(ui, &i, &mut d);
            }
            if let Some(l) = &d.levels {
                // HWS-003: the level whose turn it is, and where it leaves the one above it.
                let name = doc.get(l.now.path).map_or("", |o| o.text(hd::NAME_KEY));
                let side = match l.now.side {
                    EndSide::A => i.tr("Start"),
                    EndSide::B => i.tr("End"),
                };
                ui.strong(format!("{name}: {side}"));
                ui.label(i.tr("Click the pin it goes to; the right button leaves it here"));
            } else if matches!(
                d.draft.kind,
                PathKind::Wire | PathKind::Cable | PathKind::Duct
            ) {
                ui.horizontal(|ui| {
                    ui.label(i.tr(match d.draft.kind {
                        PathKind::Wire => "Wire part",
                        PathKind::Duct => "Duct part",
                        _ => "Cable part",
                    }));
                    ui.add(egui::TextEdit::singleline(&mut d.part.0).desired_width(120.0));
                    ui.add(egui::TextEdit::singleline(&mut d.part.1).desired_width(30.0));
                    if d.draft.kind == PathKind::Cable {
                        ui.checkbox(&mut d.empty, i.tr("Empty cable"));
                    }
                });
            }
            if let Some([a, b]) = state.carried_harness_objects(&d) {
                ui.horizontal(|ui| {
                    if d.draft.start.is_none() {
                        ui.label(i.tr("Place first"));
                        ui.selectable_value(&mut d.second_first, false, a);
                        ui.selectable_value(&mut d.second_first, true, b);
                    } else {
                        let other = if d.second_first { a } else { b };
                        ui.label(i.tr("Place now"));
                        ui.toggle_value(&mut d.last, other).on_hover_text(
                            i.tr("The next click places it; the cable goes straight there"),
                        );
                    }
                });
            }
            // The pin picker: a placed part and one of its pins.
            let placements: Vec<(ObjectId, String)> = doc
                .children(document)
                .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hpa::AUX_PIN_CLASS)
                .map(|o| (o.id, o.text(hd::NAME_KEY).to_string()))
                .collect();
            let shown = d
                .placement
                .and_then(|p| placements.iter().find(|x| x.0 == p))
                .map_or(String::new(), |x| x.1.clone());
            egui::ComboBox::from_label(i.tr("Part or auxiliary pin"))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (id, name) in &placements {
                        if ui
                            .selectable_label(d.placement == Some(*id), name)
                            .clicked()
                        {
                            d.placement = Some(*id);
                            // HDOC-071: a cable goes on the grouped pin, where there is one.
                            d.pin = doc
                                .get(*id)
                                .filter(|o| {
                                    o.class == hd::PLACEMENT_CLASS
                                        && d.draft.kind == PathKind::Cable
                                        && state.settings.bool(
                                            seized_core::harness_project_prefs::GROUPED_PIN_SETTING,
                                        )
                                })
                                .and_then(|o| {
                                    seized_core::harness_hub_tags::grouped_pin(doc, document, o)
                                });
                        }
                    }
                });
            let owner = d.placement.and_then(|p| doc.get(p));
            if let Some(o) = owner.filter(|o| o.class == hd::PLACEMENT_CLASS) {
                let pins = placement_pins(doc, o);
                let shown = d
                    .pin
                    .and_then(|p| pins.iter().find(|x| x.0 == p))
                    .map_or(String::new(), |x| x.1.clone());
                egui::ComboBox::from_label(i.tr("Pin"))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for (id, name) in &pins {
                            ui.selectable_value(&mut d.pin, Some(*id), name);
                        }
                    });
            }
            let chosen = match owner {
                Some(o) if o.class == hpa::AUX_PIN_CLASS => Some(End::Aux(o.id)),
                Some(o) => d.pin.map(|pin| End::Pin {
                    placement: o.id,
                    pin,
                }),
                None => None,
            };
            let label = if d.draft.start.is_none() {
                i.tr("Start here")
            } else {
                i.tr("End here")
            };
            if ui
                .add_enabled(chosen.is_some(), egui::Button::new(label))
                .clicked()
                && let Some(e) = chosen
            {
                ask = Some(Box::new(move |s: &mut AppState| {
                    s.harness_path_end(e).map(drop)
                }));
            }
            ui.separator();
            ui.horizontal(|ui| {
                for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                    ui.label(*axis);
                    ui.add(egui::TextEdit::singleline(&mut d.typed[k]).desired_width(50.0));
                }
                if ui.button(i.tr("Add point")).clicked() {
                    let v = d.typed.clone().map(|t| length(&t).unwrap_or(0.0));
                    ask = Some(Box::new(move |s: &mut AppState| s.harness_path_typed(v)));
                }
            });
            // HPRJ-038: how the typed values are read.
            ui.horizontal(|ui| {
                use seized_core::harness_workdesk::{Coords, Measure};
                ui.radio_value(&mut d.coords, Coords::Cartesian, i.tr("Cartesian"));
                ui.radio_value(
                    &mut d.coords,
                    Coords::Polar,
                    i.tr("Polar (radius, angle, Z)"),
                );
                ui.separator();
                ui.radio_value(&mut d.measure, Measure::Absolute, i.tr("Absolute"));
                ui.radio_value(&mut d.measure, Measure::Relative, i.tr("Relative"));
            });
            ui.label(format!(
                "{}: {}",
                i.tr("Control points"),
                d.draft.points.len()
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Backspace")).clicked() {
                    d.backspace();
                }
                if ui.button(i.tr("Add auxiliary pin")).clicked() {
                    let at = d.typed.clone().map(|t| length(&t).unwrap_or(0.0));
                    ask = Some(Box::new(move |s: &mut AppState| {
                        s.add_harness_aux_pin(at).map(drop)
                    }));
                }
                if ui.button(i.tr("Finish")).clicked() {
                    ask = Some(Box::new(|s: &mut AppState| {
                        s.finish_harness_path(None).map(drop)
                    }));
                }
            });
            if let Some(m) = &d.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if !open {
        return;
    }
    state.harness_drawing = Some(d);
    if let Some(a) = ask {
        let r = a(state);
        if let (Err(e), Some(d)) = (r, &mut state.harness_drawing) {
            d.message = Some(e);
        }
    }
}

/// The Path section of a path's properties (HPRJ-035, HPRJ-036, HPRJ-093, HWS-001).
pub fn path_section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    o: &seized_core::object::Object,
    asks: &mut Vec<crate::harness_library_ui::Ask>,
) {
    let id = o.id;
    let dec = |key: &str| o.get(key).and_then(Value::as_dec);
    let text_field = |ui: &mut egui::Ui,
                      asks: &mut Vec<crate::harness_library_ui::Ask>,
                      key: &'static str,
                      current: String,
                      enabled: bool| {
        let mut t = current;
        if crate::widgets::kept(ui, (id, key), &mut t, |ui, t| {
            ui.add_enabled(enabled, egui::TextEdit::singleline(t).desired_width(70.0))
        }) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_object_text(id, key, &t)
            }));
        }
    };
    egui::Grid::new("harness_path_props").show(ui, |ui| {
        ui.label(i.tr("Interpolation"));
        let mut v = hpa::interpolation(o);
        let before = v;
        ui.horizontal(|ui| {
            ui.radio_value(&mut v, Interpolation::Spline, i.tr("Spline"));
            ui.radio_value(
                &mut v,
                Interpolation::RoundedCorners,
                i.tr("Rounded corners"),
            );
        });
        if v != before {
            let t = hpa::interpolation_key(v).to_string();
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_harness_object_text(id, hpa::INTERPOLATION_KEY, &t)
            }));
        }
        ui.end_row();
        ui.label(i.tr("Bending radius"));
        text_field(
            ui,
            asks,
            hpa::RADIUS_KEY,
            dec(hpa::RADIUS_KEY).map_or(String::new(), |v| v.to_string()),
            true,
        );
        ui.end_row();
        let kind = o.text(hd::PATH_KIND_KEY);
        if kind == PathKind::Twist.key() {
            // HWS-025: the wire length a unit of twist holds.
            ui.label(i.tr("Twist factor"));
            text_field(
                ui,
                asks,
                hpa::TWIST_FACTOR_KEY,
                format!("{}", hpa::twist_factor(o)),
                true,
            );
            ui.end_row();
        }
        if kind == PathKind::Bundle.key() || kind == PathKind::Twist.key() {
            ui.label(i.tr("Diameter"));
            let mut t = dec(hpa::DIAMETER_KEY).map_or(String::new(), |v| v.to_string());
            if crate::widgets::kept(ui, (id, hpa::DIAMETER_KEY), &mut t, |ui, t| {
                ui.add(egui::TextEdit::singleline(t).desired_width(70.0))
            }) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.set_harness_bundle_diameter(id, &t)
                }));
            }
            ui.end_row();
            ui.label(i.tr("Empty diameter"));
            text_field(
                ui,
                asks,
                hpa::EMPTY_DIAMETER_KEY,
                dec(hpa::EMPTY_DIAMETER_KEY).map_or(String::new(), |v| v.to_string()),
                true,
            );
            ui.end_row();
            ui.label(i.tr("Colour"));
            text_field(
                ui,
                asks,
                hpa::COLOR_KEY,
                o.text(hpa::COLOR_KEY).into(),
                true,
            );
            ui.end_row();
        } else {
            ui.label(i.tr("Part number"));
            ui.label(o.text(hpa::PART_KEY));
            ui.end_row();
            ui.label(i.tr("Connected pins"));
            ui.label(hpa::connected_pins(doc, o).join(", "));
            ui.end_row();
        }
        // HPRJ-094: Length with the extra lengths, and the raw length of the routed path.
        ui.label(i.tr("Length"));
        ui.label(format!(
            "{:.1} mm",
            seized_core::harness_routing::length(doc, o)
        ));
        ui.end_row();
        ui.label(i.tr("Raw length"));
        ui.label(format!(
            "{:.1} mm",
            seized_core::harness_routing::raw_length(doc, o)
        ));
        ui.end_row();
    });
    if o.text(hd::PATH_KIND_KEY) == PathKind::Wire.key() {
        // HWS-001: per-end data, read-only until the end's user-defined flag is set.
        egui::Grid::new("harness_wire_ends").show(ui, |ui| {
            ui.label("");
            ui.strong(i.tr("End A"));
            ui.strong(i.tr("End B"));
            ui.end_row();
            ui.label(i.tr("User-defined"));
            for side in [EndSide::A, EndSide::B] {
                let mut on = hpa::user_defined(o, side);
                if ui.checkbox(&mut on, "").changed() {
                    let key = hpa::USER_DEFINED_KEYS[side.index()];
                    let t = on.to_string();
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_object_text(id, key, &t)
                    }));
                }
            }
            ui.end_row();
            for f in EndField::ALL {
                ui.label(i.tr(f.label()));
                for side in [EndSide::A, EndSide::B] {
                    let mut t =
                        hpa::end_value(doc, o, side, f).map_or(String::new(), |v| v.to_string());
                    let key = (id, f.label(), side == EndSide::A);
                    if crate::widgets::kept(ui, key, &mut t, |ui, t| {
                        ui.add_enabled(
                            hpa::user_defined(o, side),
                            egui::TextEdit::singleline(t).desired_width(60.0),
                        )
                    }) {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_end_value(id, side, f, &t)
                        }));
                    }
                }
                ui.end_row();
            }
        });
    }
    if o.text(hd::PATH_KIND_KEY) == PathKind::Cable.key() {
        // HWS-003: how far each end is stripped; empty as the document has it.
        egui::Grid::new("harness_level_ends").show(ui, |ui| {
            ui.label("");
            ui.strong(i.tr("End A"));
            ui.strong(i.tr("End B"));
            ui.end_row();
            ui.label(i.tr("Stripping length"));
            for side in [EndSide::A, EndSide::B] {
                let mut t = seized_core::harness_cable_place::stripped(o, side)
                    .map_or(String::new(), |v| v.to_string());
                let on_pin = matches!(hpa::end(o, side), End::Pin { .. });
                if crate::widgets::kept(ui, (id, "level", side.index()), &mut t, |ui, t| {
                    ui.add_enabled(on_pin, egui::TextEdit::singleline(t).desired_width(60.0))
                        .on_disabled_hover_text(i.tr("Drag the end to where the level is stripped"))
                }) {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.set_harness_level_stripping(id, side, &t)
                    }));
                }
            }
            ui.end_row();
        });
    }
    // HWS-024: the next click in the 3D view adds a control point to this path.
    if ui
        .button(i.tr("Add control point"))
        .on_hover_text(i.tr("Click in the 3D view where the point goes"))
        .clicked()
    {
        asks.push(Box::new(move |s: &mut AppState| {
            s.harness_add_point = Some(id);
            Ok(())
        }));
    }
    // HPRJ-093: each control point's own radius and the actual radius used.
    let e = hpa::evaluate(doc, o);
    let cps = hpa::control_points(doc, id);
    if !cps.is_empty() {
        egui::Grid::new("harness_path_points")
            .striped(true)
            .show(ui, |ui| {
                for h in ["Point", "Bending radius", "Actual bending radius"] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (k, c) in cps.iter().enumerate() {
                    ui.label((k + 1).to_string());
                    let cid = c.id;
                    let mut t = c
                        .get(hpa::CP_RADIUS_KEY)
                        .and_then(Value::as_dec)
                        .map_or(String::new(), |v| v.to_string());
                    if crate::widgets::kept(ui, cid, &mut t, |ui, t| {
                        ui.add(egui::TextEdit::singleline(t).desired_width(60.0))
                    }) {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.set_harness_object_text(cid, hpa::CP_RADIUS_KEY, &t)
                        }));
                    }
                    // Point k + 1 of the evaluated path: the start is point 0.
                    let actual = e.actual_radius.get(k + 1).copied().unwrap_or(0.0);
                    ui.label(if actual > 0.0 {
                        format!("{actual:.1} mm")
                    } else {
                        String::new()
                    });
                    ui.end_row();
                }
            });
    }
}

/// The meshes of the document's paths (HWS-023): tubes of their
/// diameters, each with its path.
pub fn path_meshes(
    doc: &Document,
    document: ObjectId,
    looks: &crate::harness_visibility_ui::Looks,
) -> Vec<(ObjectId, seized_geom::view3d::Mesh)> {
    // HPRJ-023: the document's electrical configuration.
    let shown = |o: &Object| !seized_core::harness_options::filtered_out(doc, document, o);
    seized_core::harness_course::drawn(doc, document, &shown)
        .into_iter()
        .filter_map(|d| {
            let o = doc.get(d.path)?;
            let kind = o.text(hd::PATH_KIND_KEY);
            if kind == PathKind::Tray.key() {
                let mesh = crate::harness_trays_ui::tray_mesh(doc, o, &d.line, looks)?;
                return Some((o.id, mesh));
            }
            if kind == PathKind::Duct.key() {
                let mesh = crate::harness_trays_ui::duct_mesh(doc, o, &d.line, looks)?;
                return Some((o.id, mesh));
            }
            // HPRJ-065, HPRJ-079: drawn as its look says; HDOC-073: what is seen in a bundle
            // looks as it does by itself, unless the bundle is picked out.
            let look = match d.within.and_then(|b| doc.get(b)).map(|b| looks.of(b)) {
                None | Some(Look::Normal) => looks.of(o),
                Some(other) => other,
            };
            let mut mesh = seized_core::harness_doc_exchange::path_mesh(doc, o, &d.line);
            mesh.color = look.color(path_color(doc, o))?;
            Some((o.id, mesh))
        })
        .collect()
}

/// A marked point is never smaller than this, mm: a thin wire's would not be seen.
const LEAST_POINT: f64 = 2.4;

/// The marks of the ends and, unless `ends_only`, the control points of the drawn paths of
/// `document`, and its auxiliary pins, as large and in the colours it says (HDOC-074).
pub fn point_meshes(
    doc: &Document,
    document: ObjectId,
    looks: &crate::harness_visibility_ui::Looks,
    ends_only: bool,
) -> Vec<seized_geom::view3d::Mesh> {
    use seized_core::harness_doc_prefs as prefs;
    use seized_core::harness_routing as hr;
    use seized_geom::view3d::{Mesh, v3};
    let Some(d) = doc.get(document) else {
        return Vec::new();
    };
    let ratio = prefs::dec(d, prefs::POINT_RATIO_KEY) / 100.0;
    let mark = |at, half: f64, color| {
        let r = v3(half, half, half);
        Mesh::cuboid(at - r, at + r, color)
    };
    let paths: Vec<&Object> = doc
        .children(document)
        .filter(|o| o.class == hd::PATH_CLASS && looks.of(o).pickable())
        .filter(|o| !seized_core::harness_options::filtered_out(doc, document, o))
        .collect();
    let mut out = Vec::new();
    for o in &paths {
        let color = if prefs::on(d, prefs::PARENT_COLOR_KEY) {
            path_color(doc, o)
        } else {
            looks.colors.end_point
        };
        let half = (hr::outside(doc, o) * ratio).max(LEAST_POINT) / 2.0;
        let pts = hpa::points(doc, o);
        out.extend(
            crate::harness_search_ui::marked_points(&pts, ends_only)
                .into_iter()
                .map(|at| mark(at, half, color)),
        );
    }
    let color = prefs::color(d, prefs::AUX_COLOR_KEY).unwrap_or(looks.colors.end_point);
    for pin in doc
        .children(document)
        .filter(|o| o.class == hpa::AUX_PIN_CLASS && looks.of(o).pickable())
    {
        let thickest = paths
            .iter()
            .filter(|o| {
                [EndSide::A, EndSide::B]
                    .iter()
                    .any(|s| hpa::end(o, *s) == End::Aux(pin.id))
            })
            .map(|o| hr::outside(doc, o) / 2.0)
            .fold(0.0, f64::max);
        let half = prefs::dec(d, prefs::AUX_RADIUS_KEY).max(thickest * ratio);
        if let Some([x, y, z]) = hpa::end_position(doc, End::Aux(pin.id)) {
            out.push(mark(v3(x, y, z), half, color));
        }
    }
    out
}

/// The colour path `o` has by itself: its own, else its part's, else its kind's.
pub(crate) fn path_color(doc: &Document, o: &Object) -> [f32; 4] {
    use seized_core::connection_data::rgba;
    let kind = o.text(hd::PATH_KIND_KEY);
    let is = |k: PathKind| kind == k.key();
    let of_part = || {
        let (n, v) = (o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY));
        let p = seized_core::part_reference::stored(doc, n, v)?;
        rgba(p.text(seized_core::harness_special::COLOR_KEY))
    };
    rgba(o.text(hpa::COLOR_KEY))
        .or_else(of_part)
        .unwrap_or(if is(PathKind::Twist) {
            [0.35, 0.3, 0.15, 1.0]
        } else if is(PathKind::Bundle) {
            [0.25, 0.25, 0.28, 1.0]
        } else if is(PathKind::Tray) {
            crate::harness_trays_ui::TRAY_COLOR
        } else if is(PathKind::Duct) {
            crate::harness_trays_ui::DUCT_COLOR
        } else {
            [0.8, 0.2, 0.2, 1.0]
        })
}

/// Registers the drawing actions.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, KeyScope};
    // HPRJ-005: the 3D view's own letters (ADR-0169).
    for (id, name, desc, kind, key) in [
        (
            "harness.draw_wire",
            "Wire",
            "Draw a wire between two pins of the open 3D document",
            PathKind::Wire,
            Some("W"),
        ),
        (
            "harness.draw_bundle",
            "Bundle",
            "Draw a bundle through points of the open 3D document",
            PathKind::Bundle,
            Some("B"),
        ),
        (
            "harness.draw_twist",
            "Twist",
            "Draw a twist through points of the open 3D document",
            PathKind::Twist,
            None,
        ),
        (
            "harness.place_cable_tray",
            "Cable tray",
            "Place a cable tray through points of the open 3D document",
            PathKind::Tray,
            None,
        ),
        (
            "harness.place_cable_duct",
            "Cable duct",
            "Place a cable duct of a library part in the open 3D document",
            PathKind::Duct,
            None,
        ),
        (
            "harness.place_cable",
            "Cable",
            "Place a cable with its content through points of the open 3D document",
            PathKind::Cable,
            None,
        ),
    ] {
        r.register(
            ActionDef::new(id, name, desc)
                .shortcut(key)
                .scope(KeyScope::View3d),
            move |s: &mut AppState, _| s.start_harness_path(kind).map_err(ActionError::Failed),
        );
    }
    r.register(
        ActionDef::new(
            "harness.place_protection",
            "Surface protection",
            "Place the surface protection chosen in the part navigator through points of the open 3D document",
        )
        .scope(KeyScope::View3d),
        |s: &mut AppState, _| s.start_harness_protection().map_err(ActionError::Failed),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn drawing_a_bundle_then_the_space_bar() {
        // T10.8 AC: three points, Backspace, Rounded corners; the space bar preselects it;
        // a second bundle presets the diameter of the first.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.start_harness_path(PathKind::Bundle).unwrap();
        for p in [
            [0.0; 3],
            [100.0, 0.0, 0.0],
            [100.0, 100.0, 0.0],
            [200.0, 0.0, 0.0],
        ] {
            s.harness_path_point(p).unwrap();
        }
        s.harness_drawing.as_mut().unwrap().draft.backspace();
        s.harness_drawing.as_mut().unwrap().draft.interpolation = Interpolation::RoundedCorners;
        let b = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hpa::control_points(doc, b).len(), 1);
        s.set_harness_bundle_diameter(b, "8").unwrap();
        s.repeat_harness_path().unwrap();
        let d = &s.harness_drawing.as_ref().unwrap().draft;
        assert_eq!(d.interpolation, Interpolation::RoundedCorners);
        assert_eq!(d.kind, PathKind::Bundle);
        s.harness_path_point([0.0, 0.0, 50.0]).unwrap();
        s.harness_path_point([50.0, 0.0, 50.0]).unwrap();
        let b2 = s.finish_harness_path(None).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(b2)
                .unwrap()
                .get(hpa::DIAMETER_KEY)
                .and_then(Value::as_dec),
            Some(8.0)
        );
        // A wire cannot start at a free point.
        s.start_harness_path(PathKind::Wire).unwrap();
        assert!(s.harness_path_point([0.0; 3]).is_err());
        // The scene shows both bundles as tubes.
        let doc = &s.session().unwrap().doc;
        assert_eq!(path_meshes(doc, ws, &Default::default()).len(), 2);
        // A control point added on the first bundle.
        s.add_harness_control_point(b, [50.0, 1.0, 0.0]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hpa::control_points(doc, b).len(), 2);
    }
}
