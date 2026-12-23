//! PLC reports (T5.24; spec RPT-016, FDEF-052, PLC-010; ADR-0081): the records of the PLC
//! diagram, PLC card overview and PLC address overview.
//!
//! A PLC point shown on a schematic page and on an overview page is one point (PLC-010):
//! reports take the multi-line or single-line representation and leave overview twins
//! out. Each point belongs to its device's card (PLC-003); its connected sensor or actuator
//! is what target tracking finds (PLC-024).

use crate::derived::Context;
use crate::form_fill::Record;
use crate::function::{Function, Representation};
use crate::object::{Document, Object};
use crate::report::{Item, parts_of, sorting_of};

pub const PLC_DIAGRAM: &str = "plc_diagram";
pub const PLC_CARD_OVERVIEW: &str = "plc_card_overview";
pub const PLC_ADDRESS_OVERVIEW: &str = "plc_address_overview";

/// The PLC report types, in the order they are generated.
pub const TYPES: [&str; 3] = [PLC_DIAGRAM, PLC_CARD_OVERVIEW, PLC_ADDRESS_OVERVIEW];

/// The records of PLC report `report_type`; none for other types.
pub fn records<'a>(ctx: &Context<'a>, report_type: &str) -> Option<Vec<Item<'a>>> {
    let cards = cards(ctx);
    Some(match report_type {
        PLC_DIAGRAM => diagram(ctx.doc, &cards),
        PLC_CARD_OVERVIEW => card_overview(ctx.doc, &cards),
        PLC_ADDRESS_OVERVIEW => address_overview(ctx.doc, &cards),
        _ => return None,
    })
}

/// A card with its DT and its points in order.
struct Card<'a> {
    card: &'a Object,
    dt: String,
    points: Vec<&'a Object>,
}

/// The project's cards by DT, each with its reportable points by plug and connection point
/// designation; points of no card are left out.
fn cards<'a>(ctx: &Context<'a>) -> Vec<Card<'a>> {
    let doc = ctx.doc;
    let c = &ctx.completion;
    let by_key = crate::plc::cards(doc, c);
    let mut out: Vec<Card<'a>> = by_key
        .values()
        .map(|card| Card {
            card,
            dt: crate::device_tag::shown(doc, card, c),
            points: Vec::new(),
        })
        .collect();
    for o in doc.of_class(crate::function::CLASS) {
        let f = Function(o);
        if !crate::plc::is_point(o)
            || !f.is_logical()
            || f.representation() == Representation::Overview
        {
            continue;
        }
        let Some(card) = by_key.get(&f.device_key(c)) else {
            continue;
        };
        if let Some(entry) = out.iter_mut().find(|x| x.card.id == card.id) {
            entry.points.push(o);
        }
    }
    let designation = |o: &Object| {
        format!(
            "{}:{}",
            crate::plc::plug_designation(doc, o),
            o.props
                .get(crate::symbol::POINT_DESIGNATION, 1)
                .and_then(crate::value::Value::as_text)
                .unwrap_or("")
        )
    };
    for card in &mut out {
        card.points.sort_by(|a, b| {
            crate::page::NaturalKey::new(&designation(a))
                .cmp(&crate::page::NaturalKey::new(&designation(b)))
                .then(a.id.cmp(&b.id))
        });
    }
    out.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.dt).cmp(&crate::page::NaturalKey::new(&b.dt))
    });
    out
}

/// The sensor or actuator target tracking reaches from point `o` (PLC-024); none when it
/// reaches neither.
fn sensor_actuator<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    match crate::plc_symbolic::track(doc, o, false) {
        crate::plc_symbolic::Tracked::Target(f, _) => doc.get(f),
        _ => None,
    }
}

fn item<'a>(doc: &'a Document, record: Record<'a>, sort_by: &Object) -> Item<'a> {
    let (identifiers, placement, output_group) = sorting_of(doc, sort_by);
    Item {
        record,
        identifiers,
        placement,
        output_group,
        ends: Vec::new(),
    }
}

