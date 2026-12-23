//! Numbering terminals (T4.18, ADR-0055; spec TRM-034, TRM-035, TRM-008): new designations
//! for the terminals of strips in a sequence, from the online designation format or a table
//! of designations, with the rules for non-floating, multiple and alphabetical terminals,
//! marked ones and multi-level terminals.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::point_logic::Potential;
use crate::terminal::{self, Strip};
use crate::value::Value;

/// A numbering scheme (TRM-035): the online designation format's counter, or a table whose
/// nth row is the nth terminal's designation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Designations {
    Online,
    Table(Vec<String>),
    /// According to device definition: each terminal the designation of the function
    /// template it overlays; terminals whose template names none stay as they are.
    DeviceDefinition,
}

/// The user's terminal numbering schemes (TRM-035) and the dialog's last one.
pub const SCHEMES_SETTING: &str = "user.terminals.numbering.schemes";
pub const CURRENT_SETTING: &str = "user.terminals.numbering.scheme";
/// The built-in scheme: according to the online numbering format.
pub const NUMERIC: &str = "Numeric";
/// The built-in scheme: according to the device definition (TRM-035).
pub const DEVICE_DEFINITION: &str = "Device definition";

/// The schemes stored in `text`, with the built-in one.
pub fn schemes(text: &str) -> crate::numbering::Schemes<Designations> {
    let mut v = crate::numbering::read_schemes(text);
    v.entry(NUMERIC.to_string())
        .or_insert(crate::numbering::Scheme {
            description: "According to online numbering format".into(),
            value: Designations::Online,
        });
    v.entry(DEVICE_DEFINITION.to_string())
        .or_insert(crate::numbering::Scheme {
            description: "According to device definition".into(),
            value: Designations::DeviceDefinition,
        });
    v
}

/// The order terminals are numbered in (TRM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sequence {
    /// The strip's order.
    LikeSorting,
    /// The graphic order of the plot frame's report direction; unplaced first.
    PageBased,
    /// The graphic order across the report direction.
    PageBasedAlternative,
    /// Level by level, each in strip order; multi-level terminals stay as they are.
    LevelBased,
    /// Cable by cable (their order in the strip), terminals without a cable last.
    CableBased,
}

impl Sequence {
    pub const ALL: [Sequence; 5] = [
        Sequence::LikeSorting,
        Sequence::PageBased,
        Sequence::PageBasedAlternative,
        Sequence::CableBased,
        Sequence::LevelBased,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Sequence::LikeSorting => "Like sorting",
            Sequence::PageBased => "Page-based",
            Sequence::PageBasedAlternative => "Page-based, alternative orientation",
            Sequence::LevelBased => "Level-based",
            Sequence::CableBased => "Cable-based",
        }
    }
}

/// Which terminals are numbered (TRM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extent {
    Selected,
    SelectedStrips,
    All,
}

/// PE/PEN, N and SH terminals (TRM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NonFloating {
    /// Left out.
    Keep,
    Number,
    /// Left as they are, holding their place in the count.
    KeepInSequence,
}

/// Terminals allowing the same designation (TRM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Multiple {
    Keep,
    /// Equal designations get equal numbers.
    Same,
    Individually,
}

/// Terminals whose designation holds letters (TRM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alphabetic {
    Keep,
    /// The letters follow the new number; a designation of letters only follows it whole.
    KeepLetters,
    Number,
}

