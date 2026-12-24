//! The style library (T10.29, ADR-0164; spec HLIB-038, HLIB-039, HPRJ-075, HDOC-045):
//! materials and hatches as named objects under the library's root, assigned by name to
//! surface protections, 3D window objects and document objects; an object edited in a
//! document keeps its own copy, Reset removes the assignment; a hatch generated as shapes
//! along a path.

use serde::{Deserialize, Serialize};

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const MATERIAL_CLASS: &str = "harness_material";
pub const HATCH_CLASS: &str = "harness_hatch";
pub const NAME_KEY: &str = "harness_style.name";
/// The style's definition, as JSON.
pub const DEFINITION_KEY: &str = "harness_style.definition";
/// The material and hatch a 3D window or document object is assigned, by name.
pub const MATERIAL_KEY: &str = "harness_style.material";
pub const HATCH_KEY: &str = "harness_style.hatch";
/// A document object's own copy of its material or hatch, as JSON (HPRJ-075, HDOC-045:
/// edited there without changing the library).
pub const OWN_MATERIAL_KEY: &str = "harness_style.own_material";
pub const OWN_HATCH_KEY: &str = "harness_style.own_hatch";

/// A texture image of a material, embedded (ADR-0164).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Texture {
    pub name: String,
    /// The file's bytes, base64.
    pub data: String,
}

/// What a material's second map is (HLIB-038: a normal map or a reflection map).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapKind {
    Normal,
    Reflection,
}

/// A material (HLIB-038).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Material {
    pub diffuse: [f32; 3],
    pub ambient: [f32; 3],
    pub emissive: [f32; 3],
    pub specular: [f32; 3],
    pub exponent: f64,
    /// 0 opaque … 1 invisible.
    pub transparency: f64,
    pub textures: Vec<Texture>,
    /// The texture names the maps use.
    pub diffuse_map: Option<String>,
    pub second_map: Option<(MapKind, String)>,
}

impl Default for Material {
    fn default() -> Material {
        Material {
            diffuse: [0.7, 0.7, 0.7],
            ambient: [0.0; 3],
            emissive: [0.0; 3],
            specular: [0.2; 3],
            exponent: 20.0,
            transparency: 0.0,
            textures: Vec::new(),
            diffuse_map: None,
            second_map: None,
        }
    }
}

impl Material {
    /// The colour it is drawn in (ADR-0164).
    pub fn color(&self) -> [f32; 4] {
        seized_geom::texture::shade(self.diffuse, self.ambient, self.emissive, self.transparency)
    }

    /// The file of its texture `name`.
    pub fn texture(&self, name: &str) -> Option<Vec<u8>> {
        let t = self.textures.iter().find(|t| t.name == name)?;
        crate::base64::decode(&t.data).ok()
    }

    /// Why it cannot be kept: a map naming no texture of it.
    pub fn check(&self) -> Result<(), String> {
        let has = |n: &str| self.textures.iter().any(|t| t.name == n);
        if let Some(n) = &self.diffuse_map
            && !has(n)
        {
            return Err(format!("The diffuse map {n} is not among the textures"));
        }
        if let Some((_, n)) = &self.second_map
            && !has(n)
        {
            return Err(format!("The map {n} is not among the textures"));
        }
        if !(0.0..=1.0).contains(&self.transparency) {
            return Err("Transparency lies between 0 and 1".into());
        }
        Ok(())
    }
}

/// The shapes a hatch outline repeats along the path (HLIB-039).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutlineShape {
    Circle,
    Square,
    Triangle,
    Line,
}

impl OutlineShape {
    pub const ALL: [OutlineShape; 4] = [
        OutlineShape::Circle,
        OutlineShape::Square,
        OutlineShape::Triangle,
        OutlineShape::Line,
    ];

    pub fn label(self) -> &'static str {
        match self {
            OutlineShape::Circle => "Circle",
            OutlineShape::Square => "Square",
            OutlineShape::Triangle => "Triangle",
            OutlineShape::Line => "Line",
        }
    }
}

