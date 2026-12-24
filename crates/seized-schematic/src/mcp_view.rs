//! Visual feedback for agents (MCP-006, ADR-0198): a page or a region of it rendered to a
//! PNG image by the shared output paint code, its devices, texts, graphics and connections
//! boxed and numbered, the numbers mapped to object ids; moving elements; pointing the
//! user's view at a page and at objects there.

use std::collections::BTreeMap;

use seized_core::object::ObjectId;
use seized_geom::{Point, Rect, Transform};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// The widest image an agent gets, in pixels: large enough for a region of an A0 page to be
/// read, small enough to stay a reasonable message.
pub const MAX_WIDTH: u32 = 4000;
/// The width the whole page is rendered at to cut a region out of it.
const MAX_FULL_WIDTH: u32 = 12_000;

/// The colour devices are boxed and numbered in.
const MARK: [u8; 4] = [200, 0, 160, 255];

/// Digits 0–9, 3 × 5 pixels each, a row per byte's low three bits: drawn without fonts, so
/// the overlay is the same on every machine.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// An RGBA image being marked up.
pub(crate) struct Canvas {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

impl Canvas {
    fn put(&mut self, x: i64, y: i64, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= i64::from(self.w) || y >= i64::from(self.h) {
            return;
        }
        let i = ((y as usize) * self.w as usize + x as usize) * 4;
        self.rgba[i..i + 4].copy_from_slice(&c);
    }

    fn fill(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, c: [u8; 4]) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, c);
            }
        }
    }

    /// A two-pixel outline.
    pub fn frame(&mut self, x0: i64, y0: i64, x1: i64, y1: i64) {
        self.fill(x0, y0, x1, y0 + 2, MARK);
        self.fill(x0, y1 - 2, x1, y1, MARK);
        self.fill(x0, y0, x0 + 2, y1, MARK);
        self.fill(x1 - 2, y0, x1, y1, MARK);
    }

    /// Number `n` on a white tag at the top left corner `(x, y)`, digits twice their size.
    pub fn label(&mut self, x: i64, y: i64, n: usize) {
        let text = n.to_string();
        let width = text.len() as i64 * 8 + 2;
        self.fill(x, y, x + width, y + 12, [255, 255, 255, 255]);
        for (k, d) in text.bytes().enumerate() {
            let glyph = DIGITS[usize::from(d - b'0')];
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..3 {
                    if bits & (4 >> col) != 0 {
                        let (px, py) = (x + 2 + k as i64 * 8 + col * 2, y + 1 + row as i64 * 2);
                        self.fill(px, py, px + 2, py + 2, MARK);
                    }
                }
            }
        }
    }

    /// Cuts out `(x, y, w, h)`, clipped to the image.
    pub fn crop(self, x: u32, y: u32, w: u32, h: u32) -> Canvas {
        let (x, y) = (x.min(self.w), y.min(self.h));
        let (w, h) = (w.min(self.w - x).max(1), h.min(self.h - y).max(1));
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let start = ((row * self.w + x) * 4) as usize;
            rgba.extend_from_slice(&self.rgba[start..start + (w * 4) as usize]);
        }
        Canvas { rgba, w, h }
    }

    pub fn png(self) -> Result<Vec<u8>, String> {
        let img = image::RgbaImage::from_raw(self.w, self.h, self.rgba)
            .ok_or("the image has the wrong size")?;
        seized_io::raster3d::png(&img)
    }
}

/// What can be numbered on a page, by the name agents ask for it and get it under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Device,
    Text,
    Graphic,
    Connection,
}

impl Kind {
    const ALL: [Kind; 4] = [Kind::Device, Kind::Text, Kind::Graphic, Kind::Connection];

    fn key(self) -> &'static str {
        match self {
            Kind::Device => "devices",
            Kind::Text => "texts",
            Kind::Graphic => "graphics",
            Kind::Connection => "connections",
        }
    }

    /// The kinds an argument names; only the devices when it is not given.
    fn asked(v: &J) -> Result<Vec<Kind>, String> {
        let Some(names) = v.as_array() else {
            return Ok(vec![Kind::Device]);
        };
        names
            .iter()
            .map(|n| {
                Kind::ALL
                    .into_iter()
                    .find(|k| n == k.key())
                    .ok_or_else(|| format!("{n} is nothing that can be numbered"))
            })
            .collect()
    }
}

