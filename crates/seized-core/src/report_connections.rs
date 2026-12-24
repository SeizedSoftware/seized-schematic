//! Connection and cable reports (T5.23; spec RPT-016, FDEF-048, FDEF-049, MD-033, CAB-009,
//! RPT-021; ADR-0080): the records of the connection list, device-connection diagram, cable
//! diagram, cable overview, cable-connection diagram and potential overview.
//!
//! A connection's ends are its source and target functions. In cable reports a cable
//! connection's devices are, with the project setting "apply source/target of cable
//! connections from connections", the connection's own ends; otherwise the cable's source
//! and target (CAB-007, CAB-008, RPT-021). Cables with fewer connections than the project's
//! minimum are left out of cable reports (RPT-021).

use crate::derived::Context;
use crate::form_fill::Record;
use crate::function::Function;
use crate::object::{Document, Object};
use crate::report::{Item, RecordSettings, parts_of, sorting_of};
use crate::report_terminals::{add_steps, cable_index, side};

pub const CONNECTION_LIST: &str = "connection_list";
pub const DEVICE_CONNECTION_DIAGRAM: &str = "device_connection_diagram";
pub const CABLE_DIAGRAM: &str = "cable_diagram";
pub const CABLE_OVERVIEW: &str = "cable_overview";
pub const CABLE_CONNECTION_DIAGRAM: &str = "cable_connection_diagram";
pub const POTENTIAL_OVERVIEW: &str = "potential_overview";
pub const CABLE_ASSIGNMENT_DIAGRAM: &str = "cable_assignment_diagram";

/// FLU-032: the connections of each conduit, piping and hose line.
pub const CONDUIT_LINE_PLAN: &str = "conduit_line_plan";

/// The connection and cable report types, in the order they are generated.
pub const TYPES: [&str; 8] = [
    CONNECTION_LIST,
    DEVICE_CONNECTION_DIAGRAM,
    CABLE_DIAGRAM,
    CABLE_OVERVIEW,
    CABLE_CONNECTION_DIAGRAM,
    CABLE_ASSIGNMENT_DIAGRAM,
    CONDUIT_LINE_PLAN,
    POTENTIAL_OVERVIEW,
];

/// The forms a cable names for its diagrams (CAB-009, RPT-028), and the flags that keep it
/// out of a cable report.
pub const DIAGRAM_FORM_KEY: &str = "cable_diagram_form";
pub const CONNECTION_DIAGRAM_FORM_KEY: &str = "cable_connection_diagram_form";
/// CAB-033: only cables naming one get a cable assignment diagram, one block per form.
pub const ASSIGNMENT_FORM_KEY: &str = "cable_assignment_diagram_form";

fn form_key(report_type: &str) -> Option<&'static str> {
    match report_type {
        CABLE_DIAGRAM => Some(DIAGRAM_FORM_KEY),
        CABLE_CONNECTION_DIAGRAM => Some(CONNECTION_DIAGRAM_FORM_KEY),
        CABLE_ASSIGNMENT_DIAGRAM => Some(ASSIGNMENT_FORM_KEY),
        _ => None,
    }
}

fn suppression_key(report_type: &str) -> Option<&'static str> {
    match report_type {
        CABLE_DIAGRAM => Some("no_output_to_cable_diagram"),
        CABLE_OVERVIEW => Some("no_output_to_cable_overview"),
        CABLE_CONNECTION_DIAGRAM => Some("no_output_to_cable_connection_diagram"),
        _ => None,
    }
}

/// The form `cable`'s main function names for `report_type`, if any.
fn own_form(cable: &Object, report_type: &str) -> Option<String> {
    let f = cable.text(form_key(report_type)?).trim();
    (!f.is_empty()).then(|| f.to_string())
}

/// The forms the project's cables name for report type `report_type` (RPT-028): what
/// generating it needs the project to hold.
pub fn own_forms(doc: &Document, report_type: &str) -> Vec<String> {
    let mut out: Vec<String> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| crate::cable::is_cable(o) && !crate::cable::is_conduit(o))
        .filter_map(|o| own_form(o, report_type))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The records of connection or cable report `report_type`; none for other types.
pub fn records<'a>(
    ctx: &Context<'a>,
    report_type: &str,
    settings: &RecordSettings,
    form: &crate::form::Form,
) -> Option<Vec<Item<'a>>> {
    let cd = &form.connection_diagram;
    Some(match report_type {
        CONNECTION_LIST => connection_list(ctx),
        DEVICE_CONNECTION_DIAGRAM => device_connection_diagram(ctx, cd),
        CABLE_DIAGRAM | CONDUIT_LINE_PLAN => cable_rows(ctx, settings, report_type, None),
        CABLE_CONNECTION_DIAGRAM => cable_rows(ctx, settings, report_type, Some(cd)),
        CABLE_OVERVIEW => cable_overview(ctx, settings, CABLE_OVERVIEW),
        CABLE_ASSIGNMENT_DIAGRAM => cable_overview(ctx, settings, CABLE_ASSIGNMENT_DIAGRAM),
        POTENTIAL_OVERVIEW => potential_overview(ctx.doc),
        _ => return None,
    })
}

/// The item of `record`, sorting under `sort_by`'s identifiers, or under those of each of
/// `ends` with "use source/target" (RPT-018).
fn item<'a>(doc: &'a Document, record: Record<'a>, sort_by: &Object, ends: &[&Object]) -> Item<'a> {
    let (identifiers, placement, output_group) = sorting_of(doc, sort_by);
    Item {
        record,
        identifiers,
        placement,
        output_group,
        ends: ends.iter().map(|e| sorting_of(doc, e).0).collect(),
    }
}

/// The functions at a cable's source and target (CAB-007), none when it has no ends.
fn cable_ends<'a>(ctx: &Context<'a>, cable: &crate::cable::Cable) -> Vec<&'a Object> {
    let doc = ctx.doc;
    crate::cable::source_target(doc, cable, &ctx.completion, &ctx.pages, ctx.cable_ends)
        .map(|(s, t)| [s, t].into_iter().filter_map(|id| doc.get(id)).collect())
        .unwrap_or_default()
}

