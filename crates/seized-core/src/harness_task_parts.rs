//! The task types about parts and wire ends (T14.23, ADR-0162; spec HWS-039, HWS-040):
//! attached parts missing, redundant and of the wrong size, stripping lengths, function
//! definitions, newer and different versions of parts, and 3D models whose file has changed.

use std::collections::BTreeSet;

use crate::command::Change;
use crate::harness_attached::{self as at, Kind};
use crate::harness_doc as hd;
use crate::harness_functions as hf;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_paths::{self as hpa, ENDS, End, EndField, EndSide};
use crate::harness_pins as pn;
use crate::harness_task_checks::{dec, fmt};
use crate::harness_task_more_checks::side_name;
use crate::harness_tasks::{Context, Found, Said, all_said, name};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

fn found(object: ObjectId, args: Vec<String>) -> Found {
    Found {
        object,
        other: None,
        args,
    }
}

fn kind_name(k: Kind) -> String {
    let text = match k {
        Kind::Seal => "cavity seal",
        Kind::Plug => "cavity plug",
        Kind::MultipleSeal => "multiple seal",
        Kind::Terminal => "wire terminal",
    };
    Said::new(text, []).stored()
}

fn placements<'a>(ctx: &'a Context) -> impl Iterator<Item = (&'a Object, &'a Object)> {
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
        .filter_map(|o| Some((o, hd::stored_part(ctx.doc, o)?)))
}

/// Whether `part` requires an attached part of `kind`: flagged on it, or by an accessory of
/// that kind it cannot do without. `on_pin` asks for a terminal on a pin without a wire.
fn requires(doc: &Document, part: &Object, kind: Kind, on_pin: bool) -> bool {
    let key = match (kind, on_pin) {
        (Kind::MultipleSeal, _) => pn::MULTIPLE_SEAL_KEY,
        (Kind::Seal, _) => "part.harness_requires_cavity_seal",
        (Kind::Plug, _) => "part.harness_requires_cavity_plug",
        (Kind::Terminal, true) => "part.harness_requires_terminal_on_pin",
        (Kind::Terminal, false) => "part.harness_requires_terminal",
    };
    let flagged = part.get(key).and_then(Value::as_bool) == Some(true);
    flagged || !on_pin && at::assigned(doc, part, kind).iter().any(|(_, must)| *must)
}

/// Missing attached parts (HWS-039): the seals, plugs and wire terminals the parts require
/// and the pins they are missing on, in one task per placed part and kind. A pin with wires
/// wants the seal and the terminals, one without them the plug.
pub(crate) fn missing(ctx: &Context) -> Vec<Found> {
    let there = at::all(ctx.doc, ctx.document);
    let mut out = Vec::new();
    for (p, part) in placements(ctx) {
        let wants = |kind, on_pin| requires(ctx.doc, part, kind, on_pin);
        let kinds = [
            (Kind::Seal, wants(Kind::Seal, false)),
            (Kind::Plug, wants(Kind::Plug, false)),
            (Kind::Terminal, wants(Kind::Terminal, false)),
        ];
        let on_pins = wants(Kind::Terminal, true);
        if !on_pins && kinds.iter().all(|k| !k.1) {
            continue;
        }
        let t = hl::item_type(part).unwrap_or(ItemType::Connector);
        let mut pins: Vec<(Kind, Vec<String>)> = Vec::new();
        for pin in pn::pins(ctx.doc, part.id) {
            let ends = at::wires_on(ctx.doc, ctx.document, p.id, pin.id);
            let on_pin = |a: &Object| {
                ObjectId::parse(a.text(at::PLACEMENT_KEY)) == Some(p.id)
                    && ObjectId::parse(a.text(at::PIN_KEY)) == Some(pin.id)
            };
            let has = |kind| there.iter().any(|a| Kind::of(a) == Some(kind) && on_pin(a));
            let with_terminal = |end: &(ObjectId, EndSide)| {
                there.iter().any(|a| {
                    Kind::of(a) == Some(Kind::Terminal)
                        && ObjectId::parse(a.text(at::WIRE_KEY)) == Some(end.0)
                        && a.text(at::SIDE_KEY) == at::side_text(end.1)
                })
            };
            for (kind, wanted) in kinds {
                let lacks = match kind {
                    Kind::Seal => wanted && !ends.is_empty() && !has(kind),
                    Kind::Plug => wanted && ends.is_empty() && !has(kind),
                    _ if ends.is_empty() => on_pins && !has(kind),
                    _ if !wanted || has(kind) => false,
                    _ if at::one_terminal(ctx.doc, ctx.document, p.id, pin.id) => {
                        !ends.iter().any(with_terminal)
                    }
                    _ => !ends.iter().all(with_terminal),
                };
                if lacks {
                    let pin = pn::full_name(t, pin);
                    match pins.iter_mut().find(|(k, _)| *k == kind) {
                        Some((_, l)) => l.push(pin),
                        None => pins.push((kind, vec![pin])),
                    }
                }
            }
        }
        for (kind, on) in pins {
            out.push(found(
                p.id,
                vec![name(ctx.doc, p.id), kind_name(kind), on.join(", ")],
            ));
        }
    }
    out
}

