//! Collada 1.4 and 1.5 (HPRJ-042): the visual scene's nodes with the triangles, polygons,
//! fans and strips of their geometries, in millimetres with Z up.

use std::collections::HashMap;

use roxmltree::{Document, Node};
use seized_core::export3d::ModelNode;
use seized_geom::view3d::{Vec3, v3};

use super::build::{self, Budget, Mat};

struct File<'a> {
    ids: HashMap<&'a str, Node<'a, 'a>>,
    budget: Budget,
}

fn children<'a>(n: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}

fn child<'a>(n: Node<'a, 'a>, name: &'static str) -> Option<Node<'a, 'a>> {
    children(n, name).next()
}

fn reals(n: Node<'_, '_>) -> Vec<f64> {
    build::numbers(n.text().unwrap_or_default())
}

fn whole(n: Node<'_, '_>) -> Vec<usize> {
    n.text()
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|w| w.parse().ok())
        .collect()
}

/// The transform of a node: its own elements in the order they stand.
fn transform(n: Node<'_, '_>) -> Mat {
    n.children().fold(build::IDENTITY, |m, c| {
        let v = reals(c);
        let own = match (c.tag_name().name(), v.as_slice()) {
            ("translate", [x, y, z]) => build::translation(v3(*x, *y, *z)),
            ("scale", [x, y, z]) => build::scaling(v3(*x, *y, *z)),
            ("rotate", [x, y, z, a]) => build::rotation(v3(*x, *y, *z), a.to_radians()),
            // Written by rows.
            ("matrix", m) if m.len() == 16 => {
                let column = |k: usize| v3(m[k], m[k + 4], m[k + 8]);
                build::from_axes(column(0), column(1), column(2), column(3))
            }
            _ => return m,
        };
        build::mul(&m, &own)
    })
}

impl<'a> File<'a> {
    /// What attribute `key` of `n` points to in this file.
    fn target(&self, n: Node<'a, 'a>, key: &str) -> Result<Node<'a, 'a>, String> {
        let url = n.attribute(key).unwrap_or_default();
        let id = url
            .strip_prefix('#')
            .ok_or_else(|| format!("{url} is outside the Collada file"))?;
        self.ids
            .get(id)
            .copied()
            .ok_or_else(|| format!("The Collada file has no {id}"))
    }

    /// The corners a `vertices` element or a source of positions stands for.
    fn corners(&self, n: Node<'a, 'a>) -> Result<Vec<Vec3>, String> {
        let source =
            match children(n, "input").find(|i| i.attribute("semantic") == Some("POSITION")) {
                Some(i) => self.target(i, "source")?,
                None => n,
            };
        let accessor = child(source, "technique_common").and_then(|t| child(t, "accessor"));
        let array = match accessor {
            Some(a) => self.target(a, "source")?,
            None => child(source, "float_array").ok_or("A source without numbers")?,
        };
        let number = |key: &str, default: usize| {
            accessor
                .and_then(|a| a.attribute(key)?.parse().ok())
                .unwrap_or(default)
        };
        let (offset, stride) = (number("offset", 0), number("stride", 3).max(1));
        let values = reals(array);
        Ok(values
            .get(offset..)
            .unwrap_or_default()
            .chunks(stride)
            .filter(|c| c.len() >= 3)
            .map(|c| v3(c[0], c[1], c[2]))
            .collect())
    }