/// A hatch's outline (HLIB-039): a shape every `distance` along the path, `width` × `height`,
/// drawn `thickness` wide, `offset` from the path; with `baseline`, a line from each shape to
/// the path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub shape: OutlineShape,
    pub distance: f64,
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub offset: f64,
    pub baseline: bool,
}

/// A family of hatch lines (HLIB-039): at `angle` degrees to the path, `distance` apart,
/// `thickness` wide, shifted `offset` along the path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HatchLine {
    pub angle: f64,
    pub distance: f64,
    pub thickness: f64,
    pub offset: f64,
}

/// A hatch (HLIB-039, HDOC-045).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hatch {
    pub outline: Option<Outline>,
    pub first: Option<HatchLine>,
    pub second: Option<HatchLine>,
}

impl Hatch {
    pub fn check(&self) -> Result<(), String> {
        if let Some(o) = &self.outline
            && o.distance <= 0.0
        {
            return Err("The distance between shapes must be more than 0".into());
        }
        for l in [&self.first, &self.second].into_iter().flatten() {
            if l.distance <= 0.0 {
                return Err("The distance between hatch lines must be more than 0".into());
            }
        }
        Ok(())
    }
}

/// Hatch `h` along the straight path from `a` to `b`, `width` wide (HLIB-039): its outline
/// shapes beside the path with their baselines, and its line families across the band,
/// each shape with its thickness.
pub fn hatch_shapes(h: &Hatch, a: Point, b: Point, width: f64) -> Vec<(Shape, f64)> {
    let d = b - a;
    let len = d.length();
    if len < 1e-9 {
        return Vec::new();
    }
    let along = pt(d.x / len, d.y / len);
    let across = pt(-along.y, along.x);
    // A point `s` along the path and `t` across it from its centre line.
    let at = |s: f64, t: f64| a + along * s + across * t;
    let mut out = Vec::new();
    if let Some(o) = &h.outline {
        let side = width / 2.0 + o.offset;
        let (hw, hh) = (o.width / 2.0, o.height / 2.0);
        let mut s = o.distance / 2.0;
        while s <= len + 1e-9 {
            // The shape's centre, beside the path.
            let c = side + hh;
            let shape = match o.shape {
                OutlineShape::Circle => Shape::Circle {
                    center: at(s, c),
                    radius: hw.min(hh),
                },
                OutlineShape::Square => Shape::Polyline {
                    points: vec![
                        at(s - hw, c - hh),
                        at(s + hw, c - hh),
                        at(s + hw, c + hh),
                        at(s - hw, c + hh),
                    ],
                    closed: true,
                    bulges: Vec::new(),
                },
                OutlineShape::Triangle => Shape::Polyline {
                    points: vec![at(s - hw, c - hh), at(s + hw, c - hh), at(s, c + hh)],
                    closed: true,
                    bulges: Vec::new(),
                },
                OutlineShape::Line => Shape::Line {
                    a: at(s, c - hh),
                    b: at(s, c + hh),
                },
            };
            out.push((shape, o.thickness));
            if o.baseline {
                out.push((
                    Shape::Line {
                        a: at(s, width / 2.0),
                        b: at(s, side),
                    },
                    o.thickness,
                ));
            }
            s += o.distance;
        }
    }
    for l in [&h.first, &h.second].into_iter().flatten() {
        // Lines at `angle` to the path, cut to the band |t| <= width / 2.
        let r = l.angle.to_radians();
        let (cos, sin) = (r.cos(), r.sin());
        if sin.abs() < 1e-9 {
            // Along the path: lines parallel to it, `distance` apart across the band.
            let mut t = -width / 2.0 + l.offset.rem_euclid(l.distance);
            while t <= width / 2.0 + 1e-9 {
                out.push((
                    Shape::Line {
                        a: at(0.0, t),
                        b: at(len, t),
                    },
                    l.thickness,
                ));
                t += l.distance;
            }
            continue;
        }
        // A line crossing the centre line at s0 runs from t = -w/2 to w/2, its s changing by
        // t * cos / sin; spaced `distance` apart perpendicular to themselves.
        let step = l.distance / sin.abs();
        let reach = (width / 2.0) * (cos / sin).abs();
        let mut s0 = -reach + l.offset.rem_euclid(step);
        while s0 <= len + reach + 1e-9 {
            let ends = [-width / 2.0, width / 2.0].map(|t| (s0 + t * cos / sin, t));
            // Clip to the path's length.
            let (mut p, mut q) = (ends[0], ends[1]);
            let clip = |e: (f64, f64), o: (f64, f64)| -> (f64, f64) {
                let s = e.0.clamp(0.0, len);
                if (o.0 - e.0).abs() < 1e-12 {
                    return e;
                }
                let k = (s - e.0) / (o.0 - e.0);
                (s, e.1 + (o.1 - e.1) * k)
            };
            if p.0.max(q.0) >= 0.0 && p.0.min(q.0) <= len {
                let (p0, q0) = (p, q);
                p = clip(p0, q0);
                q = clip(q0, p0);
                if (p.0 - q.0).abs() + (p.1 - q.1).abs() > 1e-9 {
                    out.push((
                        Shape::Line {
                            a: at(p.0, p.1),
                            b: at(q.0, q.1),
                        },
                        l.thickness,
                    ));
                }
            }
            s0 += step;
        }
    }
    out
}