/// Something numbered on a page: what is told of it, and where it is, in page mm.
struct Mark {
    kind: Kind,
    about: J,
    /// Its box; a connection's is around its longest line.
    at: Rect,
    line: Option<(Point, Point)>,
}

/// A region of a page in mm (lower left corner, size), from the tool's arguments.
fn region(v: &J) -> Result<Option<Rect>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let n = |k: &str| {
        v[k].as_f64()
            .ok_or_else(|| format!("region.{k} is missing"))
    };
    let (x, y, w, h) = (n("x")?, n("y")?, n("width")?, n("height")?);
    if w <= 0.0 || h <= 0.0 {
        return Err("The region needs a width and a height".into());
    }
    Ok(Some(Rect::from_corners(
        Point::new(x, y),
        Point::new(x + w, y + h),
    )))
}

fn region_input(description: &str) -> J {
    json!({
        "type": "object",
        "description": description,
        "properties": {"x": {"type": "number"}, "y": {"type": "number"}, "width": {"type": "number"}, "height": {"type": "number"}},
        "required": ["x", "y", "width", "height"]
    })
}

pub fn render_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "page": {"type": "string"},
            "width": {"type": "integer", "minimum": 100, "maximum": MAX_WIDTH, "description": "Pixels; 1200 when not given"},
            "region": region_input("Only this part of the page, mm: x, y (lower left, y up), width, height"),
            "identifiers": {"type": "array", "items": {"enum": Kind::ALL.map(Kind::key)}, "uniqueItems": true, "description": "What to box and number; only the devices when not given, nothing when empty"}
        },
        "required": ["page"]
    })
}

impl AppState {
    /// What of the kinds `kinds` prepared page `p` shows, in the order one reads the page.
    fn marks(
        &mut self,
        p: &crate::output_ui::Prepared,
        page: ObjectId,
        kinds: &[Kind],
    ) -> Result<Vec<Mark>, String> {
        // A device's box is around its symbol and texts; its contact image is drawn
        // elsewhere on the page and stays out.
        let mut boxes: BTreeMap<(Kind, ObjectId), Rect> = BTreeMap::new();
        let drawn = self.page_extents(p)?;
        let x = self.session().ok_or("No project is open")?;
        for (it, r) in drawn.into_iter().filter(|(it, _)| !it.apart) {
            // The frame, and lines drawn for the page itself, are no objects on it.
            let Some(o) = x.doc.get(it.id).filter(|_| it.id != page) else {
                continue;
            };
            let kind = if o.class == seized_core::function::CLASS {
                Kind::Device
            } else if it.text.is_some() {
                Kind::Text
            } else {
                Kind::Graphic
            };
            if kinds.contains(&kind) {
                boxes
                    .entry((kind, it.id))
                    .and_modify(|b| *b = b.union(r))
                    .or_insert(r);
            }
        }
        let mut marks: Vec<Mark> = boxes
            .into_iter()
            .map(|((kind, id), at)| Mark {
                kind,
                about: match kind {
                    Kind::Text => json!({
                        "id": id.0.to_string(),
                        "text": p.content.items.iter().find(|it| it.id == id)
                            .and_then(|it| it.text.as_ref()).map(|t| t.lines.join("\n")),
                    }),
                    _ => crate::mcp_build::named(self, id),
                },
                at,
                line: None,
            })
            .collect();
        if kinds.contains(&Kind::Connection) {
            for (id, a, b) in crate::mcp_build::connection_lines(x, page) {
                marks.push(Mark {
                    kind: Kind::Connection,
                    about: crate::mcp_build::connection_json(self, id),
                    at: Rect::from_corners(a, b),
                    line: Some((a, b)),
                });
            }
        }
        marks.sort_by(|a, b| {
            (b.at.max.y.total_cmp(&a.at.max.y)).then(a.at.min.x.total_cmp(&b.at.min.x))
        });
        Ok(marks)
    }