    /// The faces of `geometry`, added to `node`.
    fn mesh(&self, geometry: Node<'a, 'a>, node: &mut ModelNode) -> Result<(), String> {
        let Some(mesh) = child(geometry, "mesh") else {
            return Ok(());
        };
        for faces in mesh.children() {
            let kind = faces.tag_name().name();
            if !["triangles", "polylist", "polygons", "trifans", "tristrips"].contains(&kind) {
                continue;
            }
            let offset = |i: Node| i.attribute("offset").and_then(|o| o.parse::<usize>().ok());
            let vertex = children(faces, "input")
                .find(|i| i.attribute("semantic") == Some("VERTEX"))
                .ok_or("Faces without corners")?;
            let all = self.corners(self.target(vertex, "source")?)?;
            let step = children(faces, "input")
                .filter_map(offset)
                .max()
                .unwrap_or(0)
                + 1;
            let at = offset(vertex).unwrap_or(0);
            let runs = children(faces, "p")
                // A polygon with holes: its outline.
                .chain(children(faces, "ph").filter_map(|h| child(h, "p")))
                .map(|p| {
                    whole(p)
                        .chunks(step)
                        .filter_map(|c| c.get(at))
                        .map(|k| all.get(*k).copied().ok_or("A face names no corner"))
                        .collect::<Result<Vec<Vec3>, _>>()
                })
                .collect::<Result<Vec<_>, _>>()?;
            for run in runs {
                self.budget.spend(run.len(), 0)?;
                match kind {
                    "triangles" => run
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .for_each(|t| build::polygon(node, t)),
                    "polygons" => build::polygon(node, &run),
                    "polylist" => {
                        let mut rest = run.as_slice();
                        for n in child(faces, "vcount").map(whole).unwrap_or_default() {
                            let (face, after) = rest
                                .split_at_checked(n)
                                .ok_or("A face without its corners")?;
                            build::polygon(node, face);
                            rest = after;
                        }
                    }
                    "trifans" => {
                        for w in run.get(1..).unwrap_or_default().windows(2) {
                            build::polygon(node, &[run[0], w[0], w[1]]);
                        }
                    }
                    _ => {
                        for (k, w) in run.windows(3).enumerate() {
                            // Every other triangle of a strip runs the other way.
                            let (b, c) = if k % 2 == 0 { (1, 2) } else { (2, 1) };
                            build::polygon(node, &[w[0], w[b], w[c]]);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn node(&self, n: Node<'a, 'a>, above: &Mat, depth: usize) -> Result<ModelNode, String> {
        self.budget.spend(0, depth)?;
        let at = build::mul(above, &transform(n));
        let mut out = ModelNode {
            name: ["name", "id"]
                .iter()
                .find_map(|k| n.attribute(*k))
                .unwrap_or_default()
                .to_string(),
            ..ModelNode::default()
        };
        for i in children(n, "instance_geometry") {
            self.mesh(self.target(i, "url")?, &mut out)?;
        }
        build::place(&mut out, &at);
        for c in children(n, "node") {
            out.children.push(self.node(c, &at, depth + 1)?);
        }
        for i in children(n, "instance_node") {
            out.children
                .push(self.node(self.target(i, "url")?, &at, depth + 1)?);
        }
        Ok(out)
    }
}

pub fn read(name: &str, text: &str) -> Result<ModelNode, String> {
    let doc = Document::parse(text).map_err(|e| format!("This is no Collada file: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().name() != "COLLADA" {
        return Err("This is no Collada file".into());
    }
    let file = File {
        ids: doc
            .descendants()
            .filter_map(|n| Some((n.attribute("id")?, n)))
            .collect(),
        budget: Budget::new(),
    };
    let asset = child(root, "asset");
    let metres: f64 = asset
        .and_then(|a| child(a, "unit"))
        .and_then(|u| u.attribute("meter")?.parse().ok())
        .unwrap_or(1.0);
    let up = asset
        .and_then(|a| child(a, "up_axis"))
        .and_then(|u| u.text())
        .unwrap_or("Y_UP");
    let turned = match up.trim() {
        "X_UP" => build::rotation(v3(0.0, 1.0, 0.0), -std::f64::consts::FRAC_PI_2),
        "Z_UP" => build::IDENTITY,
        _ => build::rotation(v3(1.0, 0.0, 0.0), std::f64::consts::FRAC_PI_2),
    };
    let mm = metres * 1000.0;
    let at = build::mul(&build::scaling(v3(mm, mm, mm)), &turned);
    let scene = child(root, "scene")
        .and_then(|s| child(s, "instance_visual_scene"))
        .ok_or("The Collada file shows no scene")?;
    let nodes = children(file.target(scene, "url")?, "node")
        .map(|n| file.node(n, &at, 0))
        .collect::<Result<_, _>>()?;
    Ok(super::file_node(name, nodes))
}
