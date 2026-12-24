//! What a harness 3D document looks like in the 3D view (T10.6, ADR-0156): its placements,
//! paths, protections, auxiliary objects and backgrounds as meshes, each with the object it
//! stands for. The scene is made again only when something it shows has changed, and the
//! mouse is read against the same meshes (ADR-0280).

use std::sync::{Arc, OnceLock};

use seized_core::harness_doc as hd;
use seized_core::harness_doc_exchange as hx;
use seized_core::object::{Document, ObjectId};
use seized_geom::pick3d::Ray;
use seized_geom::primitives::ray_mesh;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::handles3d::Shape;
use crate::harness_aim_ui::Aim;
use crate::harness_visibility_ui::{Look, Looks};
use crate::state::AppState;
use crate::viewport3d::{ItemKey, mesh_key};

/// One mesh of the scene.
struct Drawn {
    tag: &'static str,
    /// The object it stands for; none for points and backgrounds, which are not picked.
    id: Option<ObjectId>,
    mesh: Mesh,
}

/// Everything the scene depends on.
#[derive(Debug, Clone, PartialEq)]
struct Stamp {
    document: ObjectId,
    revision: u64,
    looks: Looks,
    hide_points: bool,
    hide_auxiliary: bool,
}

/// A path as the pointer meets it: thinner on the screen than the pointer is exact.
#[derive(Debug)]
struct Line {
    id: ObjectId,
    points: Vec<Vec3>,
}

/// The document's drawn objects, for the mouse.
#[derive(Debug, Default)]
pub struct Shapes {
    pub all: Vec<Shape>,
    lines: Vec<Line>,
    targets: OnceLock<Vec<Aim>>,
}

impl Shapes {
    /// The points the pointer snaps to (HWS-001: the key point aid), read on first use.
    pub fn targets(&self, doc: &Document, document: ObjectId) -> &[Aim] {
        self.targets
            .get_or_init(|| crate::harness_aim_ui::targets(doc, document))
    }

    /// Path `id` as it runs, when it is drawn.
    pub fn line(&self, id: ObjectId) -> Option<&[Vec3]> {
        self.lines
            .iter()
            .find(|l| l.id == id)
            .map(|l| l.points.as_slice())
    }

    /// The objects under the ray, nearest first; a path is also taken `reach` mm beside it.
    pub fn pick(&self, ray: &Ray, reach: f64) -> Vec<ObjectId> {
        let mut hits: Vec<(f64, ObjectId)> = self
            .all
            .iter()
            .filter_map(|s| ray_mesh(ray.origin, ray.dir, &s.mesh).map(|t| (t, s.id)))
            .collect();
        for l in &self.lines {
            if hits.iter().any(|h| h.1 == l.id) {
                continue;
            }
            let near = l
                .points
                .windows(2)
                .map(|w| ray.beside(ray.nearest_on(w[0], w[1])))
                .filter(|(t, d)| *t >= 0.0 && *d <= reach)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            hits.extend(near.map(|(t, _)| (t, l.id)));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut out = Vec::new();
        for (_, id) in hits {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    pub fn of<'a>(&'a self, ids: &'a [ObjectId]) -> impl Iterator<Item = &'a Shape> {
        self.all.iter().filter(move |s| ids.contains(&s.id))
    }

    /// The box around what `ids` draw.
    pub fn bounds(&self, ids: &[ObjectId]) -> Option<(Vec3, Vec3)> {
        around(self.of(ids).flat_map(|s| s.mesh.positions.iter().copied()))
    }
}

/// The box around `points`.
fn around(points: impl Iterator<Item = Vec3>) -> Option<(Vec3, Vec3)> {
    points.fold(None, |b: Option<(Vec3, Vec3)>, p| {
        Some(b.map_or((p, p), |(lo, hi)| {
            (
                v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z)),
                v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z)),
            )
        }))
    })
}

/// The box around `placed`.
fn extent(placed: &[(bool, ObjectId, Mesh)]) -> Option<(Vec3, Vec3)> {
    around(placed.iter().flat_map(|p| p.2.positions.iter().copied()))
}

/// The scene last given to the view.
#[derive(Debug, Default)]
pub struct Scene {
    stamp: Option<Stamp>,
    key: Vec<ItemKey>,
    shapes: Arc<Shapes>,
}

/// `m` as look `look` draws it; none when it is not drawn.
fn dressed(mut m: Mesh, look: Look) -> Option<Mesh> {
    let color = look.color(m.color)?;
    if color != m.color {
        m.color = color;
        m.vertex_colors.clear();
        m.surface = None;
    }
    Some(m)
}