    /// Page `page` as a PNG image `width` pixels wide (MCP-006), only `region` of it when one
    /// is given, what `kinds` names boxed and numbered; with what the numbers stand for and
    /// how pixels map to millimetres.
    pub fn page_image(
        &mut self,
        page: ObjectId,
        width: u32,
        region: Option<Rect>,
        kinds: &[Kind],
    ) -> Result<(Vec<u8>, J), String> {
        let mut prepared = self.prepare_output(&[page], false)?;
        let p = prepared.pop().ok_or("The page is gone")?;
        let (w_mm, h_mm) = p.frame.size_mm;
        let full = match region {
            None => width,
            Some(r) => {
                let w = (f64::from(width) * w_mm / r.width()).round();
                if w > f64::from(MAX_FULL_WIDTH) {
                    return Err(format!(
                        "The region is too small for {width} pixels; ask for fewer pixels or a larger region"
                    ));
                }
                w as u32
            }
        };
        let (rgba, w, h) = self.page_rgba(&p, full)?;
        let k = f64::from(w) / w_mm;
        let to_px = |pt: Point| (pt.x * k, f64::from(h) - pt.y * k);
        let marks = self.marks(&p, page, kinds)?;
        let mut canvas = Canvas { rgba, w, h };
        let (ox, oy) = match region {
            None => (0.0, 0.0),
            Some(r) => to_px(Point::new(r.min.x, r.max.y)),
        };
        let mut told: BTreeMap<Kind, Vec<J>> = kinds.iter().map(|k| (*k, Vec::new())).collect();
        let shown = marks
            .into_iter()
            .filter(|m| region.is_none_or(|g| g.intersects(m.at)));
        for (n, m) in shown.enumerate() {
            let n = n + 1;
            let mut about = m.about;
            about["n"] = json!(n);
            if let Some((a, b)) = m.line {
                let (x, y) = to_px(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
                canvas.label(x as i64 + 2, y as i64 - 6, n);
                about["line_mm"] = json!([a.x, a.y, b.x, b.y]);
                about["at_px"] = json!([x - ox, y - oy]);
            } else {
                let (x0, y0) = to_px(Point::new(m.at.min.x, m.at.max.y));
                let (x1, y1) = to_px(Point::new(m.at.max.x, m.at.min.y));
                let (x0, y0, x1, y1) = (
                    x0.floor() - 3.0,
                    y0.floor() - 3.0,
                    x1.ceil() + 3.0,
                    y1.ceil() + 3.0,
                );
                canvas.frame(x0 as i64, y0 as i64, x1 as i64, y1 as i64);
                canvas.label(x0 as i64, y0 as i64 - 12, n);
                about["box_px"] = json!([x0 - ox, y0 - oy, x1 - ox, y1 - oy]);
                about["box_mm"] = json!([m.at.min.x, m.at.min.y, m.at.max.x, m.at.max.y]);
            }
            told.entry(m.kind).or_default().push(about);
        }
        let canvas = match region {
            None => canvas,
            Some(r) => {
                let (x1, y1) = to_px(Point::new(r.max.x, r.min.y));
                canvas.crop(
                    ox.max(0.0) as u32,
                    oy.max(0.0) as u32,
                    (x1 - ox).round() as u32,
                    (y1 - oy).round() as u32,
                )
            }
        };
        let (iw, ih) = (canvas.w, canvas.h);
        let png = canvas.png()?;
        let origin = region.map_or(Point::new(0.0, h_mm), |r| Point::new(r.min.x, r.max.y));
        let mut meta = json!({
            "page": page.0.to_string(),
            "width": iw,
            "height": ih,
            "px_per_mm": k,
            "top_left_mm": [origin.x, origin.y],
        });
        for (kind, list) in told {
            meta[kind.key()] = J::Array(list);
        }
        Ok((png, meta))
    }

    /// Moves elements `ids`, all on one page, by `d` mm as Move in the editor does.
    pub fn move_elements(&mut self, ids: &[ObjectId], d: Point) -> Result<(), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let page = ids
            .first()
            .and_then(|id| doc.get(*id))
            .and_then(|o| o.parent)
            .ok_or("The first object is gone")?;
        if ids
            .iter()
            .any(|id| doc.get(*id).and_then(|o| o.parent) != Some(page))
        {
            return Err("The objects are not all on one page".into());
        }
        self.element_selection.page = Some(page);
        self.element_selection.ids = ids.iter().copied().collect();
        self.transform_elements(page, &Transform::translate(d), false)
    }

