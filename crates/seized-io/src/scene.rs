//! What a page shows (ADR-0007, ADR-0015): its elements in drawing order, each with its
//! format and look, and its plot frame with designations and title block texts. The editor
//! draws, hits and snaps to it; output draws it.

use seized_core::format::Format;
use seized_core::graphics;
use seized_core::object::{Document, ObjectId};
use seized_core::page::{PageRef, PageStructure};
use seized_core::plot_frame::{PlotFrame, Source};
use seized_core::settings::Settings;
use seized_core::value::DisplayFormat;
use seized_geom::{Point, Shape};

/// A component's placed property as drawn (DEV-040, GED-071): the property and slot whose
/// value it shows, and its place in the component's arrangement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedRef {
    pub property: String,
    pub slot: u16,
    pub index: usize,
}

/// One element as drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: ObjectId,
    pub shape: Shape,
    /// Colour, line and fill (GED-054).
    pub format: Format,
    /// A text's lines and look (T2.15); `shape` is then its insertion point.
    pub text: Option<seized_core::text::TextLook>,
    /// A dimension's look, with its layer's colour for its lines (GED-061: the value text
    /// takes the dimension's own colour, the lines the layer's).
    pub dim: Option<(seized_core::dimension::DimLook, u8)>,
    /// An image's file reference (GED-043); `shape` is then its frame.
    pub image: Option<String>,
    /// What a QR code encodes, placeholders replaced (GED-047); `shape` is its square.
    pub qr: Option<String>,
    /// A hyperlink's document (GED-045).
    pub link: Option<String>,
    /// Its layer (PDAT-014).
    pub layer: i64,
    /// The component property (key and slot) this text shows (DEV-040, GED-071).
    pub placed: Option<PlacedRef>,
    /// Hit, selected and snapped to, but never drawn: where a connection symbol is picked
    /// whose look is its lines and marks, or nothing (an angle, ADR-0042).
    pub handle: bool,
    /// Part of a contact image: drawn for its function, but away from its symbol.
    pub apart: bool,
    /// The function an embedded contact image's reference leads to (EDT-012).
    pub jump: Option<ObjectId>,
}

impl Item {
    /// The handles shown and dragged when it is selected (GED-011): its shape's element
    /// points, and a dimension's help line ends past the dimension line (GED-066: dragging
    /// one sets how far the help lines extend).
    pub fn handles(&self) -> Vec<seized_geom::Point> {
        let mut v = self.shape.element_points();
        if let Some((d, _)) = &self.dim {
            for part in &d.parts {
                for (n, (_, end)) in part.help.iter().enumerate() {
                    let suppressed = if n == 0 {
                        d.suppress_help.0
                    } else {
                        d.suppress_help.1
                    };
                    if !suppressed && !v.iter().any(|p| p.distance(*end) < 1e-6) {
                        v.push(*end);
                    }
                }
            }
        }
        v
    }

    /// What it covers: a text's block, else its shape. Hits, windows and bounds use it.
    pub fn outline(&self) -> std::borrow::Cow<'_, Shape> {
        match &self.text {
            Some(t) => std::borrow::Cow::Owned(t.outline()),
            None => std::borrow::Cow::Borrowed(&self.shape),
        }
    }
}

/// The elements of one page in drawing order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageContent {
    /// What can be hit, snapped to and selected.
    pub items: Vec<Item>,
    /// Elements on background layers while the background is not being edited: drawn
    /// behind everything, but out of reach (GED-027).
    pub background: Vec<Item>,
    /// Autoconnect lines (CON-001, ADR-0037): derived from the components, drawn and
    /// printed, never hit or selected; they carry the page's id.
    pub connections: Vec<Item>,
}

impl PageContent {
    /// The topmost element hit at `p` (mm) within `tol` mm (GED-002 hover, GED-023); a
    /// filled element is hit inside too.
    pub fn hit(&self, p: Point, tol: f64) -> Option<&Item> {
        self.items.iter().rev().find(|it| {
            // A text is hit anywhere on its block, an image or a filled shape anywhere inside.
            let filled = it.text.is_some()
                || it.image.is_some()
                || it.qr.is_some()
                || it.format.fill != seized_core::format::Fill::None;
            it.outline().hit(p, tol, filled)
        })
    }

    /// Every element, background first, then the autoconnect lines beneath the symbols:
    /// the drawing order. Handles are left out.
    pub fn drawn(&self) -> impl Iterator<Item = &Item> {
        self.background
            .iter()
            .chain(&self.connections)
            .chain(&self.items)
            .filter(|it| !it.handle)
    }
}

/// What decides a page's content besides the document.
pub struct SceneOptions<'a> {
    pub settings: &'a Settings,
    /// The languages texts show (TRN-018).
    pub languages: &'a seized_core::translation::Display,
    /// The project object, whose properties special texts and QR codes show.
    pub project: Option<ObjectId>,
    pub display: &'a DisplayFormat,
    /// Invisible elements are shown (GED-049); in output they never are.
    pub show_invisible: bool,
    /// What a harness drawing hides is drawn in this colour, to be shown again with a click
    /// (HPRJ-065); `None`: it is not drawn, as in all output.
    pub hidden_color: Option<u8>,
    /// An empty text shows this placeholder (GED-022); `None`: it shows nothing.
    pub empty_text: Option<&'a str>,
    /// The background is being edited: its elements can be reached (GED-027).
    pub edit_background: bool,
}

/// The colour switched-off project options are drawn in when the project shows them
/// transparently (MAC-029); none: they are hidden.
fn faded_color(settings: &Settings) -> Option<u8> {
    settings
        .bool(seized_core::options::TRANSPARENT_SETTING)
        .then(|| {
            settings
                .int(seized_core::options::FADED_COLOR_SETTING)
                .clamp(0, 255) as u8
        })
}

/// The elements of `page`: invisible ones left out unless shown (GED-049); those on
/// background layers first, and out of reach unless the background is being edited
/// (GED-027).
pub fn content_of(doc: &Document, page: ObjectId, o: &SceneOptions<'_>) -> Option<PageContent> {
    let layers = seized_core::layers::Layers::of(doc);
    // GED-004: dimension text and terminations follow the page scale.
    let scale = PageRef(doc.get(page)?).scale();
    // ADR-0089: what switched-off project options hold is not drawn, or drawn lighter as a
    // construction aid (MAC-029); a hidden page shows nothing.
    let hidden = seized_core::options::Hidden::of(doc);
    let faded = faded_color(o.settings);
    if doc.get(page).is_some_and(|p| hidden.hides(doc, p)) {
        return Some(PageContent::default());
    }
    // GED-087: functional property texts show device tags as on the page; the completion
    // is built only for a page that has one.
    let completion_cell = std::cell::OnceCell::new();
    let no_completion = seized_core::device_tag::Completion::default();
    let completion = || {
        completion_cell.get_or_init(|| {
            seized_core::derived::Context::new(doc, o.settings, o.display.clone()).completion
        })
    };
    let highlighted = seized_core::harness_board_looks::highlighted(doc, page, o.settings);
    let mut items: Vec<Item> = graphics::elements(doc, page)
        .into_iter()
        .filter(|e| faded.is_some() || !hidden.hides(doc, e))
        // HDOC-004, HDOC-037: what the nailboard tree hid is not drawn.
        .filter(|e| o.hidden_color.is_some() || !seized_core::harness_doc::hidden(e))
        // ADR-0166: and what a hidden board layer holds.
        .filter(|e| seized_core::harness_board_layers::shown(doc, e))
        .filter_map(|e| {
            let layer = layers.of_element(e);
            let mut format = Format::of(e, layer);
            // Not selectable: drawn, out of reach; highlighted permanently: its colour.
            if !seized_core::harness_doc::selectable(e)
                || !seized_core::harness_board_layers::reachable(doc, e)
            {
                format.background = true;
            }
            if let Some(c) = highlighted.get(&e.id) {
                format.color = *c;
            }
            if let Some(c) = o.hidden_color
                && seized_core::harness_doc::hidden(e)
            {
                format.color = c;
            }
            if let Some(c) = faded.filter(|_| hidden.hides(doc, e)) {
                format.color = c;
            }
            (o.show_invisible || !format.invisible).then_some(())?;
            use seized_core::text::{Special, TextLook};
            let special = Special::of(e);
            let mut text = (e.class == seized_core::props::class::TEXT)
                .then(|| match (&special, o.project) {
                    // GED-009: a special text shows its property's value as it is now.
                    (Some(s), Some(project)) => {
                        let c = match s {
                            Special::Function(..) => completion(),
                            _ => &no_completion,
                        };
                        TextLook::with_content(e, layer, &s.content(doc, e, project, o.display, c))
                    }
                    _ => TextLook::shown(e, layer, o.languages),
                })
                .flatten();
            // GED-022: an empty text shows as a placeholder, to be selected and deleted; an
            // empty special text does not (its property has no value).
            if let Some(t) = text
                .as_mut()
                .filter(|t| t.lines.iter().all(String::is_empty))
                && let Some(placeholder) = o.empty_text
                && special.is_none()
            {
                t.lines = vec![placeholder.to_string()];
            }
            let dim = (e.class == seized_core::props::class::DIMENSION)
                .then(|| {
                    seized_core::dimension::DimLook::of(e, layer, scale, o.settings)
                        .map(|d| (d, layer.color))
                })
                .flatten();
            let image = (e.class == seized_core::props::class::IMAGE)
                .then(|| seized_core::image::file_of(e).to_string());
            let qr = (e.class == seized_core::props::class::QR_CODE)
                .then(|| {
                    o.project
                        .map(|p| seized_core::qr::content(doc, e, p, o.display))
                })
                .flatten();
            let link = seized_core::text::hyperlink_of(e).map(str::to_string);
            Some(Item {
                id: e.id,
                shape: graphics::shape_of(e)?.clone(),
                format,
                text,
                dim,
                image,
                qr,
                link,
                layer: layer.id,
                placed: None,
                handle: false,
                apart: false,
                jump: None,
            })
        })
        .collect();
    expand_image_borders(doc, &mut items);
    expand_components(doc, page, o, &layers, &mut items);
    expand_connection_symbols(doc, o, &mut items);
    expand_symbol_elements(doc, &layers, o.settings, &mut items);
    expand_form_elements(doc, page, &layers, o.settings, &mut items);
    expand_segment_placements(doc, page, o, &layers, &mut items);
    color_additional(doc, o.settings, &mut items);
    let looks = segment_looks(doc, page, o.settings, &layers);
    if let Some(looks) = &looks {
        color_by_segment(doc, looks, &layers, &mut items);
    }
    expand_frame_fields(doc, &layers, &mut items);
    expand_placeholders(doc, o, &layers, &mut items);
    expand_nc_records(doc, page, &mut items);
    expand_comments(doc, o, &mut items);
    expand_deletion_markers(doc, o, &mut items);
    // Boxes lie beneath what they hold: drawn first, hit last (a filled box, DEV-052).
    items.sort_by_key(|it| {
        !doc.get(it.id)
            .is_some_and(|e| seized_core::boxes::is_box(e) && it.text.is_none())
    });
    dock_texts(doc, &mut items);
    let (back, front): (Vec<Item>, Vec<Item>) =
        items.into_iter().partition(|it| it.format.background);
    let mut connections = connection_lines(doc, page, o, &layers, looks.as_ref());
    connections.extend(form_paths(doc, page, &layers, o.settings));
    connections.extend(routing_connections(doc, page, o, &layers));
    let mut watermark: Vec<Item> = watermark(doc, page, o.settings).into_iter().collect();
    watermark.extend(revision_clouds(doc, page, o.settings, &front));
    Some(if o.edit_background {
        PageContent {
            items: back.into_iter().chain(front).collect(),
            background: watermark,
            connections,
        }
    } else {
        PageContent {
            items: front,
            background: watermark.into_iter().chain(back).collect(),
            connections,
        }
    })
}

