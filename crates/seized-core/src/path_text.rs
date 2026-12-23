//! Path function texts (T4.8, ADR-0047; spec GED-058…060, EDT-051).
//!
//! A path function text is a text marked [`KEY`] on a logic page (multi-line, single-line,
//! overview). The components of its schematic path take it as their *automatic function
//! text* when they have no function text of their own: a derived property
//! ([`AUTOMATIC_KEY`]), so placing, moving, unplacing or copying a component, or moving or
//! editing the text, needs no bookkeeping. Where a component looks for its text depends on
//! its kind (GED-059): general functions in their path, the topmost (or leftmost) text first;
//! terminals and pins up, then down their path, then the paths before it; device connection
//! points against, then along their connection direction, else the function they connect to.

use crate::function::{FUNCTION_TEXT_KEY, Function};
use crate::function_definitions::ReportRole;
use crate::object::{Document, Object};
use crate::page::{PageRef, PageType};
use crate::symbol::Direction;
use crate::value::{MlText, Value};
use seized_geom::Point;

/// On a text: it is a path function text.
pub const KEY: &str = "path_function_text";
/// On a function: its function text, else its path's (derived).
pub const AUTOMATIC_KEY: &str = "function_text_automatic";
/// On a function: its device's main function's automatic function text (derived), what
/// device tag lists and parts lists show (GED-059).
pub const MAIN_FUNCTION_KEY: &str = "function_text_of_main_function";
/// Project setting (GED-058): the whole path (or field) is searched, not only straight above
/// or below the component.
pub const EXTEND_SETTING: &str = "project.graphics.extend_path_function_text";
/// Project setting (GED-059): device and PLC connection points search along their
/// connection direction first.
pub const REVERSE_SETTING: &str = "project.graphics.reverse_path_function_text_search";

/// How path function texts are looked for (GED-058, GED-059).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Settings {
    pub extend: bool,
    pub reverse: bool,
    /// PLC points search their whole path like terminals (GED-048, GED-059).
    pub plc_extended: bool,
}

impl Settings {
    pub fn from_settings(s: &crate::settings::Settings) -> Self {
        Settings {
            extend: s.bool(EXTEND_SETTING),
            reverse: s.bool(REVERSE_SETTING),
            plc_extended: s.bool(PLC_EXTENDED_SETTING),
        }
    }
}

/// Project setting (GED-048): extended adoption of path function texts by PLC points.
pub const PLC_EXTENDED_SETTING: &str = "project.graphics.plc_extended_path_function_text";

const TOL: f64 = 1e-3;

/// Whether `o` is a path function text.
pub fn is(o: &Object) -> bool {
    o.class == crate::props::class::TEXT && matches!(o.get(KEY), Some(Value::Bool(true)))
}

/// Whether path function texts count on pages of `t` (GED-059): logic pages only.
pub fn evaluated_on(t: PageType) -> bool {
    matches!(
        t,
        PageType::SchematicMultiLine | PageType::SchematicSingleLine | PageType::Overview
    )
}

/// Whether path function texts can be inserted on pages of `t` (GED-060): those with a
/// multi-line or single-line representation.
pub fn insertable_on(t: PageType) -> bool {
    matches!(
        t,
        PageType::SchematicMultiLine | PageType::SchematicSingleLine
    )
}

/// A path function text with its place.
struct PathText<'a> {
    at: Point,
    o: &'a Object,
}

/// The cell of the plot frame of `page` holding `at`: column and row index, from the left and
/// from the top.
fn cell(doc: &Document, page: &Object, at: Point) -> (i64, i64) {
    let p = PageRef(page);
    let frame = crate::plot_frame::of(doc, page);
    let (w, h) = p.sheet_mm(doc);
    let m = crate::coords::FRAME_MARGIN_MM * p.scale();
    let cw = (w - 2.0 * m) / f64::from(frame.columns.count.max(1));
    let rh = (h - 2.0 * m) / f64::from(frame.rows.count.max(1));
    (
        ((at.x - m) / cw).floor() as i64,
        ((h - m - at.y) / rh).floor() as i64,
    )
}