/// The editor's preview of hatch `h` (HLIB-039): over a rectangle standing for the path,
/// 100 × 20 mm, its outline drawn too.
pub fn preview(h: &Hatch) -> Vec<(Shape, f64)> {
    let mut out = vec![(Shape::rect(pt(0.0, -10.0), pt(100.0, 10.0)), 0.25)];
    out.extend(hatch_shapes(h, pt(0.0, 0.0), pt(100.0, 0.0), 20.0));
    out
}

/// The styles of class `class` in the library, by name.
pub fn styles<'a>(doc: &'a Document, class: &'a str) -> Vec<&'a Object> {
    let mut v: Vec<&Object> = doc.of_class(class).collect();
    v.sort_by(|a, b| a.text(NAME_KEY).cmp(b.text(NAME_KEY)));
    v
}

pub fn find<'a>(doc: &'a Document, class: &str, name: &str) -> Option<&'a Object> {
    doc.iter()
        .find(|o| o.class == class && o.text(NAME_KEY) == name)
}

pub fn material(o: &Object) -> Option<Material> {
    serde_json::from_str(o.text(DEFINITION_KEY)).ok()
}

pub fn hatch(o: &Object) -> Option<Hatch> {
    serde_json::from_str(o.text(DEFINITION_KEY)).ok()
}

fn json<T: Serialize>(v: &T) -> Value {
    Value::Text(serde_json::to_string(v).expect("a style serializes"))
}

/// Create > Material or Hatch (HLIB-038, HLIB-039): a new style named `name` under `root`.
pub fn create<T: Serialize>(
    doc: &Document,
    root: ObjectId,
    class: &str,
    name: &str,
    def: &T,
) -> Result<(ObjectId, Change), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A style needs a name".into());
    }
    if find(doc, class, name).is_some() {
        return Err(format!("There is already a style named {name}"));
    }
    let mut o = Object::new(class);
    o.parent = Some(root);
    o.props.insert_raw(NAME_KEY, 0, Value::Text(name.into()));
    o.props.insert_raw(DEFINITION_KEY, 0, json(def));
    Ok((o.id, Change::Insert(o)))
}

/// The change saving style `id`'s definition (the editor's OK).
pub fn save<T: Serialize>(id: ObjectId, def: &T) -> Change {
    Change::set(id, DEFINITION_KEY, json(def))
}

/// Copy (HLIB-038): a duplicate named "… copy", "… copy 2" ….
pub fn copy(doc: &Document, id: ObjectId) -> Result<(ObjectId, Change), String> {
    let o = doc.get(id).ok_or("No such style")?;
    let base = format!("{} copy", o.text(NAME_KEY));
    let name = std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| find(doc, &o.class, n).is_none())
        .expect("a free name exists");
    let mut c = o.clone();
    c.id = ObjectId::new();
    c.props.insert_raw(NAME_KEY, 0, Value::Text(name));
    Ok((c.id, Change::Insert(c)))
}

