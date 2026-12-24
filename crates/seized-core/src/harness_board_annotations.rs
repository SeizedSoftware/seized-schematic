//! Annotations on nailboards and cable drawings (T14.24, ADR-0285; spec HDOC-022): a text in
//! a box with a line and a pointer to what it is about. The text is typed or a formula over
//! the drawing's General info and the project's properties, evaluated by every Update. An
//! annotation picked at a point of the harness follows that point.

use std::collections::BTreeMap;

use seized_geom::{Point, Transform, pt};
use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_callout::{self as co, Style};
use crate::harness_display as hdi;
use crate::harness_nailboard as nb;
use crate::harness_spot::Spot;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// An annotation, under its drawing.
pub const CLASS: &str = "harness_annotation";
/// It, as JSON.
pub const SPEC_KEY: &str = "harness_annotation.spec";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Annotation {
    /// Its base: where the pointer is.
    pub at: (f64, f64),
    /// The middle of its text.
    pub to: (f64, f64),
    pub text: String,
    /// Shown instead of the text when there is one.
    pub formula: Option<crate::formula::Formula>,
    /// The point of the harness the base is on.
    pub on: Option<String>,
    /// Its own look; none: the display configuration's.
    pub style: Option<Style>,
}

impl Annotation {
    pub fn of(o: &Object) -> Annotation {
        serde_json::from_str(o.text(SPEC_KEY)).unwrap_or_default()
    }

    fn value(&self) -> Value {
        Value::Text(serde_json::to_string(self).expect("an annotation serializes"))
    }

    /// The change storing it as annotation `o`.
    pub fn store(&self, o: ObjectId) -> Change {
        Change::set(o, SPEC_KEY, self.value())
    }

    /// What it says on drawing `board`.
    pub fn shown(
        &self,
        doc: &Document,
        board: &Object,
        settings: &crate::settings::Settings,
    ) -> String {
        let Some(f) = &self.formula else {
            return self.text.clone();
        };
        let format =
            crate::value::DisplayFormat::from_settings(settings, crate::value::Lang::new("en"));
        let project = doc
            .of_class(crate::props::class::PROJECT)
            .find(|o| o.parent.is_none());
        let env = crate::formula::Env {
            doc,
            object: Some(board),
            part: None,
            document: Some(board),
            project,
            format: &format,
        };
        crate::formula::show(f, &env)
    }
}

/// The annotations of drawing `board`.
pub fn all(doc: &Document, board: ObjectId) -> Vec<&Object> {
    doc.children(board).filter(|o| o.class == CLASS).collect()
}

/// A new annotation of drawing `board`.
pub fn add(board: ObjectId, a: &Annotation) -> (ObjectId, Change) {
    let mut o = Object::new(CLASS);
    o.parent = Some(board);
    o.props.insert_raw(SPEC_KEY, 0, a.value());
    (o.id, Change::Insert(o))
}

/// Annotation `o` moved or scaled by `t`; `text_only`: its text alone, the pointer staying.
/// A base moved by hand no longer follows the harness.
pub(crate) fn transform(o: &Object, t: &Transform, text_only: bool) -> Vec<Change> {
    let mut a = Annotation::of(o);
    let to = t.apply(pt(a.to.0, a.to.1));
    a.to = (to.x, to.y);
    if !text_only {
        let at = t.apply(pt(a.at.0, a.at.1));
        a.at = (at.x, at.y);
        a.on = None;
    }
    vec![a.store(o.id)]
}

/// The annotations of `board` drawn on `page`, those on a point of the harness where
/// `positions` has it.
pub(crate) fn draw(
    doc: &Document,
    board: &Object,
    page: ObjectId,
    positions: &BTreeMap<Spot, Point>,
    settings: &crate::settings::Settings,
) -> Vec<Change> {
    let set = hdi::active(doc, board);
    let plain = Style::of(&set, "annotation");
    let mut out = Vec::new();
    for o in all(doc, board.id) {
        let mut a = Annotation::of(o);
        if let Some(p) =
            a.on.as_deref()
                .and_then(Spot::parse)
                .and_then(|s| positions.get(&s))
                .filter(|p| !p.approx_eq(pt(a.at.0, a.at.1)))
        {
            let by = *p - pt(a.at.0, a.at.1);
            a.at = (p.x, p.y);
            a.to = (a.to.0 + by.x, a.to.1 + by.y);
            out.push(a.store(o.id));
        }
        let text = a.shown(doc, board, settings);
        let style = a.style.as_ref().unwrap_or(&plain);
        for c in co::draw(
            page,
            Some(pt(a.at.0, a.at.1)),
            pt(a.to.0, a.to.1),
            &text,
            style,
        ) {
            let Change::Insert(mut e) = c else { continue };
            e.props
                .insert_raw(nb::OF_KEY, 0, Value::Text(o.id.to_string()));
            e.props
                .insert_raw(hdi::ROLE_KEY, 0, Value::Text("annotation".into()));
            out.push(Change::Insert(e));
        }
    }
    out
}
