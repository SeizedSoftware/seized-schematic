//! What the production 3D view draws (BLD-037, BLD-042): the order's layout with the parts' own
//! 3D models, the routed connections and the connection points of the selected one, and the
//! drill holes. The models are fetched from the server beside the work and kept on this
//! computer; until one is there its box stands for it.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use seized_core::prod_order::{Box3d, BoxKind, ConnectionKind, ModelAt, OrderData, Wire, WorkStep};
use seized_geom::drawn::{Drawn, Placed};
use seized_geom::model3d::{Model, Quat, Rigid};
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::state::AppState;
use crate::viewport3d::{Highlight, ItemKey, Mark3d};

/// The selected and the marked items.
pub const SELECTED: [f32; 4] = [1.0, 0.8, 0.0, 1.0];
/// A dark wire while it is looked at (BLD-042: black and grey wires drawn red).
pub const DARK_WIRE: [f32; 4] = [0.9, 0.1, 0.1, 1.0];
/// A wire whose colour nobody gave.
const PLAIN_WIRE: [f32; 4] = [0.55, 0.55, 0.55, 1.0];
const HOLE: [f32; 4] = [0.85, 0.1, 0.1, 1.0];
/// What a wire is drawn with when its part has no outside diameter, mm.
const WIRE_DIAMETER: f64 = 2.0;
/// Seconds the animation takes from the source to the target.
const WAY: f64 = 4.0;
/// Days a model no opened order asked for stays on this computer.
const KEPT_DAYS: u64 = 90;

/// One end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Source,
    Target,
}

/// A model as it is drawn, and as it is cut.
#[derive(Debug, Clone)]
struct Shape {
    model: Arc<Model>,
    drawn: Arc<Drawn>,
}

impl OrderModels {
    /// Models that did not come are asked for again: the server may be back.
    pub fn ask_again(&mut self) {
        self.asked = self.shapes.keys().cloned().collect();
    }
}

type Fetched = (String, Result<Shape, String>);

/// The 3D models of the orders opened in this session.
#[derive(Debug, Default)]
pub struct OrderModels {
    shapes: BTreeMap<String, Shape>,
    /// Asked for since the order was opened.
    asked: BTreeSet<String>,
    coming: Option<Receiver<Fetched>>,
}

/// Model `hash` from the kept files in `dir`, else from the server.
fn fetch(client: &seized_cloud::Client, dir: &Path, hash: &str) -> Result<Shape, String> {
    let file = seized_store::models::file_in(dir, hash).ok_or("No such model")?;
    let model = seized_store::models::load_in(dir, hash).or_else(|_| {
        // Beside and renamed, so that a broken connection leaves no half model.
        let part = file.with_extension("part");
        client.order_model(hash, &part)?;
        std::fs::rename(&part, &file).map_err(|e| format!("{}: {e}", file.display()))?;
        seized_store::models::load_in(dir, hash)
    })?;
    // Its date says when it was last used.
    if let Ok(f) = std::fs::File::options().append(true).open(&file) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Ok(Shape {
        drawn: Arc::new(Drawn::new(&model)),
        model: Arc::new(model),
    })
}

/// Removes the models in `dir` nobody used for `KEPT_DAYS`.
fn clear_old(dir: &Path) {
    let old = std::time::Duration::from_secs(KEPT_DAYS * 24 * 3600);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let unused = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|d| d > old));
        if unused {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Sends the 3D models `data` draws from the models folder `models`, those the server lacks.
/// One the project has lost is left out: the workshop sees its box.
pub fn send_models(
    client: &seized_cloud::Client,
    data: &OrderData,
    models: &Path,
) -> Result<(), String> {
    let hashes: Vec<&str> = data.models().into_iter().collect();
    if hashes.is_empty() {
        return Ok(());
    }
    for hash in client.missing_order_models(&hashes)? {
        if let Some(file) = seized_store::models::file_in(models, &hash).filter(|f| f.is_file()) {
            client.send_order_model(&hash, &file)?;
        }
    }
    Ok(())
}

fn rigid(m: &ModelAt) -> Rigid {
    let [w, x, y, z] = m.turn;
    Rigid {
        translation: point(m.at),
        rotation: Quat { w, x, y, z },
    }
}

fn point(p: [f64; 3]) -> Vec3 {
    v3(p[0], p[1], p[2])
}

/// The twelve edges of box `min`..`max` as thin bars, opaque (BLD-044: the lines drawn while
/// a reduced rotation turns the view).
fn edges(min: [f64; 3], max: [f64; 3], color: [f32; 4]) -> Vec<Mesh> {
    let t = 0.5;
    let color = [color[0], color[1], color[2], 1.0];
    let mut out = Vec::with_capacity(12);
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for pa in [min[a], max[a]] {
            for pb in [min[b], max[b]] {
                let mut lo = [0.0; 3];
                let mut hi = [0.0; 3];
                lo[axis] = min[axis];
                hi[axis] = max[axis];
                lo[a] = pa - t;
                hi[a] = pa + t;
                lo[b] = pb - t;
                hi[b] = pb + t;
                out.push(Mesh::cuboid(point(lo), point(hi), color));
            }
        }
    }
    out
}

