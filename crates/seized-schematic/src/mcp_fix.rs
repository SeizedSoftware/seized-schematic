//! Fixes an agent can apply (MCP-007): for a check message whose remedy the program can
//! name, the tool calls that carry it out. An agent runs them as they are, alone or as a
//! `batch`, so a fix passes the same permissions, dry run, undo step and review as any other
//! edit of an agent, and the choice between several stays with it.

use seized_core::check::{Message, numbers as n};
use seized_core::format::Choice;
use seized_core::function;
use seized_core::identifier::Block;
use seized_core::object::{Document, Object, ObjectId};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// The rules of the check module itself that have a fix.
mod rules {
    pub const CONTRADICTING_POINTS: u32 = 5002;
    pub const MANUAL_AND_AUTOMATIC_TEXT: u32 = 6002;
    pub const NO_MAIN_FUNCTION: u32 = 6003;
    pub const DISCONTINUED_PART: u32 = 11002;
    pub const DUPLICATE_TAG: u32 = 15001;
    pub const BEYOND_DEFINITION: u32 = 15002;
    pub const LOWER_CASE: u32 = 15004;
    pub const MACRO_BOX_USAGE: u32 = 21001;
}

fn fix(title: impl Into<String>, calls: Vec<J>) -> J {
    json!({"title": title.into(), "calls": calls})
}

fn set(id: ObjectId, key: &str, value: impl Into<J>) -> J {
    set_at(id, key, 0, value)
}

fn set_at(id: ObjectId, key: &str, index: u16, value: impl Into<J>) -> J {
    let mut arguments = json!({"id": id.0.to_string(), "key": key, "value": value.into()});
    if index > 0 {
        arguments["index"] = json!(index);
    }
    json!({"name": "object.set_property", "arguments": arguments})
}

fn delete(id: ObjectId) -> J {
    json!({"name": "objects.delete", "arguments": {"ids": [id.0.to_string()]}})
}

fn assign(id: ObjectId, number: &str, replace: bool) -> J {
    json!({"name": "device.assign_part",
        "arguments": {"id": id.0.to_string(), "number": number, "replace": replace}})
}

/// `text` as letters and the number after them.
fn split(text: &str) -> Option<(&str, u64)> {
    let digits = text.len() - text.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let (letters, number) = text.split_at(text.len() - digits);
    Some((letters, number.parse().ok()?))
}

/// `text` with the number after the highest one `taken` has with the same letters, as wide
/// as its own.
fn next_after<'a>(text: &str, taken: impl Iterator<Item = &'a str>) -> Option<String> {
    let (letters, number) = split(text)?;
    let highest = taken
        .filter_map(split)
        .filter(|(l, _)| *l == letters)
        .map(|(_, k)| k)
        .fold(number, u64::max);
    let width = text.len() - letters.len();
    Some(format!("{letters}{:0width$}", highest.checked_add(1)?))
}

/// Property `key` of object `id` as the property grid shows it, empty where it has none.
fn text_of(s: &AppState, id: ObjectId, key: &str) -> String {
    s.property_def(&[id], key)
        .map(|def| s.property_text(&[id], &def, 0))
        .unwrap_or_default()
}

/// The value the other definition points `points` agree on or give first for `key`.
fn value_of_others(s: &AppState, points: &[ObjectId], key: &str) -> Option<String> {
    points
        .iter()
        .map(|id| (id, text_of(s, *id, key)))
        .find(|(_, t)| !t.is_empty())
        .map(|(_, t)| t)
}

/// The designations of the terminals or pins of the device `o` belongs to.
fn sibling_designations<'a>(s: &AppState, doc: &'a Document, o: &Object) -> Vec<&'a str> {
    function::device_of(doc, o.id, &s.completion())
        .into_iter()
        .filter_map(|id| doc.get(id))
        .map(seized_core::terminal::designation)
        .collect()
}

