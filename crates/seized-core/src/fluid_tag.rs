//! Fluid device tags (T7.9, ADR-0108; spec FLU-017…022): the ISO 1219-2 scheme of media
//! code, circuit number and item number in the device identifier (`P0.1`), with the
//! higher-level function number in the function designation block.
//!
//! The device identifier's split (`device_tag::DeviceIdentifier`) carries the parts: its
//! letters are the media code, its counter the circuit, its subcounter the item.

use crate::command::Change;
use crate::device_tag::DeviceIdentifier;
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::trade::{self, Trade};
use crate::value::Value;

/// Project setting (FLU-017): the trade's media code is the identifier of fluid devices.
pub const MEDIA_CODE_SETTING: &str = "project.fluid.media_code";
/// Project setting (FLU-017): the media code shows in the graphic; off, displayed DTs of
/// fluid devices leave it out, full DTs keep it.
pub const SHOW_MEDIA_CODE_SETTING: &str = "project.fluid.show_media_code";

/// Project setting (FLU-019): pasted and inserted fluid devices keep their item number and
/// take the next free circuit numbers ("Number circuit number if existing").
pub const NUMBER_CIRCUIT_SETTING: &str = "project.fluid.number_circuit";

/// The ISO 1219-2 media code of trade `t` (ADR-0108); none for fluid power in general and
/// non-fluid trades.
pub fn media_code(t: Trade) -> Option<&'static str> {
    Some(match t {
        Trade::Hydraulics => "H",
        Trade::Pneumatics => "P",
        Trade::Cooling => "C",
        Trade::CoolingLubricant => "K",
        Trade::Lubrication => "L",
        Trade::GasEngineering => "G",
        _ => return None,
    })
}

/// The parts of an ISO 1219-2 device identifier: media code, circuit and item.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Parts {
    pub media: String,
    pub circuit: u64,
    pub item: u64,
}

impl Parts {
    /// `P0.1` into its parts; none when it is not media code, circuit, `.` and item.
    pub fn parse(s: &str) -> Option<Parts> {
        let d = DeviceIdentifier::parse(s);
        if !d.prefix.is_empty() || d.letters.is_empty() || d.separator != "." {
            return None;
        }
        Some(Parts {
            media: d.letters,
            circuit: d.counter.parse().ok()?,
            item: d.subcounter.parse().ok()?,
        })
    }

    pub fn text(&self) -> String {
        format!("{}{}.{}", self.media, self.circuit, self.item)
    }
}

/// Whether `o` is a fluid device: a function of a fluid trade (ADR-0108).
pub fn is_fluid(o: &Object) -> bool {
    o.class == function::CLASS && trade::of(o).is_fluid()
}

/// The ISO 1219-2 parts of every fluid device of the project, each once per function.
fn all(doc: &Document) -> Vec<(ObjectId, Parts)> {
    doc.of_class(function::CLASS)
        .filter(|o| is_fluid(o))
        .filter_map(|o| Some((o.id, Parts::parse(o.text(Block::Device.key()))?)))
        .collect()
}

/// The tags in use with media code `media`, by circuit and item, each once (FLU-021).
pub fn in_use(doc: &Document, media: &str) -> std::collections::BTreeSet<Parts> {
    all(doc)
        .into_iter()
        .map(|(_, p)| p)
        .filter(|p| p.media == media)
        .collect()
}

/// The next free item number of `media` and `circuit` (FLU-019, FLU-021): one more than the
/// highest, 1 for none.
pub fn next_item(doc: &Document, media: &str, circuit: u64) -> u64 {
    all(doc)
        .iter()
        .filter(|(_, p)| p.media == media && p.circuit == circuit)
        .map(|(_, p)| p.item)
        .max()
        .map_or(1, |m| m + 1)
}

/// The next free circuit number of `media` (FLU-021): one more than the highest, 0 for none.
pub fn next_circuit(doc: &Document, media: &str) -> u64 {
    all(doc)
        .iter()
        .filter(|(_, p)| p.media == media)
        .map(|(_, p)| p.circuit + 1)
        .max()
        .unwrap_or(0)
}

/// The circuit of the fluid device of `media` placed last (FLU-019: the circuit stays
/// constant); 0 for none. Object ids grow with their creation, so the highest is the last.
fn last_circuit(doc: &Document, media: &str) -> u64 {
    all(doc)
        .into_iter()
        .filter(|(_, p)| p.media == media)
        .max_by_key(|(id, _)| *id)
        .map_or(0, |(_, p)| p.circuit)
}

/// The device identifier a new fluid device of trade `t` proposes (FLU-019): its media code,
/// the circuit of the last one placed, and the next free item of that circuit. None for a
/// trade without a media code.
pub fn propose(doc: &Document, t: Trade) -> Option<String> {
    let media = media_code(t)?;
    let circuit = last_circuit(doc, media);
    Some(
        Parts {
            media: media.into(),
            circuit,
            item: next_item(doc, media, circuit),
        }
        .text(),
    )
}

