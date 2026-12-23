//! Defined working sections (ADR-0098; spec PRJ-076…078, PDAT-040): page filter schemes
//! a project lists, with their editors and, once filed off, the subproject they went to.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::filter::{Filter, Row};
use crate::format::Choice;
use crate::identifier::Syntax;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::trade::{self, Trade};

/// The project setting holding the sections (TOML).
pub const SETTING: &str = "project.working_sections";
/// The project setting turning sections on (PRJ-076: the dialog appears on open).
pub const ACTIVE_SETTING: &str = "project.working_sections_active";
/// The project setting of the prefix of external cross-references (PRJ-079).
pub const XREF_PREFIX_SETTING: &str = "project.working_sections_xref_prefix";

/// The number of the subproject a page, layout space or segment is filed off to (PRJ-080).
pub const NUMBER_KEY: &str = "subproject_number";

/// One defined working section (PRJ-077, PRJ-079).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// The page filter scheme describing it.
    pub scheme: String,
    #[serde(default)]
    pub description: String,
    /// The users who chose it or were assigned to it, upper-case sign-in names.
    #[serde(default)]
    pub editors: Vec<String>,
    /// The subproject it is filed off to (its number), 0 when none.
    #[serde(default)]
    pub subproject: u32,
    /// Where the subproject goes; empty: the project's folder.
    #[serde(default)]
    pub directory: String,
    /// The subproject's objects are change-protected so it can only be extended.
    #[serde(default)]
    pub only_extend: bool,
}

impl Section {
    pub fn new(scheme: &str) -> Section {
        Section {
            scheme: scheme.into(),
            ..Section::default()
        }
    }

    /// Whether `user` (any case) edits it.
    pub fn edited_by(&self, user: &str) -> bool {
        let user = user.to_uppercase();
        self.editors.contains(&user)
    }

    /// `user` added to or removed from its editors.
    pub fn set_editor(&mut self, user: &str, on: bool) {
        let user = user.trim().to_uppercase();
        self.editors.retain(|e| *e != user);
        if on && !user.is_empty() {
            self.editors.push(user);
            self.editors.sort();
        }
    }
}

/// The sections of a project, in their order.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sections {
    #[serde(default, rename = "section")]
    pub sections: Vec<Section>,
}