/// The numbering dialog's options (TRM-034).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub designations: Designations,
    pub sequence: Sequence,
    pub extent: Extent,
    pub start: u64,
    pub increment: u64,
    pub prefix: String,
    pub suffix: String,
    pub pe: NonFloating,
    pub n: NonFloating,
    pub sh: NonFloating,
    pub multiple: Multiple,
    pub alphabetic: Alphabetic,
    /// Off: empty sort codes are filled in the current order first, so it stays.
    pub allow_sort_change: bool,
    /// Only empty designations and those starting with "?".
    pub only_marked: bool,
    /// With `only_marked`: the free values from the start on, skipping used ones.
    pub fill_gaps: bool,
    /// Leave the terminals numbered using PLC data as they are (TRM-034, NUM-039); they
    /// keep their place in the counting.
    pub skip_plc: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            designations: Designations::Online,
            sequence: Sequence::LikeSorting,
            extent: Extent::SelectedStrips,
            start: 1,
            increment: 1,
            prefix: String::new(),
            suffix: String::new(),
            pe: NonFloating::Keep,
            n: NonFloating::Number,
            sh: NonFloating::Number,
            multiple: Multiple::Individually,
            alphabetic: Alphabetic::Number,
            allow_sort_change: false,
            only_marked: false,
            fill_gaps: true,
            skip_plc: false,
        }
    }
}

fn flag(o: &Object, key: &str) -> bool {
    matches!(o.get(key), Some(Value::Bool(true)))
}

fn non_floating(o: &Object, opt: &Options) -> NonFloating {
    let logic = Function(o).logic();
    let has = |p: &[Potential]| logic.iter().any(|l| p.contains(&l.potential));
    if has(&[Potential::PE, Potential::PEN]) {
        opt.pe
    } else if has(&[Potential::N]) {
        opt.n
    } else if has(&[Potential::SH]) {
        opt.sh
    } else {
        NonFloating::Number
    }
}

fn marked(d: &str) -> bool {
    d.is_empty() || d.starts_with('?')
}

/// The leading number of a designation and its other characters.
fn split(d: &str) -> (&str, String) {
    let digits = d.chars().take_while(char::is_ascii_digit).count();
    let rest: String = d.chars().skip(digits).collect();
    (&d[..digits], rest)
}

/// One numbering step: terminals that take one value together.
struct Slot {
    /// The terminals numbered, in order.
    ids: Vec<ObjectId>,
    /// A multi-level terminal whose levels share the value (TRM-008), with whether all of
    /// it is in the extent.
    shared_levels: Option<bool>,
}

/// The values a run hands out, one after another.
struct Counter<'a> {
    opt: &'a Options,
    text: &'a dyn Fn(u64) -> String,
    n: u64,
    row: usize,
    used: BTreeSet<String>,
}

impl Counter<'_> {
    /// The next value, skipping used ones when filling gaps; none when a table runs out.
    fn next(&mut self) -> Option<String> {
        loop {
            let v = match &self.opt.designations {
                Designations::Online => {
                    let v = format!(
                        "{}{}{}",
                        self.opt.prefix,
                        (self.text)(self.n),
                        self.opt.suffix
                    );
                    self.n += self.opt.increment.max(1);
                    v
                }
                Designations::Table(rows) => {
                    let v = rows.get(self.row)?.clone();
                    self.row += 1;
                    v
                }
                // Handed out per terminal by `by_definition`, never counted.
                Designations::DeviceDefinition => return None,
            };
            if !(self.opt.only_marked && self.opt.fill_gaps && self.used.contains(&v)) {
                return Some(v);
            }
        }
    }

    /// A place held in the count (non-floating terminals kept in the sequence).
    fn skip(&mut self) {
        match self.opt.designations {
            Designations::Online => self.n += self.opt.increment.max(1),
            Designations::Table(_) => self.row += 1,
            Designations::DeviceDefinition => {}
        }
    }
}

/// The graphic key of `o` (TRM-030, TRM-034): page in `pages` order (unplaced 0), then
/// along the plot frame's report direction, or across it with `alternative`.
pub(crate) fn graphic_key(
    doc: &Document,
    pages: &[ObjectId],
    o: &Object,
    alternative: bool,
) -> (usize, i64, i64) {
    let Some(page) = o.parent.and_then(|p| pages.iter().position(|x| *x == p)) else {
        return (0, 0, 0);
    };
    // A cable definition line counts where it starts (CAB-021).
    let at = crate::component::insertion_point(o)
        .or_else(|| crate::cable::line_of(o).map(|(a, _)| a))
        .unwrap_or_default();
    let vertical = o
        .parent
        .and_then(|p| doc.get(p))
        .is_none_or(|p| crate::plot_frame::of(doc, p).vertical)
        != alternative;
    let (x, y) = ((at.x * 1000.0) as i64, (-at.y * 1000.0) as i64);
    if vertical {
        (page + 1, x, y)
    } else {
        (page + 1, y, x)
    }
}