/// The non-empty text value `o` has under `key`: translatable, or plain (language-neutral).
fn text_value(o: &Object, key: &str) -> Option<Value> {
    match o.get(key)? {
        Value::MlText(m) if !m.is_empty() => Some(Value::MlText(m.clone())),
        Value::Text(t) if !t.is_empty() => Some(Value::Text(t.clone())),
        _ => None,
    }
}

fn own_text(o: &Object) -> Option<Value> {
    text_value(o, FUNCTION_TEXT_KEY)
}

fn content(o: &Object) -> Option<Value> {
    text_value(o, crate::text::CONTENT_KEY)
}

/// The automatic function text of function `f` (GED-058): its own function text, else the
/// path function text its kind finds on its page; none when it has neither.
pub fn automatic(doc: &Document, f: &Object, s: &Settings) -> Option<Value> {
    if let Some(own) = own_text(f) {
        return Some(own);
    }
    source(doc, f, s).and_then(shown_text)
}

/// The object whose text function `f` adopts (GED-059): the path function text it finds, or
/// the function connected to it that has a text of its own; none when it finds neither.
pub fn source<'a>(doc: &'a Document, f: &'a Object, s: &Settings) -> Option<&'a Object> {
    path_text(doc, f, s, 0)
}

/// The text an adopting function takes from `o`: a function's own, else a path text's content.
fn shown_text(o: &Object) -> Option<Value> {
    own_text(o).or_else(|| content(o))
}

/// Whether function `f` has a function text of its own besides the path function text its
/// kind finds (EDT-048: the check run notes it, the own text hiding the automatic one).
pub fn manual_and_path_text(doc: &Document, f: &Object, s: &Settings) -> bool {
    own_text(f).is_some() && source(doc, f, s).is_some()
}