/// Missing multiple seals (HWS-039).
pub(crate) fn missing_multiple_seals(ctx: &Context) -> Vec<Found> {
    let there = at::all(ctx.doc, ctx.document);
    placements(ctx)
        .filter(|(_, part)| requires(ctx.doc, part, Kind::MultipleSeal, false))
        .filter(|(p, _)| {
            !there.iter().any(|a| {
                Kind::of(a) == Some(Kind::MultipleSeal)
                    && ObjectId::parse(a.text(at::PLACEMENT_KEY)) == Some(p.id)
            })
        })
        .map(|(p, _)| found(p.id, vec![name(ctx.doc, p.id)]))
        .collect()
}

/// Where attached part `a` is, `X1:2` style, and the part it is.
fn host_name(doc: &Document, a: &Object) -> String {
    let id = |k| ObjectId::parse(a.text(k));
    let e = match (id(at::WIRE_KEY).and_then(|w| doc.get(w)), id(at::PIN_KEY)) {
        (Some(w), _) => return w.text(hd::NAME_KEY).to_string(),
        (None, Some(pin)) => id(at::PLACEMENT_KEY).map(|placement| End::Pin { placement, pin }),
        (None, None) => None,
    };
    match e {
        Some(e) => crate::harness_connections::end_name(doc, e),
        None => id(at::PLACEMENT_KEY).map_or(String::new(), |p| name(doc, p)),
    }
}

/// Redundant attached parts (HWS-039): a second one of its kind in the same place, a plug
/// where a wire is, a seal where none is and a terminal on a pin whose wire takes one.
pub(crate) fn redundant(ctx: &Context) -> Vec<Found> {
    let mut seen: BTreeSet<[String; 5]> = BTreeSet::new();
    let mut out = Vec::new();
    for a in at::all(ctx.doc, ctx.document) {
        let Some(kind) = Kind::of(a) else { continue };
        let place = [
            at::KIND_KEY,
            at::PLACEMENT_KEY,
            at::PIN_KEY,
            at::WIRE_KEY,
            at::SIDE_KEY,
        ]
        .map(|k| a.text(k).to_string());
        let id = |k| ObjectId::parse(a.text(k));
        let wired = id(at::PLACEMENT_KEY)
            .zip(id(at::PIN_KEY))
            .map(|(p, q)| !at::wires_on(ctx.doc, ctx.document, p, q).is_empty());
        let why = if !seen.insert(place) {
            "there is one already"
        } else {
            match (kind, wired) {
                (Kind::Plug | Kind::Terminal, Some(true)) => "the pin has a wire",
                (Kind::Seal, Some(false)) => "the pin has no wire",
                _ => continue,
            }
        };
        out.push(found(
            a.id,
            vec![
                host_name(ctx.doc, a),
                a.text(at::PART_KEY).to_string(),
                Said::new(why, []).stored(),
            ],
        ));
    }
    out
}