impl AppState {
    /// Brings the 3D view's scene up to date with harness document `document`: its objects as
    /// they look now (HPRJ-065, HPRJ-079), hidden ones left out.
    pub fn sync_harness_view(&mut self, document: ObjectId) {
        let (hide_points, hide_auxiliary) =
            self.harness_panel.as_ref().map_or((false, false), |p| {
                (p.find.hide_control_points, p.find.hide_auxiliary)
            });
        let Some(revision) = self.session().map(|s| s.doc.revision()) else {
            return;
        };
        let stamp = Stamp {
            document,
            revision,
            looks: self.harness_looks(document),
            hide_points,
            hide_auxiliary,
        };
        let scene = &self.harness_mouse.scene;
        if scene.stamp.as_ref() == Some(&stamp) && self.view3d.shows(&scene.key) {
            return;
        }
        let drawn = self.harness_drawn(&stamp);
        let key: Vec<ItemKey> = drawn.iter().map(|d| mesh_key(d.tag, &d.mesh)).collect();
        let lines = self.session().map_or(Vec::new(), |s| {
            let doc = &s.doc;
            s.doc
                .children(document)
                .filter(|o| o.class == hd::PATH_CLASS)
                // A bundle drawn as the wires in it (HDOC-073) is still taken along its line.
                .filter(|o| stamp.looks.of(o).pickable())
                .filter(|o| !seized_core::harness_cable_place::latent(o))
                .filter(|o| !seized_core::harness_options::filtered_out(doc, document, o))
                .map(|o| Line {
                    id: o.id,
                    points: seized_core::harness_course::course(doc, o),
                })
                .collect()
        });
        let shapes = Shapes {
            all: drawn
                .iter()
                .filter_map(|d| Some(Shape::new(d.id?, d.mesh.clone())))
                .collect(),
            lines,
            targets: OnceLock::new(),
        };
        if !self.view3d.shows(&key) {
            let meshes = drawn.into_iter().map(|d| d.mesh).collect();
            self.view3d.set_items(key.clone(), meshes, Vec::new());
        }
        self.harness_mouse.scene = Scene {
            stamp: Some(stamp),
            key,
            shapes: Arc::new(shapes),
        };
    }

    /// What the open document draws, as the mouse is read against it.
    pub(crate) fn harness_shapes(&mut self) -> Option<Arc<Shapes>> {
        let document = self.open_harness_document_id()?;
        self.sync_harness_view(document);
        Some(self.harness_mouse.scene.shapes.clone())
    }

    /// Document `document` as it looks with nothing selected, open or not (HPRJ-017).
    pub(crate) fn harness_document_meshes(&mut self, document: ObjectId) -> Vec<Mesh> {
        let stamp = Stamp {
            document,
            revision: 0,
            looks: Looks::default(),
            hide_points: true,
            hide_auxiliary: false,
        };
        let drawn = self.harness_drawn(&stamp);
        drawn.into_iter().map(|d| d.mesh).collect()
    }

    /// Document `document` of `doc`, a state of the open project, with what is highlighted
    /// in it and nothing selected (HPRJ-068).
    pub(crate) fn harness_meshes_in(&mut self, doc: Document, document: ObjectId) -> Vec<Mesh> {
        let Some(p) = self.project.as_mut() else {
            return Vec::new();
        };
        // The drawing reads the project's document: the state stands in for it meanwhile.
        let now = std::mem::replace(&mut p.session.doc, doc);
        let stamp = Stamp {
            document,
            revision: 0,
            looks: Looks {
                isolated: None,
                interactive: false,
                selected: Vec::new(),
                ..self.harness_looks(document)
            },
            hide_points: true,
            hide_auxiliary: false,
        };
        let drawn = self.harness_drawn(&stamp);
        if let Some(p) = self.project.as_mut() {
            p.session.doc = now;
        }
        drawn.into_iter().map(|d| d.mesh).collect()
    }

