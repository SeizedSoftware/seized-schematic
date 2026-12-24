//! 3D views for agents (MCP-006): a layout space or a 3D harness document rendered from a
//! named viewpoint by the software renderer, its items numbered, the numbers mapped to
//! object ids. The user's own 3D view is not touched.

use seized_core::harness_project as hpj;
use seized_core::object::{Document, ObjectId};
use seized_core::{harness_doc as hd, layout_space as ls};
use seized_geom::view3d::{Vec3, Viewpoint, v3};
use serde_json::{Value as J, json};

use crate::mcp_view::Canvas;
use crate::state::AppState;
use crate::viewport3d::Viewport3d;

/// The largest side in pixels: every pixel is drawn by the processor.
const MAX_SIDE: u64 = 2000;

pub fn input() -> J {
    json!({
        "type": "object",
        "properties": {
            "space": {"type": "string", "description": "Id or name of a layout space or 3D harness document"},
            "viewpoint": {"enum": Viewpoint::ALL.map(Viewpoint::code), "description": "Isometric from the south-west (sw) when not given"},
            "ids": {"type": "array", "items": {"type": "string"}, "description": "Fit the image to these items instead of everything"},
            "width": {"type": "integer", "minimum": 100, "maximum": MAX_SIDE, "description": "Pixels; 1200 when not given"},
            "height": {"type": "integer", "minimum": 100, "maximum": MAX_SIDE, "description": "Pixels; 900 when not given"},
            "identifiers": {"type": "boolean", "description": "Number the items; true when not given"}
        },
        "required": ["space"]
    })
}

/// The layout space or 3D harness document `name` names, by id or name.
fn space(doc: &Document, name: &str) -> Result<ObjectId, String> {
    let documents = doc
        .of_class(hpj::DOCUMENT_CLASS)
        .filter(|o| hpj::kind(o).is_some_and(hpj::DocKind::is_3d))
        .map(|o| (o.id, o.text(hpj::NAME_KEY).to_string()));
    let all: Vec<(ObjectId, String)> = ls::layout_spaces(doc)
        .into_iter()
        .map(|o| (o.id, ls::label(o)))
        .chain(documents)
        .collect();
    let id = ObjectId::parse(name);
    all.iter()
        .find(|(o, label)| Some(*o) == id || label == name)
        .map(|(o, _)| *o)
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|(_, n)| n.as_str()).collect();
            format!(
                "There is no layout space or 3D harness document {name}; there are: {}",
                names.join(", ")
            )
        })
}

/// The eight corners of the box `lo..hi`.
fn corners(lo: Vec3, hi: Vec3) -> impl Iterator<Item = Vec3> {
    (0..8u8).map(move |k| {
        let c = |bit: u8, a: f64, b: f64| if k >> bit & 1 == 0 { a } else { b };
        v3(c(0, lo.x, hi.x), c(1, lo.y, hi.y), c(2, lo.z, hi.z))
    })
}

impl AppState {
    /// The items the 3D view now shows, each with points spanning its box.
    fn items_shown3d(&self) -> Vec<(ObjectId, Vec<Vec3>)> {
        if let Some(document) = self.open_harness_document_id() {
            let looks = self.harness_looks(document);
            let Some(x) = self.session() else {
                return Vec::new();
            };
            return x
                .doc
                .children(document)
                .filter(|o| looks.of(o).color([1.0; 4]).is_some())
                .filter_map(|o| {
                    let points = if o.class == hd::PLACEMENT_CLASS {
                        let (lo, hi) = self.harness_bounds(&x.doc, o);
                        corners(lo, hi).collect()
                    } else if o.class == hd::PATH_CLASS {
                        seized_core::harness_paths::points(&x.doc, o)
                            .into_iter()
                            .map(|p| p.at)
                            .collect()
                    } else {
                        return None;
                    };
                    Some((o.id, points))
                })
                .collect();
        }
        self.view3d
            .picker
            .bodies
            .iter()
            .filter_map(|b| Some((b.id, b.corners()?.to_vec())))
            .collect()
    }