/// The wires attached part `a` goes round: those on its pin, or the wire end it is on with,
/// where the wires on a pin share a terminal, the others there.
fn round(ctx: &Context, a: &Object) -> Vec<(ObjectId, EndSide)> {
    let id = |k| ObjectId::parse(a.text(k));
    if let Some((p, q)) = id(at::PLACEMENT_KEY).zip(id(at::PIN_KEY)) {
        return at::wires_on(ctx.doc, ctx.document, p, q);
    }
    let Some(w) = id(at::WIRE_KEY).and_then(|w| ctx.doc.get(w)) else {
        return Vec::new();
    };
    let side = ENDS
        .into_iter()
        .find(|s| at::side_text(*s) == a.text(at::SIDE_KEY))
        .unwrap_or(EndSide::A);
    match hpa::end(w, side) {
        End::Pin { placement, pin } if at::one_terminal(ctx.doc, ctx.document, placement, pin) => {
            at::wires_on(ctx.doc, ctx.document, placement, pin)
        }
        _ => vec![(w.id, side)],
    }
}

/// Attached parts' size (HWS-039): plugs and seals for another cavity, seals and wire
/// terminals for thinner or thicker wires. A terminal without insulation crimp is only
/// asked for its cross-section.
pub(crate) fn sizes(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for a in at::all(ctx.doc, ctx.document) {
        let number = a.text(at::PART_KEY);
        let part = crate::part_reference::stored(ctx.doc, number, a.text(at::VARIANT_KEY));
        let (Some(kind), Some(part)) = (Kind::of(a), part) else {
            continue;
        };
        let ends = round(ctx, a);
        let totals = at::totals(ctx.doc, &ends);
        let id = |k| ObjectId::parse(a.text(k)).and_then(|i| ctx.doc.get(i));
        let cavity = id(at::PLACEMENT_KEY)
            .and_then(|p| hd::stored_part(ctx.doc, p))
            .zip(id(at::PIN_KEY))
            .and_then(|(host, pin)| pn::setting(host, pin, pn::CAVITY_SIZE_KEY))
            .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()));
        let known = match kind {
            // What it fits is not said, or it is on nothing yet.
            Kind::MultipleSeal => false,
            Kind::Plug => cavity.is_some(),
            Kind::Seal => totals.diameter > 0.0 && cavity.is_some(),
            Kind::Terminal => {
                totals.section > 0.0 && crate::harness_cable::terminal_problems(part).is_empty()
            }
        };
        if !known || at::suits(part, kind, totals, cavity) {
            continue;
        }
        let round = [fmt(totals.section), fmt(totals.diameter)];
        let size = || [fmt(cavity.unwrap_or(0.0))];
        let what = match kind {
            Kind::Terminal => Said::new("the wire is {1} mm² and {2} mm across", round),
            Kind::Seal => Said::new(
                "the cavity is {1} mm, the wire {2} mm across",
                [fmt(cavity.unwrap_or(0.0)), fmt(totals.diameter)],
            ),
            _ => Said::new("the cavity is {1} mm", size()),
        };
        out.push(found(
            a.id,
            vec![host_name(ctx.doc, a), number.to_string(), what.stored()],
        ));
    }
    out
}

/// What is wrong with a stripping length, and the length to give instead.
struct Strip {
    said: Said,
    better: f64,
}