/// A connection's part, from the project's store (CON-026), and its reference: the
/// connection itself carries the part number.
fn connection_part<'a>(doc: &'a Document, k: &Object) -> Option<&'a Object> {
    let number = k.text(crate::connection_data::PART_NUMBER_KEY);
    if number.is_empty() {
        return None;
    }
    crate::part_reference::stored(
        doc,
        number,
        k.text(crate::connection_data::PART_VARIANT_KEY),
    )
}

/// The devices at a connection's source and target, with their parts.
fn add_ends<'a>(
    record: &mut Record<'a>,
    doc: &'a Document,
    source: &'a Object,
    target: &'a Object,
) {
    for (name, f) in [("source", source), ("target", target)] {
        record.objects.insert(format!("device_{name}"), vec![f]);
        let (refs, parts) = parts_of(doc, f);
        record
            .objects
            .insert(format!("part_reference_{name}"), refs);
        record.objects.insert(
            format!("part_{name}"),
            parts.iter().map(|(_, p)| *p).collect(),
        );
    }
}

/// A row of one connection hands its ends the connection points it joins, as the slot of
/// their indexed properties, so a form can name an end by its point (`-K1:2`, ADR-0191).
fn add_end_points(record: &mut Record<'_>, source: usize, target: usize) {
    for (name, point) in [("source", source), ("target", target)] {
        if let Ok(slot) = u16::try_from(point) {
            record.slots.insert(format!("device_{name}"), slot);
        }
    }
}

/// One record per connection (FDEF-048), placed or not (CON-033: unplaced connections are
/// reported too), by source DT and point.
/// The definition of the wire harness or cable unit connection `k` belongs to by name.
fn harness_definition<'a>(doc: &'a Document, k: &Object) -> Option<&'a Object> {
    let (kind, name) = crate::harness::membership(k)?;
    doc.of_class(crate::function::CLASS).find(|o| {
        crate::harness::definition_kind(o) == Some(kind) && o.text(kind.name_key()) == name
    })
}

fn connection_list<'a>(ctx: &Context<'a>) -> Vec<Item<'a>> {
    let doc = ctx.doc;
    let cables = cable_index(doc, &ctx.completion);
    let mut out: Vec<(String, usize, Item<'a>)> = Vec::new();
    for k in crate::connection::connections(doc) {
        let (Some(s), Some(t)) = (k.source(), k.target()) else {
            continue;
        };
        let (Some(source), Some(target)) = (doc.get(s.function), doc.get(t.function)) else {
            continue;
        };
        let mut record = Record::with("record", k.0);
        record.objects.insert("connection".into(), vec![k.0]);
        add_ends(&mut record, doc, source, target);
        add_end_points(&mut record, s.point, t.point);
        if let Some(cable) = cables.get(&k.0.id).and_then(|c| doc.get(*c)) {
            record.objects.insert("cable".into(), vec![cable]);
        }
        // RPT-016~, ADR-0111: the connection's wire harness definition and its parts.
        if let Some(def) = harness_definition(doc, k.0) {
            record.objects.insert("wire_harness".into(), vec![def]);
            let (refs, parts) = crate::report::parts_of(doc, def);
            record
                .objects
                .insert("wire_harness_part_reference".into(), refs);
            record.objects.insert(
                "wire_harness_part".into(),
                parts.into_iter().map(|(_, p)| p).collect(),
            );
        }
        if let Some(p) = connection_part(doc, k.0) {
            record.objects.insert("connection_part".into(), vec![p]);
            record
                .objects
                .insert("connection_part_reference".into(), vec![k.0]);
        }
        let dt = crate::device_tag::shown(doc, source, &ctx.completion);
        record.name = crate::device_tag::shown(doc, k.0, &ctx.completion);
        record.device = dt.clone();
        record.group = dt.clone();
        record.header = Some(source);
        out.push((dt, s.point, item(doc, record, source, &[source, target])));
    }
    out.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.0)
            .cmp(&crate::page::NaturalKey::new(&b.0))
            .then(a.1.cmp(&b.1))
    });
    out.into_iter().map(|(_, _, i)| i).collect()
}

/// Whether `f` is reported in the device-connection diagram: a function with connection
/// points that is no terminal, pin, cable or shield (their own reports cover them).
fn device_function(f: &Object) -> bool {
    !crate::terminal::is_terminal(f)
        && !crate::plug::is_pin(f)
        && !crate::cable::is_cable(f)
        && !crate::cable::is_shield(f)
        && Function(f).point_count() > 0
}

/// One record per function of each device with connection points (MD-033), its targets by
/// side traced through terminals (the last target); the device is the header.
fn device_connection_diagram<'a>(
    ctx: &Context<'a>,
    cd: &crate::form::ConnectionDiagram,
) -> Vec<Item<'a>> {
    let doc = ctx.doc;
    let cables = cable_index(doc, &ctx.completion);
    let mut out = Vec::new();
    for d in crate::function::devices(doc, &ctx.completion) {
        let Some(main) = d
            .main
            .or_else(|| d.functions.first().copied())
            .and_then(|m| doc.get(m))
        else {
            continue;
        };
        let (refs, parts) = parts_of(doc, main);
        let dt = crate::device_tag::shown(doc, main, &ctx.completion);
        for f in d.functions.iter().filter_map(|f| doc.get(*f)) {
            if !device_function(f) {
                continue;
            }
            let sides = [false, true].map(|internal| side(doc, &[f], internal, &cables));
            // MD-033: "output only connected connection points" of the reported device.
            if cd.connected_only_device && sides.iter().all(|s| s.connections.is_empty()) {
                continue;
            }
            let mut record = Record::with("record", f);
            record.objects.insert("function".into(), vec![f]);
            record.objects.insert("device".into(), vec![main]);
            record.objects.insert("part_reference".into(), refs.clone());
            record
                .objects
                .insert("part".into(), parts.iter().map(|(_, p)| *p).collect());
            for (name, s) in ["external", "internal"].into_iter().zip(&sides) {
                record
                    .objects
                    .insert(format!("connection_point_{name}"), vec![f]);
                add_steps(&mut record, doc, &cables, cd, &[f.id], &s.connections, name);
            }
            record.name = dt.clone();
            record.device = dt.clone();
            record.group = dt.clone();
            record.header = Some(main);
            out.push(item(doc, record, f, &[]));
        }
    }
    out
}