/// The changes numbering pasted fluid devices `copies` (FLU-019, "Number circuit number if
/// existing"): off, each keeps its circuit and takes the next free item; on, each keeps its
/// item and takes the next circuit that does not have the item yet. Copies without the scheme are left alone.
pub fn number_copies(doc: &Document, copies: &[ObjectId], circuits: bool) -> Vec<Change> {
    // The project as it becomes, one copy after the other.
    let mut scratch = doc.clone();
    let mut out = Vec::new();
    for id in copies {
        let Some(o) = scratch.get(*id) else { continue };
        let Some(mut p) = Parts::parse(o.text(Block::Device.key())) else {
            continue;
        };
        // The copy does not count against itself.
        let mut without = scratch.clone();
        without.remove(*id);
        if circuits {
            let taken: std::collections::HashSet<u64> = all(&without)
                .into_iter()
                .filter(|(_, x)| x.media == p.media && x.item == p.item)
                .map(|(_, x)| x.circuit)
                .collect();
            while taken.contains(&p.circuit) {
                p.circuit += 1;
            }
        } else {
            p.item = next_item(&without, &p.media, p.circuit);
        }
        let c = Change::set(*id, Block::Device.key(), Value::Text(p.text()));
        crate::compress::apply_to(&mut scratch, &c);
        out.push(c);
    }
    out
}

/// The changes numbering the items of `devices` offline (FLU-020): `start`, then each next
/// `increment` higher, in the order given; media code and circuit stay.
pub fn number_items(
    doc: &Document,
    devices: &[ObjectId],
    start: u64,
    increment: u64,
) -> Vec<Change> {
    let mut out = Vec::new();
    let mut n = start;
    for id in devices {
        let Some(o) = doc.get(*id) else { continue };
        let Some(mut p) = Parts::parse(o.text(Block::Device.key())) else {
            continue;
        };
        p.item = n;
        n += increment;
        if p.text() != o.text(Block::Device.key()) {
            out.push(Change::set(*id, Block::Device.key(), Value::Text(p.text())));
        }
    }
    out
}

/// The changes giving `devices` circuit `circuit` (FLU-022: one circuit for many at once).
pub fn set_circuit(doc: &Document, devices: &[ObjectId], circuit: u64) -> Vec<Change> {
    devices
        .iter()
        .filter_map(|id| {
            let o = doc.get(*id)?;
            let mut p = Parts::parse(o.text(Block::Device.key()))?;
            p.circuit = circuit;
            (p.text() != o.text(Block::Device.key()))
                .then(|| Change::set(*id, Block::Device.key(), Value::Text(p.text())))
        })
        .collect()
}

/// The displayed device identifier of fluid device `o` with the media code hidden in the
/// graphic (FLU-017): its circuit and item.
pub fn without_media_code(id: &str) -> String {
    match Parts::parse(id) {
        Some(p) => format!("{}.{}", p.circuit, p.item),
        None => id.to_string(),
    }
}