/// Stripping length `side` of path `o` of `document` (HWS-039): longer than the way from its
/// pin to where it comes out of what it runs through; not what its wire terminal wants; or,
/// for a cable's insulation, shorter than what lies in it is stripped.
fn strip(doc: &Document, document: ObjectId, o: &Object, side: EndSide) -> Option<Strip> {
    let value = |o, side| hpa::end_value(doc, o, side, EndField::StrippingLength);
    let own = value(o, side);
    let terminal = at::all(doc, document)
        .into_iter()
        .filter(|a| Kind::of(a) == Some(Kind::Terminal))
        .find(|a| {
            ObjectId::parse(a.text(at::WIRE_KEY)) == Some(o.id)
                && a.text(at::SIDE_KEY) == at::side_text(side)
        })
        .and_then(|a| {
            crate::part_reference::stored(doc, a.text(at::PART_KEY), a.text(at::VARIANT_KEY))
        })
        .and_then(|p| dec(p, STRIPPING_KEY))
        .filter(|l| *l > 0.0);
    if let Some(better) = terminal.filter(|t| own.is_none_or(|l| (l - t).abs() > 1e-6)) {
        let was = fmt(own.unwrap_or(0.0));
        let said = Said::new(
            "stripped {1} mm where its terminal wants {2} mm",
            [was, fmt(better)],
        );
        return Some(Strip { said, better });
    }
    let own = own.filter(|l| *l > 0.0)?;
    let inside = crate::harness_levels::within(doc, document, o.id)
        .into_iter()
        .filter_map(|c| doc.get(c))
        .filter(|c| !crate::harness_cable_place::latent(c))
        .filter_map(|c| Some((c, value(c, side)?)))
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((c, better)) = inside.filter(|(_, l)| *l > own + 1e-9) {
        let what = [fmt(own), c.text(hd::NAME_KEY).to_string(), fmt(better)];
        let said = Said::new("stripped {1} mm where {2} in it is stripped {3} mm", what);
        return Some(Strip { said, better });
    }
    // The way it lies free: its first or last piece, up to what it runs through.
    let pieces = crate::harness_routing::pieces(doc, o);
    let free = |p: &(Option<ObjectId>, f64)| p.0.is_none().then_some(p.1);
    let room: f64 = match side {
        EndSide::A => pieces.iter().map_while(free).sum(),
        EndSide::B => pieces.iter().rev().map_while(free).sum(),
    };
    let on_pin = matches!(hpa::end(o, side), End::Pin { .. });
    (on_pin && own > room + 1e-6 && terminal.is_none()).then(|| Strip {
        said: Said::new(
            "stripped {1} mm where only {2} mm lie free",
            [fmt(own), fmt(room)],
        ),
        better: room,
    })
}

const STRIPPING_KEY: &str = "part.harness_stripping_length";

/// Whether path `o` has anything to strip: a wire with insulation, or a level of a cable.
fn strippable(doc: &Document, o: &Object) -> bool {
    let bare = crate::part_reference::stored(doc, o.text(hpa::PART_KEY), o.text(hpa::VARIANT_KEY))
        .and_then(|p| p.get(pn::INSULATED_KEY))
        .and_then(Value::as_bool)
        == Some(false);
    o.class == hd::PATH_CLASS
        && matches!(o.text(hd::PATH_KIND_KEY), "wire" | "cable")
        && !crate::harness_cable_place::latent(o)
        && !bare
}

/// Stripping lengths (HWS-039) that do not fit.
pub(crate) fn stripping(ctx: &Context) -> Vec<Found> {
    let mut out = Vec::new();
    for o in ctx
        .doc
        .children(ctx.document)
        .filter(|o| strippable(ctx.doc, o))
    {
        for side in ENDS {
            if let Some(s) = strip(ctx.doc, ctx.document, o, side) {
                let args = vec![name(ctx.doc, o.id), side_name(side), s.said.stored()];
                out.push(found(o.id, args));
            }
        }
    }
    out
}

/// Gives wire or cable `id` stripping lengths that fit, at both ends.
pub(crate) fn set_stripping(
    doc: &Document,
    document: ObjectId,
    id: ObjectId,
) -> Result<Vec<Change>, String> {
    let o = doc.get(id).ok_or("No such wire")?;
    let mut out = Vec::new();
    for side in ENDS {
        let Some(s) = strip(doc, document, o, side) else {
            continue;
        };
        if !hpa::user_defined(o, side) {
            // The end keeps what it showed until now for its other values.
            for field in [EndField::CrossSection, EndField::OutsideDiameter] {
                if let Some(v) = hpa::end_value(doc, o, side, field) {
                    out.push(Change::set(id, field.key(side), Value::Dec(v)));
                }
            }
            let flag = hpa::USER_DEFINED_KEYS[side.index()];
            out.push(Change::set(id, flag, Value::Bool(true)));
        }
        let key = EndField::StrippingLength.key(side);
        out.push(Change::set(id, key, Value::Dec(s.better)));
    }
    Ok(out)
}

/// Function definitions (HWS-040) whose pins do not belong together, one task per placed
/// part.
pub(crate) fn function_definitions(ctx: &Context) -> Vec<Found> {
    placements(ctx)
        .filter_map(|(p, part)| {
            let said = hf::mixed(ctx.doc, part.id);
            (!said.is_empty()).then(|| found(p.id, vec![name(ctx.doc, p.id), all_said(&said)]))
        })
        .collect()
}