/// The material object `o` shows (HLIB-038, HPRJ-075): its own copy, else the library
/// material it names (a surface protection part through its material field).
pub fn material_of(doc: &Document, o: &Object) -> Option<Material> {
    serde_json::from_str(material_text(doc, o)?).ok()
}

/// The definition of [`material_of`] as it is stored: what a drawing that shows many objects
/// tells materials apart by without reading each.
pub fn material_text<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a str> {
    let own = o.text(OWN_MATERIAL_KEY);
    if !own.is_empty() {
        return Some(own);
    }
    let name = match o.text(MATERIAL_KEY) {
        "" => o.text(crate::harness_special::MATERIAL_KEY),
        n => n,
    };
    find(doc, MATERIAL_CLASS, name).map(|m| m.text(DEFINITION_KEY))
}

/// The hatch object `o` shows (HDOC-045): its own copy, else the library hatch it names.
pub fn hatch_of(doc: &Document, o: &Object) -> Option<Hatch> {
    if let Ok(h) = serde_json::from_str(o.text(OWN_HATCH_KEY)) {
        return Some(h);
    }
    let name = match o.text(HATCH_KEY) {
        "" => o.text(crate::harness_special::HATCH_KEY),
        n => n,
    };
    find(doc, HATCH_CLASS, name).and_then(hatch)
}

/// The hatch an object has on one drawing only (HDOC-045): under the nailboard or cable
/// drawing, naming the object, and with a hatch assigned as an object of a document has it.
pub const DRAWING_CLASS: &str = "harness_drawing_style";
pub const DRAWING_OF_KEY: &str = "harness_drawing_style.of";

/// Object `of`'s hatch for drawing `board` alone, if it has one.
pub fn on_drawing(doc: &Document, board: ObjectId, of: ObjectId) -> Option<&Object> {
    let of = of.to_string();
    doc.children(board)
        .find(|o| o.class == DRAWING_CLASS && o.text(DRAWING_OF_KEY) == of)
}

/// The change giving object `of` a hatch of its own on drawing `board`: at first the one it
/// has everywhere.
pub fn add_to_drawing(doc: &Document, board: ObjectId, of: ObjectId) -> Result<Change, String> {
    if on_drawing(doc, board, of).is_some() {
        return Err("The object has a hatch on this drawing already".into());
    }
    let from = doc.get(of).ok_or("No such object")?;
    let mut o = Object::new(DRAWING_CLASS);
    o.parent = Some(board);
    o.props
        .insert_raw(DRAWING_OF_KEY, 0, Value::Text(of.to_string()));
    for key in keys(HATCH_CLASS) {
        if let Some(v) = from.get(key) {
            o.props.insert_raw(key, 0, v.clone());
        }
    }
    Ok(Change::Insert(o))
}

/// The keys a style of class `class` is assigned with: by its name, and as an own copy.
fn keys(class: &str) -> [&'static str; 2] {
    if class == HATCH_CLASS {
        [HATCH_KEY, OWN_HATCH_KEY]
    } else {
        [MATERIAL_KEY, OWN_MATERIAL_KEY]
    }
}

/// The style of class `class` assigned to `o` itself: its name, or that it is an own copy.
pub fn assigned<'a>(o: &'a Object, class: &str) -> (&'a str, bool) {
    let [name, own] = keys(class);
    (o.text(name), o.get(own).is_some())
}

/// The changes assigning style `name` of class `class` to object `o`, in place of an own
/// copy it has.
pub fn assign(o: &Object, class: &str, name: &str) -> Vec<Change> {
    let [key, own] = keys(class);
    let mut out = vec![Change::set(o.id, key, Value::Text(name.into()))];
    if o.get(own).is_some() {
        out.push(clear(o.id, own));
    }
    out
}