/// Whether `o`'s DT shows without its media code (FLU-017).
pub fn hides_media_code(o: &Object, s: &crate::device_tag::DtSettings) -> bool {
    s.hide_media_code && is_fluid(o) && !Function(o).block(Block::Device).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::format::Choice;
    use crate::props::{PropertyRegistry, class};

    struct Fixture {
        s: Session,
        page: ObjectId,
        key: String,
    }

    /// A fluid page of trade pneumatics.
    fn fixture() -> Fixture {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props.insert_raw(
            "page_type",
            0,
            Value::Text(crate::page::PageType::FluidSchematic.key().into()),
        );
        page.props
            .insert_raw(trade::PAGE_KEY, 0, Value::Int(Trade::Pneumatics.code()));
        let id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.key
                    .starts_with("fluid_power/valve_distributor_and_logic_item/valve/")
            })
            .unwrap()
            .key
            .clone();
        Fixture { s, page: id, key }
    }

    impl Fixture {
        /// A valve tagged `dt`, or as online numbering proposes it.
        fn valve(&mut self, dt: Option<&str>) -> ObjectId {
            let online = crate::numbering::Online {
                fluid_media_code: true,
                ..Default::default()
            };
            let page = self.s.doc.get(self.page).cloned();
            let dt = dt.map(str::to_string).unwrap_or_else(|| {
                crate::numbering::device_identifier(
                    &self.s.doc,
                    &crate::numbering::Placement {
                        blocks: &[],
                        page: page.as_ref(),
                        at: None,
                    },
                    &self.key,
                    "V",
                    &online,
                    false,
                )
                .unwrap()
            });
            let (id, ch) = function::create(
                &self.s.doc,
                self.page,
                &self.key,
                &[(Block::Device, dt)],
                &Default::default(),
            )
            .unwrap();
            self.s.commit("v", ch).unwrap();
            id
        }

        fn dt(&self, id: ObjectId) -> String {
            self.s
                .doc
                .get(id)
                .unwrap()
                .text(Block::Device.key())
                .to_string()
        }
    }

    #[test]
    fn a_new_pneumatic_valve_proposes_the_next_item() {
        // FLU-017 acceptance: trade pneumatics, a new valve proposes P0.1. FLU-019: with
        // P0.1…P0.5, three new ones become P0.6, P0.7, P0.8.
        let mut f = fixture();
        let first = f.valve(None);
        assert_eq!(f.dt(first), "P0.1");
        for _ in 0..4 {
            f.valve(None);
        }
        let ids: Vec<ObjectId> = (0..3).map(|_| f.valve(None)).collect();
        let new: Vec<String> = ids.iter().map(|id| f.dt(*id)).collect();
        assert_eq!(new, ["P0.6", "P0.7", "P0.8"]);
        // The media code hidden in the graphic: 0.1 shown, P0.1 kept.
        let mut c = crate::device_tag::Completion::default();
        c.dt.hide_media_code = true;
        let shown = crate::device_tag::shown(&f.s.doc, f.s.doc.get(first).unwrap(), &c);
        assert!(shown.ends_with("0.1") && !shown.contains('P'), "{shown}");
        assert_eq!(f.dt(first), "P0.1");
    }

    #[test]
    fn pasted_copies_take_the_next_item_or_circuit() {
        // FLU-019: P0.1, P0.2 and P1.6 exist; a copy of P0.1 pasted three times becomes
        // P0.3, P0.4, P0.5, or with "number circuit number" P1.1, P2.1, P3.1.
        for (circuits, expected) in [
            (false, ["P0.3", "P0.4", "P0.5"]),
            (true, ["P1.1", "P2.1", "P3.1"]),
        ] {
            let mut f = fixture();
            for dt in ["P0.1", "P0.2", "P1.6"] {
                f.valve(Some(dt));
            }
            let copies: Vec<ObjectId> = (0..3).map(|_| f.valve(Some("P0.1"))).collect();
            let ch = number_copies(&f.s.doc, &copies, circuits);
            f.s.commit("n", ch).unwrap();
            let got: Vec<String> = copies.iter().map(|id| f.dt(*id)).collect();
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn offline_numbering_next_free_numbers_and_one_circuit_for_many() {
        // FLU-020: P1.1, P1.2, P1.3 with start 5 and increment 3 become P1.5, P1.8, P1.11.
        let mut f = fixture();
        let ids: Vec<ObjectId> = ["P1.1", "P1.2", "P1.3"]
            .iter()
            .map(|dt| f.valve(Some(dt)))
            .collect();
        let ch = number_items(&f.s.doc, &ids, 5, 3);
        f.s.commit("n", ch).unwrap();
        let got: Vec<String> = ids.iter().map(|id| f.dt(*id)).collect();
        assert_eq!(got, ["P1.5", "P1.8", "P1.11"]);
        // FLU-021: with H1.1, H3.7, H4.5 the next free circuit is 5, the next item of
        // circuit 3 is 8.
        let mut g = fixture();
        for dt in ["H1.1", "H3.7", "H4.5"] {
            g.valve(Some(dt));
        }
        assert_eq!(next_circuit(&g.s.doc, "H"), 5);
        assert_eq!(next_item(&g.s.doc, "H", 3), 8);
        // FLU-022: circuit 3 set on four valves in one pass.
        let four: Vec<ObjectId> = (0..4)
            .map(|k| g.valve(Some(&format!("P0.{}", k + 1))))
            .collect();
        let ch = set_circuit(&g.s.doc, &four, 3);
        assert_eq!(ch.len(), 4);
        g.s.commit("c", ch).unwrap();
        assert!(four.iter().all(|id| g.dt(*id).starts_with("P3.")));
    }

    #[test]
    fn a_prefix_before_the_media_code_is_a_structure_error() {
        // FLU-018 acceptance: under ISO 1219-2 a prefix on a fluid DT is reported.
        let mut f = fixture();
        let v = f.valve(Some("P0.1"));
        let mut settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let check = |settings: &crate::settings::Settings, id: &str| {
            crate::device_tag::SyntaxCheck::from_settings(settings).check_dt(
                f.s.doc.get(v),
                &[(Block::Device, id.to_string())],
                &crate::identifier::Syntax::default(),
            )
        };
        assert!(check(&settings, "3P0.1").is_empty(), "nothing is checked");
        // The fluid rules are their own: the electrical ones do not reach a fluid device.
        settings
            .set("project.dt_check.devices.enabled", Value::Bool(true))
            .unwrap();
        assert!(check(&settings, "p0.1").is_empty());
        settings
            .set("project.dt_check.fluid.enabled", Value::Bool(true))
            .unwrap();
        assert_eq!(check(&settings, "p0.1").len(), 1, "upper-case letters only");
        assert!(
            check(&settings, "3P0.1").is_empty(),
            "prefixes are permitted"
        );
        settings.set(MEDIA_CODE_SETTING, Value::Bool(true)).unwrap();
        let found = check(&settings, "3P0.1");
        assert_eq!(found.len(), 1);
        assert!(found[0].messages[0].contains("media code"));
        assert_eq!(found[0].positions, [0]);
        assert!(check(&settings, "P0.1").is_empty());
    }
}
