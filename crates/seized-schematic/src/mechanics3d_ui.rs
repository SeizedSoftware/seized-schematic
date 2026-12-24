//! Enclosures, mounting panels, rails and ducts in the application (T8.5; spec P3D-013…016):
//! placed from the layout space navigator with typed dimensions and points.

use seized_core::busbars3d::Busbars;
use seized_core::catalogue3d as cat;
use seized_core::command::Change;
use seized_core::mechanics3d::{self as m3, EnclosureType, LengthHandle, LengthKind};
use seized_core::object::{Document, ObjectId};
use seized_core::outline::Outline;
use seized_core::part_reference::Row;
use seized_core::profile3d::Profile;
use seized_geom::model3d::Rigid;

use crate::i18n::I18n;
use crate::macro3d_ui::DeviceBody;
use crate::state::AppState;

/// What can be built from a part of the parts database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FromPart {
    Enclosure,
    Panel,
    Length(LengthKind),
    Busbars,
}

/// The corner of an enclosure's base or of a mounting panel that is put under the mouse, in
/// the order they are gone through (P3D-014, P3D-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Corner {
    #[default]
    NearLeft,
    FarLeft,
    FarRight,
    NearRight,
}

impl Corner {
    pub const ALL: [Corner; 4] = [
        Corner::NearLeft,
        Corner::FarLeft,
        Corner::FarRight,
        Corner::NearRight,
    ];

    pub fn next(self) -> Corner {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    /// Its name on an enclosure's base, and on a mounting panel.
    pub fn labels(self) -> (&'static str, &'static str) {
        match self {
            Corner::NearLeft => ("Front left", "Lower left"),
            Corner::FarLeft => ("Rear left", "Upper left"),
            Corner::FarRight => ("Rear right", "Upper right"),
            Corner::NearRight => ("Front right", "Lower right"),
        }
    }

    /// Where it lies on a rectangle `w` × `h`.
    pub fn of(self, (w, h): (f64, f64)) -> (f64, f64) {
        match self {
            Corner::NearLeft => (0.0, 0.0),
            Corner::FarLeft => (0.0, h),
            Corner::FarRight => (w, h),
            Corner::NearRight => (w, 0.0),
        }
    }
}

/// The options for placing mechanical items.
#[derive(Debug, Clone)]
pub struct MechanicsUi {
    /// Width, depth, height of an enclosure (mm).
    pub enclosure: (f64, f64, f64),
    pub component_type: bool,
    /// Width, height, depth of a free mounting panel (mm).
    pub panel: (f64, f64, f64),
    /// Profile width and height of each kind of length-variable item (mm).
    profiles: [(f64, f64); LengthKind::ALL.len()],
    /// The extrusion outline user-defined rails and wiring combs are drawn from (MD-054,
    /// MD-057), with its file's name; none for a box of the profile's size.
    outlines: [Option<(String, Outline)>; LengthKind::ALL.len()],
    /// Where a length-variable item hangs on its start and end point.
    pub length_handle: LengthHandle,
    /// The corner an enclosure or a mounting panel hangs on.
    pub corner: Corner,
    /// The parts, by number and variant, chosen for what is placed next.
    parts: Vec<(FromPart, (String, String))>,
}

impl MechanicsUi {
    /// The part chosen for `what`.
    pub fn part_of(&self, what: FromPart) -> Option<&(String, String)> {
        let chosen = self.parts.iter().find(|(w, _)| *w == what);
        chosen.map(|(_, part)| part)
    }

    /// Builds `what` from typed sizes again.
    pub fn forget_part(&mut self, what: FromPart) {
        self.parts.retain(|(w, _)| *w != what);
    }

    pub fn enclosure_type(&self) -> EnclosureType {
        if self.component_type {
            EnclosureType::Component
        } else {
            EnclosureType::Body
        }
    }

    fn index(kind: LengthKind) -> usize {
        LengthKind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
    }

    pub fn profile_of(&self, kind: LengthKind) -> (f64, f64) {
        self.profiles[Self::index(kind)]
    }

    pub fn set_profile(&mut self, kind: LengthKind, profile: (f64, f64)) {
        self.profiles[Self::index(kind)] = profile;
    }