/// The line round each image that has a border colour (HPRJ-048), over the image.
fn expand_image_borders(doc: &Document, items: &mut Vec<Item>) {
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let border = it
            .image
            .as_ref()
            .and_then(|_| seized_core::image::border(doc.get(it.id)?))
            .map(|color| Item {
                image: None,
                format: seized_core::format::Format {
                    color,
                    ..it.format.clone()
                },
                ..it.clone()
            });
        out.push(it);
        out.extend(border);
    }
    *items = out;
}

/// Deletion markers (PDAT-049): a cross at the place and the deleted object's name, in the
/// deleted colour; left out while markers are hidden, unless invisible elements are shown
/// (PDAT-047).
fn expand_deletion_markers(doc: &Document, o: &SceneOptions<'_>, items: &mut Vec<Item>) {
    use seized_core::revision as rv;
    let shown = o.settings.bool(rv::SHOW_MARKERS_SETTING) || o.show_invisible;
    let color = o.settings.int(rv::DELETED_COLOR_SETTING).clamp(0, 255) as u8;
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| e.class == rv::DELETION_CLASS) else {
            out.push(it);
            continue;
        };
        if !shown {
            continue;
        }
        let Shape::Point { at } = it.shape else {
            out.push(it);
            continue;
        };
        let mut format = it.format.clone();
        format.color = color;
        let r = 1.5;
        for (a, b) in [
            (
                Point::new(at.x - r, at.y - r),
                Point::new(at.x + r, at.y + r),
            ),
            (
                Point::new(at.x - r, at.y + r),
                Point::new(at.x + r, at.y - r),
            ),
        ] {
            out.push(Item {
                shape: Shape::Line { a, b },
                format: format.clone(),
                text: None,
                ..it.clone()
            });
        }
        // The objects deleted here, the last first (PDAT-049).
        let names: Vec<String> = (1..)
            .map_while(|n| e.props.get(rv::DELETED_NAME_KEY, n))
            .filter_map(|v| v.as_text())
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .collect();
        if !names.is_empty() {
            let pos = Point::new(at.x + 2.0, at.y + 2.0);
            out.push(Item {
                shape: Shape::Point { at: pos },
                format: format.clone(),
                text: Some(marker_text(names, pos)),
                ..it.clone()
            });
        }
    }
    *items = out;
}

/// Revision clouds (PDAT-047, PDAT-048): around what each marked element draws, a ring of
/// arcs in the colour of its marker, with the marker's text; drawn behind everything and
/// never reached; none while markers are hidden. Unless elements are marked individually, a
/// group and a new page have one cloud around all of them.
fn revision_clouds(
    doc: &Document,
    page: ObjectId,
    settings: &Settings,
    items: &[Item],
) -> Vec<Item> {
    use seized_core::revision as rv;
    struct Cloud {
        bounds: seized_geom::Rect,
        marker: Option<rv::Marker>,
        texts: Vec<String>,
        whole: bool,
    }
    if !settings.bool(rv::SHOW_MARKERS_SETTING) {
        return Vec::new();
    }
    let Some(p) = doc.get(page) else {
        return Vec::new();
    };
    let individually = settings.bool(rv::INDIVIDUAL_SETTING);
    let new_page = rv::marker(p) == Some(rv::Marker::Added);
    let unit = |id: ObjectId| {
        // Deletion markers are always marked per object.
        let deletion = doc.get(id).is_some_and(|o| o.class == rv::DELETION_CLASS);
        if individually || deletion {
            id
        } else if new_page {
            page
        } else {
            seized_core::groups::unit_of(doc, id, true)
        }
    };
    let mut clouds: std::collections::BTreeMap<ObjectId, Cloud> = std::collections::BTreeMap::new();
    for it in items {
        let Some(o) = doc.get(it.id) else { continue };
        let b = it.shape.bounds();
        let c = clouds.entry(unit(it.id)).or_insert(Cloud {
            bounds: b,
            marker: None,
            texts: Vec::new(),
            whole: false,
        });
        c.whole |= !individually && unit(it.id) != it.id;
        c.bounds = seized_geom::Rect::from_corners(
            Point::new(c.bounds.min.x.min(b.min.x), c.bounds.min.y.min(b.min.y)),
            Point::new(c.bounds.max.x.max(b.max.x), c.bounds.max.y.max(b.max.y)),
        );
        let Some(m) = rv::marker(o) else { continue };
        // A group holding different markers was changed as a group.
        c.marker = match c.marker {
            None => Some(m),
            Some(x) if x == m => Some(m),
            Some(_) => Some(rv::Marker::Changed),
        };
        let text = o.text(rv::MARKER_TEXT_KEY);
        if !text.is_empty() && !c.texts.iter().any(|t| t == text) {
            c.texts.push(text.to_string());
        }
    }
    let layers = seized_core::layers::Layers::of(doc);
    let base = Format::of(p, layers.of_element(p));
    let fixed = settings.bool(rv::FIXED_SIZE_SETTING);
    let size = settings.dec(rv::SIZE_SETTING).max(0.0);
    let outside = settings.bool(rv::TEXT_OUTSIDE_SETTING);
    let mut out = Vec::new();
    for (id, c) in clouds {
        let Some(m) = c.marker else { continue };
        let mut r = rv::marker_rect(c.bounds, fixed, size);
        let mut format = base.clone();
        format.color = settings
            .int(match m {
                rv::Marker::Added => rv::ADDED_COLOR_SETTING,
                rv::Marker::Changed => rv::CHANGED_COLOR_SETTING,
                rv::Marker::NewInReport => rv::REPORT_COLOR_SETTING,
            })
            .clamp(0, 255) as u8;
        format.background = true;
        let item = |shape: Shape, text: Option<seized_core::text::TextLook>| Item {
            id,
            shape,
            format: format.clone(),
            text,
            dim: None,
            image: None,
            qr: None,
            link: None,
            layer: 0,
            placed: None,
            handle: false,
            apart: false,
            jump: None,
        };
        let lines: Vec<String> = c
            .texts
            .iter()
            .flat_map(|t| t.lines().map(str::to_string))
            .collect();
        if !lines.is_empty() {
            let inside = c.whole || !outside;
            // The line height of a text is its size and half of it.
            let height = MARKER_TEXT_SIZE * 1.5 * lines.len() as f64;
            let above = if inside { 1.0 } else { CLOUD_MARGIN * 2.0 };
            let at = Point::new(r.min.x, r.max.y + above);
            if inside {
                let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64
                    * MARKER_TEXT_SIZE
                    * 0.7;
                r.max = Point::new(r.max.x.max(r.min.x + width), at.y + height);
            }
            out.push(item(Shape::Point { at }, Some(marker_text(lines, at))));
        }
        for arc in cloud(r, CLOUD_MARGIN) {
            out.push(item(Shape::Arc(arc), None));
        }
    }
    out
}

/// How far a revision cloud keeps from what it encloses, and the height of a marker's text
/// (mm).
const CLOUD_MARGIN: f64 = 2.0;
const MARKER_TEXT_SIZE: f64 = 2.5;

/// `lines` as a marker shows them, the lower left at `at`.
fn marker_text(lines: Vec<String>, at: Point) -> seized_core::text::TextLook {
    seized_core::text::TextLook {
        lines,
        at,
        size: MARKER_TEXT_SIZE,
        font: 1,
        bold: false,
        italic: false,
        underline: false,
        alignment: seized_core::text::Alignment::LowerLeft,
        angle: 0.0,
        row_spacing: 1.0,
        text_box: seized_core::layers::TextBox::None,
        align_box: None,
    }
}

/// The arcs of a revision cloud around `r`, `margin` mm out: semicircles of about the margin
/// along each side, bulging outwards.
fn cloud(r: seized_geom::Rect, margin: f64) -> Vec<seized_geom::ArcSpan> {
    let (x0, y0, x1, y1) = (
        r.min.x - margin,
        r.min.y - margin,
        r.max.x + margin,
        r.max.y + margin,
    );
    cloud_line(
        &[
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ],
        true,
        margin,
    )
}

/// The arcs of a cloud line along `points` (PDAT-047, PRJ-070): semicircles of about
/// `size` mm across each segment, bulging away from the enclosed area of a closed line
/// (to the right of an open one).
fn cloud_line(points: &[Point], closed: bool, size: f64) -> Vec<seized_geom::ArcSpan> {
    let n = points.len();
    if n < 2 || size <= 0.0 {
        return Vec::new();
    }
    // Counter-clockwise lines bulge to the right of their direction, clockwise ones left.
    let area: f64 = (0..n)
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    let outward = if !closed || area >= 0.0 { 180.0 } else { 0.0 };
    let segments = if closed { n } else { n - 1 };
    let mut out = Vec::new();
    for k in 0..segments {
        let (a, b) = (points[k], points[(k + 1) % n]);
        let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        let dir = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        let count = (len / (2.0 * size)).ceil().max(1.0);
        let step = len / count;
        for j in 0..count as usize {
            let t = (j as f64 + 0.5) * step / len;
            out.push(seized_geom::ArcSpan {
                center: Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t),
                radius: step / 2.0,
                start: (dir + outward).rem_euclid(360.0),
                sweep: 180.0,
            });
        }
    }
    out
}

/// Draws review comments (PRJ-069, PRJ-070): a text comment as its text in a frame at its
/// point; a rectangle or polygon as its outline (a cloud line when asked) with its text at
/// the first corner. Every part keeps the comment's id, so it selects as one.
fn expand_comments(doc: &Document, o: &SceneOptions<'_>, items: &mut Vec<Item>) {
    use seized_core::comment as cm;
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| cm::is(e)) else {
            out.push(it);
            continue;
        };
        let text = e
            .get(cm::TEXT_KEY)
            .and_then(seized_core::value::Value::as_ml)
            .map(|m| o.languages.text(m, false))
            .unwrap_or_default();
        let (at, framed) = match &it.shape {
            Shape::Point { at } => (*at, true),
            Shape::Polyline { points, closed, .. } => {
                let cloud = matches!(
                    e.get(cm::CLOUD_KEY),
                    Some(seized_core::value::Value::Bool(true))
                );
                if cloud {
                    for arc in cloud_line(points, *closed, 2.0) {
                        out.push(Item {
                            shape: Shape::Arc(arc),
                            text: None,
                            ..it.clone()
                        });
                    }
                } else {
                    out.push(Item {
                        text: None,
                        ..it.clone()
                    });
                }
                let top = points
                    .iter()
                    .copied()
                    .reduce(|a, b| {
                        if b.y > a.y || (b.y == a.y && b.x < a.x) {
                            b
                        } else {
                            a
                        }
                    })
                    .unwrap_or_default();
                (Point::new(top.x, top.y + 2.0), false)
            }
            _ => {
                out.push(it);
                continue;
            }
        };
        out.push(Item {
            shape: Shape::Point { at },
            text: Some(seized_core::text::TextLook {
                lines: text.lines().map(str::to_string).collect(),
                at,
                size: 2.5,
                font: 1,
                bold: false,
                italic: false,
                underline: false,
                alignment: seized_core::text::Alignment::LowerLeft,
                angle: 0.0,
                row_spacing: 1.0,
                text_box: if framed {
                    seized_core::layers::TextBox::Rectangle
                } else {
                    seized_core::layers::TextBox::None
                },
                align_box: None,
            }),
            ..it
        });
    }
    *items = out;
}

/// A draft page's watermark (PDAT-036, ADR-0090): the project's watermark text at the
/// sheet's centre, drawn behind everything and never reached; none on other pages.
fn watermark(doc: &Document, page: ObjectId, settings: &Settings) -> Option<Item> {
    let p = doc.get(page)?;
    if !matches!(
        p.get(seized_core::revision::DRAFT_KEY),
        Some(seized_core::value::Value::Bool(true))
    ) {
        return None;
    }
    let text = settings.text(seized_core::revision::WATERMARK_SETTING);
    if text.trim().is_empty() {
        return None;
    }
    let (w, h) = PageRef(p).sheet_mm(doc);
    let at = Point::new(w / 2.0, h / 2.0);
    let layers = seized_core::layers::Layers::of(doc);
    let mut format = Format::of(p, layers.of_element(p));
    format.color = seized_core::color::WATERMARK;
    format.background = true;
    Some(Item {
        id: page,
        shape: Shape::Point { at },
        format,
        text: Some(seized_core::text::TextLook {
            lines: vec![text],
            at,
            size: 20.0,
            font: 1,
            bold: true,
            italic: false,
            underline: false,
            alignment: seized_core::text::Alignment::MiddleCentre,
            angle: 0.0,
            row_spacing: 1.0,
            text_box: seized_core::layers::TextBox::None,
            align_box: None,
        }),
        dim: None,
        image: None,
        qr: None,
        link: None,
        layer: 0,
        placed: None,
        handle: false,
        apart: false,
        jump: None,
    })
}