/// The change bringing library style `name` of class `class` into `project`, so what is
/// assigned it there looks so without the library; none when the project has it.
pub fn bring(project: &Document, library: &Document, class: &str, name: &str) -> Option<Change> {
    if find(project, class, name).is_some() {
        return None;
    }
    let mut c = find(library, class, name)?.clone();
    c.id = ObjectId::new();
    c.parent = crate::part_reference::store(project).map(|o| o.id);
    Some(Change::Insert(c))
}

/// The change giving document object `id` its own material `m` (HPRJ-075: the library is
/// not changed).
pub fn edit_own_material(id: ObjectId, m: &Material) -> Result<Change, String> {
    m.check()?;
    Ok(Change::set(id, OWN_MATERIAL_KEY, json(m)))
}

/// The change giving document object `id` its own hatch `h` (HDOC-045).
pub fn edit_own_hatch(id: ObjectId, h: &Hatch) -> Result<Change, String> {
    h.check()?;
    Ok(Change::set(id, OWN_HATCH_KEY, json(h)))
}

fn clear(id: ObjectId, key: &str) -> Change {
    Change::SetProp {
        id,
        key: key.into(),
        slot: 0,
        value: None,
    }
}

/// Reset (HLIB-038, HLIB-039, HPRJ-075): object `o`'s style of class `class` and its own
/// copy removed.
pub fn reset(o: &Object, class: &str) -> Vec<Change> {
    keys(class)
        .into_iter()
        .filter(|k| o.get(k).is_some())
        .map(|k| clear(o.id, k))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_library::ItemType;
    use crate::harness_part::test_library::{item, library};
    use seized_geom::primitives::{Placement, Primitive};

    #[test]
    fn a_transparent_textured_material_on_a_cylinder() {
        let (mut s, root) = library(&[ItemType::Part]);
        let part = item(&mut s, root, ItemType::Part, "P-1");
        let m = Material {
            transparency: 0.4,
            textures: vec![Texture {
                name: "grain.png".into(),
                data: crate::base64::encode(&[137, 80, 78, 71]),
            }],
            diffuse_map: Some("grain.png".into()),
            ..Material::default()
        };
        // T10.29 AC (HLIB-038).
        let (id, c) = create(&s.doc, root, MATERIAL_CLASS, "Glass", &m).unwrap();
        s.commit("material", vec![c]).unwrap();
        assert!(create(&s.doc, root, MATERIAL_CLASS, "Glass", &m).is_err());
        let (cyl, cs) = crate::harness_window3d::add_primitive(
            part,
            &Primitive::Cylinder { r: 5.0, h: 20.0 },
            &Placement::default(),
            "Cylinder",
        )
        .unwrap();
        s.commit("cylinder", cs).unwrap();
        s.commit(
            "assign",
            assign(s.doc.get(cyl).unwrap(), MATERIAL_CLASS, "Glass"),
        )
        .unwrap();
        let shown = material_of(&s.doc, s.doc.get(cyl).unwrap()).unwrap();
        assert!((shown.color()[3] - 0.6).abs() < 1e-6);
        assert_eq!(shown.texture("grain.png"), Some(vec![137, 80, 78, 71]));
        // A map naming no texture is refused.
        let bad = Material {
            diffuse_map: Some("missing.png".into()),
            ..Material::default()
        };
        assert!(bad.check().is_err());
        // Copy names the duplicate; Reset removes the assignment.
        let (c2, c) = copy(&s.doc, id).unwrap();
        s.commit("copy", vec![c]).unwrap();
        assert_eq!(s.doc.get(c2).unwrap().text(NAME_KEY), "Glass copy");
        let cs = reset(s.doc.get(cyl).unwrap(), MATERIAL_CLASS);
        s.commit("reset", cs).unwrap();
        assert!(material_of(&s.doc, s.doc.get(cyl).unwrap()).is_none());
    }

    #[test]
    fn an_own_material_leaves_the_library_unchanged_and_reset_removes_it() {
        let (mut s, root) = library(&[ItemType::Loom]);
        let loom = item(&mut s, root, ItemType::Loom, "L-1");
        let (lib, c) =
            create(&s.doc, root, MATERIAL_CLASS, "Rubber", &Material::default()).unwrap();
        s.commit("material", vec![c]).unwrap();
        // A surface protection names it through its material field.
        s.commit(
            "field",
            vec![Change::set(
                loom,
                crate::harness_special::MATERIAL_KEY,
                Value::Text("Rubber".into()),
            )],
        )
        .unwrap();
        assert_eq!(
            material_of(&s.doc, s.doc.get(loom).unwrap()),
            Some(Material::default())
        );
        // T10.29 AC (HPRJ-075): a diffuse texture set on a placed housing shows, the library
        // keeps its material, and Reset removes it.
        let mut placed = Object::new("harness_placed_test");
        placed
            .props
            .insert_raw(MATERIAL_KEY, 0, Value::Text("Rubber".into()));
        let pid = placed.id;
        let mut doc = s.doc.clone();
        doc.insert(placed);
        let own = Material {
            textures: vec![Texture {
                name: "t".into(),
                data: crate::base64::encode(b"img"),
            }],
            diffuse_map: Some("t".into()),
            ..Material::default()
        };
        if let Change::SetProp {
            key,
            value: Some(v),
            ..
        } = edit_own_material(pid, &own).unwrap()
        {
            doc.get_mut(pid).unwrap().props.insert_raw(&key, 0, v);
        }
        assert_eq!(material_of(&doc, doc.get(pid).unwrap()), Some(own));
        assert_eq!(material(doc.get(lib).unwrap()), Some(Material::default()));
        for c in reset(doc.get(pid).unwrap(), MATERIAL_CLASS) {
            if let Change::SetProp { key, .. } = c {
                doc.get_mut(pid).unwrap().props.remove(&key, 0);
            }
        }
        assert!(material_of(&doc, doc.get(pid).unwrap()).is_none());
    }

    #[test]
    fn a_hatch_preview_shows_outline_baseline_and_lines() {
        // T10.29 AC (HLIB-039): outline and baseline in the preview.
        let h = Hatch {
            outline: Some(Outline {
                shape: OutlineShape::Square,
                distance: 20.0,
                width: 4.0,
                height: 4.0,
                thickness: 0.3,
                offset: 2.0,
                baseline: true,
            }),
            ..Hatch::default()
        };
        let p = preview(&h);
        // The rectangle, five squares and their five baselines.
        assert_eq!(p.len(), 1 + 5 + 5);
        assert!(
            p.iter()
                .any(|(s, _)| matches!(s, Shape::Polyline { closed: true, .. }))
        );
        // T10.29 AC (HDOC-045): enabling the first line at 45 degrees adds 45° lines.
        let with_line = Hatch {
            first: Some(HatchLine {
                angle: 45.0,
                distance: 5.0,
                thickness: 0.2,
                offset: 0.0,
            }),
            ..h.clone()
        };
        let q = preview(&with_line);
        let diagonal: Vec<&Shape> = q
            .iter()
            .map(|(s, _)| s)
            .filter(|s| match s {
                Shape::Line { a, b } => {
                    let d = *b - *a;
                    ((d.y / d.x).abs() - 1.0).abs() < 1e-6
                }
                _ => false,
            })
            .collect();
        assert!(diagonal.len() > 10, "{}", diagonal.len());
        // Every line stays inside the band and the path.
        for s in &diagonal {
            let b = s.bounds();
            assert!(b.min.y >= -10.0 - 1e-6 && b.max.y <= 10.0 + 1e-6);
            assert!(b.min.x >= -1e-6 && b.max.x <= 100.0 + 1e-6);
        }
        assert!(
            Hatch {
                first: Some(HatchLine {
                    angle: 0.0,
                    distance: 0.0,
                    thickness: 0.1,
                    offset: 0.0
                }),
                ..Hatch::default()
            }
            .check()
            .is_err()
        );
    }
}