/// A record headed by `card`: its parts and communication units (its bus ports).
fn card_record<'a>(doc: &'a Document, card: &Card<'a>, o: &'a Object) -> Record<'a> {
    let mut record = Record::with("record", o);
    record.objects.insert("plc_card".into(), vec![card.card]);
    let (refs, parts) = parts_of(doc, card.card);
    record.objects.insert("part_reference".into(), refs);
    record
        .objects
        .insert("part".into(), parts.iter().map(|(_, p)| *p).collect());
    record.objects.insert(
        "plc_card_communication_unit".into(),
        card.points
            .iter()
            .copied()
            .filter(|p| crate::plc::kind(p).is_some_and(crate::plc::Kind::is_bus_port))
            .collect(),
    );
    record.group = card.dt.clone();
    record.device = card.dt.clone();
    record.header = Some(card.card);
    record
}

/// One record per point of each card (RPT-016: the reportable connection points per PLC
/// card), with its connections, their targets and its sensor or actuator.
fn diagram<'a>(doc: &'a Document, cards: &[Card<'a>]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for card in cards {
        for p in &card.points {
            let mut record = card_record(doc, card, p);
            record
                .objects
                .insert("plc_connection_point".into(), vec![*p]);
            let mut connections = Vec::new();
            let mut targets: Vec<&Object> = Vec::new();
            for k in crate::connection::connections(doc) {
                let ends: Vec<crate::connection::End> =
                    [k.source(), k.target()].into_iter().flatten().collect();
                if !ends.iter().any(|e| e.function == p.id) {
                    continue;
                }
                connections.push(k.0);
                for e in ends {
                    if e.function != p.id
                        && let Some(t) = doc.get(e.function)
                        && !targets.iter().any(|x| x.id == t.id)
                    {
                        targets.push(t);
                    }
                }
            }
            record
                .objects
                .insert("connection".into(), connections.clone());
            record
                .objects
                .insert("connection_cable".into(), connections);
            record.objects.insert("target".into(), targets);
            if let Some(s) = sensor_actuator(doc, p) {
                record
                    .objects
                    .insert("connected_sensor_actuator".into(), vec![s]);
            }
            record.name = card.dt.clone();
            out.push(item(doc, record, p));
        }
    }
    out
}

