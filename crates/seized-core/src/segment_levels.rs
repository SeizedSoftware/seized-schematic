//! Where a block format reads pre-planning data (EDT-051, PRE-006, PRE-057; ADR-0277): from
//! functions, pages, placements and piping definition points to their segment, and from a
//! segment to its surroundings in the tree, its parts, functions, placements and templates.

use crate::object::{Document, Object};
use crate::segment_template::{self as st, Kind};
use crate::segments::{self as sg, Basic};
use crate::{part_reference as pr, piping, planning, segment_graphics};

/// The subordinate and linked segments a format reaches by index.
pub const INDEXED: u8 = 50;

/// A step of a format's path to or within pre-planning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanningLevel {
    /// The segment an object is linked to or shows.
    Segment,
    Superior,
    /// The next structure segment above.
    StructureSegment,
    Subordinate(u8),
    /// The `n`th segment linked below the segment, and the `n`th it is linked below.
    Linked(u8),
    LinkedWith(u8),
    MainFunction,
    PartReference,
    Part,
    Placement,
    /// The piping planning object that starts or ends at the segment.
    PipingObject,
    /// The loop a loop function belongs to; a loop's `n`th function.
    PctLoop,
    PctLoopFunction(u8),
    PipingDefinition,
    PipeClass,
    Substance,
    Template,
}

use PlanningLevel as L;

impl PlanningLevel {
    /// The levels reachable from an object of `class`, in the order the format editor
    /// offers them.
    pub fn from_class(class: &str) -> Vec<PlanningLevel> {
        let indexed = |f: fn(u8) -> PlanningLevel| (1..=INDEXED).map(f);
        match class {
            sg::CLASS => [L::Superior, L::StructureSegment]
                .into_iter()
                .chain(indexed(L::Subordinate))
                .chain(indexed(L::Linked))
                .chain(indexed(L::LinkedWith))
                .chain([
                    L::PartReference,
                    L::Part,
                    L::MainFunction,
                    L::Placement,
                    L::PipingObject,
                    L::PctLoop,
                ])
                .chain(indexed(L::PctLoopFunction))
                .chain([L::PipingDefinition, L::Substance, L::PipeClass, L::Template])
                .collect(),
            crate::function::CLASS | crate::boxes::STRUCTURE_BOX_CLASS => vec![L::Segment],
            segment_graphics::CLASS => vec![L::Segment],
            piping::CLASS => vec![L::Segment, L::Substance, L::PipeClass],
            _ => Vec::new(),
        }
    }