    /// Whether items of `kind` can be drawn from an outline.
    pub fn takes_outline(kind: LengthKind) -> bool {
        matches!(kind, LengthKind::UserRail | LengthKind::WiringComb)
    }

    pub fn outline_of(&self, kind: LengthKind) -> Option<&(String, Outline)> {
        self.outlines[Self::index(kind)].as_ref()
    }

    /// Draws items of `kind` from `outline`; the profile's size becomes the outline's.
    pub fn set_outline(
        &mut self,
        kind: LengthKind,
        outline: Option<(String, Outline)>,
    ) -> Result<(), String> {
        if let Some((_, o)) = &outline {
            self.set_profile(kind, Profile::new(o)?.size());
        }
        self.outlines[Self::index(kind)] = outline;
        Ok(())
    }

    /// Where the low edge of an item of `kind` lies across the line it is placed on.
    pub fn low_edge(&self, kind: LengthKind) -> f64 {
        let width = self.profile_of(kind).0;
        let origin = self
            .outline_of(kind)
            .and_then(|(_, o)| Some(Profile::new(o).ok()?.origin_across()));
        match self.length_handle {
            LengthHandle::Center => -origin.unwrap_or(width / 2.0),
            LengthHandle::Top => -width,
            LengthHandle::Bottom => 0.0,
        }
    }
}

impl Default for MechanicsUi {
    fn default() -> Self {
        const RAIL: (f64, f64) = (35.0, 7.5);
        MechanicsUi {
            enclosure: (800.0, 300.0, 1000.0),
            component_type: true,
            panel: (600.0, 800.0, 3.0),
            profiles: LengthKind::ALL.map(|k| match k {
                LengthKind::WireDuct => (40.0, 60.0),
                LengthKind::CRail => (30.0, 15.0),
                _ => RAIL,
            }),
            outlines: Default::default(),
            length_handle: LengthHandle::Center,
            corner: Corner::default(),
            parts: Vec::new(),
        }
    }
}

/// The button choosing the catalogue part of `what` among the options of its command, and the
/// one that takes it away again. Whether there is one.
pub(crate) fn part_option(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    what: FromPart,
) -> bool {
    let part = state.logic_ui.mechanics.part_of(what).cloned();
    let label = match &part {
        Some((number, variant)) if variant.is_empty() => number.clone(),
        Some((number, variant)) => format!("{number} / {variant}"),
        None => i.tr("Part…").to_string(),
    };
    let hint = i.tr("Choose the part of the parts database that is placed");
    if ui.button(label).on_hover_text(hint).clicked() {
        match state.part_chooser() {
            Ok(chooser) => state.tools3d.part_chooser = Some((what, chooser)),
            Err(e) => state.status = e,
        }
    }
    if part.is_some() && ui.button(i.tr("No part")).clicked() {
        state.logic_ui.mechanics.forget_part(what);
        return false;
    }
    part.is_some()
}

/// The part selection opened by [`part_option`].
pub(crate) fn part_window(state: &mut AppState, ctx: &egui::Context) {
    let Some((what, chooser)) = state.tools3d.part_chooser.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut slot = Some(chooser);
    let title = i.tr("Part selection");
    let chosen = crate::parts_editor::chooser_window(state, ctx, &i, title, "part3d", &mut slot);
    state.tools3d.part_chooser = slot.map(|c| (what, c));
    if let Some(id) = chosen.and_then(|ids| ids.first().copied())
        && let Err(e) = state.take_part_3d(what, id)
    {
        state.status = e;
    }
}

impl AppState {
    /// Enclosure (P3D-014) in layout space `space` at its origin.
    #[cfg(test)]
    pub fn place_enclosure(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
        kind: EnclosureType,
    ) -> Result<ObjectId, String> {
        self.place_enclosure_at(space, &Rigid::IDENTITY, size, kind)
    }

    /// Enclosure (P3D-014) below `parent`, a layout space or an item, its base's front left
    /// at `t` there.
    pub fn place_enclosure_at(
        &mut self,
        parent: ObjectId,
        t: &Rigid,
        size: (f64, f64, f64),
        kind: EnclosureType,
    ) -> Result<ObjectId, String> {
        self.place_built("Enclosure", |doc, store| {
            m3::enclosure(doc, parent, t, size, kind, store).map(|(id, _, c)| (id, c))
        })
    }