/// The fixes for message `m`, the most likely first; empty where only a person can tell.
pub fn fixes(s: &AppState, m: &Message) -> Vec<J> {
    let Some(doc) = s.session().map(|x| &x.doc) else {
        return Vec::new();
    };
    let Some(o) = m.object.and_then(|id| doc.get(id)) else {
        return Vec::new();
    };
    let main = function::MAIN_KEY;
    match m.number {
        rules::DUPLICATE_TAG => {
            let key = Block::Device.key();
            let taken = doc.of_class(function::CLASS).map(|f| f.text(key));
            let renumbered = next_after(o.text(key), taken).map(|tag| {
                fix(
                    format!("Give this device the free tag {tag}"),
                    vec![set(o.id, key, tag)],
                )
            });
            renumbered
                .into_iter()
                .chain([fix(
                    "Make this function an auxiliary function of the other device",
                    vec![set(o.id, main, false)],
                )])
                .collect()
        }
        rules::NO_MAIN_FUNCTION => vec![fix(
            "Make this function the main function",
            vec![set(o.id, main, true)],
        )],
        rules::BEYOND_DEFINITION => vec![fix("Delete the function", vec![delete(o.id)])],
        rules::LOWER_CASE => {
            let keys: Vec<&str> = if o.class == seized_core::connection::CLASS {
                vec![seized_core::connection_data::DESIGNATION_KEY]
            } else {
                seized_core::identifier::DEVICE_BLOCKS
                    .iter()
                    .map(|b| b.key())
                    .chain([seized_core::terminal::DESIGNATION_KEY])
                    .collect()
            };
            let calls: Vec<J> = keys
                .into_iter()
                .filter(|k| o.text(k).chars().any(char::is_lowercase))
                .map(|k| set(o.id, k, o.text(k).to_uppercase()))
                .collect();
            // The lower case may be its page's, not its own.
            if calls.is_empty() {
                return Vec::new();
            }
            vec![fix("Convert to upper case", calls)]
        }
        rules::MACRO_BOX_USAGE => vec![fix(
            "Make it a referencing macro box",
            vec![set(
                o.id,
                seized_core::macro_box::USAGE_KEY,
                seized_core::macro_box::Usage::Referencing.code(),
            )],
        )],
        rules::MANUAL_AND_AUTOMATIC_TEXT => vec![fix(
            "Keep the automatic function text",
            vec![set(o.id, function::FUNCTION_TEXT_KEY, "")],
        )],
        rules::DISCONTINUED_PART => m
            .args
            .get(1)
            .and_then(|number| seized_core::part_reference::stored(doc, number, ""))
            .and_then(seized_core::bom::replacement)
            .map(|r| {
                fix(
                    format!("Replace the device's parts by {r}, the replacement its maker names"),
                    vec![assign(o.id, &r, true)],
                )
            })
            .into_iter()
            .collect(),
        rules::CONTRADICTING_POINTS => {
            let Some(key) = m.args.first() else {
                return Vec::new();
            };
            let agree = value_of_others(s, &m.related, key).map(|v| {
                fix(
                    format!("Give it the value of the first definition point, {v}"),
                    vec![set(o.id, key, v)],
                )
            });
            agree
                .into_iter()
                .chain([fix(
                    "Leave the value to the other definition points",
                    vec![set(o.id, key, "")],
                )])
                .collect()
        }
        n::POTENTIAL_CONFLICT => m
            .args
            .get(1)
            .and_then(|key| Some((key, value_of_others(s, &m.related, key)?)))
            .map(|(key, v)| {
                fix(
                    format!("Give it the value of the first definition point, {v}"),
                    vec![set(o.id, key, v)],
                )
            })
            .into_iter()
            .collect(),
        n::TERMINAL_DUPLICATE | n::PIN_DUPLICATE => {
            let key = seized_core::terminal::DESIGNATION_KEY;
            let taken = sibling_designations(s, doc, o);
            let mut v: Vec<J> = next_after(o.text(key), taken.into_iter())
                .map(|d| {
                    fix(
                        format!("Give it the free designation {d}"),
                        vec![set(o.id, key, d)],
                    )
                })
                .into_iter()
                .collect();
            if m.number == n::TERMINAL_DUPLICATE {
                v.push(fix(
                    "Allow the same designation, where the duplicate is wanted",
                    vec![set(o.id, seized_core::terminal::ALLOW_SAME_KEY, true)],
                ));
            }
            v
        }
        n::PIN_WITHOUT_DESIGNATION => {
            let taken = sibling_designations(s, doc, o);
            next_after("0", taken.into_iter())
                .map(|d| {
                    let key = seized_core::terminal::DESIGNATION_KEY;
                    fix(
                        format!("Give it the free designation {d}"),
                        vec![set(o.id, key, d)],
                    )
                })
                .into_iter()
                .collect()
        }
        n::TERMINAL_MAIN_COUNT => {
            let key = function::MAIN_TERMINAL_KEY;
            let others = m.related.iter().map(|id| set(*id, key, false));
            vec![fix(
                "Make the first level the only main terminal",
                [set(o.id, key, true)].into_iter().chain(others).collect(),
            )]
        }
        // The first stays: it is the one the program uses.
        n::CABLE_MAIN_FUNCTIONS => {
            let first = m.related.first();
            let others = m.related.iter().filter(|id| Some(*id) != first);
            vec![fix(
                "Keep only the first main function",
                [o.id]
                    .iter()
                    .chain(others)
                    .map(|id| set(*id, main, false))
                    .collect(),
            )]
        }
        n::PLC_NETWORK_MASTERS => {
            let first = m.related.first();
            let others = m.related.iter().filter(|id| Some(*id) != first);
            vec![fix(
                "Keep only the first master",
                [o.id]
                    .iter()
                    .chain(others)
                    .map(|id| set(*id, seized_core::plc::MASTER_KEY, false))
                    .collect(),
            )]
        }
        n::PLC_CPU_NAME_DOT => {
            use seized_core::plc;
            let calls = [
                plc::CONFIGURATION_PROJECT_KEY,
                plc::STATION_KEY,
                plc::CPU_NAME_KEY,
            ]
            .into_iter()
            .flat_map(|key| (0..=plc::CPU_NAMES).map(move |k| (key, k)))
            .filter_map(|(key, k)| {
                let t = o.props.get(key, k)?.as_text()?;
                t.contains('.')
                    .then(|| set_at(o.id, key, k, t.replace('.', "_")))
            })
            .collect();
            vec![fix("Replace the dots by underscores", calls)]
        }
        n::PLC_MARKED_FOR_DELETION => vec![
            fix(
                "Delete it, as the imported file has it no more",
                vec![delete(o.id)],
            ),
            fix(
                "Keep it",
                vec![set(
                    o.id,
                    seized_core::plc_exchange::MARKED_FOR_DELETION_KEY,
                    false,
                )],
            ),
        ],
        n::FLUID_CHARACTER => vec![fix(
            "Make it a pair cross-reference",
            vec![set(
                o.id,
                function::REPRESENTATION_KEY,
                function::Representation::PairCrossReference.code(),
            )],
        )],
        n::MIXED_TRADES => {
            let trade = text_of(s, o.id, seized_core::trade::KEY);
            let subtrade = text_of(s, o.id, seized_core::trade::SUBTRADE_KEY);
            let calls = m
                .related
                .iter()
                .filter(|id| {
                    doc.get(**id)
                        .is_some_and(|f| seized_core::trade::of(f).is_fluid())
                })
                .flat_map(|id| {
                    [
                        set(*id, seized_core::trade::KEY, trade.clone()),
                        set(*id, seized_core::trade::SUBTRADE_KEY, subtrade.clone()),
                    ]
                })
                .collect();
            vec![fix(
                "Give all of them this function's trade and subtrade",
                calls,
            )]
        }
        n::EXCHANGED_AGAINST_FLOW => vec![fix(
            "Take the exchange back",
            vec![set(o.id, seized_core::connection::EXCHANGE_KEY, false)],
        )],
        n::PLACEMENT_PART_MISSING => m
            .args
            .get(1)
            .map(|number| {
                let holder = m.related.first().copied().unwrap_or(o.id);
                fix(
                    format!("Give the main function the placed part {number}"),
                    vec![assign(holder, number, false)],
                )
            })
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}
