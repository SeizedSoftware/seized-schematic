//! Exchange parts of enclosures (P3D-042): the part selection, the choice of a variant of the
//! new part's 3D macro, and the exchange.

use std::path::PathBuf;

use seized_core::command::Change;
use seized_core::exchange3d as x3;
use seized_core::macros::Kind;
use seized_core::object::ObjectId;
use seized_core::part_reference::{self as pr, Row};
use seized_core::part_structure as ps;
use seized_core::parts::Part;
use seized_core::placement3d as p3;
use seized_core::value::Value;
use seized_store::macro_file;

use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// The variants of a 3D macro: letter and description.
type Variants = Vec<(char, String)>;

/// Exchange parts while it asks.
pub struct Exchange {
    enclosures: Vec<ObjectId>,
    pub(crate) chooser: Option<Box<PartsEditor>>,
    /// The part chosen, its 3D macro's variants, and the one taken.
    chosen: Option<(ObjectId, Variants, char)>,
}

impl AppState {
    /// Exchange parts (P3D-042) of enclosures `ids`: asks for the new part.
    pub fn ask_exchange_enclosures(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let enclosure = |id: &ObjectId| doc.get(*id).is_some_and(x3::is_enclosure);
        let enclosures: Vec<ObjectId> = ids.iter().copied().filter(enclosure).collect();
        if enclosures.is_empty() {
            return Err("Select an enclosure".into());
        }
        self.exchange3d = Some(Exchange {
            enclosures,
            chooser: Some(self.part_chooser()?),
            chosen: None,
        });
        Ok(())
    }

    /// The 3D macro of part `part` of the parts database, with the variant the part names.
    fn enclosure_macro(&self, part: ObjectId) -> Option<(PathBuf, Option<char>)> {
        let doc = &self.parts.as_ref()?.session.doc;
        let m = seized_core::part_macro::graphical(doc.get(part)?)?;
        let at = self.macro_location(&m);
        (Kind::of_path(&at.0) == Some(Kind::Layout3d)).then_some(at)
    }

    /// Exchanges enclosures `ids` for part `part` of the parts database, drawn by variant
    /// `letter` of its 3D macro when it has one. Returns what was not taken over.
    pub fn exchange_enclosures(
        &mut self,
        ids: &[ObjectId],
        part: ObjectId,
        letter: Option<char>,
    ) -> Result<Vec<String>, String> {
        let body = match self.enclosure_macro(part) {
            Some((path, named)) => Some(crate::macro3d_ui::read_body(&path, letter.or(named))?),
            None => None,
        };
        if let Some(b) = &body {
            self.store_body(b)?;
        }
        let central = self.parts.as_ref().ok_or("no parts database is open")?;
        let central = central.session.doc.clone();
        let record = central.get(part).ok_or("the part no longer exists")?;
        let row = Row::new(Part(record).number(), Part(record).variant());
        // The box of the macro where the part says no size.
        let [w, h, d] = seized_core::devices3d::dimensions(record);
        let drawn = body.as_ref().map(|b| b.size);
        let size = (
            w.or(drawn.map(|s| s.0)),
            d.or(drawn.map(|s| s.1)),
            h.or(drawn.map(|s| s.2)),
        );
        let (Some(w), Some(d), Some(h)) = size else {
            return Err("The part has neither a 3D macro nor width, height and depth".into());
        };
        let to = x3::NewEnclosure {
            size: (w, d, h),
            body: body.as_ref().map(|b| &*b.body),
        };
        let provided = ps::accessory_parts(&central, record);

        let (changes, without, unplaced) = self.with_store(|doc, store| {
            let wanted = [(row.number.clone(), row.variant.clone())];
            let mut changes = pr::store_parts(doc, &central, &wanted)?;
            let mut copy = doc.clone();
            seized_core::collision3d::apply(&mut copy, &changes);
            let (mut without, mut unplaced) = (Vec::new(), Vec::new());
            for id in ids {
                let (c, lost) = x3::enclosure(&copy, *id, &to, store)?;
                seized_core::collision3d::apply(&mut copy, &c);
                changes.extend(c);
                unplaced.extend(lost);
                // The accessories stay that the new enclosure takes too.
                let o = copy.get(*id).ok_or("the enclosure no longer exists")?;
                let holder = p3::part_holder(&copy, o).id;
                // As a mounting panel, an enclosure is its device's main function, which
                // carries the part.
                let main = Change::set(holder, seized_core::function::MAIN_KEY, Value::Bool(true));
                seized_core::collision3d::apply(&mut copy, std::slice::from_ref(&main));
                changes.push(main);
                let mut rows = vec![row.clone()];
                for r in pr::rows(&copy, holder).into_iter().skip(1) {
                    if provided.contains(&r.number) {
                        rows.push(r);
                    } else {
                        without.push(r.number);
                    }
                }
                let c = pr::set_rows(&copy, holder, &rows)?;
                seized_core::collision3d::apply(&mut copy, &c);
                changes.extend(c);
            }
            Ok((changes, without, unplaced))
        })?;
        self.commit_sizes_3d("Exchange parts", changes)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let label = |id: &ObjectId| doc.get(*id).map(|o| seized_core::devices3d::label(doc, o));
        let names = unplaced.iter().filter_map(label);
        Ok(without.into_iter().chain(names).collect())
    }