/// The automatic function text of the main function of `f`'s device (GED-059: device tag
/// lists and parts lists use only the main function's text); `f`'s own when its device has
/// no main function.
pub fn of_main_function(
    doc: &Document,
    f: &Object,
    c: &crate::device_tag::Completion,
    s: &Settings,
) -> Option<Value> {
    let main = crate::function::device_of(doc, f.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .find(|o| crate::function::Function(o).is_main())
        .unwrap_or(f);
    automatic(doc, main, s)
}

/// The path function text `f` finds (GED-059). `depth` bounds the fallback of device
/// connection points to the function they connect to, which may itself be one.
fn path_text<'a>(doc: &'a Document, f: &'a Object, s: &Settings, depth: u8) -> Option<&'a Object> {
    let page = f.parent.and_then(|p| doc.get(p))?;
    if page.class != crate::props::class::PAGE || !evaluated_on(PageRef(page).page_type()) {
        return None;
    }
    let texts: Vec<PathText<'_>> = doc
        .children(page.id)
        .filter(|o| is(o))
        .filter_map(|o| {
            Some(PathText {
                at: crate::component::insertion_point(o)?,
                o,
            })
        })
        .collect();
    let vertical = crate::plot_frame::of(doc, page).vertical;
    let role = Function(f).definition().map(|d| d.report);
    // GED-059: a cable definition line or shield searches from the graphically first
    // definition point it placed; with none, from its start.
    if matches!(role, Some(ReportRole::Cable | ReportRole::Shield)) {
        let from = doc
            .children(page.id)
            .filter(|o| o.text(crate::cable::DEFINED_BY_KEY) == f.id.to_string())
            .filter_map(crate::component::insertion_point)
            .min_by(|a, b| graphic_order(*a, *b, vertical))
            .or_else(|| crate::cable::line_of(f).map(|(a, _)| a))?;
        return general_search(doc, page, from, &texts, vertical, s.extend);
    }
    let at = crate::component::insertion_point(f)?;
    match role {
        // Manual text only (GED-059).
        Some(ReportRole::TerminalStrip | ReportRole::Plug) => None,
        Some(ReportRole::Terminal | ReportRole::Pin) => {
            terminal_search(doc, page, at, &texts, vertical)
        }
        // GED-059: on overview pages a PLC point (or channel symbol) shows the text of its
        // multi-line representation.
        Some(ReportRole::PlcPoint) if PageRef(page).page_type() == PageType::Overview => {
            (depth == 0).then_some(())?;
            let c = crate::device_tag::Completion::default();
            crate::plc::multi_line_twin(doc, f, &c).and_then(|o| {
                own_text(o)
                    .map(|_| o)
                    .or_else(|| path_text(doc, o, s, depth + 1))
            })
        }
        // GED-048: with extended adoption PLC points search their whole path like terminals.
        Some(ReportRole::PlcPoint) if s.plc_extended => {
            let direction = crate::component::placed_variant(doc, f)
                .and_then(|(_, v)| v.points.first().map(|p| p.direction))
                .unwrap_or(Direction::Up);
            extended_search(doc, page, at, &texts, direction)
        }
        Some(ReportRole::DeviceConnectionPoint | ReportRole::PlcPoint) => {
            let direction = crate::component::placed_variant(doc, f)
                .and_then(|(_, v)| v.points.first().map(|p| p.direction))
                .unwrap_or(Direction::Up);
            point_search(at, &texts, direction, s.reverse).or_else(|| {
                // Nothing in the path: the text of the function it is connected to.
                (depth == 0).then_some(())?;
                crate::connection::connections(doc)
                    .filter_map(|c| {
                        let (a, b) = (c.source()?, c.target()?);
                        if a.function == f.id {
                            Some(b.function)
                        } else if b.function == f.id {
                            Some(a.function)
                        } else {
                            None
                        }
                    })
                    .filter_map(|id| doc.get(id))
                    .find_map(|o| {
                        own_text(o)
                            .map(|_| o)
                            .or_else(|| path_text(doc, o, s, depth + 1))
                    })
            })
        }
        _ => general_search(doc, page, at, &texts, vertical, s.extend),
    }
}

/// The graphic order of two points on a page (EDT-002): in a vertically reporting frame by
/// column (left to right), then top to bottom; else by row, then left to right.
fn graphic_order(a: Point, b: Point, vertical: bool) -> std::cmp::Ordering {
    if vertical {
        a.x.total_cmp(&b.x).then(b.y.total_cmp(&a.y))
    } else {
        b.y.total_cmp(&a.y).then(a.x.total_cmp(&b.x))
    }
}

/// General functions (GED-058, GED-059): texts straight above or below the component (in a
/// vertically reporting frame; else beside it), or with the extended search the whole path,
/// within the component's field when the frame has rows and columns; the topmost (leftmost)
/// wins.
fn general_search<'a>(
    doc: &Document,
    page: &Object,
    at: Point,
    texts: &[PathText<'a>],
    vertical: bool,
    extend: bool,
) -> Option<&'a Object> {
    let (col, row) = cell(doc, page, at);
    let frame = crate::plot_frame::of(doc, page);
    let both = frame.columns.count > 1 && frame.rows.count > 1;
    let mut candidates: Vec<&PathText<'_>> = texts
        .iter()
        .filter(|t| {
            if !extend {
                return if vertical {
                    (t.at.x - at.x).abs() < TOL
                } else {
                    (t.at.y - at.y).abs() < TOL
                };
            }
            let (tc, tr) = cell(doc, page, t.at);
            match (vertical, both) {
                (_, true) => tc == col && tr == row,
                (true, false) => tc == col,
                (false, false) => tr == row,
            }
        })
        .collect();
    candidates.sort_by(|a, b| {
        if vertical {
            b.at.y.total_cmp(&a.at.y)
        } else {
            a.at.x.total_cmp(&b.at.x)
        }
    });
    candidates.first().and_then(|t| content(t.o).map(|_| t.o))
}