/// The autoconnect lines of `page` on the connections layer (CON-001); none while the
/// layer is hidden, unless invisible elements are shown (GED-049).
fn connection_lines(
    doc: &Document,
    page: ObjectId,
    o: &SceneOptions<'_>,
    layers: &seized_core::layers::Layers,
    looks: Option<&seized_core::segment_graphics::Looks>,
) -> Vec<Item> {
    let Some(layer) = layers.get(seized_core::layers::CONNECTIONS) else {
        return Vec::new();
    };
    let format = Format::of(&seized_core::object::Object::new("connection"), layer);
    if format.invisible && !o.show_invisible {
        return Vec::new();
    }
    // CON-041: a connection's own line format from its definition points.
    let own = seized_core::connection::line_formats(doc, page);
    let same = |p: Point, q: Point| p.distance(q) < 1e-6;
    // FLU-007: the bundle lines are thick.
    let thick = seized_core::bundle::thick_lines(doc, page);
    // FLU-031: fluid lines on the layer of their line type.
    let fluid = seized_core::fluid_line::line_layers(doc, page);
    // PRE-042: the lines of a coloured piping.
    let colored: Vec<(seized_core::connection::Segment, u8)> = looks
        .map(|looks| {
            seized_core::connection::page_courses(doc, page)
                .into_iter()
                .filter_map(|(c, lines)| Some((looks.line(c.id)?, lines)))
                .flat_map(|(color, lines)| lines.into_iter().map(move |l| (l, color)))
                .collect()
        })
        .unwrap_or_default();
    let mut out: Vec<Item> = seized_core::connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| {
            let mut format = format.clone();
            let mut on = layer;
            // FLU-031: a fluid line's type, unless its definition point names a layer.
            if let Some(l) = fluid
                .iter()
                .find(|((p, q), _)| (same(*p, a) && same(*q, b)) || (same(*p, b) && same(*q, a)))
                .and_then(|(_, id)| layers.get(*id))
            {
                on = l;
                format = Format::of(&seized_core::object::Object::new("connection"), l);
            }
            if thick
                .iter()
                .any(|(p, q)| (same(*p, a) && same(*q, b)) || (same(*p, b) && same(*q, a)))
            {
                format.thickness = seized_core::bundle::LINE_THICKNESS;
            }

            if let Some((_, f)) = own
                .iter()
                .find(|((p, q), _)| (same(*p, a) && same(*q, b)) || (same(*p, b) && same(*q, a)))
            {
                use seized_core::connection_data::FORMAT;
                use seized_core::value::Value;
                // CON-041: a line without a layer of its own takes its potential type's.
                let potential_layer = f
                    .get(seized_core::potential::TYPE_KEY)
                    .and_then(Value::as_int)
                    .and_then(seized_core::point_logic::Potential::from_code)
                    .and_then(seized_core::layers::for_potential);
                if let Some(l) = f
                    .get(FORMAT[0])
                    .and_then(Value::as_int)
                    .or(potential_layer)
                    .and_then(|id| layers.get(id))
                {
                    on = l;
                    format = Format::of(&seized_core::object::Object::new("connection"), l);
                }
                if let Some(c) = f.get(FORMAT[1]).and_then(Value::as_int) {
                    format.color = c.clamp(0, 255) as u8;
                }
                let length = |v: &Value| match v {
                    Value::Dec(d) | Value::Coord(d) => Some(*d),
                    _ => None,
                };
                if let Some(t) = f.get(FORMAT[2]).and_then(length) {
                    format.thickness = t;
                }
                if let Some(t) = f.get(FORMAT[3]).and_then(Value::as_int) {
                    use seized_core::format::Choice;
                    format.line_type = seized_core::format::LineType::from_code(t);
                }
                if let Some(t) = f.get(FORMAT[4]).and_then(length) {
                    format.pattern_length = t;
                }
            }
            if let Some((_, c)) = colored
                .iter()
                .find(|((p, q), _)| (same(*p, a) && same(*q, b)) || (same(*p, b) && same(*q, a)))
            {
                format.color = *c;
            }
            Item {
                id: page,
                shape: Shape::Line { a, b },
                format,
                text: None,
                dim: None,
                image: None,
                qr: None,
                link: None,
                layer: on.id,
                placed: None,
                handle: false,
                apart: false,
                jump: None,
            }
        })
        // PRE-055: a line on a layer of its own is hidden with it.
        .filter(|it| !it.format.invisible || o.show_invisible)
        .collect();
    if is_pandi(doc, page) {
        out = pipings_drawn(doc, page, o.settings, out);
    }
    out
}

/// The connection lines of P&I page `page` with the gaps and interruptions of the pipings
/// (PRE-042, PRE-051), and the arrows of their flow.
fn pipings_drawn(
    doc: &Document,
    page: ObjectId,
    settings: &Settings,
    items: Vec<Item>,
) -> Vec<Item> {
    use seized_core::piping_drawing as pd;
    let lines: Vec<(seized_core::connection::Segment, f64)> = items
        .iter()
        .filter_map(|it| match it.shape {
            Shape::Line { a, b } => Some(((a, b), it.format.thickness)),
            _ => None,
        })
        .collect();
    let arrows = pd::Arrows::from_settings(settings);
    let mut out = Vec::with_capacity(items.len());
    for a in arrows
        .iter()
        .flat_map(|s| pd::arrows(doc, page, s).into_iter().map(move |a| (s, a)))
    {
        let (settings, arrow) = a;
        let Some(v) = settings.variant(doc, arrow.direction) else {
            continue;
        };
        // An arrow has the format of its line.
        let line = lines.iter().position(|((p, q), _)| {
            seized_core::connection_symbol::nearest_on_segment(*p, *q, arrow.at).distance(arrow.at)
                < 1e-6
        });
        let Some(item) = line.and_then(|k| items.get(k)) else {
            continue;
        };
        let v = v.transformed(&seized_geom::Transform::translate(arrow.at), (false, false));
        for shape in v.shapes {
            let filled = matches!(shape, Shape::Polyline { closed: true, .. });
            let mut it = Item {
                shape,
                ..item.clone()
            };
            it.format.line_type = seized_core::format::LineType::Solid;
            if filled {
                it.format.fill = seized_core::format::Fill::Solid;
                it.format.fill_color = it.format.color;
            }
            out.push(it);
        }
    }
    let parts = pd::visible_parts(doc, page, &lines, settings.bool(pd::GAPS_SETTING));
    for (it, parts) in items.into_iter().zip(parts) {
        for (a, b) in parts {
            out.push(Item {
                shape: Shape::Line { a, b },
                ..it.clone()
            });
        }
    }
    out
}

/// CAB-041, CAB-045: the colours of drawn and generated routing paths and of routing
/// connections along a track and without one: dark red, orange, pink.
const PATH_COLOR: u8 = 1;
const UNROUTED_COLOR: u8 = 54;
const ROUTED_COLOR: u8 = 221;

/// The routing connections of a topology page (CAB-045), beneath its paths and points:
/// routed ones along their paths, the others as a thin direct line.
fn routing_connections(
    doc: &Document,
    page: ObjectId,
    o: &SceneOptions<'_>,
    layers: &seized_core::layers::Layers,
) -> Vec<Item> {
    use seized_core::routing;
    let is_topology = doc
        .get(page)
        .is_some_and(|p| PageRef(p).page_type() == seized_core::page::PageType::Topology);
    if !is_topology || !o.settings.bool(routing::SHOW_SETTING) {
        return Vec::new();
    }
    let Some(layer) = layers.get(seized_core::layers::CONNECTIONS) else {
        return Vec::new();
    };
    // As wide on paper at every page scale, like the paths.
    let scale = doc.get(page).map_or(1.0, |p| PageRef(p).scale());
    let format = Format::of(&seized_core::object::Object::new(routing::CLASS), layer);
    if format.invisible && !o.show_invisible {
        return Vec::new();
    }
    routing::page_courses(doc, page)
        .into_iter()
        .map(|c| Item {
            id: c.routing_connection.unwrap_or(page),
            shape: Shape::polyline(c.points, false),
            format: Format {
                color: if c.routed {
                    ROUTED_COLOR
                } else {
                    UNROUTED_COLOR
                },
                // Wider than the path drawn over it, which would hide it.
                thickness: if c.routed { scale } else { 0.0 },
                ..format.clone()
            },
            text: None,
            dim: None,
            image: None,
            qr: None,
            link: None,
            layer: layer.id,
            placed: None,
            handle: false,
            apart: false,
            jump: None,
        })
        .collect()
}

/// Draws connection symbols (ADR-0042) in place of their insertion points: a junction's
/// target marks or its dot under the project's junction display (CON-004…006, CON-010), a
/// diagonal connection's line (CON-011). Angles draw nothing of their own, their lines make
/// the corner; break points show a small cross only while invisible elements are shown
/// (CON-008). The insertion point stays as an item, so every connection symbol can be hit
/// and selected there; every part keeps the symbol's id.
fn expand_connection_symbols(doc: &Document, o: &SceneOptions<'_>, items: &mut Vec<Item>) {
    use seized_core::connection_symbol as cs;
    let display = cs::Display::of(o.settings);
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| e.class == cs::CLASS) else {
            out.push(it);
            continue;
        };
        let part = |shape: Shape| Item {
            shape,
            ..it.clone()
        };
        for m in cs::marks(doc, e, display) {
            out.push(match m {
                cs::Mark::Line(shape) => part(shape),
                cs::Mark::Filled(shape) => {
                    let mut filled = part(shape);
                    filled.format.fill = seized_core::format::Fill::Solid;
                    filled.format.fill_color = filled.format.color;
                    filled
                }
                cs::Mark::Hidden(shape) if o.show_invisible => part(shape),
                cs::Mark::Hidden(_) => continue,
                cs::Mark::Dot { at, radius } => {
                    let mut dot = part(Shape::Circle { center: at, radius });
                    dot.format.fill = seized_core::format::Fill::Solid;
                    dot.format.fill_color = dot.format.color;
                    dot
                }
            });
        }
        let kind = cs::kind_of(doc, e);
        // These draw nothing of their own: seen and reached with the invisible elements.
        let unseen = matches!(
            kind,
            Some(cs::Kind::BreakPoint | cs::Kind::Gap | cs::Kind::Interruption)
        );
        if matches!(kind, Some(cs::Kind::BreakPoint | cs::Kind::Gap))
            && o.show_invisible
            && let Shape::Point { at } = it.shape
        {
            for (dx, dy) in [(1.0, 1.0), (1.0, -1.0)] {
                out.push(part(Shape::Line {
                    a: Point::new(at.x - dx, at.y - dy),
                    b: Point::new(at.x + dx, at.y + dy),
                }));
            }
        }
        // The insertion point is where it is picked; a diagonal is picked on its line.
        if !matches!(it.shape, Shape::Line { .. }) && (!unseen || o.show_invisible) {
            out.push(Item { handle: true, ..it });
        }
    }
    *items = out;
}