    /// Shows page `page` in the user's editor, zoomed to `region` or else to `ids`, and
    /// highlights `ids` there for a while (MCP-006: the agent points at what it means). The
    /// area it zoomed to; none when nothing of `ids` is drawn there.
    pub fn show_to_user(
        &mut self,
        page: ObjectId,
        ids: Vec<ObjectId>,
        region: Option<Rect>,
    ) -> Result<Option<Rect>, String> {
        let area = match region {
            None if !ids.is_empty() => {
                let p = self.prepare_output(&[page], false)?;
                let p = p.first().ok_or("The page is gone")?;
                self.page_extents(p)?
                    .into_iter()
                    .filter(|(it, _)| ids.contains(&it.id) && !it.apart)
                    .map(|(_, r)| r)
                    .reduce(|a, b| a.union(b))
                    .map(|r| {
                        // Enough of what is around them to know where on the page they are.
                        let m = 0.5 * r.width().max(r.height()).max(40.0);
                        Rect::from_corners(
                            Point::new(r.min.x - m, r.min.y - m),
                            Point::new(r.max.x + m, r.max.y + m),
                        )
                    })
            }
            given => given,
        };
        self.open_page(page);
        self.zoom_request = area.map(|r| (page, r.min, r.max));
        if !ids.is_empty() {
            self.agent_marks = Some((ids, std::time::Instant::now()));
        }
        Ok(area)
    }
}

pub fn render_page(s: &mut AppState, a: &J) -> Result<J, String> {
    let page = crate::mcp_edit::page_id(s, &a["page"])?;
    let width = u32::try_from(a["width"].as_u64().unwrap_or(1200)).unwrap_or(MAX_WIDTH);
    let kinds = Kind::asked(&a["identifiers"])?;
    let (png, mut meta) =
        s.page_image(page, width.min(MAX_WIDTH), region(&a["region"])?, &kinds)?;
    meta[IMAGE] = json!(seized_core::base64::encode(&png));
    Ok(meta)
}

/// The key a tool's result carries its PNG image under (base64): it goes to the answer's
/// image content, not its structured content.
pub const IMAGE: &str = "_image_png";

pub fn move_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "ids": {"type": "array", "items": {"type": "string"}, "minItems": 1},
            "dx": {"type": "number", "description": "mm, right"},
            "dy": {"type": "number", "description": "mm, up"}
        },
        "required": ["ids", "dx", "dy"]
    })
}

pub fn move_objects(s: &mut AppState, a: &J) -> Result<J, String> {
    let ids = ids(&a["ids"])?;
    let d = Point::new(
        a["dx"].as_f64().unwrap_or(0.0),
        a["dy"].as_f64().unwrap_or(0.0),
    );
    s.move_elements(&ids, d)?;
    Ok(json!({"changed": ids.len()}))
}

pub(crate) fn ids(v: &J) -> Result<Vec<ObjectId>, String> {
    v.as_array()
        .ok_or("Give the ids as a list")?
        .iter()
        .map(|x| {
            x.as_str()
                .and_then(ObjectId::parse)
                .ok_or_else(|| format!("{x} is no object id"))
        })
        .collect()
}

pub fn show_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "page": {"type": "string"},
            "ids": {"type": "array", "items": {"type": "string"}, "description": "Objects to highlight on it; the view zooms to them"},
            "region": region_input("Zoom to this part of the page instead, mm: x, y (lower left, y up), width, height")
        },
        "required": ["page"]
    })
}

pub fn show(s: &mut AppState, a: &J) -> Result<J, String> {
    let page = crate::mcp_edit::page_id(s, &a["page"])?;
    let marked = if a["ids"].is_null() {
        Vec::new()
    } else {
        ids(&a["ids"])?
    };
    let area = s.show_to_user(page, marked, region(&a["region"])?)?;
    Ok(json!({
        "shown": page.0.to_string(),
        "zoomed_to_mm": area.map(|r| [r.min.x, r.min.y, r.max.x, r.max.y]),
    }))
}