/// Terminals and pins (GED-059): in a vertically reporting frame, up the terminal's path
/// from the terminal, then down, then the paths to its left, each from the bottom up;
/// horizontally, left, then right, then the paths above, each from right to left.
fn terminal_search<'a>(
    doc: &Document,
    page: &Object,
    at: Point,
    texts: &[PathText<'a>],
    vertical: bool,
) -> Option<&'a Object> {
    let (col, row) = cell(doc, page, at);
    let path_of = |t: &PathText<'_>| {
        let (c, r) = cell(doc, page, t.at);
        if vertical { c } else { r }
    };
    let own = if vertical { col } else { row };
    let mut same: Vec<&PathText<'_>> = texts.iter().filter(|t| path_of(t) == own).collect();
    // Up (or left) first, nearest first; then down (or right), nearest first.
    let before = |t: &PathText<'_>| {
        if vertical {
            t.at.y > at.y
        } else {
            t.at.x < at.x
        }
    };
    let distance = |t: &PathText<'_>| {
        if vertical {
            (t.at.y - at.y).abs()
        } else {
            (t.at.x - at.x).abs()
        }
    };
    same.sort_by(|a, b| {
        before(b)
            .cmp(&before(a))
            .then(distance(a).total_cmp(&distance(b)))
    });
    if let Some(t) = same.first() {
        return content(t.o).map(|_| t.o);
    }
    // The paths before it, nearest first, each from the bottom up (from the right).
    let mut others: Vec<&PathText<'_>> = texts.iter().filter(|t| path_of(t) < own).collect();
    others.sort_by(|a, b| {
        path_of(b).cmp(&path_of(a)).then(if vertical {
            a.at.y.total_cmp(&b.at.y)
        } else {
            b.at.x.total_cmp(&a.at.x)
        })
    });
    others.first().and_then(|t| content(t.o).map(|_| t.o))
}

/// PLC points with extended adoption (GED-059): their whole path (the column for a point
/// facing up or down, the row for one facing left or right), against the connection
/// direction first, then along it, nearest first; then the paths before it (left, or above),
/// as terminals search them.
fn extended_search<'a>(
    doc: &Document,
    page: &Object,
    at: Point,
    texts: &[PathText<'a>],
    d: Direction,
) -> Option<&'a Object> {
    let v = d.vector();
    let vertical = v.x == 0.0;
    let (col, row) = cell(doc, page, at);
    let path_of = |t: &PathText<'_>| {
        let (c, r) = cell(doc, page, t.at);
        if vertical { c } else { r }
    };
    let own = if vertical { col } else { row };
    let along = |t: &PathText<'_>| (t.at.x - at.x) * v.x + (t.at.y - at.y) * v.y;
    let mut same: Vec<&PathText<'_>> = texts.iter().filter(|t| path_of(t) == own).collect();
    same.sort_by(|a, b| {
        (along(a) > 0.0)
            .cmp(&(along(b) > 0.0))
            .then(along(a).abs().total_cmp(&along(b).abs()))
    });
    if let Some(t) = same.first() {
        return content(t.o).map(|_| t.o);
    }
    let mut others: Vec<&PathText<'_>> = texts.iter().filter(|t| path_of(t) < own).collect();
    others.sort_by(|a, b| {
        path_of(b).cmp(&path_of(a)).then(if vertical {
            a.at.y.total_cmp(&b.at.y)
        } else {
            b.at.x.total_cmp(&a.at.x)
        })
    });
    others.first().and_then(|t| content(t.o).map(|_| t.o))
}