    /// Every mesh of the scene, backgrounds first, under everything else.
    fn harness_drawn(&mut self, stamp: &Stamp) -> Vec<Drawn> {
        let document = stamp.document;
        let looks = &stamp.looks;
        let mut out: Vec<Drawn> = self
            .harness_background_meshes(document)
            .into_iter()
            .map(|(id, mesh)| Drawn {
                tag: "harness_background",
                id: Some(id),
                mesh,
            })
            .collect();
        let Some(s) = self.session() else {
            return out;
        };
        let doc = &s.doc;
        let painter = crate::style_ui::Painter::new(doc);
        out.extend(self.harness_placement_meshes(doc, document, looks, &painter));
        let mut objects = Vec::new();
        // HWS-020, HWS-021: auxiliary objects and annotations, unless switched off (HPRJ-081).
        if !stamp.hide_auxiliary {
            objects.push(("harness_auxiliary", self.harness_auxiliary_meshes(document)));
        }
        // HPRJ-077, HPRJ-082: loops; HWS-026: junctions; HWS-028: the surface protections
        // over their bundles; HWS-051: the imported panel layout.
        objects.extend([
            (
                "harness_loops",
                crate::harness_organizers_ui::loop_meshes(doc, document),
            ),
            (
                "harness_junctions",
                crate::harness_trays_ui::junction_meshes(doc, document),
            ),
            (
                "harness_protections",
                crate::harness_protection_ui::meshes(doc, document, &painter),
            ),
            (
                "harness_panel_layout",
                crate::harness_panel_layout_ui::meshes(doc, document, &|h| self.model_by_hash(h)),
            ),
        ]);
        for (tag, meshes) in objects {
            for (id, mesh) in meshes {
                let look = doc.get(id).map_or(Look::Normal, |o| looks.of(o));
                if let Some(mesh) = dressed(mesh, look) {
                    out.push(Drawn {
                        tag,
                        id: Some(id),
                        mesh,
                    });
                }
            }
        }
        // T10.8: the paths as tubes of their diameters, in their materials (HPRJ-075).
        for (id, mut mesh) in crate::harness_draw_ui::path_meshes(doc, document, looks) {
            if let Some(o) = doc.get(id)
                && looks.of(o) == Look::Normal
            {
                painter.paint(&mut mesh, o, &Default::default());
            }
            out.push(Drawn {
                tag: "harness_path",
                id: Some(id),
                mesh,
            });
        }
        // HPRJ-081, HDOC-074: ends and control points; HPRJ-077: shared points.
        let points = crate::harness_draw_ui::point_meshes(doc, document, looks, stamp.hide_points);
        let shared = crate::harness_organizers_ui::shared_marks(doc, document)
            .map(|(at, h, color)| Mesh::cuboid(at - v3(h, h, h), at + v3(h, h, h), color));
        out.extend(points.into_iter().chain(shared).map(|mesh| Drawn {
            tag: "harness_point",
            id: None,
            mesh,
        }));
        out
    }

    /// The placements' meshes: their parts' windows or imported models, else boxes (ADR-0160,
    /// ADR-0161), cut by the cutting planes where they allow it (HPRJ-069).
    fn harness_placement_meshes(
        &self,
        doc: &Document,
        document: ObjectId,
        looks: &Looks,
        painter: &crate::style_ui::Painter,
    ) -> Vec<Drawn> {
        use seized_core::harness_cutting as hc;
        let placed = self.harness_placed(doc, document, looks, painter);
        let planes = doc
            .get(document)
            .filter(|d| hc::is_on(d))
            .map(|d| hc::planes(d, hc::PLANES_KEY));
        let bounds = extent(&placed);
        placed
            .into_iter()
            .flat_map(|(allow, id, m)| {
                let parts = match (&planes, bounds) {
                    (Some(planes), Some((lo, hi))) if allow => hc::cut(&m, planes, lo, hi),
                    _ => vec![m],
                };
                parts.into_iter().map(move |mesh| Drawn {
                    tag: "harness",
                    id: Some(id),
                    mesh,
                })
            })
            .collect()
    }

    /// The box the sliders of the cutting planes span: the whole scene, uncut (HPRJ-069).
    pub(crate) fn harness_cutting_box(&self, document: ObjectId) -> Option<(Vec3, Vec3)> {
        let doc = self.project_doc().ok()?;
        let painter = crate::style_ui::Painter::new(doc);
        let looks = self.harness_looks(document);
        extent(&self.harness_placed(doc, document, &looks, &painter))
    }

    /// The placements' meshes as they are, each with whether it allows cutting.
    fn harness_placed(
        &self,
        doc: &Document,
        document: ObjectId,
        looks: &Looks,
        painter: &crate::style_ui::Painter,
    ) -> Vec<(bool, ObjectId, Mesh)> {
        use seized_core::part_reference::stored;
        let mut placed: Vec<(bool, ObjectId, Mesh)> = Vec::new();
        for o in doc
            .children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .filter(|o| !seized_core::harness_options::filtered_out(doc, document, o))
        {
            let look = looks.of(o);
            let Some(color) = look.color(looks.colors.item) else {
                continue;
            };
            // HPRJ-075: a placement in no other colour shows its own or assigned material,
            // else each body's from the part's 3D window or the imported model.
            let plain = look == Look::Normal;
            for b in hx::placement_bodies(doc, o, color, &|h| self.model_by_hash(h)) {
                let mut m = b.mesh;
                let part = || stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY));
                if plain && let Some(c) = part().and_then(seized_core::harness_prototypes::color) {
                    m.color = c;
                }
                if plain
                    && !painter.paint(&mut m, o, &b.frame)
                    && let Some(look) = doc.get(b.look)
                {
                    painter.paint(&mut m, look, &b.frame);
                }
                placed.push((hx::allow_cutting(o), o.id, m));
            }
        }
        placed
    }
}