/// The slots of strip `s` in sequence order.
fn slots(
    doc: &Document,
    s: &Strip,
    opt: &Options,
    c: &Completion,
    st: &crate::page::PageStructure,
    in_extent: &dyn Fn(ObjectId) -> bool,
) -> Vec<Slot> {
    let mut devices = crate::strip_edit::devices(doc, s, c);
    let distributed = |d: &[ObjectId]| {
        d.len() > 1
            && doc
                .get(d[0])
                .is_some_and(crate::distributed::is_distributed)
    };
    if matches!(
        opt.sequence,
        Sequence::PageBased | Sequence::PageBasedAlternative
    ) {
        let pages: Vec<ObjectId> = crate::page::pages(doc, st)
            .iter()
            .map(crate::page::PageRef::id)
            .collect();
        let alternative = opt.sequence == Sequence::PageBasedAlternative;
        // A device goes where its graphically first terminal is.
        devices.sort_by_key(|d| {
            d.iter()
                .filter_map(|t| doc.get(*t))
                .map(|o| graphic_key(doc, &pages, o, alternative))
                .min()
                .unwrap_or_default()
        });
    }
    if opt.sequence == Sequence::CableBased {
        // TRM-034: cable by cable in the order the cables first appear; the rest after.
        let cable = |d: &Vec<ObjectId>| {
            d.iter()
                .filter_map(|t| doc.get(*t))
                .find_map(|o| crate::strip_edit::cable_at(doc, o, None, c))
        };
        let keys: Vec<Option<String>> = devices.iter().map(cable).collect();
        let mut first: Vec<String> = Vec::new();
        for k in keys.iter().flatten() {
            if !first.contains(k) {
                first.push(k.clone());
            }
        }
        let mut indexed: Vec<(usize, usize, Vec<ObjectId>)> = devices
            .into_iter()
            .zip(keys)
            .enumerate()
            .map(|(k, (d, key))| {
                let group = key
                    .and_then(|x| first.iter().position(|y| *y == x))
                    .unwrap_or(usize::MAX);
                (group, k, d)
            })
            .collect();
        indexed.sort_by_key(|(g, k, _)| (*g, *k));
        devices = indexed.into_iter().map(|(_, _, d)| d).collect();
    }
    let same_levels = s
        .definition
        .and_then(|d| doc.get(d))
        .is_some_and(|d| flag(d, terminal::MULTI_SAME_KEY))
        && opt.designations == Designations::Online
        && opt.sequence != Sequence::LevelBased;
    let mut out = Vec::new();
    if opt.sequence == Sequence::LevelBased {
        // Level by level; associated distributed terminals stay one slot.
        let level = |d: &Vec<ObjectId>, k: usize| doc.get(d[k]).map_or(0, terminal::level);
        let mut levels: Vec<i64> = devices
            .iter()
            .flat_map(|d| (0..d.len()).map(|k| level(d, k)).collect::<Vec<_>>())
            .collect();
        levels.sort_unstable();
        levels.dedup();
        for l in levels {
            for d in &devices {
                if distributed(d) {
                    if level(d, 0) == l {
                        out.push(Slot {
                            ids: d.clone(),
                            shared_levels: None,
                        });
                    }
                    continue;
                }
                for (k, t) in d.iter().enumerate() {
                    if level(d, k) == l {
                        out.push(Slot {
                            ids: vec![*t],
                            shared_levels: None,
                        });
                    }
                }
            }
        }
    } else {
        for d in devices {
            if distributed(&d) {
                out.push(Slot {
                    ids: d,
                    shared_levels: None,
                });
            } else if d.len() > 1 && same_levels {
                let whole = d.iter().all(|t| in_extent(*t));
                out.push(Slot {
                    ids: d,
                    shared_levels: Some(whole),
                });
            } else {
                out.extend(d.into_iter().map(|t| Slot {
                    ids: vec![t],
                    shared_levels: None,
                }));
            }
        }
    }
    out
}

