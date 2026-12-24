//! 3MF core specification 1.2.3 (HLIB-055): a ZIP package whose model part holds meshes,
//! objects of components and the build. The production extension's paths to further model
//! parts are followed.

use std::collections::HashMap;
use std::fmt::Write as _;

use roxmltree::{Document, Node};
use seized_core::export3d::{ModelNode, Solid};
use seized_geom::view3d::{Vec3, v3};

use super::build::{self, Budget, Mat};

const MODEL_RELATION: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
const MODEL_PATH: &str = "3D/3dmodel.model";

fn escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The package of `solids`: an object for each, with one vertex where its faces meet, as a
/// solid in 3MF must have.
pub fn write(name: &str, solids: &[Solid]) -> Vec<u8> {
    let mut model = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n\
         <metadata name=\"Title\">{}</metadata>\n\
         <metadata name=\"Application\">Seized Schematic</metadata>\n<resources>\n",
        escape(name)
    );
    let mut build = String::new();
    for (k, s) in solids.iter().enumerate() {
        let id = k + 1;
        let mut corners: HashMap<[u64; 3], usize> = HashMap::new();
        let mut vertices = String::new();
        let index: Vec<usize> = s
            .positions
            .iter()
            .map(|p| {
                // Zero has two signs, which are one place.
                let c = [p.x + 0.0, p.y + 0.0, p.z + 0.0];
                let next = corners.len();
                *corners.entry(c.map(f64::to_bits)).or_insert_with(|| {
                    let _ = writeln!(
                        vertices,
                        "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                        c[0], c[1], c[2]
                    );
                    next
                })
            })
            .collect();
        let _ = write!(
            model,
            "<object id=\"{id}\" type=\"model\" name=\"{}\"><mesh><vertices>\n{vertices}\
             </vertices><triangles>\n",
            escape(&s.name)
        );
        for t in &s.triangles {
            let [a, b, c] = t.map(|i| index[i as usize]);
            // Two corners in one place make no triangle, and 3MF forbids them.
            if a != b && b != c && a != c {
                let _ = writeln!(model, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
            }
        }
        model.push_str("</triangles></mesh></object>\n");
        let _ = writeln!(build, "<item objectid=\"{id}\"/>");
    }
    let _ = write!(model, "</resources>\n<build>\n{build}</build>\n</model>\n");
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" \
         ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"model\" \
         ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n";
    let relations = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Target=\"/{MODEL_PATH}\" Id=\"rel0\" Type=\"{MODEL_RELATION}\"/>\
         </Relationships>\n"
    );
    crate::list_file::zip(&[
        ("[Content_Types].xml", types.into()),
        ("_rels/.rels", relations.into_bytes()),
        (MODEL_PATH, model.into_bytes()),
    ])
}

/// A package's model parts by their path, parsed.
struct Package<'a> {
    parts: HashMap<&'a str, Document<'a>>,
    budget: Budget,
}

fn children<'a>(n: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    n.children().filter(move |c| c.tag_name().name() == name)
}

fn child<'a>(n: Node<'a, 'a>, name: &'static str) -> Option<Node<'a, 'a>> {
    children(n, name).next()
}

/// An attribute whatever its namespace: the production extension's `path` has one.
fn attribute<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    n.attributes().find(|a| a.name() == name).map(|a| a.value())
}

/// A 3MF transform: the rows of a matrix points are multiplied to from the left.
fn transform(n: Node<'_, '_>) -> Result<Mat, String> {
    let Some(t) = n.attribute("transform") else {
        return Ok(build::IDENTITY);
    };
    let m = build::numbers(t);
    if m.len() != 12 {
        return Err(format!("A transform of {} numbers", m.len()));
    }
    let row = |k: usize| v3(m[k], m[k + 1], m[k + 2]);
    Ok(build::from_axes(row(0), row(3), row(6), row(9)))
}