    /// The class of the objects this level reaches.
    pub fn class(self) -> &'static str {
        match self {
            L::MainFunction => crate::function::CLASS,
            L::PartReference => pr::CLASS,
            L::Part => crate::parts::CLASS,
            L::Placement => segment_graphics::CLASS,
            L::PipingDefinition => piping::CLASS,
            L::PipeClass | L::Substance | L::Template => st::CLASS,
            _ => sg::CLASS,
        }
    }

    /// English name for people.
    pub fn label(self) -> String {
        match self {
            L::Segment => "Segment data".into(),
            L::Superior => "Superior segment".into(),
            L::StructureSegment => "Superior structure segment".into(),
            L::Subordinate(n) => format!("Subordinate segment {n}"),
            L::Linked(n) => format!("Linked segment {n}"),
            L::LinkedWith(n) => format!("Linked with superior segment {n}"),
            L::MainFunction => "Linked main function".into(),
            L::PartReference => "Part reference".into(),
            L::Part => "Part".into(),
            L::Placement => "Placement".into(),
            L::PipingObject => "Piping planning object".into(),
            L::PctLoop => "PCT loop".into(),
            L::PctLoopFunction(n) => format!("PCT loop function {n}"),
            L::PipingDefinition => "Piping definition".into(),
            L::PipeClass => "Pipe class".into(),
            L::Substance => "Substance".into(),
            L::Template => "Segment template".into(),
        }
    }

    /// The level one index lower, of the indexed levels past their first.
    pub fn previous(self) -> Option<PlanningLevel> {
        let (n, f): (u8, fn(u8) -> PlanningLevel) = match self {
            L::Subordinate(n) => (n, L::Subordinate),
            L::Linked(n) => (n, L::Linked),
            L::LinkedWith(n) => (n, L::LinkedWith),
            L::PctLoopFunction(n) => (n, L::PctLoopFunction),
            _ => return None,
        };
        (n > 1).then(|| f(n - 1))
    }

    /// The object this level reaches from `o`; `None` when there is none.
    pub fn reach<'a>(self, doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
        let nth = |n: u8, v: Vec<&'a Object>| v.into_iter().nth(usize::from(n).checked_sub(1)?);
        let named = |kind: Kind| st::find_kind(doc, kind, o.text(kind.reference_key()).trim());
        if o.class != sg::CLASS {
            return match self {
                L::Segment => segment_of(doc, o),
                L::PipeClass if piping::is(o) => named(Kind::PipeClass),
                L::Substance if piping::is(o) => named(Kind::Substance),
                _ => None,
            };
        }
        match self {
            L::Segment => Some(o),
            L::Superior => o
                .parent
                .and_then(|p| doc.get(p))
                .filter(|p| p.class == sg::CLASS),
            L::StructureSegment => sg::chain(doc, o)
                .into_iter()
                .rev()
                .skip(1)
                .find(|s| sg::basic_of(doc, s) == Some(Basic::StructureSegment)),
            L::Subordinate(n) => nth(n, sg::children(doc, o.id)),
            L::Linked(n) => nth(n, sg::linked_below(doc, o)),
            L::LinkedWith(n) => nth(n, {
                sg::links_to(doc, o.id)
                    .into_iter()
                    .filter_map(|l| doc.get(l.parent?))
                    .collect()
            }),
            L::MainFunction => {
                let all: Vec<&Object> = planning::linked_functions(doc, o.id)
                    .into_iter()
                    .filter_map(|id| doc.get(id))
                    .collect();
                all.iter()
                    .find(|f| crate::function::Function(f).is_main())
                    .or(all.first())
                    .copied()
            }
            L::PartReference => pr::references(doc, o.id).into_iter().next(),
            L::Part => {
                let r = pr::references(doc, o.id).into_iter().next()?;
                pr::stored(doc, r.text(pr::NUMBER_KEY), r.text(pr::VARIANT_KEY))
            }
            L::Placement => segment_graphics::placements_of(doc, o.id)
                .into_iter()
                .next(),
            L::PipingObject => doc
                .of_class(sg::CLASS)
                .filter(|s| sg::basic_of(doc, s) == Some(Basic::PipingPlanningObject))
                .find(|s| {
                    [segment_graphics::SOURCE_KEY, segment_graphics::TARGET_KEY]
                        .iter()
                        .any(|k| segment_graphics::end_of(s, k) == Some(o.id))
                }),
            L::PctLoop => crate::pct::loop_of(doc, o),
            L::PctLoopFunction(n) => nth(
                n,
                sg::children(doc, o.id)
                    .into_iter()
                    .filter(|s| crate::pct::is_loop_function(doc, s))
                    .collect(),
            ),
            L::PipingDefinition => {
                let id = o.id.to_string();
                doc.of_class(piping::CLASS)
                    .find(|p| p.text(piping::PLANNING_OBJECT_KEY) == id)
            }
            L::PipeClass => named(Kind::PipeClass),
            L::Substance => named(Kind::Substance),
            L::Template => named(Kind::Segment),
        }
    }
}

/// The segment object `o` is linked to, shows or defines the piping of.
pub fn segment_of<'a>(doc: &'a Document, o: &Object) -> Option<&'a Object> {
    let id = if segment_graphics::is(o) {
        segment_graphics::segment_of(o)
    } else if piping::is(o) {
        o.text(piping::PLANNING_OBJECT_KEY)
            .parse()
            .ok()
            .map(crate::object::ObjectId)
    } else {
        planning::linked_segment(o)
    }?;
    doc.get(id).filter(|s| s.class == sg::CLASS)
}

impl From<PlanningLevel> for String {
    fn from(l: PlanningLevel) -> String {
        match l {
            L::Segment => "segment".into(),
            L::Superior => "superior_segment".into(),
            L::StructureSegment => "structure_segment".into(),
            L::Subordinate(n) => format!("subordinate_segment:{n}"),
            L::Linked(n) => format!("linked_segment:{n}"),
            L::LinkedWith(n) => format!("linked_with_segment:{n}"),
            L::MainFunction => "segment_main_function".into(),
            L::PartReference => "segment_part_reference".into(),
            L::Part => "segment_part".into(),
            L::Placement => "segment_placement".into(),
            L::PipingObject => "piping_planning_object".into(),
            L::PctLoop => "pct_loop".into(),
            L::PctLoopFunction(n) => format!("pct_loop_function:{n}"),
            L::PipingDefinition => "piping_definition".into(),
            L::PipeClass => "pipe_class".into(),
            L::Substance => "substance".into(),
            L::Template => "segment_template".into(),
        }
    }
}