    /// Builds `what` from part `id` of the parts database from now on, in the size the part
    /// says (P3D-014…016).
    pub fn take_part_3d(&mut self, what: FromPart, id: ObjectId) -> Result<(), String> {
        let busbars = match what {
            FromPart::Busbars => Some(self.catalogue_busbars(id)?),
            _ => None,
        };
        let body = match what {
            FromPart::Enclosure => self.enclosure_body(id, None)?,
            _ => None,
        };
        let db = &self.parts.as_ref().ok_or("no parts database is open")?;
        let part = db.session.doc.get(id).ok_or("the part no longer exists")?;
        let m = &mut self.logic_ui.mechanics;
        match what {
            FromPart::Enclosure => {
                m.enclosure = cat::enclosure_size(part, body.as_ref().map(DeviceBody::drawing))?;
                m.component_type = cat::enclosure_type(part) == EnclosureType::Component;
            }
            FromPart::Panel => {
                m.panel = seized_core::devices3d::all_dimensions(part)
                    .ok_or("The part has no width, height and depth")?;
            }
            // An outline draws the profile, whatever the part says.
            FromPart::Length(kind) if m.outline_of(kind).is_some() => {}
            FromPart::Length(kind) => {
                let [_, h, d] = seized_core::devices3d::dimensions(part);
                let profile = h.zip(d).ok_or("The part has no height and depth")?;
                m.set_profile(kind, profile);
            }
            FromPart::Busbars => {}
        }
        let p = seized_core::parts::Part(part);
        let part = (p.number().to_string(), p.variant().to_string());
        m.forget_part(what);
        m.parts.push((what, part));
        if let Some(b) = busbars {
            self.place_ui.busbars = b;
        }
        Ok(())
    }

    /// Busbar system `part` of the parts database, its supports as large as their 3D macro
    /// draws them and hanging on its handle (P3D-017).
    fn catalogue_busbars(&self, part: ObjectId) -> Result<Busbars, String> {
        let db = &self.parts.as_ref().ok_or("no parts database is open")?;
        let db = &db.session.doc;
        let part = db.get(part).ok_or("the part no longer exists")?;
        let found = seized_core::busbars3d::from_catalogue(db, part)?;
        let mut bars = found.bars;
        let drawing = found.support.and_then(|row| self.support_body(db, &row));
        if let Some(d) = drawing {
            bars.support.along = d.size.0;
            bars.support.across = Some(d.size.1);
            bars.support.handle = d.body.handle.as_ref().map(|h| h.at);
        }
        Ok(bars)
    }

    /// The part chosen for `what`, with a copy of the parts database it is in.
    pub(crate) fn chosen_part_3d(
        &self,
        what: FromPart,
    ) -> Result<Option<(Document, ObjectId, Row)>, String> {
        let Some((number, variant)) = self.logic_ui.mechanics.part_of(what) else {
            return Ok(None);
        };
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        let doc = db.session.doc.clone();
        let part = seized_core::parts::find(&doc, number, variant)
            .ok_or("the part no longer exists")?
            .id;
        Ok(Some((doc, part, Row::new(number, variant))))
    }

    /// Places the enclosure the options describe below `parent`, its base's front left at `t`
    /// there: with the equipment of its part where one is chosen (P3D-014).
    pub fn place_chosen_enclosure(
        &mut self,
        parent: ObjectId,
        t: &Rigid,
    ) -> Result<ObjectId, String> {
        let Some((db, part, _)) = self.chosen_part_3d(FromPart::Enclosure)? else {
            let m = &self.logic_ui.mechanics;
            return self.place_enclosure_at(parent, t, m.enclosure, m.enclosure_type());
        };
        let body = self.enclosure_body(part, None)?;
        let from = cat::Source {
            db: &db,
            part,
            drawing: body.as_ref().map(DeviceBody::drawing),
            accessories: self
                .settings
                .bool(crate::device_insert_ui::ACCESSORIES_SETTING),
        };
        self.place_built("Enclosure", |doc, store| {
            let placed = cat::enclosure(doc, (parent, t), from, store)?;
            Ok((placed.enclosure, placed.changes()?))
        })
    }