/// Draws the symbol editor's own elements (ADR-0027) in place of their insertion points: a
/// connection point as a small circle with a stroke in its direction, a placed property as
/// its property's name in angle brackets on that property's layer, the insertion point as a
/// circle with a cross. Every part keeps the element's id, so it selects as one. Placed
/// properties show in their rotated or their normal placements as the view says, as their
/// numbers with "properties as numbers" (MD-020).
fn expand_symbol_elements(
    doc: &Document,
    layers: &seized_core::layers::Layers,
    settings: &seized_core::settings::Settings,
    items: &mut Vec<Item>,
) {
    let show_rotated = settings.bool(seized_core::symbol_page::SHOW_ROTATED_SETTING);
    let numbers = settings.bool(seized_core::symbol_page::NUMBERS_SETTING);
    let mut number = 0;
    use seized_core::format::Choice;
    use seized_core::layers as l;
    use seized_core::symbol_page as sp;
    use seized_core::value::Value;
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| sp::is_symbol_element(e)) else {
            out.push(it);
            continue;
        };
        let Shape::Point { at } = it.shape else {
            out.push(it);
            continue;
        };
        let part = |shape: Shape| Item {
            shape,
            ..it.clone()
        };
        match e.class.as_str() {
            sp::POINT_CLASS => {
                let d = sp::direction_of(e).vector();
                out.push(part(Shape::Circle {
                    center: at,
                    radius: 0.5,
                }));
                out.push(part(Shape::Line {
                    a: at,
                    b: Point::new(at.x + d.x * 2.0, at.y + d.y * 2.0),
                }));
            }
            sp::ORIGIN_CLASS => {
                out.push(part(Shape::Circle {
                    center: at,
                    radius: 1.0,
                }));
                for (dx, dy) in [(1.5, 0.0), (0.0, 1.5)] {
                    out.push(part(Shape::Line {
                        a: Point::new(at.x - dx, at.y - dy),
                        b: Point::new(at.x + dx, at.y + dy),
                    }));
                }
            }
            _ if sp::is_rotated(e) != show_rotated => {}
            _ => {
                number += 1;
                let key = e.text(sp::PROPERTY_KEY);
                let layer_id = match key {
                    seized_core::symbol::POINT_DESIGNATION => l::POINT_DESIGNATION_TEXTS,
                    seized_core::function::FUNCTION_TEXT_KEY => l::FUNCTION_TEXTS,
                    _ => l::DEVICE_TAG_TEXTS,
                };
                let layer = layers.get(layer_id).unwrap_or(layers.of_element(e));
                let name = seized_core::props::PropertyRegistry::shared()
                    .get(seized_core::function::CLASS, key)
                    .map_or_else(|| key.to_string(), |d| d.name.clone());
                let slot = e.get(sp::SLOT_KEY).and_then(Value::as_int).unwrap_or(0);
                let label = if numbers {
                    number.to_string()
                } else if slot > 0 {
                    format!("<{name} {slot}>")
                } else {
                    format!("<{name}>")
                };
                out.push(Item {
                    text: Some(seized_core::text::TextLook {
                        lines: vec![label],
                        at,
                        size: layer.font_size,
                        font: 1,
                        bold: false,
                        italic: false,
                        underline: false,
                        alignment: seized_core::text::Alignment::from_code(
                            e.get(seized_core::text::ALIGNMENT_KEY)
                                .and_then(Value::as_int)
                                .unwrap_or(layer.alignment),
                        ),
                        angle: seized_core::format::number(e, seized_core::text::ANGLE_KEY)
                            .unwrap_or(0.0),
                        row_spacing: layer.row_spacing,
                        text_box: seized_core::layers::TextBox::None,
                        align_box: None,
                    }),
                    layer: layer.id,
                    ..it
                });
            }
        }
    }
    *items = out;
}

/// Draws placeholder objects (MAC-018, ADR-0088) as an anchor at their point and outline
/// definition points (MD-055, ADR-0250) as a cross in a circle, a guide rail's direction as
/// an arrow, and a drilling pattern frame's own origin (MFG-037) as its axes; beside them, as their property arrangement places them, their properties
/// (DEV-053, ADR-0103: by default the name), on their layer. Every part keeps the element's
/// id, so it is hit and selected as one.
fn expand_placeholders(
    doc: &Document,
    o: &SceneOptions<'_>,
    layers: &seized_core::layers::Layers,
    items: &mut Vec<Item>,
) {
    use seized_core::drilling_frame as df;
    use seized_core::outline_page as op;
    use seized_core::placeholder as ph;
    let derived = seized_core::derived::Context::new(doc, o.settings, o.display.clone());
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc
            .get(it.id)
            .filter(|e| ph::is(e) || e.class == op::POINT_CLASS || df::is(e))
        else {
            out.push(it);
            continue;
        };
        let at = match &it.shape {
            Shape::Point { at } => *at,
            _ if df::is(e) => {
                let b = it.shape.bounds();
                Point::new(b.min.x, b.max.y)
            }
            _ => {
                out.push(it);
                continue;
            }
        };
        let part = |shape: Shape| Item {
            shape,
            text: None,
            ..it.clone()
        };
        let line = |a: Point, b: Point| part(Shape::Line { a, b });
        if df::is(e) {
            out.push(it.clone());
            // MFG-037: two arrows along the axes from an origin of its own.
            if let Some(o) = df::custom_origin(e) {
                out.push(part(Shape::Circle {
                    center: o,
                    radius: 1.0,
                }));
                for (along, a) in [(Point::new(6.0, 0.0), 0.0), (Point::new(0.0, 6.0), 90.0)] {
                    let tip = o + along;
                    out.push(line(o, tip));
                    out.push(line(tip, tip.polar(1.5, a + 150.0)));
                    out.push(line(tip, tip.polar(1.5, a - 150.0)));
                }
            }
        } else {
            out.push(part(Shape::Circle {
                center: at,
                radius: 0.5,
            }));
        }
        if let Some(p) = op::point(e) {
            out.push(line(at - Point::new(1.0, 0.0), at + Point::new(1.0, 0.0)));
            out.push(line(at - Point::new(0.0, 1.0), at + Point::new(0.0, 1.0)));
            if let Some(d) = p.direction {
                let tip = at.polar(op::ARROW, d);
                out.push(line(at, tip));
                out.push(line(tip, tip.polar(2.0, d + 150.0)));
                out.push(line(tip, tip.polar(2.0, d - 150.0)));
            }
        } else if ph::is(e) {
            // An anchor: ring, shank and arms, 4 mm high, its ring at the point.
            out.push(line(
                Point::new(at.x, at.y - 0.5),
                Point::new(at.x, at.y - 4.0),
            ));
            out.push(part(Shape::Arc(seized_geom::ArcSpan {
                center: Point::new(at.x, at.y - 2.5),
                radius: 1.5,
                start: 180.0,
                sweep: 180.0,
            })));
        }
        let layer = layers.of_element(e);
        let text_item = |line: String, p: Point, align: i64, angle: f64, _: i64| {
            use seized_core::format::Choice;
            Item {
                shape: Shape::Point { at: p },
                text: Some(seized_core::text::TextLook {
                    lines: vec![line],
                    at: p,
                    size: 2.5,
                    font: 1,
                    bold: false,
                    italic: false,
                    underline: false,
                    alignment: seized_core::text::Alignment::from_code(align),
                    angle,
                    row_spacing: layer.row_spacing,
                    text_box: seized_core::layers::TextBox::None,
                    align_box: None,
                }),
                placed: None,
                ..it.clone()
            }
        };
        let props = seized_core::component::arrangements(doc, e)
            .map(|a| a.shown.properties)
            .unwrap_or_default();
        placed_texts(
            &derived,
            o,
            e,
            at,
            (None, None),
            &props,
            |p| Some(p.slot),
            |_| layer.id,
            layers,
            layer,
            text_item,
            &mut out,
        );
    }
    *items = out;
}

/// Draws an outline's origin and the NC record its page shows (MD-055, MD-058, MFG-006;
/// ADR-0250): the origin as a red circle, the record's tool path in the colours of
/// [`seized_core::outline::Mark`], its drill holes and fins as elements of their own. The
/// other records are left out.
fn expand_nc_records(doc: &Document, page: ObjectId, items: &mut Vec<Item>) {
    use seized_core::outline::{self as ol, Mark};
    use seized_core::outline_page as op;
    const RED: u8 = 1;
    const GREEN: u8 = 3;
    const BLUE: u8 = 5;
    let Some(header) = op::header_of(doc, page) else {
        return;
    };
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| op::is_outline_element(e)) else {
            out.push(it);
            continue;
        };
        if op::is_hidden(doc, e) {
            continue;
        }
        let Some(at) = op::at_of(e) else {
            out.push(it);
            continue;
        };
        let part = |shape: Shape, color: u8| {
            let mut format = it.format.clone();
            format.color = color;
            Item {
                shape,
                format,
                ..it.clone()
            }
        };
        match e.class.as_str() {
            op::ORIGIN_CLASS => {
                let center = at;
                out.push(part(
                    Shape::Circle {
                        center,
                        radius: 1.5,
                    },
                    RED,
                ));
                out.push(part(
                    Shape::Circle {
                        center,
                        radius: 0.3,
                    },
                    RED,
                ));
            }
            op::RECORD_CLASS => {
                let Some(record) = op::record(e) else {
                    continue;
                };
                let Ok(outline) = op::outline_of(doc, page) else {
                    continue;
                };
                let Some(r) = outline.records.iter().find(|r| r.machine == record.machine) else {
                    continue;
                };
                // The holes are elements of their own.
                let r = ol::NcRecord {
                    drills: Vec::new(),
                    ..r.clone()
                };
                let place = seized_geom::Transform::translate(header.offset);
                for (shape, mark) in ol::record_drawing(&outline, &r) {
                    let color = match mark {
                        Mark::Pilot => BLUE,
                        Mark::Above => GREEN,
                        Mark::In => RED,
                    };
                    out.push(part(shape.transform(&place), color));
                }
            }
            op::DRILL_CLASS => {
                let radius = op::size_of(e).map_or(1.0, |(_, d)| d / 2.0);
                let center = at;
                out.push(part(Shape::Circle { center, radius }, BLUE));
                out.push(part(
                    Shape::Circle {
                        center,
                        radius: 0.3,
                    },
                    BLUE,
                ));
            }
            op::FIN_CLASS => {
                let radius = op::size_of(e).map_or(1.0, |(_, w)| w / 2.0);
                let (a, b) = (
                    at - Point::new(radius, radius),
                    at + Point::new(radius, radius),
                );
                out.push(part(Shape::rect(a, b), GREEN));
            }
            _ => out.push(it),
        }
    }
    *items = out;
}

/// Draws the plot frame editor's title block fields (ADR-0076) as what they show, in angle
/// brackets, at their height. Every part keeps the element's id, so it selects as one.
fn expand_frame_fields(doc: &Document, layers: &seized_core::layers::Layers, items: &mut [Item]) {
    use seized_core::frame_page as fr;
    for it in items.iter_mut() {
        let Some(e) = doc
            .get(it.id)
            .filter(|e| e.class == fr::FIELD_CLASS || e.class == fr::PATH_TEXT_CLASS)
        else {
            continue;
        };
        let Shape::Point { at } = &it.shape else {
            continue;
        };
        // A column or row text is centred where the designation stands (MD-037).
        let (height, alignment) = match (fr::field(e), fr::path_text(e)) {
            (Some(f), _) => (f.height, seized_core::text::Alignment::LowerLeft),
            (None, Some((t, _))) => (t.height, seized_core::text::Alignment::MiddleCentre),
            (None, None) => continue,
        };
        let layer = layers.of_element(e);
        it.text = Some(seized_core::text::TextLook {
            lines: vec![fr::label(e).unwrap_or_default()],
            at: *at,
            size: height,
            font: 1,
            bold: false,
            italic: false,
            underline: false,
            alignment,
            angle: 0.0,
            row_spacing: layer.row_spacing,
            text_box: seized_core::layers::TextBox::None,
            align_box: None,
        });
    }
}

