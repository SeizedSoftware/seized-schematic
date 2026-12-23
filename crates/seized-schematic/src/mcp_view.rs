//! Visual feedback for agents (MCP-006, ADR-0198): a page or a region of it rendered to a
//! PNG image by the shared output paint code, its devices boxed and numbered, the numbers
//! mapped to object ids and device tags; moving elements; pointing the user's view at a
//! page and highlighting objects there.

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
struct Canvas {
    rgba: Vec<u8>,
    w: u32,
    h: u32,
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
    fn frame(&mut self, x0: i64, y0: i64, x1: i64, y1: i64) {
        self.fill(x0, y0, x1, y0 + 2, MARK);
        self.fill(x0, y1 - 2, x1, y1, MARK);
        self.fill(x0, y0, x0 + 2, y1, MARK);
        self.fill(x1 - 2, y0, x1, y1, MARK);
    }

    /// Number `n` on a white tag at the top left corner `(x, y)`, digits twice their size.
    fn label(&mut self, x: i64, y: i64, n: usize) {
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
    fn crop(self, x: u32, y: u32, w: u32, h: u32) -> Canvas {
        let (x, y) = (x.min(self.w), y.min(self.h));
        let (w, h) = (w.min(self.w - x).max(1), h.min(self.h - y).max(1));
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let start = ((row * self.w + x) * 4) as usize;
            rgba.extend_from_slice(&self.rgba[start..start + (w * 4) as usize]);
        }
        Canvas { rgba, w, h }
    }

    fn png(self) -> Result<Vec<u8>, String> {
        let img = image::RgbaImage::from_raw(self.w, self.h, self.rgba)
            .ok_or("the image has the wrong size")?;
        seized_io::raster3d::png(&img)
    }
}

/// The mm a drawn item covers; a text's from its lines and size, either side of its
/// insertion point, as its alignment is not resolved here.
pub(crate) fn extent(it: &seized_io::scene::Item) -> Rect {
    let b = it.shape.bounds();
    let Some(t) = &it.text else {
        return b;
    };
    let chars = t.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let (w, h) = (
        chars * t.size * 0.7,
        t.lines.len().max(1) as f64 * t.size * 1.5,
    );
    Rect::from_corners(
        Point::new(t.at.x - w, t.at.y - h),
        Point::new(t.at.x + w, t.at.y + h),
    )
}

/// The gap (mm) that still joins two items into one group.
const NEAR: f64 = 5.0;

/// The box of the group of `rects` the first one starts: what lies within [`NEAR`] of it, and
/// of what joins it in turn. A device's symbol is drawn first; what is drawn for it far
/// away (its contact image at the foot of the path) stays out.
fn cluster(rects: &[Rect]) -> Rect {
    let mut b = rects[0];
    let mut taken = vec![false; rects.len()];
    taken[0] = true;
    loop {
        let grown = Rect::from_corners(
            Point::new(b.min.x - NEAR, b.min.y - NEAR),
            Point::new(b.max.x + NEAR, b.max.y + NEAR),
        );
        let mut more = false;
        for (k, r) in rects.iter().enumerate() {
            if !taken[k] && grown.intersects(*r) {
                taken[k] = true;
                b = b.union(*r);
                more = true;
            }
        }
        if !more {
            return b;
        }
    }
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

pub fn render_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "page": {"type": "string"},
            "width": {"type": "integer", "minimum": 100, "maximum": MAX_WIDTH, "description": "Pixels; 1200 when not given"},
            "region": {"type": "object", "description": "Only this part of the page, mm: x, y (lower left, y up), width, height",
                "properties": {"x": {"type": "number"}, "y": {"type": "number"}, "width": {"type": "number"}, "height": {"type": "number"}},
                "required": ["x", "y", "width", "height"]},
            "identifiers": {"type": "boolean", "description": "Box and number the devices; true when not given"}
        },
        "required": ["page"]
    })
}