/// The project's cables with at least the minimum of connections (RPT-021) whose main
/// function does not keep them out of `report_type` (CAB-009), by DT. The conduit / line plan
/// takes the conduits, pipings and hose lines, one hose being enough; the reports on cables
/// leave those out (FLU-032).
fn reported_cables<'a>(
    doc: &'a Document,
    c: &crate::device_tag::Completion,
    settings: &RecordSettings,
    report_type: &str,
) -> Vec<(crate::cable::Cable, &'a Object)> {
    let lines = report_type == CONDUIT_LINE_PLAN;
    let least = if lines {
        1
    } else {
        settings.min_cable_connections
    };
    let suppressed = |main: &Object| {
        suppression_key(report_type)
            .is_some_and(|k| matches!(main.get(k), Some(crate::value::Value::Bool(true))))
    };
    let mut v: Vec<(crate::cable::Cable, &Object)> = crate::cable::cables(doc, c)
        .into_iter()
        .filter(|k| k.connections.len() >= least)
        .filter_map(|k| {
            let main = k.main(doc).and_then(|m| doc.get(m))?;
            (!suppressed(main) && crate::cable::is_conduit(main) == lines).then_some((k, main))
        })
        .collect();
    v.sort_by(|(a, _), (b, _)| {
        crate::page::NaturalKey::new(&a.dt).cmp(&crate::page::NaturalKey::new(&b.dt))
    });
    v
}

/// One record per connection of each cable, in the cable's order (CAB-010): the cable
/// diagram (FDEF-049) and the conduit / line plan with the devices at its ends, or the cable-connection diagram with
/// the targets on both sides traced through terminals.
fn cable_rows<'a>(
    ctx: &Context<'a>,
    settings: &RecordSettings,
    report_type: &str,
    connection_diagram: Option<&crate::form::ConnectionDiagram>,
) -> Vec<Item<'a>> {
    let doc = ctx.doc;
    // What the forms of the type call the cable, its parts and its connections.
    let [cable_name, reference_name, part_name, connection_name] =
        if report_type == CONDUIT_LINE_PLAN {
            ["conduit_line", "part_reference", "part", "connection"]
        } else {
            [
                "cable",
                "cable_part_reference",
                "cable_part",
                "cable_connection",
            ]
        };
    let cables = cable_index(doc, &ctx.completion);
    let mut out = Vec::new();
    for (cable, main) in reported_cables(doc, &ctx.completion, settings, report_type) {
        let (refs, parts) = parts_of(doc, main);
        let form = own_form(main, report_type);
        let ends = cable_ends(ctx, &cable);
        let cable_source =
            crate::cable::source_target(doc, &cable, &ctx.completion, &ctx.pages, ctx.cable_ends)
                .map(|(s, _)| s);
        for id in crate::cable::sorted_connections(doc, &cable, &ctx.completion, &ctx.pages, false)
        {
            let Some(k) = doc.get(id) else { continue };
            // CAB-009, RPT-021: the ends in the cable's context.
            let (Some(s), Some(t)) = crate::cable::connection_ends(
                doc,
                Some(main),
                cable_source,
                k,
                settings.connection_ends,
            ) else {
                continue;
            };
            let (Some(source), Some(target)) = (doc.get(s.function), doc.get(t.function)) else {
                continue;
            };
            let mut record = Record::with("record", k);
            record.objects.insert(cable_name.into(), vec![main]);
            record.objects.insert(reference_name.into(), refs.clone());
            record
                .objects
                .insert(part_name.into(), parts.iter().map(|(_, p)| *p).collect());
            record.objects.insert(connection_name.into(), vec![k]);
            if let Some(cd) = connection_diagram {
                // The internal side leads to the source end, the external to the target end.
                for (name, here) in [("internal", target), ("external", source)] {
                    add_steps(&mut record, doc, &cables, cd, &[here.id], &[k], name);
                }
            } else {
                add_ends(&mut record, doc, source, target);
                add_end_points(&mut record, s.point, t.point);
                if let Some(p) = connection_part(doc, k) {
                    record.objects.insert("connection_part".into(), vec![p]);
                    record
                        .objects
                        .insert("connection_part_reference".into(), vec![k]);
                }
            }
            record.name = cable.dt.clone();
            record.device = cable.dt.clone();
            record.group = cable.dt.clone();
            record.header = Some(main);
            record.form = form.clone();
            out.push(item(doc, record, main, &ends));
        }
    }
    out
}

/// One record per cable (FDEF-049) with the devices at its source and target ends.
///
/// The cable assignment diagram (CAB-033, MD-031) has the same records, of the cables
/// naming a form for it, each with that form, so all cables of one form make one block; in
/// schematic order, unplaced cables last by DT.
fn cable_overview<'a>(
    ctx: &Context<'a>,
    settings: &RecordSettings,
    report_type: &str,
) -> Vec<Item<'a>> {
    let doc = ctx.doc;
    let mut out = Vec::new();
    let mut cables = reported_cables(doc, &ctx.completion, settings, report_type);
    if report_type == CABLE_ASSIGNMENT_DIAGRAM {
        cables.retain(|(_, main)| own_form(main, report_type).is_some());
        let pages: Vec<crate::object::ObjectId> = crate::page::pages(doc, &ctx.pages)
            .iter()
            .map(crate::page::PageRef::id)
            .collect();
        // Stable: reported_cables gives the DT order the unplaced keep.
        cables.sort_by_key(|(_, main)| {
            let k = crate::terminal_numbering::graphic_key(doc, &pages, main, false);
            (k.0 == 0, k)
        });
    }
    for (cable, main) in cables {
        let mut record = Record::with("record", main);
        record.form = own_form(main, report_type);
        record.objects.insert("cable".into(), vec![main]);
        let (refs, parts) = parts_of(doc, main);
        record.objects.insert("cable_part_reference".into(), refs);
        record
            .objects
            .insert("cable_part".into(), parts.iter().map(|(_, p)| *p).collect());
        let ends = cable_ends(ctx, &cable);
        if let [s, t] = ends[..] {
            add_ends(&mut record, doc, s, t);
        }
        record.name = cable.dt.clone();
        record.device = cable.dt.clone();
        record.group = cable.dt.clone();
        record.header = Some(main);
        out.push(item(doc, record, main, &ends));
    }
    out
}