/// The rows and columns of a form page (MD-044 "schematic paths"), while they are shown:
/// drawn and printed like the autoconnect lines, never hit; they carry the page's id.
fn form_paths(
    doc: &Document,
    page: ObjectId,
    layers: &seized_core::layers::Layers,
    settings: &seized_core::settings::Settings,
) -> Vec<Item> {
    use seized_core::form_page as fp;
    if !settings.bool(fp::PATHS_SETTING) {
        return Vec::new();
    }
    let Ok(form) = fp::header_of(doc, page) else {
        return Vec::new();
    };
    let origin = graphics::elements(doc, page)
        .into_iter()
        .find(|e| e.class == fp::ORIGIN_CLASS)
        .and_then(|e| match graphics::shape_of(e) {
            Some(Shape::Point { at }) => Some(*at),
            _ => None,
        })
        .unwrap_or(form.origin);
    let form = seized_core::form::Form { origin, ..form };
    let Some(layer) = layers.get(seized_core::layers::GRAPHICS) else {
        return Vec::new();
    };
    let format = Format::of(&seized_core::object::Object::new("form_path"), layer);
    fp::path_lines(&form, 180.0)
        .into_iter()
        .map(|(a, b)| Item {
            id: page,
            shape: Shape::Line { a, b },
            format: format.clone(),
            text: None,
            dim: None,
            image: None,
            qr: None,
            link: None,
            layer: layer.id,
            placed: None,
            handle: false,
            apart: false,
            jump: None,
        })
        .collect()
}

/// Whether `page` is a P&I diagram.
fn is_pandi(doc: &Document, page: ObjectId) -> bool {
    doc.get(page)
        .is_some_and(|p| PageRef(p).page_type() == seized_core::PageType::ProcessInstrumentation)
}

/// EDT-006: components of an additional representation type take the user's colour for them.
fn color_additional(doc: &Document, settings: &Settings, items: &mut [Item]) {
    use seized_core::function::{Function, Representation};
    let color = settings.int(seized_core::xref::ADDITIONAL_COLOR_SETTING);
    let Ok(color) = u8::try_from(color) else {
        return;
    };
    for it in items {
        if doc.get(it.id).is_some_and(|o| {
            o.class == seized_core::function::CLASS
                && Representation::ADDITIONAL.contains(&Function(o).representation())
        }) {
            it.format.color = color;
        }
    }
}

/// The looks segments give what is drawn on `page` (PRE-042), on P&I pages with the
/// colouring switched on.
fn segment_looks(
    doc: &Document,
    page: ObjectId,
    settings: &seized_core::settings::Settings,
    layers: &seized_core::layers::Layers,
) -> Option<seized_core::segment_graphics::Looks> {
    use seized_core::segment_graphics as sg;
    (is_pandi(doc, page) && settings.bool(sg::COLOR_SETTING))
        .then(|| sg::Looks::of(doc, layers, settings.bool(sg::PIPING_COLOR_SETTING)))
}

/// PRE-042, PRE-055: what is linked to a segment, or lies in a piping, takes its colour, or
/// is hidden by its switched-off layer. The texts at a piping keep their own colour unless
/// the segment's is one that hides them.
fn color_by_segment(
    doc: &Document,
    looks: &seized_core::segment_graphics::Looks,
    layers: &seized_core::layers::Layers,
    items: &mut Vec<Item>,
) {
    use seized_core::color::{BACKGROUND, INVERSE, WATERMARK};
    use seized_core::segment_graphics as sg;
    items.retain_mut(|it| {
        let Some(o) = doc.get(it.id) else { return true };
        match looks.component(doc, layers, o) {
            Some(sg::Look::Hidden) => false,
            Some(sg::Look::Color(c)) => {
                let text = it.text.is_some() && !sg::is(o);
                if !text || [BACKGROUND, INVERSE, WATERMARK].contains(&c) {
                    it.format.color = c;
                }
                true
            }
            None => true,
        }
    });
}

/// PRE-022, PRE-023 (ADR-0113): a segment placement as its outline (a structure segment
/// dash-dotted, a planning object dashed, unless formatted otherwise), two overlapping
/// squares in the upper right corner of every placement but the first, the segment's full
/// designation inside the upper left corner, and the cross-references below that.
fn expand_segment_placements(
    doc: &Document,
    page: ObjectId,
    o: &SceneOptions<'_>,
    layers: &seized_core::layers::Layers,
    items: &mut Vec<Item>,
) {
    use seized_core::segment_graphics as sg;
    if !items.iter().any(|it| doc.get(it.id).is_some_and(sg::is)) {
        return;
    }
    use seized_core::segments::Basic;
    let st = PageStructure::default();
    let xref = seized_core::xref::Settings::from_settings(o.settings);
    let derived = seized_core::derived::Context::new(doc, o.settings, o.display.clone());
    let auto = doc.get(page).map_or((None, None), |p| {
        seized_core::plot_frame::auto_coordinates(doc, p)
    });
    let mut out = Vec::with_capacity(items.len());
    for mut it in items.drain(..) {
        let Some(p) = doc.get(it.id).filter(|o| sg::is(o)) else {
            out.push(it);
            continue;
        };
        let b = it.shape.bounds();
        let seg = sg::segment_of(p).and_then(|s| doc.get(s));
        // NEWS-026: half-size loop symbols have layers of their own for their texts.
        let layer = seg
            .and_then(|s| match seized_core::pct::is_loop(doc, s) {
                true => Some(false),
                false => seized_core::pct::is_loop_function(doc, s).then_some(true),
            })
            .and_then(|function| seized_core::pct::text_layer(p, function))
            .and_then(|id| layers.get(id))
            .unwrap_or_else(|| layers.of_element(p));
        let template = it.clone();
        let text = |lines: Vec<String>, at: Point, alignment| Item {
            shape: Shape::Point { at },
            text: Some(seized_core::text::TextLook {
                lines,
                at,
                size: layer.font_size,
                font: 1,
                bold: false,
                italic: false,
                underline: false,
                alignment,
                angle: 0.0,
                row_spacing: layer.row_spacing,
                text_box: seized_core::layers::TextBox::None,
                align_box: None,
            }),
            placed: None,
            layer: layer.id,
            ..template.clone()
        };
        use seized_core::text::Alignment;
        let references: Vec<String> = sg::references(doc, p, &xref, &st)
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        // PRE-036: the segment's properties the placement shows, by its arrangement.
        let arranged = |it: &Item| {
            let mut texts = Vec::new();
            if let Some(s) = seg {
                placed_texts(
                    &derived,
                    o,
                    s,
                    Point::new(b.min.x, b.max.y),
                    auto,
                    &sg::arrangements(doc, p).shown.properties,
                    |p| Some(p.slot),
                    |_| layer.id,
                    layers,
                    layer,
                    |line, at, align, angle, _| {
                        use seized_core::format::Choice;
                        let mut t = text(vec![line], at, Alignment::from_code(align));
                        if let Some(look) = t.text.as_mut() {
                            look.angle = angle;
                        }
                        Item {
                            format: it.format.clone(),
                            ..t
                        }
                    },
                    &mut texts,
                );
            }
            // They belong to the placement as a whole.
            for t in &mut texts {
                t.placed = None;
            }
            texts
        };
        // PRE-007: relevant to safety, GMP, quality.
        for shape in seg
            .map(|s| seized_core::pct::marker_shapes(s, &b))
            .unwrap_or_default()
        {
            out.push(Item {
                shape,
                ..it.clone()
            });
        }
        // PRE-044: a PCT loop or loop function shows its PCT type's instrument symbol in its
        // box, its designation in the middle.
        let instrument = seg.filter(|s| {
            seized_core::pct::is_loop(doc, s) || seized_core::pct::is_loop_function(doc, s)
        });
        if let Some(s) = instrument {
            use seized_core::pct;
            for shape in pct::drawn_symbol(doc, pct::library_of(p), pct::pct_type(s), &b) {
                out.push(Item {
                    shape,
                    ..it.clone()
                });
            }
            // PRE-045: shortened inside its structure's box.
            let lines = sg::visible_designation(doc, p)
                .split(' ')
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
            out.push(text(lines, b.center(), Alignment::MiddleCentre));
            if !references.is_empty() {
                let at = Point::new(b.min.x, b.min.y - 1.0);
                out.push(text(references, at, Alignment::UpperLeft));
            }
            out.extend(arranged(&it));
            continue;
        }
        // The first line is the designation's, unless its arrangement moves it.
        let references = (!references.is_empty()).then(|| {
            let at = Point::new(b.min.x + 1.0, b.max.y - 1.0);
            let lines = std::iter::once(String::new()).chain(references).collect();
            text(lines, at, Alignment::UpperLeft)
        });
        let further = (!sg::is_main(p) && it.shape.is_closed()).then(|| {
            let side = 2.0;
            [side + 1.8, side + 1.0].map(|d| Item {
                shape: Shape::Rectangle {
                    corner: Point::new(b.max.x - d, b.max.y - d),
                    width: side,
                    height: side,
                    angle: 0.0,
                },
                ..it.clone()
            })
        });
        if p.get(seized_core::format::LINE_TYPE_KEY).is_none() && it.shape.is_closed() {
            use seized_core::format::LineType;
            it.format.line_type = match seg.and_then(|s| seized_core::segments::basic_of(doc, s)) {
                Some(Basic::StructureSegment) => LineType::DashDot,
                Some(_) => LineType::Dashed,
                None => it.format.line_type,
            };
        }
        let texts = arranged(&it);
        out.push(it);
        out.extend(further.into_iter().flatten());
        out.extend(references);
        out.extend(texts);
    }
    *items = out;
}

/// Draws the form editor's own elements (ADR-0075) in place of their insertion points: a
/// placeholder text, special text or next-form insertion point as what it outputs in angle
/// brackets (or as its number with "properties as numbers", MD-044), a dynamic area as its
/// rectangle labelled with its kind at its upper left (MD-039), the reporting origin as a
/// circle with a cross. Placeholder texts are left out while they are hidden (MD-044).
/// Every part keeps the element's id, so it selects as one.
fn expand_form_elements(
    doc: &Document,
    page: ObjectId,
    layers: &seized_core::layers::Layers,
    settings: &seized_core::settings::Settings,
    items: &mut Vec<Item>,
) {
    use seized_core::form_page as fp;
    use seized_core::format::Choice;
    if !items
        .iter()
        .any(|it| doc.get(it.id).is_some_and(fp::is_form_element))
    {
        return;
    }
    let numbers = settings.bool(seized_core::symbol_page::NUMBERS_SETTING);
    let hide = settings.bool(fp::HIDE_PLACEHOLDERS_SETTING);
    let form_type = fp::header_of(doc, page)
        .map(|f| f.form_type)
        .unwrap_or_default();
    let mut number = 0;
    let mut out = Vec::with_capacity(items.len());
    for it in items.drain(..) {
        let Some(e) = doc.get(it.id).filter(|e| fp::is_form_element(e)) else {
            out.push(it);
            continue;
        };
        let layer = layers.of_element(e);
        let text_item = |lines: Vec<String>, at: Point, size: f64, align: i64, angle: f64| Item {
            text: Some(seized_core::text::TextLook {
                lines,
                at,
                size,
                font: 1,
                bold: false,
                italic: false,
                underline: false,
                alignment: seized_core::text::Alignment::from_code(align),
                angle,
                row_spacing: layer.row_spacing,
                text_box: seized_core::layers::TextBox::None,
                align_box: None,
            }),
            ..it.clone()
        };
        match (e.class.as_str(), &it.shape) {
            (fp::ORIGIN_CLASS, Shape::Point { at }) => {
                let at = *at;
                let part = |shape: Shape| Item {
                    shape,
                    ..it.clone()
                };
                out.push(part(Shape::Circle {
                    center: at,
                    radius: 1.0,
                }));
                for (dx, dy) in [(1.5, 0.0), (0.0, 1.5)] {
                    out.push(part(Shape::Line {
                        a: Point::new(at.x - dx, at.y - dy),
                        b: Point::new(at.x + dx, at.y + dy),
                    }));
                }
            }
            (fp::AREA_CLASS, shape) => {
                let b = shape.bounds();
                let label = fp::label(e, &form_type).unwrap_or_default();
                out.push(it.clone());
                out.push(text_item(
                    vec![label],
                    Point::new(b.min.x + 0.5, b.max.y - 0.5),
                    layer.font_size.min(2.5),
                    seized_core::text::Alignment::UpperLeft.code(),
                    0.0,
                ));
            }
            (fp::PLACEHOLDER_CLASS, _) if hide => {}
            (_, Shape::Point { at }) => {
                number += 1;
                let (size, align, angle) = match e.class.as_str() {
                    fp::PLACEHOLDER_CLASS => fp::placeholder(e)
                        .map(|p| (p.size, p.align, p.angle))
                        .unwrap_or((layer.font_size, 0, 0.0)),
                    fp::SPECIAL_CLASS => fp::special(e)
                        .map(|s| (s.size, s.align, 0.0))
                        .unwrap_or((layer.font_size, 0, 0.0)),
                    _ => (layer.font_size, 0, 0.0),
                };
                let label = if numbers && e.class != fp::NEXT_FORM_CLASS {
                    number.to_string()
                } else {
                    fp::label(e, &form_type).unwrap_or_else(|| "<?>".into())
                };
                out.push(text_item(vec![label], *at, size, align, angle));
            }
            _ => out.push(it),
        }
    }
    *items = out;
}