/// The placed parts and cables with the part of each.
fn parted<'a>(ctx: &'a Context) -> impl Iterator<Item = (&'a Object, &'a Object)> {
    ctx.doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
        .filter(|o| o.text(crate::harness_cable_place::CABLE_KEY).is_empty())
        .filter_map(|o| Some((o, hd::stored_part(ctx.doc, o)?)))
}

/// Check for highest library version (HWS-040): objects of parts the open library holds
/// newer than the project.
pub(crate) fn newer_parts(ctx: &Context) -> Vec<Found> {
    let Some(library) = ctx.library else {
        return Vec::new();
    };
    let newer = crate::harness_replace::outdated(ctx.doc, library);
    if newer.is_empty() {
        return Vec::new();
    }
    parted(ctx)
        .filter_map(|(o, part)| {
            let p = crate::parts::Part(part);
            let key = (p.number().to_string(), p.variant().to_string());
            newer
                .contains(&key)
                .then(|| found(o.id, vec![name(ctx.doc, o.id), key.0]))
        })
        .collect()
}

/// Different versions of the same part (HWS-040). The project holds each variant of a part
/// number once, and all of them are meant to be of one version, so what can differ is the
/// version of the variants in use: every object whose variant is behind the newest.
pub(crate) fn part_versions(ctx: &Context) -> Vec<Found> {
    let version = |p: &Object| {
        p.get(crate::harness_part::REVISION_KEY)
            .and_then(Value::as_int)
            .unwrap_or(0)
    };
    let all: Vec<_> = parted(ctx).collect();
    all.iter()
        .filter_map(|(o, part)| {
            let number = crate::parts::Part(part).number();
            let newest = all
                .iter()
                .filter(|(_, p)| crate::parts::Part(p).number() == number)
                .map(|(_, p)| version(p))
                .max()?;
            let own = version(part);
            (own < newest).then(|| {
                let args = [name(ctx.doc, o.id), number.into()];
                let versions = [own.to_string(), newest.to_string()];
                found(o.id, args.into_iter().chain(versions).collect())
            })
        })
        .collect()
}