    /// Runs `f` with a 3D view of its own on `space`, nothing selected, and gives the user's
    /// back.
    pub(crate) fn in_own_view3d<T>(
        &mut self,
        space: ObjectId,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let mut own = Viewport3d::default();
        own.open(space);
        let view = std::mem::replace(&mut self.view3d, own);
        let selection = std::mem::take(&mut self.selection3d);
        self.sync_view3d();
        let r = f(self);
        self.view3d = view;
        self.selection3d = selection;
        r
    }
}

pub fn render(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = &s.session().ok_or("No project is open")?.doc;
    let space = space(doc, a["space"].as_str().unwrap_or(""))?;
    let viewpoint = match a["viewpoint"].as_str() {
        None => Viewpoint::default(),
        Some(code) => {
            Viewpoint::from_code(code).ok_or_else(|| format!("There is no viewpoint {code}"))?
        }
    };
    let wanted = match &a["ids"] {
        J::Null => Vec::new(),
        ids => crate::mcp_view::ids(ids)?,
    };
    let side = |k: &str, default: u64| a[k].as_u64().unwrap_or(default).clamp(100, MAX_SIDE) as u32;
    let size = (side("width", 1200), side("height", 900));
    let identifiers = a["identifiers"].as_bool().unwrap_or(true);
    s.in_own_view3d(space, |s| {
        let items = s.items_shown3d();
        if let Some(gone) = wanted
            .iter()
            .find(|id| !items.iter().any(|(i, _)| i == *id))
        {
            return Err(format!("{} is not shown in this 3D view", gone.0));
        }
        let mut camera = s.view3d.camera;
        camera.view = viewpoint.view();
        let fitted = items
            .iter()
            .filter(|(id, _)| wanted.is_empty() || wanted.contains(id))
            .flat_map(|(_, p)| p.iter().copied());
        // An empty space shows its axes.
        let axes = s.view3d.axis_length;
        let (lo, hi) =
            seized_geom::drawn::around(fitted).unwrap_or((v3(0.0, 0.0, 0.0), v3(axes, axes, axes)));
        let (w, h) = (f64::from(size.0), f64::from(size.1));
        camera.fit(lo, hi, (w, h));
        let scene = s.view3d.scene.clone();
        let img = seized_io::raster3d::render(
            &scene.meshes,
            &scene.models,
            &camera,
            size,
            crate::viewport3d::background(&s.settings),
        );
        let mut canvas = Canvas {
            rgba: img.into_raw(),
            w: size.0,
            h: size.1,
        };
        let mut boxes: Vec<(ObjectId, [f64; 4])> = items
            .iter()
            .filter_map(|(id, points)| {
                let b = points
                    .iter()
                    .map(|p| {
                        let (x, y) = camera.to_screen(*p);
                        [x + w / 2.0, y + h / 2.0, x + w / 2.0, y + h / 2.0]
                    })
                    .reduce(|a, b| {
                        [
                            a[0].min(b[0]),
                            a[1].min(b[1]),
                            a[2].max(b[2]),
                            a[3].max(b[3]),
                        ]
                    })?;
                (b[2] >= 0.0 && b[3] >= 0.0 && b[0] <= w && b[1] <= h).then_some((*id, b))
            })
            .collect();
        boxes.sort_by(|(_, a), (_, b)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
        let mut told = Vec::new();
        for (n, (id, b)) in boxes.iter().enumerate() {
            let mut about = crate::mcp_build::named(s, *id);
            let name = s
                .session()
                .and_then(|x| x.doc.get(*id))
                .map(|o| o.text(seized_core::placement3d::NAME_KEY).to_string())
                .unwrap_or_default();
            if !name.is_empty() {
                about["name"] = json!(name);
            }
            about["box_px"] = json!(b);
            if identifiers {
                about["n"] = json!(n + 1);
                // In the middle: the boxes of a view in depth overlap too much to be drawn.
                let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                canvas.label(x as i64 - 5, y as i64 - 6, n + 1);
            }
            told.push(about);
        }
        let (width, height) = (canvas.w, canvas.h);
        Ok(json!({
            "space": space.0.to_string(),
            "viewpoint": viewpoint.code(),
            "width": width,
            "height": height,
            "px_per_mm": 1.0 / camera.scale,
            "items": told,
            crate::mcp_view::IMAGE: seized_core::base64::encode(&canvas.png()?),
        }))
    })
}