/// The colour of a box of `kind` at transparency `level` (BLD-042), selected or not.
pub fn box_color(kind: BoxKind, level: u8, selected: bool) -> [f32; 4] {
    if selected {
        return SELECTED;
    }
    let (rgb, alpha): ([f32; 3], f32) = match (kind, level) {
        (BoxKind::Enclosure, _) => ([0.75, 0.75, 0.78], 0.15),
        (BoxKind::Duct, 1) => ([0.55, 0.55, 0.6], 0.3),
        (BoxKind::Panel, 2) => ([0.85, 0.85, 0.8], 0.25),
        (BoxKind::Panel, _) => ([0.85, 0.85, 0.8], 1.0),
        (BoxKind::Rail | BoxKind::Duct | BoxKind::Device, 2) => ([0.6, 0.6, 0.65], 0.25),
        (BoxKind::Rail, 3) => ([0.2, 0.5, 0.9], 0.5),
        (BoxKind::Duct, 3) => ([0.3, 0.7, 0.3], 0.5),
        (BoxKind::Device, 3) => ([0.9, 0.4, 0.2], 0.5),
        (BoxKind::Rail, _) => ([0.6, 0.6, 0.65], 1.0),
        (BoxKind::Duct, _) => ([0.55, 0.55, 0.6], 1.0),
        (BoxKind::Device, _) => ([0.35, 0.35, 0.4], 1.0),
    };
    [rgb[0], rgb[1], rgb[2], alpha]
}

/// Whether a wire of colour `c` is black or grey: hard to see among the others (BLD-042).
fn dark(c: [f32; 4]) -> bool {
    let (lo, hi) = c[..3]
        .iter()
        .fold((1.0_f32, 0.0_f32), |(a, b), x| (a.min(*x), b.max(*x)));
    hi - lo < 0.12 && hi < 0.75
}

/// How deep and how high the boxes reach.
fn heights(boxes: &[&Box3d]) -> (f64, f64) {
    boxes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x.min[2]), b.max(x.max[2]))
        })
}

/// The device a connection's end `name` is on: the longest of `tags` it starts with, before
/// the colon of its connection point.
fn device_of<'a>(name: &str, tags: impl Iterator<Item = (usize, &'a str)>) -> Option<usize> {
    tags.filter(|(_, t)| {
        !t.is_empty()
            && name
                .strip_prefix(t)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(':'))
    })
    .max_by_key(|(_, t)| t.len())
    .map(|(k, _)| k)
}

/// The part of polyline `way` up to share `t` of its length.
fn begun(way: &[Vec3], t: f64) -> Vec<Vec3> {
    let whole: f64 = way.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut left = whole * t.clamp(0.0, 1.0);
    let mut out: Vec<Vec3> = way.first().copied().into_iter().collect();
    for w in way.windows(2) {
        let d = (w[1] - w[0]).length();
        if left < d {
            out.push(w[0] + (w[1] - w[0]) * (left / d));
            break;
        }
        left -= d;
        out.push(w[1]);
    }
    out
}

impl AppState {
    fn order_models_dir(&self) -> PathBuf {
        self.config.root.join("production-models")
    }