/// The layer property `key` of a function is shown on.
fn property_layer(key: &str) -> i64 {
    use seized_core::layers as l;
    match key {
        seized_core::symbol_starter::DT_KEY => l::DEVICE_TAG_TEXTS,
        seized_core::symbol::POINT_DESIGNATION => l::POINT_DESIGNATION_TEXTS,
        // EDT-048: block properties on a layer of their own.
        seized_core::block_format::VALUE_KEY => l::BLOCK_PROPERTY_TEXTS,
        seized_core::xref::KEY => l::CROSS_REFERENCE_TEXTS,
        _ => l::FUNCTION_TEXTS,
    }
}

/// `text` of function `f` at `at`, looking as `layer` says.
fn text_item_on(
    f: &seized_core::object::Object,
    layer: &seized_core::layers::Layer,
    text: String,
    at: Point,
    align: i64,
    angle: f64,
) -> Item {
    use seized_core::format::Choice;
    Item {
        id: f.id,
        shape: Shape::Point { at },
        format: Format::of(f, layer),
        text: Some(seized_core::text::TextLook {
            lines: vec![text],
            at,
            size: layer.font_size,
            font: 1,
            bold: false,
            italic: false,
            underline: false,
            alignment: seized_core::text::Alignment::from_code(align),
            angle,
            row_spacing: 1.0,
            text_box: seized_core::layers::TextBox::None,
            align_box: None,
        }),
        dim: None,
        image: None,
        qr: None,
        link: None,
        layer: layer.id,
        placed: None,
        handle: false,
        apart: false,
        jump: None,
    }
}

/// Replaces each component's item (its insertion point) by its symbol variant's shapes and
/// fixed labels on the symbol graphics layer, and its placed properties (device tag,
/// connection point designations, function text) on theirs (ADR-0018). Every item keeps the
/// component's id, so hitting any part selects the component. A component whose symbol is
/// missing shows as its insertion point.
/// The red of a missing symbol's X (DEV-019): palette colour 247, pure red on any background.
pub const MISSING_SYMBOL_COLOR: u8 = 247;