/// The changes numbering the terminals of `strips` (TRM-034, TRM-035, TRM-008): those of
/// `selected` with [`Extent::Selected`], else all of each strip.
pub fn number(
    doc: &Document,
    strips: &[Strip],
    selected: &[ObjectId],
    opt: &Options,
    c: &Completion,
    st: &crate::page::PageStructure,
) -> Vec<Change> {
    let mut out = Vec::new();
    for s in strips {
        // Pins take the pins' designation format (TRM-034: the plug commands).
        let pins = s
            .terminals
            .first()
            .and_then(|t| doc.get(*t))
            .is_some_and(crate::plug::is_pin);
        let group = if pins { "pins" } else { "terminals" };
        out.extend(number_one(doc, s, selected, opt, c, st, group));
    }
    out
}

/// Numbering according to device definition (TRM-035): each terminal in the extent the
/// designation of its template; with "only marked" only empty and "?" designations change.
/// Terminals without a designation from a template are left unnumbered (TRM-034).
fn by_definition(doc: &Document, s: &Strip, selected: &[ObjectId], opt: &Options) -> Vec<Change> {
    crate::terminal_devices::designations_from_definition(doc, s)
        .into_iter()
        .filter(|(t, _)| opt.extent != Extent::Selected || selected.contains(t))
        .filter_map(|(t, name)| {
            let current = terminal::designation(doc.get(t)?);
            (current != name && (!opt.only_marked || marked(current)))
                .then(|| Change::set(t, terminal::DESIGNATION_KEY, Value::Text(name)))
        })
        .collect()
}