    /// Asks for the models the open order draws and takes those that came (BLD-042).
    pub fn production_models(&mut self, ctx: &egui::Context) {
        let models = &mut self.production3d.models;
        if let Some(rx) = &models.coming {
            loop {
                match rx.try_recv() {
                    Ok((hash, Ok(shape))) => {
                        models.shapes.insert(hash, shape);
                    }
                    // Its box stays; asked for again when an order is opened.
                    Ok((_, Err(_))) => {}
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        models.coming = None;
                        break;
                    }
                }
            }
        }
        if self.production3d.models.coming.is_some() {
            return;
        }
        let Some(v) = &self.production else { return };
        let wanted: Vec<String> = v
            .order
            .data
            .models()
            .into_iter()
            .filter(|h| !self.production3d.models.asked.contains(*h))
            .map(String::from)
            .collect();
        if wanted.is_empty() {
            return;
        }
        let Ok(client) = self.production_client_of() else {
            return;
        };
        let dir = self.order_models_dir();
        let first = self.production3d.models.asked.is_empty();
        let models = &mut self.production3d.models;
        models.asked.extend(wanted.iter().cloned());
        let (tx, rx) = channel();
        models.coming = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if first {
                clear_old(&dir);
            }
            for hash in wanted {
                let shape = std::fs::create_dir_all(&dir)
                    .map_err(|e| format!("{}: {e}", dir.display()))
                    .and_then(|()| fetch(&client, &dir, &hash));
                // Nobody listens any more once the client is closed.
                if tx.send((hash, shape)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    /// The boxes of the open order's layout space the 3D view shows.
    pub fn production_boxes(&self) -> Vec<&Box3d> {
        let Some(space) = self.production_space() else {
            return Vec::new();
        };
        self.production
            .iter()
            .flat_map(|v| &v.order.data.layout)
            .filter(|b| b.space == space)
            .collect()
    }

    /// The layout space the 3D view shows: the one chosen, else the first.
    fn production_space(&self) -> Option<&str> {
        self.production3d.space.as_deref().or_else(|| {
            let v = self.production.as_ref()?;
            Some(v.order.data.layout.first()?.space.as_str())
        })
    }

    /// The box item `(step, index)` is seen by: its own, or for a terminal its strip's.
    pub(crate) fn production_box(&self, step: WorkStep, index: usize) -> Option<&Box3d> {
        let boxes = self.production_boxes();
        if let Some(b) = boxes.iter().find(|b| b.item == Some((step, index))) {
            return Some(b);
        }
        let parts = &self.production.as_ref()?.order.data.components;
        let strip = parts
            .get(index)
            .filter(|_| step == WorkStep::Components)
            .map(|c| &c.strip)
            .filter(|s| !s.is_empty())?;
        boxes.into_iter().find(|b| {
            b.item.is_some_and(|(s, k)| {
                s == WorkStep::Components && parts.get(k).is_some_and(|c| c.strip == *strip)
            })
        })
    }

    /// The selected connection, in its work step.
    pub(crate) fn production_wire(&self) -> Option<&Wire> {
        let v = self.production.as_ref()?;
        (v.step == Some(WorkStep::Connections))
            .then(|| v.order.data.connections.get(v.selected?))?
    }

    /// Where `side` of connection `w` is in the layout space shown: its connection point, the
    /// end of its route, or the middle of the front of its device (BLD-037).
    pub(crate) fn production_end(&self, w: &Wire, side: Side) -> Option<Vec3> {
        let space = self.production_space()?;
        let (k, name) = match side {
            Side::Source => (0, &w.from),
            Side::Target => (1, &w.to),
        };
        if let Some(p) = w.ends[k].as_ref().filter(|p| p.space == space) {
            return Some(point(p.at));
        }
        if let Some(r) = w.route.as_ref().filter(|r| r.space == space) {
            let p = match side {
                Side::Source => r.points.first(),
                Side::Target => r.points.last(),
            };
            return p.map(|p| point(*p));
        }
        let parts = &self.production.as_ref()?.order.data.components;
        let k = device_of(
            name,
            parts.iter().map(|c| c.device_tag.as_str()).enumerate(),
        )
        .or_else(|| device_of(name, parts.iter().map(|c| c.strip.as_str()).enumerate()))?;
        let b = self.production_box(WorkStep::Components, k)?;
        Some(v3(
            (b.min[0] + b.max[0]) / 2.0,
            (b.min[1] + b.max[1]) / 2.0,
            b.max[2],
        ))
    }

    /// The way of connection `w` in the layout space shown: its route, else straight from end
    /// to end; empty when an end is elsewhere.
    pub(crate) fn production_way(&self, w: &Wire) -> Vec<Vec3> {
        let routed = w
            .route
            .as_ref()
            .filter(|r| Some(r.space.as_str()) == self.production_space());
        match routed {
            Some(r) => r.points.iter().map(|p| point(*p)).collect(),
            None => self
                .production_end(w, Side::Source)
                .zip(self.production_end(w, Side::Target))
                .map(|(a, b)| vec![a, b])
                .unwrap_or_default(),
        }
    }

    /// The colour the selected wire `w` is drawn in: its own, a dark one red (BLD-042).
    fn wire_colour(&self, w: &Wire, selected: bool) -> [f32; 4] {
        let own = seized_core::connection_data::rgba(&w.color).unwrap_or(PLAIN_WIRE);
        if selected && self.production3d.dark_wires && w.kind == ConnectionKind::Wire && dark(own) {
            DARK_WIRE
        } else {
            own
        }
    }

    /// What the scene is made of, so that it is made again only when that changes.
    pub(crate) fn production_scene_key(&self) -> Vec<ItemKey> {
        let Some(v) = &self.production else {
            return Vec::new();
        };
        let p = &self.production3d;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&v.order.id, v.order.data.layout.len(), &p.space, p.level).hash(&mut h);
        // An update of the order gives it another layout.
        (v.order.edited, p.clip.to_bits(), p.holes, p.dark_wires).hash(&mut h);
        (
            v.step.map(|s| s as u8),
            v.selected,
            &v.marked,
            self.production_lines(),
        )
            .hash(&mut h);
        p.models.shapes.len().hash(&mut h);
        vec![(
            "production".into(),
            [h.finish(), 0, 0, 0, 0, 0, 0],
            Highlight::None,
        )]
    }

    /// BLD-044: reduced rotation draws each box's edges only while the view rotates.
    fn production_lines(&self) -> bool {
        self.production_client
            .as_ref()
            .is_some_and(|p| p.user.lines_only(self.production3d.rotating))
    }

    /// The scene of the production 3D view (BLD-042): each part in its level's colour, the
    /// selected and the marked items highlighted, in the connections step the routed
    /// connections, with the drill holes if wanted, everything above the clipping height cut
    /// away.
    pub fn production_scene(&self) -> (Vec<Mesh>, Vec<Placed>) {
        let (mut meshes, mut models) = (Vec::new(), Vec::new());
        let Some(v) = &self.production else {
            return (meshes, models);
        };
        let p = &self.production3d;
        let picked = v
            .step
            .zip(v.selected)
            .and_then(|(s, k)| self.production_box(s, k));
        let marked = |b: &Box3d| {
            picked.is_some_and(|x| std::ptr::eq(x, b))
                || b.item
                    .is_some_and(|(s, k)| Some(s) == v.step && v.marked.contains(&k))
        };
        let boxes = self.production_boxes();
        let (zmin, zmax) = heights(&boxes);
        let cut = zmax - p.clip.clamp(0.0, 1.0) * (zmax - zmin);
        let lines = self.production_lines();
        for b in &boxes {
            let on = marked(b);
            let color = box_color(b.kind, p.level, on);
            if lines {
                meshes.extend(edges(b.min, b.max, color));
                continue;
            }
            let shape = b
                .model
                .as_ref()
                .and_then(|m| Some((p.models.shapes.get(&m.hash)?, rigid(m))));
            match shape {
                Some((s, at)) if p.clip > 0.0 => meshes.push(s.model.to_mesh(&at, color)),
                Some((s, at)) => models.push(Placed {
                    model: s.drawn.clone(),
                    at,
                    color,
                    // A highlight and the colours of level 3 say what an item is.
                    own_colors: !on && p.level != 3,
                }),
                None => meshes.push(Mesh::cuboid(point(b.min), point(b.max), color)),
            }
        }
        if v.step == Some(WorkStep::Connections) && !lines {
            let space = self.production_space();
            for (k, w) in v.order.data.connections.iter().enumerate() {
                let Some(r) = w.route.as_ref().filter(|r| Some(r.space.as_str()) == space) else {
                    continue;
                };
                let on = Some(k) == v.selected || v.marked.contains(&k);
                let mut color = self.wire_colour(w, on);
                let mut size = if r.diameter > 0.0 {
                    r.diameter
                } else {
                    WIRE_DIAMETER
                };
                if on {
                    size = (size * 2.0).max(5.0);
                } else if v.selected.is_some() {
                    // The others step back behind the one to be wired.
                    color[3] *= 0.3;
                }
                for s in r.points.windows(2) {
                    meshes.extend(crate::routing3d_ui::bar(
                        point(s[0]),
                        point(s[1]),
                        size,
                        color,
                    ));
                }
            }
        }
        if p.holes && !lines {
            let space = self.production_space();
            let selected = v.step.zip(v.selected);
            for hole in &v.order.data.holes {
                if Some(hole.space.as_str()) != space {
                    continue;
                }
                let on = hole.item.is_some() && hole.item == selected;
                meshes.extend(crate::routing3d_ui::bar(
                    point(hole.from),
                    point(hole.to),
                    hole.diameter,
                    if on { SELECTED } else { HOLE },
                ));
            }
        }
        if p.clip > 0.0 {
            for m in &mut meshes {
                *m = m.clipped(v3(0.0, 0.0, 1.0), cut);
            }
        }
        meshes.retain(|m| !m.triangles.is_empty());
        (meshes, models)
    }

    /// The marks at the selected connection (BLD-037): its two connection points with their
    /// names, its way while it has no route, and the running animation at time `now`.
    pub(crate) fn production_connection_marks(&self, now: f64) -> Vec<Mark3d> {
        let mut out = Vec::new();
        let Some(w) = self.production_wire() else {
            return out;
        };
        let [r, g, b, _] = self.wire_colour(w, true);
        let color: egui::Color32 = egui::Rgba::from_rgb(r, g, b).into();
        let way = self.production_way(w);
        if w.route.is_none() && way.len() == 2 {
            out.push(Mark3d::Line {
                points: way.clone(),
                color,
                width: 2.0,
            });
        }
        for (side, name) in [(Side::Source, &w.from), (Side::Target, &w.to)] {
            if let Some(at) = self.production_end(w, side) {
                out.push(Mark3d::Point {
                    at,
                    color,
                    filled: true,
                });
                out.push(Mark3d::Text {
                    at,
                    text: name.clone(),
                });
            }
        }
        if let Some(start) = self.production3d.animated
            && way.len() > 1
        {
            let points = begun(&way, ((now - start) / WAY).rem_euclid(1.0));
            if let Some(at) = points.last().copied() {
                out.push(Mark3d::Point {
                    at,
                    color: egui::Color32::from_rgb(0x1e, 0x88, 0xe5),
                    filled: true,
                });
            }
            out.push(Mark3d::Line {
                points,
                color: egui::Color32::from_rgb(0x1e, 0x88, 0xe5),
                width: 4.0,
            });
        }
        out
    }

    /// Goes close to `side` of the selected connection (BLD-037: zoom to source/target).
    pub fn production_zoom_end(&mut self, side: Side) -> Result<(), String> {
        const AROUND: f64 = 60.0;
        let at = self
            .production_wire()
            .and_then(|w| self.production_end(w, side))
            .ok_or("This end is not in the layout space shown")?;
        let d = v3(AROUND, AROUND, AROUND);
        self.production3d.viewport.zoom_to(at - d, at + d);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ends_device_is_the_longest_tag_before_its_point() {
        let tags = ["=A1-K1", "=A1-K11", "=A1-X1:1", "=A1-X1"];
        let of = |n: &str| device_of(n, tags.iter().copied().enumerate());
        assert_eq!(of("=A1-K1:13"), Some(0));
        assert_eq!(of("=A1-K11:13"), Some(1));
        assert_eq!(of("=A1-X1:1"), Some(2));
        assert_eq!(of("=A1-X1:2"), Some(3));
        assert_eq!(of("=A1-K12:1"), None);
    }

    #[test]
    fn black_and_grey_are_dark_and_colours_are_not() {
        // BLD-042: dark connections highlight.
        let c = |t: &str| dark(seized_core::connection_data::rgba(t).unwrap());
        assert!(c("BK") && c("GY"));
        assert!(!c("BU") && !c("RD") && !c("BN") && !c("WH"));
    }

    #[test]
    fn the_animation_runs_along_the_way() {
        let way = [
            v3(0.0, 0.0, 0.0),
            v3(100.0, 0.0, 0.0),
            v3(100.0, 100.0, 0.0),
        ];
        assert_eq!(begun(&way, 0.25), [way[0], v3(50.0, 0.0, 0.0)]);
        assert_eq!(begun(&way, 0.75), [way[0], way[1], v3(100.0, 50.0, 0.0)]);
        assert_eq!(begun(&way, 1.0), way);
    }
}