    /// Exchanges as chosen and says what was not taken over.
    fn finish_exchange(&mut self, x: &Exchange, part: ObjectId, letter: Option<char>) {
        self.status = match self.exchange_enclosures(&x.enclosures, part, letter) {
            Ok(left) if left.is_empty() => String::new(),
            Ok(left) => {
                let text = self.i18n.tr("Not taken over, to be placed by hand: {0}");
                text.replace("{0}", &left.join(", "))
            }
            Err(e) => e,
        };
    }
}

/// The windows of Exchange parts.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut x) = state.exchange3d.take() else {
        return;
    };
    let i = state.i18n.clone();
    let Some((part, variants, mut letter)) = x.chosen.take() else {
        let picked = crate::parts_editor::chooser_window(
            state,
            ctx,
            &i,
            i.tr("Part selection"),
            "enclosure_part",
            &mut x.chooser,
        );
        match picked.and_then(|ids| ids.first().copied()) {
            Some(part) => {
                let at = state.enclosure_macro(part);
                let read = at.as_ref().map(|(path, _)| macro_file::variants(path));
                let variants: Variants = match read {
                    Some(Ok(all)) => all.into_iter().map(|v| (v.letter, v.description)).collect(),
                    _ => Vec::new(),
                };
                let named = at.and_then(|(_, letter)| letter);
                if variants.len() > 1 {
                    let first = named.unwrap_or(variants[0].0);
                    x.chosen = Some((part, variants, first));
                    state.exchange3d = Some(x);
                } else {
                    state.finish_exchange(&x, part, named);
                }
            }
            // Cancelled when the chooser is closed.
            None if x.chooser.is_none() => {}
            None => state.exchange3d = Some(x),
        }
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Choose the macro variant"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            for (l, description) in &variants {
                ui.radio_value(&mut letter, *l, format!("{l}  {description}"));
            }
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => state.finish_exchange(&x, part, Some(letter)),
        Some(false) => {}
        None => {
            x.chosen = Some((part, variants, letter));
            state.exchange3d = Some(x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::mechanics3d::{self as m3, EnclosureType, LengthKind};
    use seized_core::object::Document;
    use seized_core::{part_data, parts};

    #[test]
    fn an_enclosure_is_exchanged_with_its_equipment_and_shared_accessories() {
        // P3D-042: equipment stays on its panel; an accessory the new part lacks is named.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let size = (800.0, 300.0, 1000.0);
        let kind = EnclosureType::Component;
        let enclosure = s.place_enclosure(space, size, kind).unwrap();
        let on = crate::devices3d_ui::surfaces(&s.session().unwrap().doc, space);
        let on = on[0].0;
        let points = ((100.0, 200.0), (400.0, 200.0));
        let profile = (35.0, 7.5);
        let rail = LengthKind::MountingRail;
        let rail = s.place_length_item(on, rail, profile, points).unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let mut make = |number: &str, size: Option<[f64; 3]>| {
            let (id, c) = parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            let keys = [
                part_data::WIDTH_KEY,
                part_data::HEIGHT_KEY,
                seized_core::devices3d::PART_DEPTH_KEY,
            ];
            let values = keys.into_iter().zip(size.into_iter().flatten());
            let c = values.map(|(k, v)| Change::set(id, k, Value::Dec(v)));
            db.session.commit("s", c.collect()).unwrap();
            id
        };
        for number in ["Old", "Plinth", "Lamp"] {
            make(number, None);
        }
        let bare = make("Bare", None);
        let new = make("New", Some([1000.0, 1200.0, 400.0]));
        let row = [(ps::ACC_PART_KEY, Value::Text("Plinth".into()))];
        let (_, c) = ps::ACCESSORIES.add(&db.session.doc, new, &row);
        db.session.commit("a", vec![c]).unwrap();
        let main = seized_core::function::MAIN_KEY;
        let main = Change::set(enclosure, main, Value::Bool(true));
        s.commit_3d("main", vec![main]).unwrap();
        let rows = ["Old", "Plinth", "Lamp"].map(|n| Row::new(n, ""));
        let c = pr::set_rows(&s.session().unwrap().doc, enclosure, &rows).unwrap();
        s.commit_sizes_3d("rows", c).unwrap();

        assert!(s.exchange_enclosures(&[enclosure], bare, None).is_err());
        let left = s.exchange_enclosures(&[enclosure], new, None).unwrap();
        assert_eq!(left, ["Lamp"]);
        let doc = |s: &AppState| -> Document { s.session().unwrap().doc.clone() };
        let now = doc(&s);
        let numbers = |d: &Document| -> Vec<String> {
            pr::rows(d, enclosure)
                .into_iter()
                .map(|r| r.number)
                .collect()
        };
        assert_eq!(numbers(&now), ["New", "Plinth"]);
        let o = now.get(enclosure).unwrap();
        assert_eq!(o.text(m3::ENCLOSURE_SIZE_KEY), "1000,400,1200");
        assert_eq!(p3::part_of(&now, o).unwrap().text(parts::NUMBER_KEY), "New");
        assert!(now.get(rail).is_some_and(|r| r.parent.is_some()));
        assert_eq!(numbers(&now), numbers(&doc(&s)));
        // One step to undo.
        s.project.as_mut().unwrap().session.undo().unwrap();
        assert_eq!(numbers(&doc(&s)), ["Old", "Plinth", "Lamp"]);
    }
}