fn expand_components(
    doc: &Document,
    page: ObjectId,
    o: &SceneOptions<'_>,
    layers: &seized_core::layers::Layers,
    items: &mut Vec<Item>,
) {
    use seized_core::format::Choice;
    use seized_core::layers as l;
    use seized_core::text::{Alignment, TextLook};
    let Some(page_obj) = doc.get(page) else {
        return;
    };
    let page_scale = PageRef(page_obj).scale();
    let derived = seized_core::derived::Context::new(doc, o.settings, o.display.clone());
    let mut out = Vec::with_capacity(items.len());
    // ADR-0021: a box shows its DT (a structure box its identifiers) inside its upper left
    // corner, on the device tag layer.
    let box_label =
        |it: &Item, o: &seized_core::object::Object, text: String, k: f64| -> Option<Item> {
            let at = seized_core::boxes::anchor(o)?;
            let at = Point::new(at.x + k, at.y - k);
            let layer = layers
                .get(l::DEVICE_TAG_TEXTS)
                .unwrap_or(layers.of_element(o));
            (!text.is_empty()).then(|| Item {
                shape: Shape::Point { at },
                format: Format::of(o, layer),
                text: Some(TextLook {
                    lines: vec![text],
                    at,
                    size: layer.font_size * k,
                    font: 1,
                    bold: false,
                    italic: false,
                    underline: false,
                    alignment: Alignment::UpperLeft,
                    angle: 0.0,
                    row_spacing: layer.row_spacing,
                    text_box: seized_core::layers::TextBox::None,
                    align_box: None,
                }),
                dim: None,
                image: None,
                qr: None,
                link: None,
                layer: layer.id,
                placed: None,
                ..it.clone()
            })
        };
    for it in items.drain(..) {
        // ADR-0043: a connection definition point is drawn like a component: its symbol's
        // shapes and its arrangement's texts, on layers of its own.
        let Some(f) = doc.get(it.id).filter(|f| {
            f.class == seized_core::function::CLASS
                || f.class == seized_core::definition_point::CLASS
                || seized_core::interruption::is(f)
                || seized_core::bundle::is(f)
                || seized_core::potential::is(f)
        }) else {
            let label = doc
                .get(it.id)
                .filter(|o| o.class == seized_core::boxes::STRUCTURE_BOX_CLASS)
                .and_then(|o| {
                    let ctx = seized_core::device_tag::Context::of_page(Some(page_obj));
                    // ADR-0024: with its product aspect, when it has one.
                    let mut blocks = seized_core::boxes::structure_blocks(o);
                    blocks.push((
                        seized_core::identifier::Block::Device,
                        o.text(seized_core::identifier::Block::Device.key())
                            .to_string(),
                    ));
                    let text = derived.pages.syntax.format_blocks(
                        blocks
                            .iter()
                            .filter(|(b, v)| !v.is_empty() && ctx.block(*b) != v)
                            .map(|(b, v)| (*b, v.as_str())),
                    );
                    box_label(&it, o, text, 1.0)
                });
            let mut it = it;
            // EDT-029: the outline leaves the label's corner out.
            if let Some(l) = label.as_ref().and_then(|l| l.text.as_ref())
                && o.settings.bool(seized_core::boxes::RECESS_SETTING)
            {
                let chars = l.lines.iter().map(|t| t.chars().count()).max().unwrap_or(0);
                let width = chars as f64 * l.size * 0.7 + 2.0;
                it.shape = seized_core::boxes::recessed(&it.shape, width, l.size + 2.0);
            }
            out.push(it);
            out.extend(label);
            continue;
        };
        let mut it = it;
        // ADR-0265: what the program draws of a topology itself looks the same at every
        // page scale, as its symbols do.
        let k = if f.class == seized_core::function::CLASS
            && seized_core::function::Function(f).representation()
                == seized_core::function::Representation::Topology
        {
            page_scale
        } else {
            1.0
        };
        // CAB-041: a routing path without a colour of its own is dark red, a generated
        // one orange.
        if seized_core::topology::is_path(f)
            && f.get(seized_core::format::COLOR_KEY).is_none()
            && it.text.is_none()
        {
            it.format.color = if seized_core::topology::is_automatic(f) {
                UNROUTED_COLOR
            } else {
                PATH_COLOR
            };
        }
        it.format.thickness *= k;
        let Some((symbol, v)) = seized_core::component::placed_variant(doc, f) else {
            // A device box, mounting panel or part placement (ADR-0106): its outline and
            // its displayed DT.
            // ADR-0110: routing points and paths too; a routing point as a small circle, a
            // topology function without a symbol as a small square at its topology
            // connection point.
            if let Some(seized_geom::Shape::Point { at }) =
                seized_core::graphics::shape_of(f).cloned()
            {
                let mark = if seized_core::topology::is_routing_point(f) {
                    Some(Shape::Circle {
                        center: at,
                        radius: k,
                    })
                } else if seized_core::topology::is_topology_function(f) {
                    Some(Shape::Rectangle {
                        corner: Point::new(at.x - 2.0 * k, at.y - 2.0 * k),
                        width: 4.0 * k,
                        height: 4.0 * k,
                        angle: 0.0,
                    })
                } else {
                    None
                };
                if let Some(shape) = mark {
                    out.push(Item {
                        shape,
                        text: None,
                        ..it.clone()
                    });
                }
            }
            let label = (seized_core::boxes::is_device_box(f)
                || seized_core::topology::is_routing_point(f)
                || seized_core::topology::is_path(f)
                || seized_core::topology::is_topology_function(f)
                // ADR-0111: a placed wire harness or cable unit definition.
                || (seized_core::harness::definition_kind(f).is_some()
                    && seized_core::component::SymbolRef::of(f).is_none()))
            .then(|| {
                let dt = seized_core::device_tag::shown(doc, f, &derived.completion);
                box_label(&it, f, dt, k)
            })
            .flatten();
            // GED-072: a placement with its part's macro shows that instead of its outline.
            let drawn = seized_core::panel_layout::drawn(f);
            // CAB-003: a cable definition line's or shield's cross-references below its
            // start.
            let xref = seized_core::cable::line_of(f).and_then(|(a, _)| {
                let text = seized_core::derived::value(&derived, f, seized_core::xref::KEY, 0)?
                    .as_text()?
                    .to_string();
                let layer = layers
                    .get(l::CROSS_REFERENCE_TEXTS)
                    .unwrap_or(layers.of_element(f));
                let at = Point::new(a.x, a.y - 1.0);
                Some(Item {
                    shape: Shape::Point { at },
                    format: Format::of(f, layer),
                    text: Some(TextLook {
                        lines: text.lines().map(str::to_string).collect(),
                        at,
                        size: layer.font_size,
                        font: 1,
                        bold: false,
                        italic: false,
                        underline: false,
                        alignment: Alignment::UpperLeft,
                        angle: 0.0,
                        row_spacing: layer.row_spacing,
                        text_box: seized_core::layers::TextBox::None,
                        align_box: None,
                    }),
                    dim: None,
                    image: None,
                    qr: None,
                    link: None,
                    layer: layer.id,
                    placed: None,
                    ..it.clone()
                })
            });
            // CAB-006: a cable definition line or shield: its DT (a shield's name after it)
            // above its start.
            let label = label.or_else(|| {
                let (at, alignment, angle) = seized_core::cable::label_place(f)?;
                let mut text = seized_core::device_tag::shown(doc, f, &derived.completion);
                let name = seized_core::cable::shield_name(f);
                if !name.is_empty() {
                    text = format!("{text} {name}").trim().to_string();
                }
                let layer = layers
                    .get(l::DEVICE_TAG_TEXTS)
                    .unwrap_or(layers.of_element(f));
                (!text.is_empty()).then(|| Item {
                    shape: Shape::Point { at },
                    format: Format::of(f, layer),
                    text: Some(TextLook {
                        lines: vec![text],
                        at,
                        size: layer.font_size * k,
                        font: 1,
                        bold: false,
                        italic: false,
                        underline: false,
                        alignment,
                        angle,
                        row_spacing: layer.row_spacing,
                        text_box: seized_core::layers::TextBox::None,
                        align_box: None,
                    }),
                    dim: None,
                    image: None,
                    qr: None,
                    link: None,
                    layer: layer.id,
                    placed: None,
                    ..it.clone()
                })
            });
            // DEV-019: a component whose symbol is missing (a macro's library the project
            // lacks) shows a red X where it stands.
            if seized_core::component::SymbolRef::of(f).is_some()
                && let Some(at) = seized_core::component::insertion_point(f)
            {
                let mut red = Format::of(f, layers.of_element(f));
                red.color = MISSING_SYMBOL_COLOR;
                for (a, b) in [
                    (Point::new(-2.5, -2.5), Point::new(2.5, 2.5)),
                    (Point::new(-2.5, 2.5), Point::new(2.5, -2.5)),
                ] {
                    out.push(Item {
                        shape: Shape::Line {
                            a: Point::new(at.x + a.x, at.y + a.y),
                            b: Point::new(at.x + b.x, at.y + b.y),
                        },
                        format: red.clone(),
                        text: None,
                        placed: None,
                        ..it.clone()
                    });
                }
            }
            let mut it = it;
            if let Some(hull) = seized_core::cable::conduit_outline(f) {
                it.shape = hull;
            }
            match drawn {
                None => out.push(it),
                Some((v, angle)) => {
                    let text_layer = layers
                        .get(l::SYMBOL_GRAPHIC)
                        .unwrap_or(layers.of_element(f));
                    out.extend(v.labels.into_iter().map(|text| Item {
                        shape: Shape::Point { at: text.at },
                        format: it.format.clone(),
                        text: Some(TextLook {
                            lines: vec![text.text],
                            at: text.at,
                            size: text.size,
                            font: 1,
                            bold: false,
                            italic: false,
                            underline: false,
                            alignment: Alignment::from_code(text.align),
                            angle,
                            row_spacing: text_layer.row_spacing,
                            text_box: seized_core::layers::TextBox::None,
                            align_box: None,
                        }),
                        ..it.clone()
                    }));
                    out.extend(v.shapes.into_iter().map(|shape| Item {
                        shape,
                        ..it.clone()
                    }));
                }
            }
            out.extend(label);
            out.extend(xref);
            // GED-080: a placement's or panel's property arrangement, turned with it.
            if let (Some((angle, frame)), Some(a)) = (
                seized_core::panel_layout::text_frame(f),
                seized_core::component::arrangements(doc, f),
            ) {
                let layer = layers.of_element(f);
                let mut texts = Vec::new();
                placed_texts(
                    &derived,
                    o,
                    f,
                    Point::ORIGIN,
                    (None, None),
                    &a.shown.properties,
                    |p| Some(p.slot),
                    |p| match p.property.as_str() {
                        seized_core::report_panel::LEGEND_ITEM_KEY => l::DEVICE_TAG_TEXTS,
                        key => property_layer(key),
                    },
                    layers,
                    layer,
                    |text, at, align, angle, id| {
                        let layer = layers.get(id).unwrap_or(layer);
                        text_item_on(f, layer, text, at, align, angle)
                    },
                    &mut texts,
                );
                out.extend(texts.into_iter().map(|mut t| {
                    t.shape = t.shape.transform(&frame);
                    if let Some(look) = t.text.as_mut() {
                        look.at = frame.apply(look.at);
                        look.angle += angle;
                    }
                    t
                }));
            }
            continue;
        };
        let definition_point =
            f.class == seized_core::definition_point::CLASS || seized_core::potential::is(f);
        let graphic = layers
            .get(if definition_point {
                l::DEFINITION_POINTS
            } else {
                l::SYMBOL_GRAPHIC
            })
            .unwrap_or(layers.of_element(f));
        // DEV-037: graphical and external components in their own colours; MAC-029: those of
        // switched-off project options lighter.
        let faded = faded_color(o.settings)
            .filter(|_| seized_core::options::Hidden::of(doc).hides(doc, f))
            .map(i64::from);
        let own_color = faded
            .or(match seized_core::function::Function(f).representation() {
                seized_core::function::Representation::Graphical => {
                    Some(o.settings.int("user.display.graphical_color"))
                }
                seized_core::function::Representation::External => {
                    Some(o.settings.int("user.display.external_color"))
                }
                _ => None,
            })
            .map(|c| c.clamp(0, 255) as u8);
        let colored = |mut fm: Format| {
            if let Some(c) = own_color {
                fm.color = c;
            }
            fm
        };
        // CAB-043: a topology symbol for pages of 1:50 has lines and texts 50 times as large.
        let k = symbol.topology.unwrap_or(1.0);
        let mut format = colored(Format::of(f, graphic));
        format.thickness *= k;
        let text_item = |lines: String, at: Point, align: i64, angle: f64, layer_id: i64| {
            let layer = layers.get(layer_id).unwrap_or(graphic);
            let mut item = text_item_on(f, layer, lines, at, align, angle);
            if let Some(look) = item.text.as_mut() {
                look.size *= k;
            }
            Item {
                format: colored(item.format.clone()),
                ..item
            }
        };
        for shape in v.shapes {
            out.push(Item {
                shape,
                format: format.clone(),
                text: None,
                ..it.clone()
            });
        }
        for label in v.labels {
            let mut t = text_item(label.text, label.at, label.align, 0.0, l::SYMBOL_GRAPHIC);
            if let Some(look) = t.text.as_mut() {
                look.size = label.size;
            }
            out.push(t);
        }
        // FLU-003: a definition point's conductor count (`3+PE`), a slash across the line
        // with the count beside it, whether or not its arrangement places the property.
        if f.class == seized_core::definition_point::CLASS {
            let count = f
                .text(seized_core::connection_data::NUMBER_OF_FUNCTIONS_KEY)
                .trim();
            if let Some(at) = seized_core::definition_point::insertion_point(f)
                && !count.is_empty()
            {
                use seized_core::format::Choice;
                out.push(Item {
                    shape: Shape::Line {
                        a: Point::new(at.x - 1.5, at.y - 1.5),
                        b: Point::new(at.x + 1.5, at.y + 1.5),
                    },
                    format: format.clone(),
                    text: None,
                    ..it.clone()
                });
                out.push(text_item(
                    count.to_string(),
                    Point::new(at.x + 2.0, at.y + 2.0),
                    seized_core::text::Alignment::LowerLeft.code(),
                    0.0,
                    l::CONNECTION_TEXTS,
                ));
            }
        }
        let mapping = seized_core::component::point_mapping(
            seized_core::function::Function(f),
            v.points.len(),
        );
        // DEV-040: the component's arrangement says which properties show, where and how.
        let origin = seized_core::component::insertion_point(f).unwrap_or_default();
        let props = seized_core::component::arrangements(doc, f)
            .map(|a| a.shown.properties)
            .unwrap_or_default();
        let (auto_x, auto_y) = seized_core::plot_frame::auto_coordinates(doc, page_obj);
        let rotated = o
            .settings
            .bool(seized_core::symbol::ROTATED_DESIGNATIONS_SETTING);
        // GED-048, MD-020: designations in their rotated placement when the project says so.
        let props: Vec<seized_core::arrangement::PlacedProperty> = props
            .into_iter()
            .map(|mut p| {
                if let Some(r) = p
                    .rotated
                    .filter(|_| rotated && p.property == seized_core::symbol::POINT_DESIGNATION)
                {
                    p.at = r.at;
                    p.align = r.align;
                    p.angle = r.angle;
                }
                p
            })
            .collect();
        let layer_of = |p: &seized_core::arrangement::PlacedProperty| match p.property.as_str() {
            _ if definition_point => l::CONNECTION_TEXTS,
            key => property_layer(key),
        };
        placed_texts(
            &derived,
            o,
            f,
            origin,
            (auto_x, auto_y),
            &props,
            |p| seized_core::component::stored_slot(&mapping, &p.property, p.slot),
            layer_of,
            layers,
            graphic,
            text_item,
            &mut out,
        );
        // EDT-007: a main function's contact image.
        if let Some(ci) = seized_core::contact_image::of(doc, f)
            && let Some(anchor) = seized_core::contact_image::anchor(doc, page_obj, f, &ci)
        {
            let layer = layers.get(l::CROSS_REFERENCE_TEXTS).unwrap_or(graphic);
            let project = seized_core::contact_image::Project::from_settings(o.settings);
            let entries = seized_core::contact_image::entries(
                doc,
                f,
                &derived.completion,
                &derived.xref,
                &derived.pages,
            );
            let options = project.options(&ci);
            // EDT-012: an embedded form the project holds, else the default image.
            let image = match seized_core::form::project_copy(doc, &options.embedded_form) {
                Some(form) => seized_core::contact_image::embedded(&derived, f, &entries, &form),
                None => {
                    let own = seized_core::xref::location(
                        doc,
                        f,
                        None,
                        &derived.pages,
                        &derived.xref.format,
                    );
                    seized_core::contact_image::layout(
                        &entries,
                        options,
                        &project,
                        &own,
                        &seized_core::contact_image::PartLines::of(doc, f),
                        layer.font_size,
                    )
                }
            };
            let at = |p: Point| Point::new(anchor.x + p.x, anchor.y + p.y);
            let first = out.len();
            for t in image.texts {
                let mut item = text_item(t.text, at(t.at), t.align, t.angle, layer.id);
                if let Some(look) = item.text.as_mut() {
                    look.size = t.size.unwrap_or(image.size);
                    look.underline = t.underline;
                }
                item.jump = t.target;
                out.push(item);
            }
            let t = seized_geom::Transform::translate(anchor);
            for shape in image.shapes {
                out.push(Item {
                    shape: shape.transform(&t),
                    format: colored(Format::of(f, layer)),
                    text: None,
                    layer: layer.id,
                    placed: None,
                    ..it.clone()
                });
            }
            let line_format = colored(Format::of(f, layer));
            for (a, b) in image.lines {
                out.push(Item {
                    shape: Shape::Line { a: at(a), b: at(b) },
                    format: line_format.clone(),
                    text: None,
                    layer: layer.id,
                    placed: None,
                    ..it.clone()
                });
            }
            // Entries as their symbols, at half size: the contact image variant if they have
            // one.
            for (id, p) in image.symbols {
                let Some(shapes) = doc.get(id).and_then(|e| {
                    let r = seized_core::component::SymbolRef::of(e)?;
                    let s = seized_core::component::symbol(doc, &r.library, r.number)?;
                    let v = s
                        .variants
                        .get(&seized_core::symbol::VariantName::ContactImage)
                        .or_else(|| s.variants.get(&seized_core::symbol::VariantName::A))?;
                    let t = seized_geom::Transform::scale(0.5, Point::new(0.0, 0.0))
                        .then(seized_geom::Transform::translate(at(p)));
                    Some(v.transformed(&t, (false, false)).shapes)
                }) else {
                    continue;
                };
                for shape in shapes {
                    out.push(Item {
                        shape,
                        format: line_format.clone(),
                        text: None,
                        layer: layer.id,
                        placed: None,
                        ..it.clone()
                    });
                }
            }
            for part in &mut out[first..] {
                part.apart = true;
            }
        }
    }
    *items = out;
}

/// Places docked texts by their main texts (GED-031): a text docked to a main text shown
/// on the page sits by it, with its angle and alignment; its insertion point (shape) is
/// where it is drawn, for hits and snapping. Docked to a docked text, it follows that one.
fn dock_texts(doc: &Document, items: &mut [Item]) {
    use seized_core::text;
    let index: std::collections::HashMap<ObjectId, usize> =
        items.iter().enumerate().map(|(k, it)| (it.id, k)).collect();
    let docked: Vec<(usize, usize)> = items
        .iter()
        .enumerate()
        .filter_map(|(k, it)| {
            it.text.as_ref()?;
            let main = text::docked_to(doc.get(it.id)?)?;
            let m = *index.get(&main)?;
            (items[m].text.is_some() && m != k).then_some((k, m))
        })
        .collect();
    // Chains settle in as many rounds as they are long; a cycle stops after a few.
    for _ in 0..docked.len().min(8) {
        for &(k, m) in &docked {
            let main = items[m].text.clone().expect("a text");
            let Some(o) = doc.get(items[k].id) else {
                continue;
            };
            let it = &mut items[k];
            if let Some(look) = it.text.as_mut() {
                text::place_docked(look, o, &main);
                it.shape = Shape::Point { at: look.at };
            }
        }
    }
}