/// One record per potential (FDEF-048, CON-049): each name the project's potential
/// definition points define, by name, its defining point (the graphically first) as the
/// potential.
fn potential_overview(doc: &Document) -> Vec<Item<'_>> {
    let mut names: Vec<&str> = doc
        .of_class(crate::potential::CLASS)
        .map(crate::potential::potential_name)
        .filter(|n| !n.is_empty())
        .collect();
    names.sort_by(|a, b| crate::page::NaturalKey::new(a).cmp(&crate::page::NaturalKey::new(b)));
    names.dedup();
    names
        .into_iter()
        .filter_map(|name| {
            let defining = crate::potential::definition(doc, name, false)?;
            let mut record = Record::with("record", defining);
            record.objects.insert("potential".into(), vec![defining]);
            record.name = name.to_string();
            record.group = name.to_string();
            let (identifiers, placement, output_group) = sorting_of(doc, defining);
            Some(Item {
                record,
                identifiers,
                placement,
                output_group,
                ends: Vec::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::connection::{ConnectionRef, End};
    use crate::function_definitions::ReportRole;
    use crate::identifier::Block;
    use crate::object::ObjectId;
    use crate::props::PropertyRegistry;
    use crate::value::{Lang, Value};

    fn def(report: ReportRole) -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                let points = matches!(report, ReportRole::Device | ReportRole::Terminal);
                d.report == report
                    && !d.deprecated
                    && (!points || d.point_count().is_some_and(|n| n >= 2))
            })
            .unwrap()
            .key
            .clone()
    }

    fn function(s: &mut Session, report: ReportRole, dt: &str) -> ObjectId {
        let mut o = Object::new(crate::function::CLASS);
        o.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(def(report)));
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        let id = o.id;
        s.commit("f", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn wire(s: &mut Session, a: (ObjectId, usize), b: (ObjectId, usize), cable: &str) -> ObjectId {
        let mut o = crate::unplaced::new_object(
            &s.doc,
            Some(End {
                function: a.0,
                point: a.1,
            }),
            Some(End {
                function: b.0,
                point: b.1,
            }),
            None,
            &crate::connection::Options::default(),
        )
        .unwrap();
        if !cable.is_empty() {
            o.props
                .insert_raw(Block::Device.key(), 0, Value::Text(cable.into()));
        }
        let id = o.id;
        s.commit("wire", vec![Change::Insert(o)]).unwrap();
        id
    }

    /// Devices A1 and M1, terminal X1 and cable W1: A1:1–X1:1 individual; W1 joins M1:1 to
    /// X1:2 and M1:2 to A1:2 (both drawn from M1; creation orients them).
    struct Fixture {
        s: Session,
        a1: ObjectId,
        m1: ObjectId,
        x1: ObjectId,
        w1: ObjectId,
        individual: ObjectId,
        to_motor: ObjectId,
        from_motor: ObjectId,
    }

    fn fixture() -> Fixture {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let a1 = function(&mut s, ReportRole::Device, "A1");
        let m1 = function(&mut s, ReportRole::Device, "M1");
        let x1 = function(&mut s, ReportRole::Terminal, "X1");
        let w1 = function(&mut s, ReportRole::Cable, "W1");
        let individual = wire(&mut s, (a1, 1), (x1, 1), "");
        let to_motor = wire(&mut s, (m1, 1), (x1, 2), "W1");
        let from_motor = wire(&mut s, (m1, 2), (a1, 2), "W1");
        Fixture {
            s,
            a1,
            m1,
            x1,
            w1,
            individual,
            to_motor,
            from_motor,
        }
    }

    fn rows<'a>(ctx: &Context<'a>, t: &str, settings: &RecordSettings) -> Vec<Item<'a>> {
        with_form(ctx, t, settings).unwrap()
    }

    /// The records with a form of the type's defaults.
    fn with_form<'a>(
        ctx: &Context<'a>,
        t: &str,
        settings: &RecordSettings,
    ) -> Option<Vec<Item<'a>>> {
        records(ctx, t, settings, &crate::form::Form::new("f", t))
    }

    fn id(r: &Record, element: &str) -> Option<ObjectId> {
        r.objects.get(element).and_then(|v| v.first()).map(|o| o.id)
    }

    fn context(doc: &Document) -> Context<'_> {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let fmt = crate::value::DisplayFormat::from_settings(&settings, Lang::new("en"));
        Context::new(doc, &settings, fmt)
    }

    #[test]
    fn a_connection_names_its_ends_and_a_row_slot_leaves_single_values_alone() {
        // A connection's Source and Target read as its ends by name. A slot handed down by
        // a report row applies to indexed properties only: a property with one value
        // reads the same at any slot.
        let f = fixture();
        let ctx = context(&f.s.doc);
        let text = |o: ObjectId, key: &str, slot: u16| {
            crate::derived::value(&ctx, f.s.doc.get(o).unwrap(), key, slot)
                .and_then(|v| v.as_text().map(str::to_string))
                .unwrap_or_default()
        };
        let ends = [
            text(f.individual, crate::connection::SOURCE_KEY, 0),
            text(f.individual, crate::connection::TARGET_KEY, 0),
        ];
        assert_eq!(ends, ["-A1:1", "-X1:1"]);
        let key = crate::identifier::Block::Device.key();
        assert_eq!(text(f.m1, key, 0), "M1");
        assert_eq!(text(f.m1, key, 2), "M1", "one value, whatever the slot");
    }

    #[test]
    fn the_connection_list_has_a_record_per_connection() {
        // FDEF-048, CON-033: every connection, placed or not, with its devices and cable,
        // by source DT.
        let f = fixture();
        let ctx = context(&f.s.doc);
        let rows = rows(&ctx, CONNECTION_LIST, &RecordSettings::default());
        assert_eq!(rows.len(), 3);
        let of = |k: ObjectId| {
            &rows
                .iter()
                .find(|i| id(&i.record, "connection") == Some(k))
                .unwrap()
                .record
        };
        assert_eq!(id(of(f.individual), "device_source"), Some(f.a1));
        assert_eq!(id(of(f.individual), "device_target"), Some(f.x1));
        assert_eq!(id(of(f.individual), "cable"), None);
        assert_eq!(id(of(f.to_motor), "cable"), Some(f.w1));
        let sources: Vec<String> = rows.iter().map(|i| i.record.device.clone()).collect();
        let mut sorted = sources.clone();
        sorted.sort();
        assert_eq!(sources, sorted, "by source DT");
        assert!(with_form(&ctx, "parts_list", &RecordSettings::default()).is_none());
    }

    #[test]
    fn cable_reports_follow_the_cable_direction() {
        // FDEF-049, CAB-007: the cable's source (X1, a strip) comes first on every row;
        // RPT-021: with the setting, each connection's own ends.
        let f = fixture();
        let ctx = context(&f.s.doc);
        let settings = RecordSettings::default();
        let rows = rows(&ctx, CABLE_DIAGRAM, &settings);
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|i| id(&i.record, "cable") == Some(f.w1)));
        let of = |rows: &[Item<'_>], k: ObjectId| {
            rows.iter()
                .find(|i| id(&i.record, "cable_connection") == Some(k))
                .map(|i| {
                    (
                        id(&i.record, "device_source").unwrap(),
                        id(&i.record, "device_target").unwrap(),
                    )
                })
                .unwrap()
        };
        let (cs, _) = crate::cable::source_target(
            &f.s.doc,
            &crate::cable::cables(&f.s.doc, &ctx.completion)[0],
            &ctx.completion,
            &ctx.pages,
            ctx.cable_ends,
        )
        .unwrap();
        let drawn = |k: ObjectId| {
            let r = ConnectionRef(f.s.doc.get(k).unwrap());
            (r.source().unwrap().function, r.target().unwrap().function)
        };
        // CAB-007: a cable between a strip and a device starts at the strip; CAB-009: an end
        // that is the cable's source is the connection's source.
        assert_eq!(cs, f.x1);
        assert_eq!(drawn(f.to_motor), (f.m1, f.x1));
        assert_eq!(of(&rows, f.to_motor), (f.x1, f.m1));
        // M1–A1 touches neither end of the cable: as stored.
        assert_eq!(of(&rows, f.from_motor), drawn(f.from_motor));
        let own = RecordSettings {
            connection_ends: true,
            ..RecordSettings::default()
        };
        let rows = with_form(&ctx, CABLE_DIAGRAM, &own).unwrap();
        assert_eq!(of(&rows, f.from_motor), drawn(f.from_motor), "as drawn");
        assert_eq!(of(&rows, f.to_motor), drawn(f.to_motor), "as drawn");
        // The overview: one record per cable.
        let rows = with_form(&ctx, CABLE_OVERVIEW, &settings).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].record.name, "-W1");
    }

    #[test]
    fn cables_are_restricted_and_suppressed() {
        // RPT-021: fewer connections than the minimum; CAB-009: the cable's flag.
        let mut f = fixture();
        let ctx = context(&f.s.doc);
        let three = RecordSettings {
            min_cable_connections: 3,
            ..RecordSettings::default()
        };
        assert!(with_form(&ctx, CABLE_OVERVIEW, &three).unwrap().is_empty());
        let two = RecordSettings {
            min_cable_connections: 2,
            ..RecordSettings::default()
        };
        assert_eq!(with_form(&ctx, CABLE_OVERVIEW, &two).unwrap().len(), 1);
        drop(ctx);
        f.s.commit(
            "flag",
            vec![Change::set(
                f.w1,
                "no_output_to_cable_overview",
                Value::Bool(true),
            )],
        )
        .unwrap();
        let ctx = context(&f.s.doc);
        assert!(with_form(&ctx, CABLE_OVERVIEW, &two).unwrap().is_empty());
        assert_eq!(
            with_form(&ctx, CABLE_DIAGRAM, &two).unwrap().len(),
            2,
            "only the overview's flag"
        );
    }

    /// A placeholder of `key` of `element` at height `y`.
    fn placeholder(element: &str, key: &str, y: f64) -> crate::form::PlaceholderText {
        use crate::block_format::{BlockFormat, Element, PropertyElement};
        use crate::format::Choice;
        crate::form::PlaceholderText {
            at: seized_geom::pt(20.0, y),
            element: element.into(),
            index: 0,
            format: BlockFormat {
                elements: vec![Element::Property(PropertyElement {
                    path: Vec::new(),
                    key: key.into(),
                    slot: 0,
                    options: Default::default(),
                })],
                ..Default::default()
            },
            size: 2.5,
            align: 0,
            angle: 0.0,
            summation: crate::form::Summation::None.code(),
            add_up_in_row: false,
            replace_identical: false,
            all_connections: false,
            form_positions: 0,
            alignment_box: None,
            display: crate::form::Display::Text.code(),
            graphic: None,
        }
    }

    #[test]
    fn cable_assignment_diagrams_make_a_block_per_form_with_their_parts() {
        // CAB-033 AC: two cable types with different forms give two blocks, each with the
        // diagram and the parts pages. MD-031 AC: two cables with the same part, 3 m and
        // 5 m, total 8 m. MD-027 AC: the summarized parts list comes from the next form.
        use crate::report::{Output, ReportSettings, Request, generate, pages_of};
        let mut f = fixture();
        let b1 = function(&mut f.s, ReportRole::Device, "B1");
        let b2 = function(&mut f.s, ReportRole::Device, "B2");
        wire(&mut f.s, (b1, 1), (b2, 1), "W2");
        wire(&mut f.s, (b1, 2), (b2, 2), "W3");
        let w2 = function(&mut f.s, ReportRole::Cable, "W2");
        let w3 = function(&mut f.s, ReportRole::Cable, "W3");
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        for n in ["NYM", "NYY"] {
            let (_, Change::Insert(mut p)) =
                crate::parts::new_part(&central, db_id, n, "").unwrap()
            else {
                panic!()
            };
            p.props.insert_raw(
                crate::parts::GROUP_KEY,
                0,
                Value::Text(crate::cable_parts::GROUP.into()),
            );
            central.insert(p);
        }
        let parts: Vec<(String, String)> = ["NYM", "NYY"]
            .iter()
            .map(|n| (n.to_string(), String::new()))
            .collect();
        let c = crate::part_reference::store_parts(&f.s.doc, &central, &parts).unwrap();
        f.s.commit("parts", c).unwrap();
        // W1 (3 m) and W3 (5 m) are the standard cable A of NYM, W2 (7 m) B of NYY; X1
        // names no form and stays out.
        for (cable, form, part, length) in [
            (f.w1, "A", "NYM", 3.0),
            (w3, "A", "NYM", 5.0),
            (w2, "B", "NYY", 7.0),
        ] {
            f.s.commit(
                "main",
                vec![Change::set(
                    cable,
                    crate::function::MAIN_KEY,
                    Value::Bool(true),
                )],
            )
            .unwrap();
            let mut c = crate::part_reference::set_rows(
                &f.s.doc,
                cable,
                &[crate::part_reference::Row::new(part, "")],
            )
            .unwrap();
            c.push(Change::set(
                cable,
                ASSIGNMENT_FORM_KEY,
                Value::Text(form.into()),
            ));
            c.push(Change::set(
                cable,
                crate::cable::LENGTH_KEY,
                Value::Dec(length),
            ));
            f.s.commit("cable", c).unwrap();
        }
        let mut sum = crate::form::Form::new("Sum", crate::report::SUMMARIZED_PARTS_LIST);
        sum.rows = 10;
        sum.row_height = 5.0;
        sum.combine_by = vec![crate::parts::NUMBER_KEY.into()];
        sum.placeholders = vec![
            placeholder("part", crate::parts::NUMBER_KEY, 250.0),
            placeholder(
                crate::cable_parts::SUMMARY_ELEMENT,
                crate::cable_parts::TOTAL_CABLE_LENGTH_KEY,
                240.0,
            ),
        ];
        let mut changes = crate::form::store_copy(&f.s.doc, &sum).unwrap();
        f.s.commit("sum", std::mem::take(&mut changes)).unwrap();
        for name in ["A", "B"] {
            let mut form = crate::form::Form::new(name, CABLE_ASSIGNMENT_DIAGRAM);
            form.rows = 10;
            form.row_height = 5.0;
            form.placeholders = vec![placeholder("cable", Block::Device.key(), 250.0)];
            form.next_forms.push(crate::form::NextForm {
                at: seized_geom::pt(20.0, 100.0),
                report_type: crate::report::SUMMARIZED_PARTS_LIST.into(),
                form: "Sum".into(),
                filter: None,
                sort: Vec::new(),
                new_page: true,
            });
            let c = crate::form::store_copy(&f.s.doc, &form).unwrap();
            f.s.commit("form", c).unwrap();
        }
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let ctx_fmt = |s: &crate::settings::Settings| {
            crate::value::DisplayFormat::from_settings(s, Lang::new("en"))
        };
        let ctx = Context::new(&f.s.doc, &settings, ctx_fmt(&settings));
        let main = crate::form::Form::new("Main", CABLE_ASSIGNMENT_DIAGRAM);
        let req = Request {
            report_type: CABLE_ASSIGNMENT_DIAGRAM.into(),
            form: &main,
            partial_form: None,
            own_forms: &[],
            output: Output {
                subpage: "number".into(),
                ..Default::default()
            },
            start_structure: Vec::new(),
            start_name: Some("1".into()),
            use_form: false,
            settings: ReportSettings::default(),
            identical: String::new(),
            group_offset: 0,
            part_graphics: &Default::default(),
            record_settings: RecordSettings::default(),
            replace_connections: Default::default(),
            variable_values: Default::default(),
            creator: "me".into(),
            now: 0,
            lang: Lang::new("en"),
        };
        let st = crate::page::PageStructure::default();
        let (changes, blocks) = generate(&f.s.doc, &st, &ctx, &req).unwrap();
        drop(ctx);
        f.s.commit("report", changes).unwrap();
        assert_eq!(blocks.len(), 2);
        let pages = |doc: &Document, b: ObjectId| -> Vec<Vec<String>> {
            pages_of(doc, b)
                .iter()
                .map(|p| {
                    doc.children(p.id)
                        .filter(|o| o.class == crate::props::class::TEXT)
                        .map(|o| crate::text::content_of(o, &Lang::new("en")))
                        .collect()
                })
                .collect()
        };
        let a = pages(&f.s.doc, blocks[0]);
        assert_eq!(a.len(), 2, "{a:?}");
        assert!(a[0].contains(&"W1".to_string()) && a[0].contains(&"W3".to_string()));
        assert!(!a[0].contains(&"W2".to_string()));
        assert_eq!(a[1], ["NYM", "8"]);
        let b = pages(&f.s.doc, blocks[1]);
        assert_eq!(b, [vec!["W2".to_string()], vec!["NYY".into(), "7".into()]]);
        // MD-040: without "new page" the list goes on the diagram's page, at the marker.
        for name in ["A", "B"] {
            let mut form = crate::form::project_copy(&f.s.doc, name).unwrap();
            form.next_forms[0].new_page = false;
            let c = crate::form::store_copy(&f.s.doc, &form).unwrap();
            f.s.commit("form", c).unwrap();
        }
        let ctx = Context::new(&f.s.doc, &settings, ctx_fmt(&settings));
        let req = Request {
            start_name: Some("10".into()),
            ..req
        };
        let (changes, blocks) = generate(&f.s.doc, &st, &ctx, &req).unwrap();
        drop(ctx);
        f.s.commit("report", changes).unwrap();
        let a = pages(&f.s.doc, blocks[0]);
        assert_eq!(a.len(), 1, "{a:?}");
        assert!(
            ["W1", "W3", "NYM", "8"]
                .iter()
                .all(|t| a[0].contains(&t.to_string()))
        );
        let y = |text: &str| {
            pages_of(&f.s.doc, blocks[0])
                .iter()
                .flat_map(|p| f.s.doc.children(p.id))
                .find(|o| crate::text::content_of(o, &Lang::new("en")) == text)
                .and_then(crate::graphics::shape_of)
                .map(|s| s.bounds().min.y)
                .unwrap()
        };
        // The list's first row moved by the marker (20, 100) from where its form puts it.
        assert!((y("NYM") - (250.0 + 100.0)).abs() < 1e-9, "{}", y("NYM"));
    }

    #[test]
    fn cable_own_forms_name_the_records_form() {
        // RPT-028: a cable's own diagram form.
        let mut f = fixture();
        f.s.commit(
            "form",
            vec![Change::set(
                f.w1,
                DIAGRAM_FORM_KEY,
                Value::Text("Own cable".into()),
            )],
        )
        .unwrap();
        assert_eq!(own_forms(&f.s.doc, CABLE_DIAGRAM), ["Own cable"]);
        assert!(own_forms(&f.s.doc, CABLE_CONNECTION_DIAGRAM).is_empty());
        assert_eq!(
            crate::report::own_forms(&f.s.doc, CABLE_DIAGRAM),
            ["Own cable"]
        );
        let ctx = context(&f.s.doc);
        let rows = with_form(&ctx, CABLE_DIAGRAM, &RecordSettings::default()).unwrap();
        assert!(
            rows.iter()
                .all(|i| i.record.form.as_deref() == Some("Own cable"))
        );
    }

    #[test]
    fn device_and_cable_connection_diagrams_trace_their_targets() {
        // MD-033: a device's function with its targets by side, through terminals to the
        // last target; the cable-connection diagram's ends on both sides.
        let f = fixture();
        let ctx = context(&f.s.doc);
        let settings = RecordSettings::default();
        let rows = with_form(&ctx, DEVICE_CONNECTION_DIAGRAM, &settings).unwrap();
        let functions: Vec<ObjectId> = rows
            .iter()
            .filter_map(|i| id(&i.record, "function"))
            .collect();
        assert!(functions.contains(&f.a1) && functions.contains(&f.m1));
        assert!(
            !functions.contains(&f.x1),
            "terminals have reports of their own"
        );
        assert!(!functions.contains(&f.w1));
        let a1 = &rows
            .iter()
            .find(|i| id(&i.record, "function") == Some(f.a1))
            .unwrap()
            .record;
        // Step 1 is the first connection's target only (MD-033: without "display all
        // targets").
        let step1: Vec<ObjectId> = ["target_external_level_1_3", "target_internal_level_1_3"]
            .iter()
            .filter_map(|e| a1.objects.get(*e).and_then(|v| v.first()).map(|o| o.id))
            .collect();
        assert!(!step1.is_empty());
        assert!(step1.iter().all(|t| [f.x1, f.m1].contains(t)));
        let rows = with_form(&ctx, CABLE_CONNECTION_DIAGRAM, &settings).unwrap();
        assert_eq!(rows.len(), 2);
        for i in &rows {
            assert!(id(&i.record, "target_external_level_1_3").is_some());
            assert!(id(&i.record, "target_internal_level_1_3").is_some());
            assert_eq!(id(&i.record, "cable"), Some(f.w1));
        }
    }

    #[test]
    fn a_targets_part_image_is_report_data() {
        // NEWS-011: the placeholder elements of externally and internally connected targets
        // give the image of each of the target's parts, by index.
        let mut f = fixture();
        let mut central = Session::new(Document::new(), PropertyRegistry::standard());
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central
            .commit_system("db", vec![Change::Insert(db)])
            .unwrap();
        for (n, image) in [("P1", ""), ("P2", "motor.png")] {
            let (_, mut c) = crate::parts::new_part(&central.doc, db_id, n, "").unwrap();
            if let Change::Insert(p) = &mut c {
                p.props
                    .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
                p.props
                    .insert_raw("part.image_file", 0, Value::Text(image.into()));
            }
            central.commit("part", vec![c]).unwrap();
        }
        let names = ["P1", "P2"].map(|n| (n.to_string(), String::new()));
        let mut c = crate::part_reference::store_parts(&f.s.doc, &central.doc, &names).unwrap();
        let rows = names
            .each_ref()
            .map(|(n, v)| crate::part_reference::Row::new(n, v));
        let main = Change::set(f.m1, crate::function::MAIN_KEY, Value::Bool(true));
        f.s.commit("main", vec![main]).unwrap();
        c.extend(crate::part_reference::set_rows(&f.s.doc, f.m1, &rows).unwrap());
        f.s.commit("parts", c).unwrap();
        let ctx = context(&f.s.doc);
        let settings = RecordSettings::default();
        let rows = with_form(&ctx, CABLE_CONNECTION_DIAGRAM, &settings).unwrap();
        let image = crate::block_format::BlockFormat::of_property(
            crate::part_reference::FUNCTION_IMAGE_KEY,
        );
        let shown: Vec<String> = ["target_external_level_1_3", "target_internal_level_1_3"]
            .iter()
            .filter_map(|e| rows[0].record.objects.get(*e))
            .flatten()
            .filter(|o| o.id == f.m1)
            .flat_map(|o| [1, 2].map(|k| image.with_slot(k).evaluate(&ctx, o)))
            .collect();
        assert_eq!(shown, ["", "motor.png"]);
    }

    #[test]
    fn connection_diagrams_trace_steps_through_terminals() {
        // MD-033: from A1 through X1 (reached on its external point 1, left by its internal
        // point 2) to M1, where tracking stops; per step the connection, target, its
        // connection point (as the index's slot), the cable and the counter-connection.
        let mut f = fixture();
        f.s.commit(
            "X1:2 internal",
            vec![Change::SetProp {
                id: f.x1,
                key: crate::function::override_key(crate::point_logic::Field::Internal).into(),
                slot: 2,
                value: Some(Value::Bool(false)),
            }],
        )
        .unwrap();
        let doc = &f.s.doc;
        let individual = doc.get(f.individual).unwrap();
        let st = crate::report_terminals::steps(doc, &[f.a1], individual, false);
        let chain: Vec<(ObjectId, ObjectId, usize)> = st
            .iter()
            .map(|s| (s.connection.id, s.target.id, s.point))
            .collect();
        assert_eq!(chain, [(f.individual, f.x1, 1), (f.to_motor, f.m1, 1)]);
        let cables = cable_index(doc, &Default::default());
        let only_connected = crate::form::ConnectionDiagram {
            connected_only_targets: true,
            ..Default::default()
        };
        let mut r = Record::default();
        crate::report_terminals::add_steps(
            &mut r,
            doc,
            &cables,
            &only_connected,
            &[f.a1],
            &[individual],
            "external",
        );
        assert_eq!(
            r.object("target_external_level_1_3", 2).map(|o| o.id),
            Some(f.m1)
        );
        assert_eq!(r.object("cable_external_level_1_3", 1), None, "individual");
        assert_eq!(
            r.object("cable_external_level_1_3", 2).map(|o| o.id),
            Some(f.w1)
        );
        assert_eq!(
            r.object("target_external_counter_connection_level_1_3", 1)
                .map(|o| o.id),
            Some(f.to_motor)
        );
        assert_eq!(
            r.index_slots
                .get(&("target_external_connection_point_level_1_3".into(), 1)),
            Some(&1)
        );
        assert_eq!(id(&r, "last_external_target"), Some(f.m1));
        // Without "only connected connection points" a target shows all its points.
        let mut all = Record::default();
        crate::report_terminals::add_steps(
            &mut all,
            doc,
            &cables,
            &Default::default(),
            &[f.a1],
            &[individual],
            "external",
        );
        assert!(all.index_slots.is_empty());
        // One step shown; the last target is still where tracking ends.
        let one = crate::form::ConnectionDiagram {
            steps: [1, 0],
            ..Default::default()
        };
        let mut r = Record::default();
        crate::report_terminals::add_steps(
            &mut r,
            doc,
            &cables,
            &one,
            &[f.a1],
            &[individual],
            "external",
        );
        assert_eq!(r.object("target_external_level_1_3", 2), None);
        assert_eq!(id(&r, "last_external_target"), Some(f.m1));
        // "Display all targets": the first step holds every connection's target.
        let from_motor = doc.get(f.from_motor).unwrap();
        let every = crate::form::ConnectionDiagram {
            all_targets: true,
            ..Default::default()
        };
        let mut r = Record::default();
        crate::report_terminals::add_steps(
            &mut r,
            doc,
            &cables,
            &every,
            &[f.a1],
            &[individual, from_motor],
            "external",
        );
        let firsts: Vec<ObjectId> = r
            .objects_at("target_external_level_1_3", 1)
            .iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(firsts, [f.x1, f.m1]);
        // Starting at X1 the other way, the first step reaches A1, a device: tracking stops.
        let back = crate::report_terminals::steps(doc, &[f.m1, f.x1], individual, false);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].target.id, f.a1);
    }

    #[test]
    fn tracking_across_all_devices_follows_target_tracking() {
        // MD-033: from X1 to M1, whose point 1 names point 2 under "target tracking (PLC)
        // to" (FUN-008 syntax): across all devices the steps go on to A1; else they end at M1.
        let mut f = fixture();
        let set = |id, key: &str, slot, v: Value| Change::SetProp {
            id,
            key: key.into(),
            slot,
            value: Some(v),
        };
        f.s.commit(
            "tracking",
            vec![
                set(
                    f.m1,
                    crate::symbol::POINT_DESIGNATION,
                    1,
                    Value::Text("1".into()),
                ),
                set(
                    f.m1,
                    crate::symbol::POINT_DESIGNATION,
                    2,
                    Value::Text("2".into()),
                ),
                set(
                    f.m1,
                    crate::function::override_key(crate::point_logic::Field::TrackingTo),
                    1,
                    Value::Text("\"2\"".into()),
                ),
            ],
        )
        .unwrap();
        let doc = &f.s.doc;
        assert_eq!(Function(doc.get(f.m1).unwrap()).points_named("\"2\""), [2]);
        let to_motor = doc.get(f.to_motor).unwrap();
        let targets = |all| -> Vec<ObjectId> {
            crate::report_terminals::steps(doc, &[f.x1], to_motor, all)
                .iter()
                .map(|s| s.target.id)
                .collect()
        };
        assert_eq!(targets(false), [f.m1]);
        assert_eq!(targets(true), [f.m1, f.a1]);
    }

    #[test]
    fn the_potential_overview_lists_each_potential_once() {
        // FDEF-048: one record per potential name.
        let mut f = fixture();
        for name in ["N", "L1", "L1"] {
            let mut o = Object::new(crate::potential::CLASS);
            o.props
                .insert_raw(crate::potential::NAME_KEY, 0, Value::Text(name.into()));
            f.s.commit("p", vec![Change::Insert(o)]).unwrap();
        }
        let ctx = context(&f.s.doc);
        let rows = with_form(&ctx, POTENTIAL_OVERVIEW, &RecordSettings::default()).unwrap();
        let names: Vec<&str> = rows.iter().map(|i| i.record.name.as_str()).collect();
        assert_eq!(names, ["L1", "N"]);
        assert!(rows.iter().all(|i| id(&i.record, "potential").is_some()));
    }
}