/// [`number`] for one strip or plug with the online format of designation group `group`.
fn number_one(
    doc: &Document,
    s: &Strip,
    selected: &[ObjectId],
    opt: &Options,
    c: &Completion,
    st: &crate::page::PageStructure,
    group: &str,
) -> Vec<Change> {
    if opt.designations == Designations::DeviceDefinition {
        return by_definition(doc, s, selected, opt);
    }
    let format = c.online.designation_group(group).format;
    let text = |n: u64| {
        format
            .counter()
            .map_or_else(|| n.to_string(), |k| k.text(n))
    };
    let mut out = Vec::new();
    {
        let in_extent = |t: ObjectId| opt.extent != Extent::Selected || selected.contains(&t);
        if !opt.allow_sort_change {
            // The current order kept: empty sort codes take the strip's order.
            for (k, t) in s.terminals.iter().enumerate() {
                if doc.get(*t).is_some_and(|o| terminal::sort_code(o) == 0) {
                    out.push(Change::set(
                        *t,
                        terminal::SORT_KEY,
                        Value::Text((k + 1).to_string()),
                    ));
                }
            }
        }
        let used: BTreeSet<String> = s
            .terminals
            .iter()
            .filter_map(|t| doc.get(*t))
            .map(|o| terminal::designation(o).to_string())
            .filter(|d| !marked(d))
            .collect();
        let mut counter = Counter {
            opt,
            text: &text,
            n: opt.start,
            row: 0,
            used,
        };
        // Multiple terminals numbered the same: old designation to new.
        let mut same: BTreeMap<String, String> = BTreeMap::new();
        // Keeping letters: the last slot's old number and its new value.
        let mut last: Option<(String, String)> = None;
        for slot in slots(doc, s, opt, c, st, &in_extent) {
            let mine: Vec<ObjectId> = slot.ids.iter().copied().filter(|t| in_extent(*t)).collect();
            let Some(first) = doc.get(slot.ids[0]) else {
                continue;
            };
            if mine.is_empty() {
                continue;
            }
            let old = terminal::designation(first).to_string();
            let set = |out: &mut Vec<Change>, id: ObjectId, v: String| {
                if doc.get(id).is_some_and(|o| terminal::designation(o) != v) {
                    out.push(Change::set(id, terminal::DESIGNATION_KEY, Value::Text(v)));
                }
            };
            // TRM-008: a partly selected multi-level terminal takes its first one's.
            if slot.shared_levels == Some(false) {
                for t in &mine {
                    set(&mut out, *t, old.clone());
                }
                continue;
            }
            match non_floating(first, opt) {
                NonFloating::Keep => continue,
                NonFloating::KeepInSequence => {
                    counter.skip();
                    continue;
                }
                NonFloating::Number => {}
            }
            let multiple = flag(first, terminal::ALLOW_SAME_KEY);
            if multiple && opt.multiple == Multiple::Keep {
                continue;
            }
            if opt.only_marked && !marked(&old) {
                continue;
            }
            if opt.skip_plc && crate::plc_numbering::numbered(first) {
                counter.skip();
                continue;
            }
            let (old_number, letters) = split(&old);
            let has_letters = !letters.is_empty() && !marked(&old);
            if has_letters && opt.alphabetic == Alphabetic::Keep {
                continue;
            }
            let keep_letters = has_letters && opt.alphabetic == Alphabetic::KeepLetters;
            // The value: shared with an equal multiple terminal, with the previous one of
            // the same old number when keeping letters, else the next.
            let shared = if multiple && opt.multiple == Multiple::Same {
                same.get(&old).cloned()
            } else if keep_letters {
                last.as_ref()
                    .filter(|(n, _)| !n.is_empty() && n == old_number)
                    .map(|(_, v)| v.clone())
            } else {
                None
            };
            let Some(value) = shared.or_else(|| counter.next()) else {
                break;
            };
            if multiple && opt.multiple == Multiple::Same {
                same.insert(old.clone(), value.clone());
            }
            last = Some((old_number.to_string(), value.clone()));
            let with_letters = |d: &str| {
                if opt.alphabetic != Alphabetic::KeepLetters || marked(d) {
                    return value.clone();
                }
                let (_, l) = split(d);
                format!("{value}{l}")
            };
            if slot.shared_levels == Some(true) {
                // TRM-008: every level the value, its own letters kept when asked.
                for t in &mine {
                    let d = doc.get(*t).map_or("", terminal::designation);
                    set(&mut out, *t, with_letters(d));
                }
            } else {
                // One terminal, or associated distributed terminals sharing it.
                let v = with_letters(&old);
                for t in &mine {
                    set(&mut out, *t, v.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::function_definitions::ReportRole;
    use crate::identifier::Block;
    use crate::props::PropertyRegistry;

    fn general() -> String {
        crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == ReportRole::Terminal && !d.deprecated && d.point_count() == Some(2)
            })
            .unwrap()
            .key
            .clone()
    }

    /// Unplaced terminals of X1 with these designations in this order, each with its own
    /// device position.
    fn strip(names: &[&str]) -> (Session, Vec<ObjectId>) {
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "root",
            vec![Change::Insert(Object::new(crate::props::class::PROJECT))],
        )
        .unwrap();
        let ids = names
            .iter()
            .enumerate()
            .map(|(k, d)| {
                let mut o = Object::new(crate::function::CLASS);
                o.props
                    .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(general()));
                o.props
                    .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
                o.props
                    .insert_raw(terminal::DESIGNATION_KEY, 0, Value::Text((*d).into()));
                o.props
                    .insert_raw(terminal::POSITION_KEY, 0, Value::Text((k + 1).to_string()));
                let id = o.id;
                s.commit("t", vec![Change::Insert(o)]).unwrap();
                id
            })
            .collect();
        (s, ids)
    }

    fn run(s: &mut Session, opt: &Options) -> Vec<String> {
        let c = Completion::default();
        let strips = terminal::strips(&s.doc, &c);
        let ch = number(
            &s.doc,
            &strips,
            &[],
            opt,
            &c,
            &crate::page::PageStructure::default(),
        );
        s.commit("number", ch).unwrap();
        terminal::strips(&s.doc, &c)[0]
            .terminals
            .iter()
            .map(|t| terminal::designation(s.doc.get(*t).unwrap()).to_string())
            .collect()
    }

    fn opts() -> Options {
        Options {
            extent: Extent::All,
            ..Default::default()
        }
    }

    #[test]
    fn only_marked_ones_fill_the_gaps() {
        // TRM-034 acceptance: 1,?,3,4,?,?,7,8 with fill gaps gives 1…8; without, 1,1,3,4,2,3,7,8.
        let example = ["1", "?", "3", "4", "?", "?", "7", "8"];
        let (mut s, _) = strip(&example);
        let o = Options {
            only_marked: true,
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["1", "2", "3", "4", "5", "6", "7", "8"]);
        let (mut s, _) = strip(&example);
        let o = Options {
            only_marked: true,
            fill_gaps: false,
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["1", "1", "3", "4", "2", "3", "7", "8"]);
    }

    #[test]
    fn terminals_numbered_using_plc_data_can_be_left_alone() {
        // TRM-034, NUM-039: three of five terminals numbered from PLC data keep their
        // designations when the run skips them.
        let (mut s, ids) = strip(&["E1", "2", "E3", "E4", "5"]);
        let flags = [0, 2, 3].map(|k| {
            Change::set(
                ids[k],
                crate::plc_numbering::NUMBERED_KEY,
                Value::Bool(true),
            )
        });
        s.commit("plc", flags.to_vec()).unwrap();
        let o = Options {
            skip_plc: true,
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["E1", "2", "E3", "E4", "5"]);
        assert_eq!(run(&mut s, &opts()), ["1", "2", "3", "4", "5"]);
    }

    #[test]
    fn start_increment_prefix_and_suffix() {
        let (mut s, _) = strip(&["9", "8", "7"]);
        let o = Options {
            start: 1,
            increment: 5,
            prefix: "K".into(),
            suffix: "a".into(),
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["K1a", "K6a", "K11a"]);
    }

    #[test]
    fn pe_terminals_kept_numbered_or_counted() {
        // TRM-034: 1,4,PE,8,2 gives 1,2,PE,3,4 / 1,2,3,4,5 / 1,2,PE,4,5.
        let set_pe = |s: &mut Session, id: ObjectId| {
            let pe = Potential::PE.code();
            let key = crate::function::override_key(crate::point_logic::Field::Potential);
            s.commit(
                "pe",
                (1..=2)
                    .map(|slot| Change::SetProp {
                        id,
                        key: key.into(),
                        slot,
                        value: Some(Value::Int(pe)),
                    })
                    .collect(),
            )
            .unwrap();
        };
        for (pe, want) in [
            (NonFloating::Keep, ["1", "2", "PE", "3", "4"]),
            (NonFloating::Number, ["1", "2", "3", "4", "5"]),
            (NonFloating::KeepInSequence, ["1", "2", "PE", "4", "5"]),
        ] {
            let (mut s, ids) = strip(&["1", "4", "PE", "8", "2"]);
            set_pe(&mut s, ids[2]);
            let o = Options { pe, ..opts() };
            assert_eq!(run(&mut s, &o), want, "{pe:?}");
        }
    }

    #[test]
    fn alphabetical_elements() {
        // TRM-034: 1,1+,1PE from 2: kept 2,1+,1PE; letters kept 2,2+,2PE; numbered 2,3,4.
        for (alphabetic, want) in [
            (Alphabetic::Keep, ["2", "1+", "1PE"]),
            (Alphabetic::KeepLetters, ["2", "2+", "2PE"]),
            (Alphabetic::Number, ["2", "3", "4"]),
        ] {
            let (mut s, _) = strip(&["1", "1+", "1PE"]);
            let o = Options {
                start: 2,
                alphabetic,
                ..opts()
            };
            assert_eq!(run(&mut s, &o), want, "{alphabetic:?}");
        }
    }

    #[test]
    fn multiple_terminals() {
        let allow = |s: &mut Session, ids: &[ObjectId]| {
            s.commit(
                "allow",
                ids.iter()
                    .map(|id| Change::set(*id, terminal::ALLOW_SAME_KEY, Value::Bool(true)))
                    .collect(),
            )
            .unwrap();
        };
        for (multiple, want) in [
            (Multiple::Keep, ["1", "5", "5", "2"]),
            (Multiple::Same, ["1", "2", "2", "3"]),
            (Multiple::Individually, ["1", "2", "3", "4"]),
        ] {
            let (mut s, ids) = strip(&["7", "5", "5", "9"]);
            allow(&mut s, &ids[1..3]);
            let o = Options { multiple, ..opts() };
            assert_eq!(run(&mut s, &o), want, "{multiple:?}");
        }
    }

    #[test]
    fn multi_level_terminals_share_a_number() {
        // TRM-008 acceptance: levels 3, 4+, 5- with both rules on become 1, 1+, 1-.
        let (mut s, ids) = strip(&["3", "4+", "5-"]);
        let mut def = Object::new(crate::function::CLASS);
        let strip_def = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == ReportRole::TerminalStrip && !d.deprecated)
            .unwrap()
            .key
            .clone();
        def.props
            .insert_raw(crate::function::DEFINITION_KEY, 0, Value::Text(strip_def));
        def.props
            .insert_raw(Block::Device.key(), 0, Value::Text("X1".into()));
        def.props
            .insert_raw(terminal::MULTI_SAME_KEY, 0, Value::Bool(true));
        let mut ch = vec![Change::Insert(def)];
        for (k, id) in ids.iter().enumerate() {
            ch.push(Change::set(
                *id,
                terminal::POSITION_KEY,
                Value::Text("1".into()),
            ));
            ch.push(Change::set(
                *id,
                terminal::LEVEL_KEY,
                Value::Int(k as i64 + 1),
            ));
            ch.push(Change::set(
                *id,
                crate::function::MAIN_TERMINAL_KEY,
                Value::Bool(k == 0),
            ));
        }
        s.commit("multi", ch).unwrap();
        let o = Options {
            alphabetic: Alphabetic::KeepLetters,
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["1", "1+", "1-"]);
        // Without the rule each level its own number.
        let (mut s2, ids2) = strip(&["3", "4", "5"]);
        let mut ch = Vec::new();
        for (k, id) in ids2.iter().enumerate() {
            ch.push(Change::set(
                *id,
                terminal::POSITION_KEY,
                Value::Text("1".into()),
            ));
            ch.push(Change::set(
                *id,
                terminal::LEVEL_KEY,
                Value::Int(k as i64 + 1),
            ));
        }
        s2.commit("multi", ch).unwrap();
        assert_eq!(run(&mut s2, &opts()), ["1", "2", "3"]);
    }

    #[test]
    fn a_table_scheme_hands_out_its_rows() {
        // TRM-035 acceptance: a table of A1, A2, A3 numbers three terminals A1–A3.
        let (mut s, _) = strip(&["x", "y", "z"]);
        let o = Options {
            designations: Designations::Table(vec!["A1".into(), "A2".into(), "A3".into()]),
            ..opts()
        };
        assert_eq!(run(&mut s, &o), ["A1", "A2", "A3"]);
    }

    #[test]
    fn the_extent_selected_numbers_only_those() {
        let (mut s, ids) = strip(&["5", "6", "7"]);
        let c = Completion::default();
        let strips = terminal::strips(&s.doc, &c);
        let o = Options {
            extent: Extent::Selected,
            start: 10,
            ..Default::default()
        };
        let ch = number(
            &s.doc,
            &strips,
            &[ids[1]],
            &o,
            &c,
            &crate::page::PageStructure::default(),
        );
        s.commit("number", ch).unwrap();
        let names: Vec<_> = ids
            .iter()
            .map(|t| terminal::designation(s.doc.get(*t).unwrap()).to_string())
            .collect();
        assert_eq!(names, ["5", "10", "7"]);
    }

    #[test]
    fn schemes_keep_the_numeric_one() {
        let v = schemes("");
        assert_eq!(v[NUMERIC].value, Designations::Online);
    }
}