/// A page's plot frame as drawn (ADR-0014): sheet, designations and title block texts.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameView {
    pub frame: std::rc::Rc<PlotFrame>,
    /// The page scale 1:n: the frame grows with it (GED-004).
    pub scale: f64,
    /// The sheet in mm at the page scale.
    pub size_mm: (f64, f64),
    pub columns: Vec<String>,
    pub rows: Vec<String>,
    /// Where the column and row designations stand (MD-037), mm at 1:1.
    pub path_texts: seized_core::plot_frame::PathTexts,
    /// Title block texts: lower-left corner and height (mm at 1:1), text.
    pub fields: Vec<(Point, f64, String)>,
    /// Not drawn: what stands on the page is shown by itself.
    pub hidden: bool,
}

/// The frame of page `p`. Title block fields show properties as they are displayed now
/// (like special texts, GED-009), captions through `tr`; `sheet` is the page's number and
/// the page count.
pub fn frame_view(
    doc: &Document,
    p: &PageRef<'_>,
    st: &PageStructure,
    project: Option<ObjectId>,
    fmt: &DisplayFormat,
    sheet: Option<(usize, usize)>,
    tr: &dyn Fn(&str) -> String,
) -> FrameView {
    let frame = seized_core::plot_frame::of(doc, p.0);
    let (first, suffix) = seized_core::plot_frame::stored(doc, p.0);
    let project = project.and_then(|id| doc.get(id));
    let segment = frame
        .fields
        .iter()
        .any(|f| matches!(f.source, Source::Segment(_)))
        .then(|| seized_core::segment_graphics::segment_of_page(doc, p.0.id))
        .flatten();
    let value = |o: Option<&seized_core::object::Object>, key: &str| {
        o.and_then(|o| o.get(key))
            .map(|v| v.display(fmt))
            .unwrap_or_default()
    };
    let fields = frame
        .fields
        .iter()
        .map(|f| {
            let text = match &f.source {
                Source::Caption(c) => tr(c),
                // HDOC-002: a nailboard's page shows its document's General info.
                Source::Page(k) => seized_core::harness_board::page_value(doc, p.0, k)
                    .map(|v| v.display(fmt))
                    .unwrap_or_default(),
                Source::Project(k) => value(project, k),
                Source::Segment(k) => segment
                    .and_then(|s| {
                        let settings = seized_core::settings::Settings::default();
                        let mut c = seized_core::derived::Context::new(doc, &settings, fmt.clone());
                        c.pages = st.clone();
                        seized_core::derived::value(&c, s, k, 0)
                    })
                    .map(|v| v.display(fmt))
                    .unwrap_or_default(),
                Source::FullName => p.full_name(st),
                Source::Sheet => sheet
                    .map(|(n, of)| format!("{n} / {of}"))
                    .unwrap_or_default(),
            };
            (f.at, f.height, text)
        })
        .collect();
    FrameView {
        path_texts: frame.path_text_points(),
        columns: frame.column_designations(first, &suffix),
        rows: frame.row_designations(),
        frame,
        scale: p.scale(),
        size_mm: p.sheet_mm(doc),
        fields,
        hidden: false,
    }
}

/// The texts of placed properties `props` of `f` around `origin` (DEV-040, DEV-054..056;
/// ADR-0103: components and placeholder objects alike): each value as shown, on the layer
/// `layer_of` names, positioned, docked and boxed, with leader lines, QR codes and images.
/// `slot_of` gives the stored slot of a placed property, none when there is nothing to show.
#[allow(clippy::too_many_arguments)]
fn placed_texts(
    derived: &seized_core::derived::Context<'_>,
    o: &SceneOptions<'_>,
    f: &seized_core::object::Object,
    origin: Point,
    (auto_x, auto_y): (Option<f64>, Option<f64>),
    props: &[seized_core::arrangement::PlacedProperty],
    slot_of: impl Fn(&seized_core::arrangement::PlacedProperty) -> Option<u16>,
    layer_of: impl Fn(&seized_core::arrangement::PlacedProperty) -> i64,
    layers: &seized_core::layers::Layers,
    graphic: &seized_core::layers::Layer,
    text_item: impl Fn(String, Point, i64, f64, i64) -> Item,
    out: &mut Vec<Item>,
) {
    use seized_core::format::Choice;
    use seized_core::text::TextLook;
    let mut entries: Vec<(Item, bool, String)> = Vec::with_capacity(props.len());
    for (index, p) in props.iter().enumerate() {
        let slot = slot_of(p);
        // Any property as text, derived ones (the displayed DT, block properties) as
        // computed: numbers and quantities too (DEV-055); a symbol point shows the
        // function point's it stands for (FUN-009).
        // GED-055: a date in the property's own patterns, else the project's.
        let value = slot
            .and_then(|slot| seized_core::derived::value(derived, f, &p.property, slot))
            .map(|v| match v {
                seized_core::value::Value::DateTime(t)
                    if !p.date_format.is_empty() || !p.time_format.is_empty() =>
                {
                    p.date_time(o.settings).date_time(t)
                }
                // DEV-054: a multilingual value in the property's languages.
                seized_core::value::Value::MlText(ml) => seized_core::translation::shown_in(
                    o.languages,
                    &ml,
                    &p.language,
                    p.languages_horizontal,
                ),
                v => v.display(o.display),
            })
            .unwrap_or_default();
        let layer_id = layer_of(p);
        let value = p.shown(&value);
        // UI-047: in a macro project block properties and cross-references show as set.
        let value = seized_core::macro_box::shown(
            o.settings,
            seized_core::props::PropertyRegistry::shared(),
            &p.property,
            value,
        );
        // DEV-056: automatic path coordinates replace the base point's.
        let x = match (p.auto_x, auto_x) {
            (true, Some(x)) => x,
            _ => origin.x,
        } + p.at.x;
        let y = match (p.auto_y, auto_y) {
            (true, Some(y)) => y,
            _ => origin.y,
        } + p.at.y;
        let mut t = text_item(String::new(), Point::new(x, y), p.align, p.angle, layer_id);
        // GED-045: a value that is a hyperlink is placed as one.
        t.link = seized_core::text::link_in_value(&value);
        let layer = layers.get(layer_id).unwrap_or(graphic);
        if let Some(look) = t.text.as_mut() {
            look.size = p.size.unwrap_or(look.size);
            // DEV-054: row spacing, text box and alignment box.
            look.row_spacing = p.row_spacing.unwrap_or(layer.row_spacing);
            look.text_box = p
                .text_box
                .map_or(layer.text_box, seized_core::layers::TextBox::from_code);
            look.lines = match &p.align_box {
                Some(r) => r.layout(&value, look.size),
                None => value.split('\n').map(str::to_string).collect(),
            };
            look.align_box = p.align_box.map(|r| (r.width, r.height));
        }
        t.placed = slot.map(|slot| PlacedRef {
            property: p.property.clone(),
            slot,
            index,
        });
        let show = p.visible && !value.is_empty() && slot.is_some();
        entries.push((t, show, value));
    }
    let shown: Vec<bool> = entries.iter().map(|(_, s, _)| *s).collect();
    let mut looks: Vec<TextLook> = entries
        .iter()
        .map(|(t, _, _)| t.text.clone().expect("a text item"))
        .collect();
    seized_core::arrangement::dock(props, &mut looks, &shown);
    for (((mut t, show, value), look), p) in entries.into_iter().zip(looks).zip(props) {
        if show {
            if p.leader {
                // DEV-054: the leader line belongs to the component, not to the text.
                let (a, b) = seized_core::arrangement::leader(&look, origin);
                out.push(Item {
                    shape: Shape::Line { a, b },
                    text: None,
                    placed: None,
                    ..t.clone()
                });
            }
            // DEV-054, GED-055: a QR code of the value or the image it names, in the
            // alignment box; without a box there is nothing to show it in.
            match p.display() {
                seized_core::form::Display::Qr | seized_core::form::Display::Image => {
                    if look.align_box.is_some_and(|(w, h)| w > 0.0 && h > 0.0) {
                        let content = value;
                        let frame = Shape::polyline(look.corners().to_vec(), true);
                        let qr = p.display() == seized_core::form::Display::Qr;
                        out.push(Item {
                            shape: frame,
                            text: None,
                            qr: qr.then(|| content.clone()),
                            image: (!qr).then_some(content),
                            ..t
                        });
                    }
                }
                _ => {
                    t.shape = Shape::Point { at: look.at };
                    t.text = Some(look);
                    out.push(t);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::color::{Background, rgb};

    #[test]
    fn topology_colours_are_dark_red_orange_and_pink() {
        // CAB-041, CAB-045: the default graphic conventions, by palette index.
        let on_white = |index| rgb(index, Background::White);
        let [r, g, b] = on_white(PATH_COLOR);
        assert!((100..=160).contains(&r) && g < 50 && b < 50, "dark red");
        let [r, g, b] = on_white(UNROUTED_COLOR);
        assert!(r > 200 && (80..=170).contains(&g) && b < 50, "orange");
        let [r, g, b] = on_white(ROUTED_COLOR);
        assert!(r > 180 && b > 100 && r > b && b > g, "pink");
    }

    #[test]
    fn topology_marks_and_symbols_keep_their_size_on_paper() {
        // CAB-043, ADR-0265: at 1:50 a page is 50 times as large, and so are its marks, its
        // symbols and their device tags.
        use seized_core::props::class;
        use seized_core::value::{Lang, Value};
        use seized_core::{function, topology};
        const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
        let settings = seized_core::settings::Settings::new(
            seized_core::settings::SettingsRegistry::standard(),
        );
        let languages = seized_core::translation::Display::single(Lang::new("en"));
        let display = DisplayFormat::new(Lang::new("en"), Lang::new("en"));
        let drawn = |scale: f64| {
            let root = seized_core::object::Object::new(class::PROJECT);
            let mut page = seized_core::object::Object::new(class::PAGE);
            page.parent = Some(root.id);
            page.props
                .insert_raw("page_type", 0, Value::Text("topology".into()));
            page.props.insert_raw("scale", 0, Value::Dec(scale));
            let (root, page_id, mut doc) = (root.clone(), page.id, Document::new());
            let root_id = root.id;
            let c = seized_core::device_tag::Completion::default();
            let apply = |doc: &mut Document, changes: Vec<seized_core::command::Change>| {
                for ch in &changes {
                    match ch {
                        seized_core::command::Change::Insert(o) => {
                            doc.insert(o.clone());
                        }
                        other => panic!("{other:?}"),
                    }
                }
            };
            apply(
                &mut doc,
                vec![
                    seized_core::command::Change::Insert(root),
                    seized_core::command::Change::Insert(page),
                ],
            );
            let tag = [(seized_core::identifier::Block::Device, "K1".to_string())];
            let (k, ch) = function::create(&doc, root_id, COIL, &tag, &c).unwrap();
            apply(&mut doc, ch);
            let at = Point::new(0.0, 0.0);
            let (t, ch) = topology::new_topology_function(&doc, page_id, k, at, &c).unwrap();
            apply(&mut doc, ch);
            let (p, ch) = topology::new_routing_point(&doc, page_id, at, false, &tag, &c).unwrap();
            apply(&mut doc, ch);
            let content = content_of(
                &doc,
                page_id,
                &SceneOptions {
                    settings: &settings,
                    languages: &languages,
                    project: Some(root_id),
                    display: &display,
                    show_invisible: false,
                    hidden_color: None,
                    empty_text: None,
                    edit_background: false,
                },
            )
            .unwrap();
            let of = |id| content.items.iter().filter(move |i| i.id == id);
            let text = |id| {
                of(id)
                    .filter_map(|i| i.text.as_ref())
                    .find(|x| x.lines.iter().any(|l| l.contains("K1")))
                    .expect("the device tag")
                    .size
            };
            let frame = of(t).map(|i| i.shape.bounds().width()).fold(0.0, f64::max);
            let circle = of(p).map(|i| i.shape.bounds().width()).fold(0.0, f64::max);
            [frame, circle, text(t), text(p)]
        };
        let (one, fifty) = (drawn(1.0), drawn(50.0));
        for (a, b) in one.into_iter().zip(fifty) {
            assert!(a > 0.0 && (b - 50.0 * a).abs() < 1e-6, "{one:?} {fifty:?}");
        }
    }
}