/// Device and PLC connection points (GED-059): straight against the connection direction
/// first, then along it (`reverse` swaps the two); the nearest text in each.
fn point_search<'a>(
    at: Point,
    texts: &[PathText<'a>],
    d: Direction,
    reverse: bool,
) -> Option<&'a Object> {
    let v = d.vector();
    let on_axis = |t: &PathText<'_>| {
        if v.x == 0.0 {
            (t.at.x - at.x).abs() < TOL
        } else {
            (t.at.y - at.y).abs() < TOL
        }
    };
    // Positive: along the direction.
    let along = |t: &PathText<'_>| (t.at.x - at.x) * v.x + (t.at.y - at.y) * v.y;
    let pick = |forward: bool| {
        texts
            .iter()
            .filter(|t| on_axis(t))
            .filter(|t| {
                if forward {
                    along(t) > 0.0
                } else {
                    along(t) < 0.0
                }
            })
            .min_by(|a, b| along(a).abs().total_cmp(&along(b).abs()))
            .and_then(|t| content(t.o).map(|_| t.o))
    };
    if reverse {
        pick(true).or_else(|| pick(false))
    } else {
        pick(false).or_else(|| pick(true))
    }
}

/// `v` with its line breaks removed, in every language (GED-058: they would disturb PLC
/// overviews and reports).
pub fn single_line(v: Value) -> Value {
    fn line(text: &str) -> String {
        text.split(['\n', '\r'])
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }
    match v {
        Value::MlText(m) => Value::MlText(MlText(
            m.0.into_iter().map(|(lang, t)| (lang, line(&t))).collect(),
        )),
        Value::Text(t) => Value::Text(line(&t)),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Change;
    use crate::command::Session;
    use crate::object::ObjectId;
    use crate::props::PropertyRegistry;
    use crate::symbol::VariantName;
    use crate::symbol_starter;
    use crate::value::Lang;
    use seized_geom::pt;

    /// A project with one multi-line page (A3 landscape: ten 40 mm columns from x = 10, six
    /// rows, reporting vertically).
    fn page() -> (Session, ObjectId) {
        let root = Object::new(crate::props::class::PROJECT);
        let root_id = root.id;
        let mut doc = Document::new();
        doc.insert(root.clone());
        let mut changes = vec![Change::Insert(root)];
        let (_, c) =
            crate::project_symbols::add(&doc, root_id, &symbol_starter::library()).unwrap();
        changes.extend(c);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text("1".into()));
        let id = page.id;
        changes.push(Change::Insert(page));
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("setup", changes).unwrap();
        (s, id)
    }

    /// Starter symbol `number` placed at `at`.
    fn place(s: &mut Session, page: ObjectId, number: u32, at: Point) -> ObjectId {
        let sym = crate::component::symbol(&s.doc, symbol_starter::NAME, number).unwrap();
        let (id, c) = crate::component::place(
            &s.doc,
            page,
            symbol_starter::NAME,
            &sym,
            VariantName::A,
            at,
            &Default::default(),
        )
        .unwrap();
        s.commit("place", c).unwrap();
        id
    }

    /// A path function text reading `text` at `at`.
    fn path_text_at(s: &mut Session, page: ObjectId, at: Point, text: &str) -> ObjectId {
        let (id, c) = crate::text::new_text(
            page,
            at,
            [
                (
                    crate::text::CONTENT_KEY,
                    Value::MlText(MlText::single(Lang::new("en"), text)),
                ),
                (KEY, Value::Bool(true)),
            ],
        );
        s.commit("text", vec![c]).unwrap();
        id
    }

    fn move_to(s: &mut Session, id: ObjectId, at: Point) {
        let c = Change::set(
            id,
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(seized_geom::Shape::Point { at }),
        );
        s.commit("move", vec![c]).unwrap();
    }

    fn auto(s: &Session, f: ObjectId, settings: &Settings) -> String {
        match automatic(&s.doc, s.doc.get(f).unwrap(), settings).map(single_line) {
            Some(Value::MlText(m)) => crate::text::in_language(&m, &Lang::new("en")),
            Some(Value::Text(t)) => t,
            _ => String::new(),
        }
    }

    const PLAIN: Settings = Settings {
        extend: false,
        reverse: false,
        plc_extended: false,
    };

    #[test]
    fn a_text_above_a_relay_is_its_automatic_function_text() {
        // GED-058 acceptance: a path function text above a relay is its automatic function
        // text; shifted away it is gone unless the extended search is on.
        let (mut s, p) = page();
        let k = place(&mut s, p, 1, pt(70.0, 200.0));
        let t = path_text_at(&mut s, p, pt(70.0, 230.0), "Pump\non");
        assert_eq!(auto(&s, k, &PLAIN), "Pump on", "line breaks are removed");
        move_to(&mut s, t, pt(80.0, 230.0));
        assert_eq!(auto(&s, k, &PLAIN), "");
        let extended = Settings {
            extend: true,
            ..PLAIN
        };
        assert_eq!(auto(&s, k, &extended), "Pump on", "same field");
        // A3 has rows and columns: the extended search stays in the component's field.
        move_to(&mut s, t, pt(80.0, 270.0));
        assert_eq!(auto(&s, k, &extended), "");
        // Its own function text wins.
        s.commit(
            "own",
            vec![Change::set(
                k,
                crate::function::FUNCTION_TEXT_KEY,
                Value::MlText(MlText::single(Lang::new("en"), "Own")),
            )],
        )
        .unwrap();
        assert_eq!(auto(&s, k, &extended), "Own");
    }

    #[test]
    fn auxiliary_functions_report_their_main_functions_text() {
        // GED-059: device tag lists and parts lists use only the main function's text.
        let (mut s, p) = page();
        let main = place(&mut s, p, 1, pt(70.0, 200.0));
        let aux = place(&mut s, p, 1, pt(150.0, 200.0));
        path_text_at(&mut s, p, pt(70.0, 230.0), "Pump");
        path_text_at(&mut s, p, pt(150.0, 230.0), "Fan");
        let dt = |id| {
            Change::set(
                id,
                crate::identifier::Block::Device.key(),
                Value::Text("K1".into()),
            )
        };
        s.commit(
            "device",
            vec![
                dt(main),
                dt(aux),
                Change::set(main, crate::function::MAIN_KEY, Value::Bool(true)),
                Change::set(aux, crate::function::MAIN_KEY, Value::Bool(false)),
            ],
        )
        .unwrap();
        let c = crate::device_tag::Completion::default();
        let text = |f: ObjectId| match of_main_function(&s.doc, s.doc.get(f).unwrap(), &c, &PLAIN) {
            Some(Value::MlText(m)) => crate::text::in_language(&m, &Lang::new("en")),
            _ => String::new(),
        };
        assert_eq!(auto(&s, aux, &PLAIN), "Fan", "its own path's");
        assert_eq!(text(aux), "Pump");
        assert_eq!(text(main), "Pump");
    }

    #[test]
    fn the_topmost_text_wins_and_logic_pages_only() {
        // GED-059: the text farthest up wins; outside logic pages texts are plain graphics.
        let (mut s, p) = page();
        let k = place(&mut s, p, 1, pt(70.0, 150.0));
        path_text_at(&mut s, p, pt(70.0, 100.0), "Below");
        path_text_at(&mut s, p, pt(70.0, 280.0), "Top");
        assert_eq!(auto(&s, k, &PLAIN), "Top");
        s.commit(
            "type",
            vec![Change::set(
                p,
                "page_type",
                Value::Text(crate::page::PageType::Graphics.key().into()),
            )],
        )
        .unwrap();
        assert_eq!(auto(&s, k, &PLAIN), "");
    }

    #[test]
    fn a_terminal_searches_its_path_then_the_paths_to_its_left() {
        // GED-059 acceptance: X2:1 with a text below it in its path takes it; with none in its
        // own path, the text of the path to its left.
        let (mut s, p) = page();
        let x = place(&mut s, p, 23, pt(110.0, 200.0));
        let below = path_text_at(&mut s, p, pt(100.0, 120.0), "Below");
        assert_eq!(auto(&s, x, &PLAIN), "Below", "anywhere in its path");
        let above = path_text_at(&mut s, p, pt(120.0, 270.0), "Above");
        assert_eq!(auto(&s, x, &PLAIN), "Above", "upward first");
        s.commit("delete", vec![Change::Remove(above), Change::Remove(below)])
            .unwrap();
        // Two paths to the left: the nearest, from the bottom up.
        path_text_at(&mut s, p, pt(30.0, 60.0), "Far");
        path_text_at(&mut s, p, pt(70.0, 250.0), "Left top");
        path_text_at(&mut s, p, pt(70.0, 60.0), "Left bottom");
        assert_eq!(auto(&s, x, &PLAIN), "Left bottom");
    }

    #[test]
    fn a_device_connection_point_searches_against_its_direction_first() {
        // GED-059: against the connection direction first, then along it; the project option
        // reverses the order.
        let (mut s, p) = page();
        let d = place(&mut s, p, 37, pt(150.0, 150.0));
        let dir = crate::component::placed_variant(&s.doc, s.doc.get(d).unwrap())
            .unwrap()
            .1
            .points[0]
            .direction
            .vector();
        let at = |k: f64| pt(150.0 + dir.x * k, 150.0 + dir.y * k);
        path_text_at(&mut s, p, at(-30.0), "Against");
        path_text_at(&mut s, p, at(30.0), "Along");
        assert_eq!(auto(&s, d, &PLAIN), "Against");
        let reverse = Settings {
            reverse: true,
            ..PLAIN
        };
        assert_eq!(auto(&s, d, &reverse), "Along");
    }

    #[test]
    fn plc_points_with_extended_adoption_search_their_whole_path() {
        // GED-048, GED-059: an up-facing PLC point (starter symbol 35) finds nothing straight
        // above or below it unless extended adoption searches its path and those before.
        let (mut s, p) = page();
        let x = place(&mut s, p, 35, pt(115.0, 150.0));
        path_text_at(&mut s, p, pt(105.0, 260.0), "Same path");
        assert_eq!(auto(&s, x, &PLAIN), "");
        let extended = Settings {
            plc_extended: true,
            ..PLAIN
        };
        assert_eq!(auto(&s, x, &extended), "Same path");
        let below = path_text_at(&mut s, p, pt(100.0, 60.0), "Below");
        assert_eq!(
            auto(&s, x, &extended),
            "Below",
            "against its direction first"
        );
        s.commit("delete", vec![Change::Remove(below)]).unwrap();
        let same = s.doc.children(p).find(|o| is(o)).map(|o| o.id).unwrap();
        s.commit("delete", vec![Change::Remove(same)]).unwrap();
        path_text_at(&mut s, p, pt(70.0, 60.0), "Left");
        assert_eq!(auto(&s, x, &extended), "Left", "the path to its left");
    }

    #[test]
    fn a_plc_point_on_an_overview_page_shows_its_multi_line_text() {
        // GED-059: the automatic function text of the same point on the multi-line page.
        let (mut s, p) = page();
        let x = place(&mut s, p, 35, pt(150.0, 150.0));
        path_text_at(&mut s, p, pt(150.0, 120.0), "Level switch");
        let mut ov = Object::new(crate::props::class::PAGE);
        ov.parent = s.doc.get(p).unwrap().parent;
        ov.props.insert_raw("page_name", 0, Value::Text("2".into()));
        ov.props
            .insert_raw("page_type", 0, Value::Text(PageType::Overview.key().into()));
        let ov_id = ov.id;
        s.commit("page", vec![Change::Insert(ov)]).unwrap();
        let y = place(&mut s, ov_id, 35, pt(150.0, 150.0));
        // The same card and designation.
        let dt = |id| Change::set(id, "device_identifier", Value::Text("A1".into()));
        s.commit("dt", vec![dt(x), dt(y)]).unwrap();
        assert_eq!(
            Function(s.doc.get(y).unwrap()).representation(),
            crate::function::Representation::Overview
        );
        assert_eq!(auto(&s, y, &PLAIN), "Level switch");
    }

    #[test]
    fn a_channel_symbol_on_an_overview_page_shows_its_first_points_text() {
        // GED-059: a channel symbol (a PLC point of another definition, several points)
        // takes the text of the multi-line point its first designation names.
        let (mut s, p) = page();
        let x = place(&mut s, p, 35, pt(150.0, 150.0));
        path_text_at(&mut s, p, pt(150.0, 120.0), "Level switch");
        let mut ov = Object::new(crate::props::class::PAGE);
        ov.parent = s.doc.get(p).unwrap().parent;
        ov.props
            .insert_raw("page_type", 0, Value::Text(PageType::Overview.key().into()));
        let ov_id = ov.id;
        let mut ch = Object::new(crate::function::CLASS);
        ch.parent = Some(ov_id);
        ch.props.insert_raw(
            crate::function::DEFINITION_KEY,
            0,
            Value::Text("electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_variable/plc_connection_point_variable".into()),
        );
        ch.props
            .insert_raw(crate::function::POINT_COUNT_KEY, 0, Value::Int(3));
        ch.props.insert_raw(
            crate::function::REPRESENTATION_KEY,
            0,
            Value::Int(crate::function::Representation::Overview.code()),
        );
        ch.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point { at: pt(80.0, 80.0) }),
        );
        let ch_id = ch.id;
        let dt = |id| Change::set(id, "device_identifier", Value::Text("A1".into()));
        let first = |id| Change::SetProp {
            id,
            key: crate::symbol::POINT_DESIGNATION.into(),
            slot: 1,
            value: Some(Value::Text("4".into())),
        };
        s.commit(
            "overview",
            vec![
                Change::Insert(ov),
                Change::Insert(ch),
                dt(x),
                dt(ch_id),
                first(x),
                first(ch_id),
            ],
        )
        .unwrap();
        assert_eq!(auto(&s, ch_id, &PLAIN), "Level switch");
    }

    #[test]
    fn a_device_connection_point_without_a_text_shows_its_partners() {
        // GED-059: nothing in the path: the function text of the connected function.
        let (mut s, p) = page();
        let d = place(&mut s, p, 37, pt(150.0, 150.0));
        let o = s.doc.get(d).unwrap();
        let point = crate::component::placed_variant(&s.doc, o)
            .unwrap()
            .1
            .points[0];
        // A coil whose point lies on the line leaving the connection point.
        let k = place(&mut s, p, 1, pt(0.0, 0.0));
        let (_, kv) = crate::component::placed_variant(&s.doc, s.doc.get(k).unwrap()).unwrap();
        let facing = kv
            .points
            .iter()
            .find(|q| q.direction.vector() == -point.direction.vector())
            .unwrap()
            .at;
        let target = pt(
            point.at.x + point.direction.vector().x * 20.0,
            point.at.y + point.direction.vector().y * 20.0,
        );
        move_to(&mut s, k, pt(target.x - facing.x, target.y - facing.y));
        assert_eq!(
            crate::connection::between(&s.doc, d, k).len(),
            1,
            "connected"
        );
        s.commit(
            "text",
            vec![Change::set(
                k,
                crate::function::FUNCTION_TEXT_KEY,
                Value::MlText(MlText::single(Lang::new("en"), "Motor")),
            )],
        )
        .unwrap();
        assert_eq!(auto(&s, d, &PLAIN), "Motor");
    }

    #[test]
    fn a_converted_text_no_longer_feeds_the_function() {
        // GED-060 acceptance: clearing the box makes it an ordinary text on the text layer.
        let (mut s, p) = page();
        let k = place(&mut s, p, 1, pt(70.0, 200.0));
        let t = path_text_at(&mut s, p, pt(70.0, 230.0), "Pump");
        assert_eq!(
            crate::layers::layer_of(s.doc.get(t).unwrap()),
            Some(crate::layers::PATH_FUNCTION_TEXTS)
        );
        assert_eq!(auto(&s, k, &PLAIN), "Pump");
        s.commit("convert", vec![Change::set(t, KEY, Value::Bool(false))])
            .unwrap();
        assert_eq!(auto(&s, k, &PLAIN), "");
        assert_eq!(
            crate::layers::layer_of(s.doc.get(t).unwrap()),
            Some(crate::layers::TEXTS)
        );
    }
}