    /// Free mounting panel (P3D-015) in layout space `space` at its origin.
    #[cfg(test)]
    pub fn place_free_panel(
        &mut self,
        space: ObjectId,
        size: (f64, f64, f64),
    ) -> Result<ObjectId, String> {
        self.place_free_panel_at(space, &Rigid::IDENTITY, size)
    }

    /// Free mounting panel (P3D-015) below `parent`, a layout space or an item, its lower
    /// left at `t` there.
    pub fn place_free_panel_at(
        &mut self,
        parent: ObjectId,
        t: &Rigid,
        size: (f64, f64, f64),
    ) -> Result<ObjectId, String> {
        let part = self.chosen_part_3d(FromPart::Panel)?;
        self.place_built("Free mounting panel", |doc, store| {
            let (id, mut changes) = m3::mounting_panel(doc, &[], parent, t, size, store)?;
            if let Some((db, _, row)) = &part {
                cat::give_part(doc, db, (id, row), &mut changes)?;
            }
            Ok((id, changes))
        })
    }

    /// A length-variable item (P3D-016) on mounting surface `surface` by two points: a
    /// user-defined rail or wiring comb from the outline chosen for its kind, a wiring comb
    /// with its cut-out (MD-057).
    pub fn place_length_item(
        &mut self,
        surface: ObjectId,
        kind: LengthKind,
        profile: (f64, f64),
        points: ((f64, f64), (f64, f64)),
    ) -> Result<ObjectId, String> {
        let handle = self.logic_ui.mechanics.length_handle;
        let outline = self
            .logic_ui
            .mechanics
            .outline_of(kind)
            .map(|(_, o)| o.clone());
        let part = self.chosen_part_3d(FromPart::Length(kind))?;
        self.place_combs(kind.label(), |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let (id, mut changes) = match &outline {
                Some(o) => m3::outlined_item(s, kind, o, points, handle, store),
                None => m3::length_item(s, kind, profile, points, handle, store),
            }?;
            if let Some((db, _, row)) = &part {
                cat::give_part(doc, db, (id, row), &mut changes)?;
            }
            Ok((id, changes))
        })
    }

    /// Resizes free mounting panel `panel` (DEV-058); a panel with a part keeps its size.
    pub fn resize_panel(&mut self, panel: ObjectId, size: (f64, f64, f64)) -> Result<(), String> {
        let changes = self.with_store(|doc, store| m3::resize_panel(doc, panel, size, store))?;
        // The size properties are read-only to editing: only this command writes them.
        self.commit_sizes_3d("Resize mounting panel", changes)
    }

    /// Adopt length (P3D-016): a parallel copy of length-variable item `item`.
    pub fn adopt_length(&mut self, item: ObjectId, offset: f64) -> Result<ObjectId, String> {
        self.place_combs("Adopt length", |doc, store| {
            let o = doc.get(item).ok_or("the item no longer exists")?;
            m3::adopt_length(doc, o, offset, store)
        })
    }

    /// Place centred (P3D-016): a copy of length-variable item `first` half way to `second`.
    pub fn place_centred(&mut self, first: ObjectId, second: ObjectId) -> Result<ObjectId, String> {
        self.place_combs("Place centred", |doc, store| {
            let gone = "the item no longer exists";
            let (a, b) = (doc.get(first).ok_or(gone)?, doc.get(second).ok_or(gone)?);
            m3::adopt_length(doc, a, m3::half_way(doc, a, b)?, store)
        })
    }