impl<'a> Package<'a> {
    fn object(&'a self, path: &str, id: &str, at: &Mat, depth: usize) -> Result<ModelNode, String> {
        let model = self
            .parts
            .get(path)
            .ok_or_else(|| format!("The package has no part {path}"))?
            .root_element();
        let object = child(model, "resources")
            .and_then(|r| children(r, "object").find(|o| o.attribute("id") == Some(id)))
            .ok_or_else(|| format!("The model has no object {id}"))?;
        let mut node = ModelNode {
            name: object.attribute("name").unwrap_or_default().to_string(),
            props: child(object, "metadatagroup")
                .into_iter()
                .flat_map(|g| children(g, "metadata"))
                .filter_map(|m| {
                    let text = m.text().unwrap_or_default().to_string();
                    Some((m.attribute("name")?.to_string(), text))
                })
                .collect(),
            ..ModelNode::default()
        };
        self.budget.spend(0, depth)?;
        if let Some(mesh) = child(object, "mesh") {
            let number = |n: Node, key: &str| n.attribute(key).and_then(|v| v.parse::<f64>().ok());
            for v in child(mesh, "vertices")
                .into_iter()
                .flat_map(|v| children(v, "vertex"))
            {
                let p = (number(v, "x"), number(v, "y"), number(v, "z"));
                let (Some(x), Some(y), Some(z)) = p else {
                    return Err("A vertex without its three coordinates".into());
                };
                node.positions.push(v3(x, y, z));
            }
            for t in child(mesh, "triangles")
                .into_iter()
                .flat_map(|t| children(t, "triangle"))
            {
                let corner = |key: &str| {
                    t.attribute(key)
                        .and_then(|v| v.parse::<u32>().ok())
                        .filter(|k| (*k as usize) < node.positions.len())
                        .ok_or("A triangle names no vertex")
                };
                let t = [corner("v1")?, corner("v2")?, corner("v3")?];
                node.triangles.push(t);
            }
            self.budget
                .spend(node.positions.len() + node.triangles.len(), depth)?;
            build::place(&mut node, at);
        }
        for c in child(object, "components")
            .into_iter()
            .flat_map(|c| children(c, "component"))
        {
            node.children.push(self.instance(path, c, at, depth + 1)?);
        }
        Ok(node)
    }

    /// The object a component or a build item puts somewhere.
    fn instance(
        &'a self,
        path: &str,
        n: Node<'a, 'a>,
        at: &Mat,
        depth: usize,
    ) -> Result<ModelNode, String> {
        let id = n.attribute("objectid").ok_or("A part names no object")?;
        let path = attribute(n, "path").map_or(path, |p| p.trim_start_matches('/'));
        self.object(path, id, &build::mul(at, &transform(n)?), depth)
    }
}

/// The objects the package's build places (HLIB-055, HPRJ-042), in millimetres.
pub fn read(name: &str, bytes: &[u8]) -> Result<ModelNode, String> {
    let files = crate::list_file::unzip(bytes)?;
    let texts: Vec<(&str, &str)> = files
        .iter()
        .filter_map(|(n, b)| Some((n.trim_start_matches('/'), std::str::from_utf8(b).ok()?)))
        .collect();
    let text = |path: &str| texts.iter().find(|(n, _)| *n == path).map(|(_, t)| *t);
    // The package's relations name its first model part.
    let relations = text("_rels/.rels").ok_or("The package names no 3D model")?;
    let relations = Document::parse(relations).map_err(|e| e.to_string())?;
    let first = relations
        .descendants()
        .find(|r| r.attribute("Type") == Some(MODEL_RELATION))
        .and_then(|r| r.attribute("Target"))
        .ok_or("The package names no 3D model")?
        .trim_start_matches('/')
        .to_string();
    let mut parts = HashMap::new();
    for (n, t) in &texts {
        if n.to_ascii_lowercase().ends_with(".model") {
            let d = Document::parse(t).map_err(|e| format!("{n}: {e}"))?;
            parts.insert(*n, d);
        }
    }
    let package = Package {
        parts,
        budget: Budget::new(),
    };
    let model = package
        .parts
        .get(first.as_str())
        .ok_or_else(|| format!("The package has no part {first}"))?
        .root_element();
    let unit = match model.attribute("unit").unwrap_or("millimeter") {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        other => return Err(format!("The unit {other} is unknown")),
    };
    let scale = build::scaling(Vec3 {
        x: unit,
        y: unit,
        z: unit,
    });
    let items = child(model, "build")
        .into_iter()
        .flat_map(|b| children(b, "item"))
        .map(|item| package.instance(&first, item, &scale, 0))
        .collect::<Result<_, _>>()?;
    Ok(super::file_node(name, items))
}