/// Imported 3D model version check (HWS-040): placed models, and parts whose 3D window holds
/// an imported model, whose file is still where it was read from but holds something else.
pub(crate) fn newer_models(ctx: &Context) -> Vec<Found> {
    use crate::harness_doc_exchange as hx;
    use crate::harness_window_exchange as hwx;
    let changed = |path: &str, hash: &str| {
        !path.is_empty() && (ctx.file_hash)(path).is_some_and(|now| now != hash)
    };
    let mut out = Vec::new();
    for o in ctx
        .doc
        .children(ctx.document)
        .filter(|o| o.class == hd::PLACEMENT_CLASS)
    {
        let path = if hx::is_imported(o) {
            let path = o.text(hx::SOURCE_PATH_KEY);
            changed(path, o.text(hx::SOURCE_HASH_KEY)).then_some(path)
        } else {
            hd::stored_part(ctx.doc, o).and_then(|part| {
                ctx.doc.children(part.id).find_map(|n| {
                    let path = n.text(hwx::SOURCE_PATH_KEY);
                    changed(path, n.text(hwx::SOURCE_HASH_KEY)).then_some(path)
                })
            })
        };
        if let Some(path) = path {
            out.push(found(o.id, vec![name(ctx.doc, o.id), path.to_string()]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_attached::tests::{Fx, fixture, wire};
    use crate::harness_part_extras as px;
    use crate::harness_tasks as tk;

    /// The texts of the tasks of type `key`.
    fn texts(f: &mut Fx, key: &str, hash: Option<&str>) -> Vec<String> {
        let cs = tk::process(&Context {
            doc: &f.doc,
            document: f.document,
            load: &|_| None,
            library: Some(&f.lib),
            file_hash: &|_| hash.map(String::from),
        });
        apply_raw(&mut f.doc, cs);
        tk::tasks(&f.doc, f.document)
            .iter()
            .filter(|t| t.text(tk::TYPE_KEY) == key)
            .map(|t| tk::text(t))
            .collect()
    }

    fn part(f: &Fx, number: &str) -> ObjectId {
        crate::part_reference::stored(&f.doc, number, "")
            .unwrap()
            .id
    }

    fn set(f: &mut Fx, id: ObjectId, key: &str, v: Value) {
        apply_raw(&mut f.doc, vec![Change::set(id, key, v)]);
    }

    fn resolve(f: &mut Fx, key: &str) {
        let ids: Vec<ObjectId> = tk::tasks(&f.doc, f.document)
            .iter()
            .filter(|t| t.text(tk::TYPE_KEY) == key)
            .map(|t| t.id)
            .collect();
        assert!(tk::can_resolve_selected(&f.doc, &ids));
        let (cs, errors) = tk::resolve(&f.doc, f.document, &ids);
        assert!(errors.is_empty(), "{errors:?}");
        apply_raw(&mut f.doc, cs);
    }

    #[test]
    fn required_attached_parts_are_missed_until_they_are_there() {
        let mut f = fixture();
        wire(&mut f, "W1", 0);
        // The accessories the library has the connector never go without came along with it.
        assert_eq!(texts(&mut f, "missing_attached", None).len(), 6);
        let c = part(&f, "C");
        let links: Vec<ObjectId> = (f.doc.children(c))
            .filter(|l| l.class == px::LINK_CLASS)
            .map(|l| l.id)
            .collect();
        for l in links {
            set(&mut f, l, px::LINK_MANDATORY_KEY, Value::Bool(false));
        }
        assert!(texts(&mut f, "missing_attached", None).is_empty());
        set(
            &mut f,
            c,
            "part.harness_requires_cavity_plug",
            Value::Bool(true),
        );
        set(
            &mut f,
            c,
            "part.harness_requires_terminal",
            Value::Bool(true),
        );
        let found = texts(&mut f, "missing_attached", None);
        assert_eq!(found.len(), 4, "{found:?}");
        assert!(found.contains(&"X1: cavity plug missing on pin 2, 3".into()));
        assert!(found.contains(&"X2: wire terminal missing on pin 1".into()));
        for pin in [1, 2] {
            let (d, x, p) = (f.document, f.x1, Some(f.pins[pin]));
            let (_, c) = at::place_on_pin(&f.doc, d, Kind::Plug, x, p, "P", "").unwrap();
            apply_raw(&mut f.doc, vec![c]);
        }
        assert_eq!(texts(&mut f, "missing_attached", None).len(), 3);
        set(&mut f, c, pn::MULTIPLE_SEAL_KEY, Value::Bool(true));
        assert_eq!(texts(&mut f, "missing_multiple_seal", None).len(), 2);
        // HWS-039: every pin of a grouped pin is to have a wire.
        let open = texts(&mut f, "unconnected_pins", None);
        assert_eq!(open[0], "X1: no wire is on pin 2, 3");
    }

    #[test]
    fn redundant_and_unfitting_attached_parts() {
        let mut f = fixture();
        let (d, x) = (f.document, f.x1);
        let plug = |f: &mut Fx, pin: usize| {
            let p = Some(f.pins[pin]);
            let (_, c) = at::place_on_pin(&f.doc, d, Kind::Plug, x, p, "P", "").unwrap();
            apply_raw(&mut f.doc, vec![c]);
        };
        plug(&mut f, 0);
        plug(&mut f, 1);
        plug(&mut f, 1);
        let w = wire(&mut f, "W1", 0);
        let found = texts(&mut f, "redundant_attached", None);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].ends_with("P is redundant: the pin has a wire"));
        resolve(&mut f, "redundant_attached");
        assert_eq!(at::all(&f.doc, d).len(), 1);
        // A terminal for 2 to 4 mm² on a wire of 1 mm², and a plug for another cavity.
        let (_, c) = at::place_terminal_on_end(&f.doc, d, w, EndSide::A, "T-L", "").unwrap();
        apply_raw(&mut f.doc, vec![c]);
        let c = part(&f, "C");
        set(&mut f, c, pn::CAVITY_SIZE_KEY, Value::Dec(4.0));
        let found = texts(&mut f, "attached_size", None);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found
                .iter()
                .any(|t| t.ends_with("P does not fit: the cavity is 4 mm"))
        );
        assert!(
            found
                .iter()
                .any(|t| t.contains("T-L does not fit: the wire is 1 mm²"))
        );
    }

    #[test]
    fn a_stripping_length_fits_its_terminal_and_the_way_to_the_pin() {
        let mut f = fixture();
        let w = wire(&mut f, "W1", 0);
        let c = part(&f, "C");
        set(&mut f, c, STRIPPING_KEY, Value::Dec(5.0));
        assert!(texts(&mut f, "stripping_length", None).is_empty());
        let (_, t) =
            at::place_terminal_on_end(&f.doc, f.document, w, EndSide::B, "T-S", "").unwrap();
        apply_raw(&mut f.doc, vec![t]);
        let t = part(&f, "T-S");
        set(&mut f, t, STRIPPING_KEY, Value::Dec(3.5));
        let found = texts(&mut f, "stripping_length", None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].ends_with("end: stripped 5 mm where its terminal wants 3.5 mm"));
        resolve(&mut f, "stripping_length");
        let strip = |f: &Fx, side| {
            hpa::end_value(
                &f.doc,
                f.doc.get(w).unwrap(),
                side,
                EndField::StrippingLength,
            )
        };
        assert_eq!(strip(&f, EndSide::B), Some(3.5));
        // Longer than the wire: down to its length.
        set(&mut f, c, STRIPPING_KEY, Value::Dec(500.0));
        assert_eq!(texts(&mut f, "stripping_length", None).len(), 1);
        resolve(&mut f, "stripping_length");
        assert!(strip(&f, EndSide::A).unwrap() <= 100.0 + 1e-6);
        // A bare wire is not looked at.
        set(&mut f, c, STRIPPING_KEY, Value::Dec(500.0));
        let own = hpa::USER_DEFINED_KEYS[0];
        set(&mut f, w, own, Value::Bool(false));
        let p = part(&f, "W1");
        set(&mut f, p, pn::INSULATED_KEY, Value::Bool(false));
        assert!(texts(&mut f, "stripping_length", None).is_empty());
    }

    #[test]
    fn newer_parts_and_changed_model_files() {
        use crate::harness_doc_exchange as hx;
        let mut f = fixture();
        assert!(texts(&mut f, "newer_part", None).is_empty());
        let c = crate::parts::find(&f.lib, "C", "").unwrap().id;
        let later = Change::set(
            c,
            crate::parts::MODIFIED_KEY,
            Value::DateTime(4_000_000_000),
        );
        apply_raw(&mut f.lib, vec![later]);
        let found = texts(&mut f, "newer_part", None);
        assert_eq!(found.len(), 2, "{found:?}");
        let x = f.x1;
        set(
            &mut f,
            x,
            hd::TYPE_KEY,
            Value::Text(hx::IMPORTED_TYPE.into()),
        );
        set(
            &mut f,
            x,
            hx::SOURCE_PATH_KEY,
            Value::Text("/m/box.step".into()),
        );
        set(&mut f, x, hx::SOURCE_HASH_KEY, Value::Text("aa".into()));
        assert!(texts(&mut f, "newer_model", None).is_empty());
        assert!(texts(&mut f, "newer_model", Some("aa")).is_empty());
        let found = texts(&mut f, "newer_model", Some("bb"));
        assert_eq!(found.len(), 1);
        assert!(found[0].ends_with("/m/box.step"));
    }

    #[test]
    fn variants_of_different_versions() {
        let mut f = fixture();
        let mut other = f.doc.get(part(&f, "C")).unwrap().clone();
        let own = crate::harness_part::REVISION_KEY;
        other = {
            let mut o = Object::new(&other.class);
            o.parent = other.parent;
            o.props = other.props;
            o
        };
        let id = other.id;
        apply_raw(&mut f.doc, vec![Change::Insert(other)]);
        set(
            &mut f,
            id,
            crate::parts::VARIANT_KEY,
            Value::Text("2".into()),
        );
        set(&mut f, id, own, Value::Int(3));
        let x = f.x2;
        set(&mut f, x, hd::VARIANT_KEY, Value::Text("2".into()));
        assert_eq!(
            texts(&mut f, "part_versions", None),
            ["X1 is of version 0 of part C, others are of version 3"]
        );
    }
}