    /// [`Self::place_built`], a wiring comb's cut-out as a device of its own (RTE-011).
    fn place_combs(
        &mut self,
        label: &str,
        build: impl FnOnce(&Document, &mut m3::Store<'_>) -> Result<(ObjectId, Vec<Change>), String>,
    ) -> Result<ObjectId, String> {
        let c = self.completion();
        self.place_built(label, |doc, store| {
            let (id, mut changes) = build(doc, store)?;
            changes.extend(seized_core::routing_aids3d::tag_cutouts(doc, &changes, &c)?);
            Ok((id, changes))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::logic3d as lg;
    use seized_core::placement3d as p3;

    #[test]
    fn a_comb_takes_its_cut_out_from_an_outline() {
        // RTE-011, MD-057: the outline chosen in the options gives both their measures.
        use seized_core::outline::{Element, Kind, Outline, PointKind, add_point};
        use seized_geom::pt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut o = Outline::new(Kind::Extrusion);
        o.elements = vec![Element::Rectangle {
            corner: pt(0.0, 0.0),
            width: 30.0,
            height: 40.0,
        }];
        for (kind, x, y) in [
            (PointKind::WiringCombFront, 5.0, 40.0),
            (PointKind::WiringCombFront, 25.0, 40.0),
            (PointKind::WiringCombRear, 15.0, 0.0),
        ] {
            add_point(&mut o, kind, pt(x, y), None).unwrap();
        }
        let mechanics = &mut s.logic_ui.mechanics;
        mechanics
            .set_outline(LengthKind::WiringComb, Some(("Comb 30".into(), o)))
            .unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let surface = lg::of_item(&s.session().unwrap().doc, panel)
            .into_iter()
            .find(|o| o.text(lg::NAME_KEY) == "Front")
            .unwrap()
            .id;
        let profile = s.logic_ui.mechanics.profile_of(LengthKind::WiringComb);
        assert_eq!(profile, (30.0, 40.0));
        let points = ((50.0, 700.0), (250.0, 700.0));
        s.place_length_item(surface, LengthKind::WiringComb, profile, points)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let aids = seized_core::routing_aids3d::aids_in(doc, space);
        assert_eq!(aids.len(), 1);
        let cut = seized_core::routing_aids3d::Cuboid::of(aids[0]).unwrap();
        assert_eq!((cut.size.x, cut.size.y, cut.size.z), (200.0, 20.0, 40.0));
        let tag = seized_core::routing_aids3d::tag_of(doc, aids[0]);
        assert_eq!(tag, Some("U1"));
        let id = aids[0].id;
        s.delete_logic_element(id).unwrap();
    }

    #[test]
    fn an_enclosure_with_a_rail_and_a_free_panel_through_the_app() {
        // P3D-014, P3D-015, P3D-016 through the application: models stored and drawn.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let enc = s
            .place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let panel = p3::items_in(doc, space)
            .into_iter()
            .find(|o| o.text(p3::NAME_KEY) == "Mounting panel")
            .unwrap()
            .id;
        let surface = lg::of_item(doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(lg::Kind::MountingSurface))
            .unwrap()
            .id;
        let rail = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 100.0), (500.0, 100.0)),
            )
            .unwrap();
        let second = s.adopt_length(rail, -100.0).unwrap();
        // In a layout space of its own: at the origin it would lie inside the enclosure.
        let other = s.new_layout_space().unwrap();
        let free = s.place_free_panel(other, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(free).unwrap().text(m3::GROUPING_KEY), "MP2");
        assert_eq!(m3::groupings(doc, doc.get(second).unwrap()), ["MP1", "S1"]);
        assert_eq!(doc.get(enc).unwrap().text(m3::GROUPING_KEY), "S1");
        s.open_layout_space(space).unwrap();
        s.sync_view3d();
        // Body, door, panel, two rails.
        assert_eq!(s.view3d.scene.models.len(), 5);
        s.open_layout_space(other).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 1, "the free panel");
        // DEV-058: the free panel resizes; fully transparent, it is not drawn.
        s.resize_panel(free, (400.0, 500.0, 2.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            m3::panel_size(doc.get(free).unwrap()),
            Some((400.0, 500.0, 2.0))
        );
        let mut drawn = |percent| {
            let t = seized_core::value::Value::Int(percent);
            let c = vec![Change::set(free, m3::TRANSPARENCY_KEY, t)];
            s.commit_3d("t", c).unwrap();
            s.sync_view3d();
            let models = s.view3d.scene.models.iter();
            models.map(|m| m.color[3]).collect::<Vec<f32>>()
        };
        assert_eq!(drawn(0), [1.0]);
        assert_eq!(drawn(25), [0.75], "in part it shows through");
        assert_eq!(drawn(100), [0.0; 0]);
    }
}