impl TryFrom<&str> for PlanningLevel {
    type Error = ();

    fn try_from(s: &str) -> Result<PlanningLevel, ()> {
        let (name, n) = match s.split_once(':') {
            Some((name, n)) => (
                name,
                n.parse::<u8>()
                    .ok()
                    .filter(|n| (1..=INDEXED).contains(n))
                    .ok_or(())?,
            ),
            None => (s, 0),
        };
        Ok(match (name, n) {
            ("segment", 0) => L::Segment,
            ("superior_segment", 0) => L::Superior,
            ("structure_segment", 0) => L::StructureSegment,
            ("subordinate_segment", 1..) => L::Subordinate(n),
            ("linked_segment", 1..) => L::Linked(n),
            ("linked_with_segment", 1..) => L::LinkedWith(n),
            ("segment_main_function", 0) => L::MainFunction,
            ("segment_part_reference", 0) => L::PartReference,
            ("segment_part", 0) => L::Part,
            ("segment_placement", 0) => L::Placement,
            ("piping_planning_object", 0) => L::PipingObject,
            ("pct_loop", 0) => L::PctLoop,
            ("pct_loop_function", 1..) => L::PctLoopFunction(n),
            ("piping_definition", 0) => L::PipingDefinition,
            ("pipe_class", 0) => L::PipeClass,
            ("substance", 0) => L::Substance,
            ("segment_template", 0) => L::Template,
            _ => return Err(()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::props::{PropertyRegistry, class};
    use crate::value::Value;

    #[test]
    fn every_level_reads_back_and_is_offered_somewhere() {
        for class in [sg::CLASS, crate::function::CLASS, piping::CLASS] {
            for l in PlanningLevel::from_class(class) {
                let s = String::from(l);
                assert_eq!(PlanningLevel::try_from(s.as_str()), Ok(l), "{s}");
            }
        }
        assert!(PlanningLevel::try_from("subordinate_segment:51").is_err());
        assert!(PlanningLevel::try_from("subordinate_segment").is_err());
        assert_eq!(L::Linked(2).previous(), Some(L::Linked(1)));
        assert_eq!(L::Linked(1).previous(), None);
    }

    #[test]
    fn a_format_reads_the_segments_around_an_object() {
        // EDT-051: "segment data" from a function; superior, subordinate and linked
        // segments, the part and the template from a segment.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let ch = sg::ensure_builtin(&s.doc, root_id);
        s.commit_system("defs", ch).unwrap();
        let mut add = |parent, kind: Basic, name: &str| {
            let (id, ch) = sg::new_segment(&s.doc, parent, &kind.builtin_name(), name).unwrap();
            s.commit("seg", vec![ch]).unwrap();
            id
        };
        let area = add(root_id, Basic::StructureSegment, "Area");
        let other = add(root_id, Basic::StructureSegment, "Other");
        let pump = add(area, Basic::PlanningObject, "Pump");
        let motor = add(pump, Basic::PlanningObject, "Motor");
        let (_, link) = sg::new_link(&s.doc, area, other).unwrap();
        let mut f = Object::new(crate::function::CLASS);
        f.parent = Some(root_id);
        f.props
            .insert_raw(planning::LINK_KEY, 0, Value::Text(motor.to_string()));
        let f_id = f.id;
        let mut ch = vec![link, Change::Insert(f)];
        ch.extend(pr::new_references(motor, &[pr::Row::new("P-1", "1")]).unwrap());
        s.commit_system("data", ch).unwrap();
        let at = |from, path: &[PlanningLevel]| {
            let mut o = s.doc.get(from)?;
            for l in path {
                o = l.reach(&s.doc, o)?;
            }
            Some(o.id)
        };
        assert_eq!(at(f_id, &[L::Segment]), Some(motor));
        assert_eq!(at(f_id, &[L::Segment, L::Superior]), Some(pump));
        assert_eq!(at(motor, &[L::StructureSegment]), Some(area));
        assert_eq!(at(area, &[L::Subordinate(1)]), Some(pump));
        assert_eq!(at(area, &[L::Subordinate(2)]), None);
        assert_eq!(at(area, &[L::Linked(1)]), Some(other));
        assert_eq!(at(other, &[L::LinkedWith(1)]), Some(area));
        assert_eq!(at(motor, &[L::MainFunction]), Some(f_id));
        assert!(at(motor, &[L::PartReference]).is_some());
        assert_eq!(at(root_id, &[L::Superior]), None);
    }
}
