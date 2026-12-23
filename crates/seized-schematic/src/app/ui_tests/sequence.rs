//! Operational sequence sheets through the application (T14.15, ADR-0257, ADR-0258).

use super::*;
use crate::sequence_ui::GrafcetPlace;
use crate::tools::Tool;
use seized_core::grafcet::{self, Element, Variant};
use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_geom::{Point, pt};

/// How many strokes the only page of the project's PDF has.
fn pdf_strokes(s: &mut AppState, file: &std::path::Path) -> usize {
    let mut c = ActionContext::from([("file", file.to_str().unwrap()), ("entire", "1")]);
    s.run_action(None, "project.export_pdf", &mut c).unwrap();
    let pdf = lopdf::Document::load(file).unwrap();
    let pages = pdf.get_pages();
    assert_eq!(pages.len(), 1);
    let content = pdf.get_and_decode_page_content(pages[&1]).unwrap();
    content
        .operations
        .iter()
        .filter(|o| ["l", "re"].contains(&o.operator.as_str()))
        .count()
}

/// Every GRAFCET element of `page` with what it follows, and the link lines drawn.
fn sequence(s: &AppState, page: ObjectId) -> (Vec<(ObjectId, Vec<ObjectId>)>, usize) {
    let doc = &s.session().unwrap().doc;
    let mut elements: Vec<_> = doc
        .children(page)
        .filter(|o| grafcet::element_of(o).is_some())
        .map(|o| (o.id, grafcet::predecessors(o)))
        .collect();
    elements.sort();
    let links = doc
        .children(page)
        .filter(|o| o.class == class::GRAPHICAL_ELEMENT && !o.text(grafcet::LINK_KEY).is_empty())
        .count();
    (elements, links)
}

#[test]
fn a_grafcet_with_a_divergence_is_kept_and_exported() {
    // T14.15 done when: a GRAFCET with a divergence round-trips and exports to PDF.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "Press").unwrap();
    let page = s.create_page("1", PageType::Overview, "", "", "").unwrap();
    let empty = pdf_strokes(s, &tmp.path().join("empty.pdf"));
    let place = |s: &mut AppState, what: GrafcetPlace, at: Point| {
        s.start_tool(Tool::PlaceGrafcet(what));
        s.pick_with(page, at, 1.0, false).unwrap();
    };
    let end = |s: &AppState, id: ObjectId| {
        let doc = &s.session().unwrap().doc;
        grafcet::next_point(doc, doc.get(id).unwrap()).unwrap()
    };
    // An initial step and its transition, which starts two steps at once; a transition waits
    // for both and leads back to the first step.
    let top = pt(150.0, 250.0);
    place(s, GrafcetPlace::StepWithTransition(Variant::Initial), top);
    let doc = &s.session().unwrap().doc;
    let of_kind = |k| {
        doc.children(page)
            .find(|o| grafcet::element_of(o) == Some(k))
            .unwrap()
            .id
    };
    let (step, transition) = (of_kind(Element::Step), of_kind(Element::Transition));
    let below = end(s, transition);
    place(s, GrafcetPlace::Divergence(2), below);
    let branches = grafcet::successors(&s.session().unwrap().doc, page, transition);
    assert_eq!(branches.len(), 2);
    s.start_tool(Tool::PlaceGrafcet(GrafcetPlace::Convergence(Vec::new())));
    for b in &branches {
        let p = end(s, *b);
        s.pick_with(page, p, 1.0, false).unwrap();
    }
    s.pick_with(page, pt(150.0, 180.0), 1.0, false).unwrap();
    let last = grafcet::successors(&s.session().unwrap().doc, page, branches[0])[0];
    let p = end(s, last);
    s.pick_with(page, p, 1.0, false).unwrap();
    s.pick_with(page, top, 1.0, false).unwrap();
    let drawn = sequence(s, page);
    assert_eq!(drawn.0.len(), 5);
    assert!(drawn.0.contains(&(step, vec![last])), "the loop is closed");
    // Two double lines, the links to and from them and the loop.
    assert!(drawn.1 >= 8, "{} links", drawn.1);
    let strokes = pdf_strokes(s, &tmp.path().join("press.pdf"));
    assert!(strokes >= empty + drawn.1, "{strokes} against {empty}");
    let file = s.project.as_ref().unwrap().path.clone();
    drop(h);

    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.open_project(&file, OpenMode::Default).unwrap();
    assert_eq!(sequence(s, page), drawn);
    assert_eq!(pdf_strokes(s, &tmp.path().join("again.pdf")), strokes);
}