impl AppState {
    /// Page `page` as a PNG image `width` pixels wide (MCP-006), only `region` of it when one
    /// is given, its devices boxed and numbered when `identifiers`; with what the numbers
    /// stand for and how pixels map to millimetres.
    pub fn page_image(
        &mut self,
        page: ObjectId,
        width: u32,
        region: Option<Rect>,
        identifiers: bool,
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
        // The devices on the page, each with the box of what is drawn around its symbol.
        let mut drawn: BTreeMap<ObjectId, Vec<Rect>> = BTreeMap::new();
        for it in &p.content.items {
            drawn.entry(it.id).or_default().push(extent(it));
        }
        let boxes: BTreeMap<ObjectId, Rect> = drawn
            .into_iter()
            .map(|(id, rects)| (id, cluster(&rects)))
            .collect();
        let doc = &self.session().ok_or("No project is open")?.doc;
        let syntax = self.completion().syntax;
        let mut devices: Vec<(ObjectId, String, Rect)> = boxes
            .into_iter()
            .filter_map(|(id, r)| {
                let o = doc.get(id)?;
                (o.class == seized_core::function::CLASS).then(|| {
                    let tag = seized_core::function::Function(o).device_tag(&syntax);
                    (id, tag, r)
                })
            })
            .filter(|(_, _, r)| region.is_none_or(|g| g.intersects(*r)))
            .collect();
        // Numbered top to bottom, left to right, as one reads the page.
        devices.sort_by(|a, b| {
            b.2.max
                .y
                .total_cmp(&a.2.max.y)
                .then(a.2.min.x.total_cmp(&b.2.min.x))
        });
        let mut canvas = Canvas { rgba, w, h };
        let (ox, oy) = match region {
            None => (0.0, 0.0),
            Some(r) => to_px(Point::new(r.min.x, r.max.y)),
        };
        let mut marks = Vec::new();
        for (n, (id, tag, r)) in devices.iter().enumerate() {
            let n = n + 1;
            let (x0, y0) = to_px(Point::new(r.min.x, r.max.y));
            let (x1, y1) = to_px(Point::new(r.max.x, r.min.y));
            let (x0, y0, x1, y1) = (
                x0.floor() - 3.0,
                y0.floor() - 3.0,
                x1.ceil() + 3.0,
                y1.ceil() + 3.0,
            );
            if identifiers {
                canvas.frame(x0 as i64, y0 as i64, x1 as i64, y1 as i64);
                canvas.label(x0 as i64, y0 as i64 - 12, n);
            }
            marks.push(json!({
                "n": n,
                "id": id.0.to_string(),
                "device_tag": tag,
                "box_px": [x0 - ox, y0 - oy, x1 - ox, y1 - oy],
                "box_mm": [r.min.x, r.min.y, r.max.x, r.max.y],
            }));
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
        Ok((
            png,
            json!({
                "page": page.0.to_string(),
                "width": iw,
                "height": ih,
                "px_per_mm": k,
                "top_left_mm": [origin.x, origin.y],
                "devices": marks,
            }),
        ))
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

    /// Shows page `page` in the user's editor and highlights `ids` there for a while
    /// (MCP-006: the agent points at what it means).
    pub fn show_to_user(&mut self, page: ObjectId, ids: Vec<ObjectId>) {
        self.open_page(page);
        if !ids.is_empty() {
            self.agent_marks = Some((ids, std::time::Instant::now()));
        }
    }
}

pub fn render_page(s: &mut AppState, a: &J) -> Result<J, String> {
    let page = crate::mcp_edit::page_id(s, &a["page"])?;
    let width = u32::try_from(a["width"].as_u64().unwrap_or(1200)).unwrap_or(MAX_WIDTH);
    let identifiers = a["identifiers"].as_bool().unwrap_or(true);
    let (png, mut meta) = s.page_image(
        page,
        width.min(MAX_WIDTH),
        region(&a["region"])?,
        identifiers,
    )?;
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

fn ids(v: &J) -> Result<Vec<ObjectId>, String> {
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
            "ids": {"type": "array", "items": {"type": "string"}, "description": "Objects to highlight on it"}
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
    s.show_to_user(page, marked);
    Ok(json!({"shown": page.0.to_string()}))
}