/// One record per card (RPT-016: addressing), its points indexed with the sensor or
/// actuator of each at the same index.
fn card_overview<'a>(doc: &'a Document, cards: &[Card<'a>]) -> Vec<Item<'a>> {
    cards
        .iter()
        .map(|card| {
            let mut record = card_record(doc, card, card.card);
            record
                .objects
                .insert("plc_connection_point".into(), card.points.clone());
            let mut sensors = Vec::new();
            let mut at = Vec::new();
            for (n, p) in card.points.iter().enumerate() {
                if let Some(s) = sensor_actuator(doc, p) {
                    sensors.push(s);
                    at.push(n as i64 + 1);
                }
            }
            let key = "connected_sensor_actuator_per_connection_point";
            record.objects.insert(key.into(), sensors);
            record.positions.insert(key.into(), at);
            record.name = card.dt.clone();
            item(doc, record, card.card)
        })
        .collect()
}

/// One record per addressed point (RPT-016: the PLC addresses), by card and point.
fn address_overview<'a>(doc: &'a Document, cards: &[Card<'a>]) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for card in cards {
        for p in &card.points {
            if p.text(crate::plc::ADDRESS_KEY).trim().is_empty() {
                continue;
            }
            let mut record = Record::with("record", p);
            record.objects.insert("plc_addresses".into(), vec![*p]);
            record
                .objects
                .insert("plc_connection_point".into(), vec![*p]);
            record.group = card.dt.clone();
            record.device = card.dt.clone();
            record.header = Some(card.card);
            record.name = p.text(crate::plc::ADDRESS_KEY).to_string();
            out.push(item(doc, record, p));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::object::ObjectId;
    use crate::page::PageType;
    use crate::plc::tests::{DI, P, PORT, t};
    use crate::plc_symbolic::tests::{COIL, TERMINAL, signal, wire};
    use crate::point_logic::Signal;
    use crate::value::{Lang, Value};
    use seized_geom::pt;

    fn context(doc: &Document) -> Context<'_> {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        Context::new(doc, &settings, fmt)
    }

    fn ids(v: Option<&Vec<&Object>>) -> Vec<ObjectId> {
        v.map_or_else(Vec::new, |v| v.iter().map(|o| o.id).collect())
    }

    #[test]
    fn plc_reports_list_each_cards_points() {
        // RPT-016, FDEF-052: card A1 with DI 2 (wired through X1 to sensor B1), DI 1 and a
        // bus port; its overview twin of DI 1 is not reported again.
        let mut p = P::new(PageType::SchematicMultiLine);
        let card = p.add(
            crate::plc::BOX_DEFINITION,
            "A1",
            None,
            &[(crate::function::MAIN_KEY, Value::Bool(true))],
        );
        let di2 = p.point(DI, "A1", pt(0.0, 0.0), "2", &[]);
        let di1 = p.point(
            DI,
            "A1",
            pt(20.0, 0.0),
            "1",
            &[(crate::plc::ADDRESS_KEY, t("I0.0"))],
        );
        let port = p.point(PORT, "A1", pt(40.0, 0.0), "X1", &[]);
        let x = p.add(TERMINAL, "X1", Some(pt(0.0, 20.0)), &[]);
        let b = p.add(COIL, "B1", Some(pt(0.0, 40.0)), &[]);
        signal(&mut p, b, Signal::Sensor);
        wire(&mut p, (di2, 1), (x, 1));
        wire(&mut p, (x, 2), (b, 1));
        let twin = p.add(
            DI,
            "A1",
            None,
            &[(
                crate::function::REPRESENTATION_KEY,
                Value::Int(Representation::Overview.code()),
            )],
        );
        p.s.commit(
            "d",
            vec![Change::SetProp {
                id: twin,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: 1,
                value: Some(Value::Text("1".into())),
            }],
        )
        .unwrap();
        let doc = &p.s.doc;
        let ctx = context(doc);
        let rows = records(&ctx, PLC_DIAGRAM).unwrap();
        let points: Vec<ObjectId> = rows
            .iter()
            .map(|i| i.record.objects["plc_connection_point"][0].id)
            .collect();
        assert_eq!(points, [di1, di2, port], "by designation; no overview twin");
        assert!(
            rows.iter()
                .all(|i| ids(i.record.objects.get("plc_card")) == [card])
        );
        let r = &rows[1].record;
        assert_eq!(ids(r.objects.get("target")), [x]);
        assert_eq!(ids(r.objects.get("connected_sensor_actuator")), [b]);
        assert_eq!(ids(r.objects.get("plc_card_communication_unit")), [port]);
        // The card overview: one record, the sensor at DI 2's index.
        let rows = records(&ctx, PLC_CARD_OVERVIEW).unwrap();
        assert_eq!(rows.len(), 1);
        let r = &rows[0].record;
        assert_eq!(ids(r.objects.get("plc_connection_point")), [di1, di2, port]);
        assert_eq!(
            r.object("connected_sensor_actuator_per_connection_point", 2)
                .map(|o| o.id),
            Some(b)
        );
        assert_eq!(
            r.object("connected_sensor_actuator_per_connection_point", 1),
            None
        );
        // The address overview: the addressed point only.
        let rows = records(&ctx, PLC_ADDRESS_OVERVIEW).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(ids(rows[0].record.objects.get("plc_addresses")), [di1]);
        assert!(records(&ctx, "parts_list").is_none());
    }
}