impl Sections {
    pub fn from_text(text: &str) -> Sections {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// The section of scheme `name`.
    pub fn get(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.scheme == name)
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Section> {
        self.sections.iter_mut().find(|s| s.scheme == name)
    }

    /// The next free subproject number (PRJ-079: consecutive; a later section gets the next).
    pub fn next_number(&self, used: &[u32]) -> u32 {
        (1..)
            .find(|n| !used.contains(n) && !self.sections.iter().any(|s| s.subproject == *n))
            .expect("a free number")
    }
}

/// Whether objects of `class` are what a section takes in as a whole (PRJ-076, PRJ-079):
/// pages, layout spaces and pre-planning segments, each with what lies on or in it.
pub fn is_member(class: &str) -> bool {
    [
        class::PAGE,
        crate::layout_space::CLASS,
        crate::segments::CLASS,
    ]
    .contains(&class)
}

/// The page, layout space or segment `id` lies on or in (itself for one); none for what
/// belongs to no section: unplaced functions, project data.
pub fn member_of(doc: &Document, id: ObjectId) -> Option<ObjectId> {
    let mut at = Some(id);
    for _ in 0..64 {
        let o = doc.get(at?)?;
        if is_member(&o.class) {
            return Some(o.id);
        }
        at = o.parent;
    }
    None
}

/// The changes among `changes` to objects of the section `scope`, or of none (PRJ-076: an
/// operation on the whole project changes the section only).
pub fn within(doc: &Document, scope: &BTreeSet<ObjectId>, changes: Vec<Change>) -> Vec<Change> {
    changes
        .into_iter()
        .filter(|c| {
            let at = match c {
                Change::Insert(o) if is_member(&o.class) => Some(o.id),
                Change::Insert(o) => o.parent,
                c => Some(c.target()),
            };
            at.and_then(|id| member_of(doc, id))
                .is_none_or(|m| scope.contains(&m))
        })
        .collect()
}

/// The pages, layout spaces and segments of the project a section's `filter` lets through.
/// `passes` tests a page the way the page filter does; `syntax` joins the segments'
/// structure identifiers.
pub fn members(
    doc: &Document,
    filter: &Filter,
    syntax: &Syntax,
    passes: impl Fn(&Filter, &Object) -> bool,
) -> BTreeSet<ObjectId> {
    let trades = filter.tests(|k| k == trade::PAGE_KEY);
    let general = for_general(filter);
    // Pages naming no trade have the trades of what is placed on them.
    let mut placed: BTreeMap<ObjectId, BTreeSet<i64>> = BTreeMap::new();
    if trades {
        for f in doc.of_class(crate::function::CLASS) {
            if let Some(p) = f.parent {
                placed.entry(p).or_default().insert(trade::of(f).code());
            }
        }
    }
    let page_passes = |p: &Object| {
        if !trades {
            return passes(filter, p);
        }
        let of: Vec<Trade> = match trade::of_page(p) {
            Some(t) => vec![t],
            None => Trade::ALL
                .iter()
                .copied()
                .filter(|t| placed.get(&p.id).is_some_and(|s| s.contains(&t.code())))
                .collect(),
        };
        // PRJ-077: pages of the general trade pass whatever trade is asked, and so does
        // a page nothing gives a trade, such as a report page.
        if of.is_empty() || of.contains(&Trade::General) {
            return passes(&general, p);
        }
        // A section of general fluid power includes the specific fluid trades.
        let fluid = of.iter().any(|t| t.is_fluid()).then_some(Trade::FluidPower);
        of.into_iter().chain(fluid).any(|t| {
            let mut p = p.clone();
            p.props
                .insert_raw(trade::PAGE_KEY, 0, crate::value::Value::Int(t.code()));
            passes(filter, &p)
        })
    };
    // Layout spaces and segments have no trade: they pass as general ones.
    doc.of_class(class::PAGE)
        .filter(|p| page_passes(p))
        .chain(
            doc.of_class(crate::layout_space::CLASS)
                .filter(|o| passes(&general, o)),
        )
        .map(|o| o.id)
        .chain(
            doc.of_class(crate::segments::CLASS)
                .filter(|o| {
                    let mut o = (*o).clone();
                    for b in crate::identifier::PAGE_BLOCKS {
                        let v = crate::segments::complete(doc, &o, b, syntax);
                        o.props.insert_raw(b.key(), 0, crate::value::Value::Text(v));
                    }
                    passes(&general, &o)
                })
                .map(|o| o.id),
        )
        .collect()
}

/// What each function and interruption point of the section `members` refers to outside it
/// (PRJ-079), as [`crate::xref::EXTERNAL_KEY`] keeps it: the references as the project
/// writes them, `prefix` before each, own ones marked so the list keeps its order.
pub fn external_references(
    ctx: &crate::derived::Context<'_>,
    members: &BTreeSet<ObjectId>,
    prefix: &str,
) -> Vec<(ObjectId, String)> {
    use crate::{contact_image, interruption, xref};
    let doc = ctx.doc;
    // Read in another project: a page name alone would mean one of that project's pages.
    let mut refs = ctx.xref.clone();
    refs.format.full_structure = true;
    let mut points = ctx.interruption_xref.clone();
    points.format.full_structure = true;
    let inside = |id| member_of(doc, id).is_some_and(|m| members.contains(&m));
    let mut out = Vec::new();
    // Lines of (own, text); without an outside one there is nothing to keep.
    let mut keep = |id, lines: Vec<(bool, String)>| {
        if lines.iter().any(|(own, _)| !own) {
            let lines: Vec<String> = lines
                .into_iter()
                .map(|(own, t)| if own { xref::OWN_MARK.into() } else { t })
                .collect();
            out.push((id, lines.join("\n")));
        }
    };
    for f in doc.of_class(crate::function::CLASS) {
        if !inside(f.id) {
            continue;
        }
        if crate::function::Function(f).is_main() && contact_image::of(doc, f).is_some() {
            let entries = contact_image::entries(doc, f, &ctx.completion, &refs, &ctx.pages);
            // An unplaced contact is in no section: the subproject has it too.
            keep(
                f.id,
                entries
                    .iter()
                    .map(|e| {
                        let outside = member_of(doc, e.id).is_some() && !inside(e.id);
                        (!outside, e.to_external(prefix))
                    })
                    .collect(),
            );
            continue;
        }
        keep(
            f.id,
            xref::targets(doc, f, &ctx.completion, &ctx.xref, &ctx.pages)
                .into_iter()
                .map(|t| {
                    let at = xref::location(doc, t, None, &ctx.pages, &refs.format);
                    (inside(t.id), format!("{prefix}{at}"))
                })
                .collect(),
        );
    }
    for p in doc.of_class(interruption::CLASS) {
        if !inside(p.id) {
            continue;
        }
        keep(
            p.id,
            interruption::referenced(doc, p)
                .into_iter()
                .map(|t| {
                    let at = interruption::location(doc, t, &ctx.pages, &points);
                    (inside(t.id), format!("{prefix}{at}"))
                })
                .collect(),
        );
    }
    out
}

/// `filter` as it tests a page of the general trade: the trade criteria left out (PRJ-077).
pub fn for_general(filter: &Filter) -> Filter {
    let mut f = filter.clone();
    for row in &mut f.rows {
        if let Row::Criterion(c) = row
            && c.key == trade::PAGE_KEY
        {
            c.active = false;
        }
    }
    f
}

/// Whether section `i` of `members` (each section's) overlaps another: shares one.
pub fn overlaps(members: &[BTreeSet<ObjectId>], i: usize) -> bool {
    members
        .iter()
        .enumerate()
        .any(|(j, p)| j != i && !p.is_disjoint(&members[i]))
}

/// A subproject's file name (PRJ-079): the project's name, `#` and the zero-padded number.
pub fn subproject_name(project: &str, number: u32) -> String {
    format!("{project}#{number:03}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::Criterion;

    #[test]
    fn sections_survive_their_text_and_number_consecutively() {
        let mut s = Sections::default();
        s.sections.push(Section::new("=A"));
        let mut b = Section::new("=B");
        b.set_editor("anna", true);
        b.subproject = 1;
        s.sections.push(b);
        let back = Sections::from_text(&s.to_text());
        assert_eq!(back, s);
        assert!(back.get("=B").unwrap().edited_by("Anna"));
        assert_eq!(back.next_number(&[]), 2);
        assert_eq!(back.next_number(&[2]), 3);
        assert_eq!(subproject_name("P", 3), "P#003");
    }

    #[test]
    fn general_pages_pass_trade_criteria_and_overlap_is_a_shared_page() {
        let c: Criterion = toml::from_str("key = \"trade\"\nvalue = \"Hydraulics\"\n").unwrap();
        let f = Filter {
            rows: vec![Row::Criterion(c)],
        };
        assert!(matches!(
            &f.rows[0],
            Row::Criterion(Criterion { active: true, .. })
        ));
        let g = for_general(&f);
        assert!(matches!(&g.rows[0], Row::Criterion(c) if !c.active));
        let (a, b, c) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        let sets = vec![
            BTreeSet::from([a, b]),
            BTreeSet::from([b]),
            BTreeSet::from([c]),
        ];
        assert!(overlaps(&sets, 0) && overlaps(&sets, 1) && !overlaps(&sets, 2));
    }

    fn trade_filter(t: Trade) -> Filter {
        Filter {
            rows: vec![Row::Criterion(crate::filter::Criterion::new(
                trade::PAGE_KEY,
                crate::filter::Operator::Equal,
                &t.code().to_string(),
            ))],
        }
    }

    #[test]
    fn a_section_of_hydraulics_lists_general_pages_too() {
        // PRJ-077 acceptance; and general fluid power includes the specific trades.
        let mut doc = Document::default();
        let mut page = |t: Option<Trade>| {
            let mut o = Object::new(class::PAGE);
            if let Some(t) = t {
                o.props
                    .insert_raw(trade::PAGE_KEY, 0, crate::value::Value::Int(t.code()));
            }
            let id = o.id;
            doc.insert(o);
            id
        };
        let hydraulic = page(Some(Trade::Hydraulics));
        let general = page(Some(Trade::General));
        let electric = page(Some(Trade::ElectricalEngineering));
        let none = page(None);
        let placed = page(None);
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(placed);
        doc.insert(f);
        let fmt = {
            let en = crate::value::Lang::new("en");
            crate::value::DisplayFormat::new(en.clone(), en)
        };
        let members = |t| {
            super::members(&doc, &trade_filter(t), &Syntax::default(), |f, o| {
                f.matches(o, &fmt)
            })
        };
        let on_placed = trade::of(doc.of_class(crate::function::CLASS).next().unwrap());
        assert_eq!(on_placed, Trade::ElectricalEngineering);
        assert_eq!(
            members(Trade::Hydraulics),
            BTreeSet::from([hydraulic, general, none])
        );
        assert_eq!(
            members(Trade::FluidPower),
            BTreeSet::from([hydraulic, general, none])
        );
        assert_eq!(
            members(Trade::ElectricalEngineering),
            BTreeSet::from([electric, general, none, placed])
        );
    }

    #[test]
    fn changes_outside_the_section_are_left_out() {
        // PRJ-076: a whole-project operation changes the section only.
        let mut doc = Document::default();
        let (a, b) = (Object::new(class::PAGE), Object::new(class::PAGE));
        let (ia, ib) = (a.id, b.id);
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(ib);
        let fid = f.id;
        let free = Object::new(crate::function::CLASS);
        let free_id = free.id;
        for o in [a, b, f, free] {
            doc.insert(o);
        }
        let set = |id| Change::set(id, "x", crate::value::Value::Int(1));
        let kept = within(
            &doc,
            &BTreeSet::from([ia]),
            vec![set(ia), set(ib), set(fid), set(free_id)],
        );
        let ids: Vec<ObjectId> = kept.iter().map(Change::target).collect();
        assert_eq!(ids, [ia, free_id]);
    }
}
