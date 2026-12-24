//! VRML 1.0 and 2.0 (HPRJ-042): groups and transforms with their face sets, height fields and
//! solids. Both versions are nodes with fields in text; they differ in how a tree is walked.

use std::collections::HashMap;
use std::rc::Rc;

use seized_core::export3d::ModelNode;
use seized_geom::primitives::Primitive;
use seized_geom::view3d::{Vec3, v3};

use super::build::{self, Budget, Mat};

/// A field's value: whichever of these its text holds.
#[derive(Debug, Default)]
struct Value {
    numbers: Vec<f64>,
    words: Vec<String>,
    nodes: Vec<Rc<Entry>>,
}

#[derive(Debug, Default)]
struct Entry {
    kind: String,
    /// The name `DEF` gave it.
    name: String,
    fields: HashMap<String, Value>,
    /// Nodes standing in the node itself: VRML 1.0's children.
    children: Vec<Rc<Entry>>,
}

impl Entry {
    fn numbers(&self, field: &str) -> &[f64] {
        self.fields.get(field).map_or(&[], |v| &v.numbers)
    }

    fn nodes(&self, field: &str) -> &[Rc<Entry>] {
        self.fields.get(field).map_or(&[], |v| &v.nodes)
    }

    fn number(&self, field: &str, default: f64) -> f64 {
        self.numbers(field).first().copied().unwrap_or(default)
    }

    fn vector(&self, field: &str, default: f64) -> Vec3 {
        match *self.numbers(field) {
            [x, y, z, ..] => v3(x, y, z),
            _ => v3(default, default, default),
        }
    }

    fn turn(&self, field: &str) -> Mat {
        match *self.numbers(field) {
            [x, y, z, a, ..] => build::rotation(v3(x, y, z), a),
            _ => build::IDENTITY,
        }
    }

    fn points(&self, field: &str) -> Vec<Vec3> {
        self.numbers(field)
            .as_chunks::<3>()
            .0
            .iter()
            .map(|c| v3(c[0], c[1], c[2]))
            .collect()
    }

    fn says(&self, field: &str, word: &str) -> bool {
        self.fields
            .get(field)
            .is_some_and(|v| v.words.iter().any(|w| w == word))
    }
}

/// The file's words: names, numbers, texts in quotes (kept with their first quote, so they
/// are never names), brackets and braces.
fn words(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let from = at;
        match bytes[at] {
            b'#' => {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
            }
            b'"' => {
                at += 1;
                while at < bytes.len() && bytes[at] != b'"' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
                // An escape may end inside a character of more bytes.
                while !text.is_char_boundary(at) {
                    at += 1;
                }
                out.push(&text[from..at]);
            }
            b'[' | b']' | b'{' | b'}' | b'(' | b')' | b'|' => {
                at += 1;
                out.push(&text[from..at]);
            }
            c if c.is_ascii_whitespace() || c == b',' => at += 1,
            _ => {
                while at < bytes.len()
                    && !bytes[at].is_ascii_whitespace()
                    && !b"[]{}()|,#\"".contains(&bytes[at])
                {
                    at += 1;
                }
                out.push(&text[from..at]);
            }
        }
    }
    out
}

struct Reader<'a> {
    words: Vec<&'a str>,
    at: usize,
    names: HashMap<&'a str, Rc<Entry>>,
}

/// How deep nodes may stand in each other in the text.
const MAX_DEPTH: usize = 128;

impl<'a> Reader<'a> {
    fn peek(&self) -> Option<&'a str> {
        self.words.get(self.at).copied()
    }

    fn next(&mut self) -> Result<&'a str, String> {
        let w = self.peek().ok_or("The VRML file is cut off")?;
        self.at += 1;
        Ok(w)
    }

    /// Whether a node begins here: `DEF`, `USE`, or a type and its brace.
    fn node_ahead(&self) -> bool {
        matches!(self.peek(), Some("DEF" | "USE"))
            || self.words.get(self.at + 1) == Some(&"{") && self.peek() != Some("{")
    }

    /// Skips from an opening bracket or brace past its closing one.
    fn skip(&mut self) -> Result<(), String> {
        let mut open = 0usize;
        loop {
            match self.next()? {
                "[" | "{" => open += 1,
                "]" | "}" => open = open.saturating_sub(1),
                _ => {}
            }
            if open == 0 {
                return Ok(());
            }
        }
    }

    /// Statements that are no node: prototypes and routes, skipped. `true` when there was one.
    fn statement(&mut self) -> Result<bool, String> {
        match self.peek() {
            Some("PROTO") => {
                self.at += 2;
                self.skip()?;
                self.skip()?;
            }
            Some("EXTERNPROTO") => {
                self.at += 2;
                self.skip()?;
                self.skip()?;
            }
            Some("ROUTE") => self.at += 4,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn node(&mut self, depth: usize) -> Result<Rc<Entry>, String> {
        if depth > MAX_DEPTH {
            return Err("The VRML file's nodes are nested too deeply".into());
        }
        let mut name = "";
        let mut kind = self.next()?;
        if kind == "USE" {
            let n = self.next()?;
            return self
                .names
                .get(n)
                .cloned()
                .ok_or_else(|| format!("The VRML file uses {n} before it defines it"));
        }
        if kind == "DEF" {
            name = self.next()?;
            kind = self.next()?;
        }
        let mut out = Entry {
            kind: kind.to_string(),
            name: name.to_string(),
            ..Entry::default()
        };
        if self.next()? != "{" {
            return Err(format!("{kind} has no contents"));
        }
        loop {
            if self.peek() == Some("}") {
                self.at += 1;
                break;
            }
            if self.statement()? {
            } else if self.node_ahead() {
                let c = self.node(depth + 1)?;
                out.children.push(c);
            } else {
                let field = self.next()?;
                let value = self.value(depth)?;
                out.fields.insert(field.to_string(), value);
            }
        }
        let out = Rc::new(out);
        if !name.is_empty() {
            self.names.insert(name, out.clone());
        }
        Ok(out)
    }

    /// A field's value: one list in brackets, or what stands up to the next field's name.
    /// Those begin with a small letter, which no value outside quotes does.
    fn value(&mut self, depth: usize) -> Result<Value, String> {
        let mut out = Value::default();
        let list = self.peek() == Some("[");
        if list {
            self.at += 1;
        }
        loop {
            match self.peek() {
                None => return Err("The VRML file is cut off".into()),
                Some("]") if list => {
                    self.at += 1;
                    return Ok(out);
                }
                Some("}") => return Ok(out),
                Some(_) if self.node_ahead() => {
                    if !list && !(out.nodes.is_empty() && out.words.is_empty()) {
                        return Ok(out);
                    }
                    // A 1.0 node after a field's numbers is the parent's next child.
                    if !list && !out.numbers.is_empty() {
                        return Ok(out);
                    }
                    let n = self.node(depth + 1)?;
                    out.nodes.push(n);
                }
                Some(w) => {
                    if let Ok(n) = number(w) {
                        out.numbers.push(n);
                    } else if !list && w.starts_with(|c: char| c.is_ascii_lowercase()) {
                        return Ok(out);
                    } else {
                        out.words.push(w.to_string());
                    }
                    self.at += 1;
                }
            }
        }
    }
}

fn number(w: &str) -> Result<f64, ()> {
    if let Some(hex) = w.strip_prefix("0x") {
        return u32::from_str_radix(hex, 16).map(f64::from).map_err(|_| ());
    }
    // Rust reads "inf" and "nan" as numbers too; they are words here.
    if !w.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c)) {
        return Err(());
    }
    w.parse().map_err(|_| ())
}

struct Scene {
    budget: Budget,
    /// The kinds of geometry the file has and this reader does not know.
    missing: Vec<String>,
}

/// What VRML 1.0's nodes change for those after them.
#[derive(Clone)]
struct State {
    at: Mat,
    corners: Rc<Vec<Vec3>>,
}

/// The faces `index` cuts out of `corners`: runs of corner numbers, each ended by −1.
fn faces(node: &mut ModelNode, corners: &[Vec3], index: &[f64], clockwise: bool) {
    for run in index.split(|k| *k < 0.0) {
        let mut face: Vec<Vec3> = run
            .iter()
            .filter_map(|k| corners.get(*k as usize).copied())
            .collect();
        if clockwise {
            face.reverse();
        }
        build::polygon(node, &face);
    }
}

impl Scene {
    /// The faces of geometry `g`, with `corners` where the node has none of its own (1.0).
    fn geometry(&mut self, g: &Entry, corners: &[Vec3]) -> Result<ModelNode, String> {
        let mut out = ModelNode::default();
        let axis_up = build::rotation(v3(1.0, 0.0, 0.0), -std::f64::consts::FRAC_PI_2);
        // The program's round solids stand on their base with their axis along Z, VRML's
        // round their middle along Y.
        let round = |out: &mut ModelNode, p: Primitive, h: f64| {
            let m = p.mesh([1.0; 4]);
            out.positions = m.positions;
            out.triangles = m.triangles;
            let down = build::translation(v3(0.0, 0.0, -h / 2.0));
            build::place(out, &build::mul(&axis_up, &down));
        };
        match g.kind.as_str() {
            "IndexedFaceSet" => {
                let own: Vec<Vec3> = g
                    .nodes("coord")
                    .first()
                    .map(|c| c.points("point"))
                    .unwrap_or_default();
                let corners = if own.is_empty() { corners } else { &own };
                let index = g.numbers("coordIndex");
                self.budget.spend(index.len(), 0)?;
                faces(&mut out, corners, index, g.says("ccw", "FALSE"));
            }
            "ElevationGrid" => {
                let (nx, nz) = (g.number("xDimension", 0.0), g.number("zDimension", 0.0));
                let (dx, dz) = (g.number("xSpacing", 1.0), g.number("zSpacing", 1.0));
                let height = g.numbers("height");
                let (nx, nz) = (nx as usize, nz as usize);
                if nx < 2 || nz < 2 || nx.checked_mul(nz).is_none_or(|n| n > height.len()) {
                    return Err("A height field without its heights".into());
                }
                self.budget.spend(nx * nz, 0)?;
                let at = |x: usize, z: usize| v3(x as f64 * dx, height[x + z * nx], z as f64 * dz);
                for z in 0..nz - 1 {
                    for x in 0..nx - 1 {
                        let (a, b) = (at(x, z), at(x + 1, z));
                        let (c, d) = (at(x + 1, z + 1), at(x, z + 1));
                        build::polygon(&mut out, &[a, d, c]);
                        build::polygon(&mut out, &[a, c, b]);
                    }
                }
            }
            "Box" | "Cube" => {
                let s = if g.kind == "Box" {
                    g.vector("size", 2.0)
                } else {
                    v3(
                        g.number("width", 2.0),
                        g.number("height", 2.0),
                        g.number("depth", 2.0),
                    )
                };
                let m = Primitive::Cuboid {
                    dx: s.x,
                    dy: s.y,
                    dz: s.z,
                }
                .mesh([1.0; 4]);
                out.positions = m.positions;
                out.triangles = m.triangles;
            }
            "Cylinder" => {
                let (r, h) = (g.number("radius", 1.0), g.number("height", 2.0));
                round(&mut out, Primitive::Cylinder { r, h }, h);
            }
            "Cone" => {
                let (r1, h) = (g.number("bottomRadius", 1.0), g.number("height", 2.0));
                round(&mut out, Primitive::Cone { r1, r2: 0.0, h }, h);
            }
            "Sphere" => {
                let r = g.number("radius", 1.0);
                round(&mut out, Primitive::Sphere { r }, 0.0);
            }
            // Drawn, but no bodies.
            "IndexedLineSet" | "PointSet" | "Text" | "AsciiText" => {}
            other => {
                let other = other.to_string();
                if !self.missing.contains(&other) {
                    self.missing.push(other);
                }
            }
        }
        self.budget.spend(out.positions.len(), 0)?;
        Ok(out)
    }

    /// Node `n` of a 2.0 file.
    fn node(&mut self, n: &Entry, above: &Mat, depth: usize) -> Result<Option<ModelNode>, String> {
        self.budget.spend(0, depth)?;
        let mut at = *above;
        if n.kind == "Shape" {
            let Some(g) = n.nodes("geometry").first() else {
                return Ok(None);
            };
            let mut out = self.geometry(g, &[])?;
            build::place(&mut out, &at);
            out.name = [&n.name, &g.name]
                .into_iter()
                .find(|n| !n.is_empty())
                .cloned()
                .unwrap_or_default();
            return Ok(out.is_part().then_some(out));
        }
        if n.kind == "Transform" {
            let center = n.vector("center", 0.0);
            let (axes, back) = (n.turn("scaleOrientation"), n.numbers("scaleOrientation"));
            let unturned = match *back {
                [x, y, z, a, ..] => build::rotation(v3(x, y, z), -a),
                _ => build::IDENTITY,
            };
            for m in [
                build::translation(n.vector("translation", 0.0)),
                build::translation(center),
                n.turn("rotation"),
                axes,
                build::scaling(n.vector("scale", 1.0)),
                unturned,
                build::translation(center * -1.0),
            ] {
                at = build::mul(&at, &m);
            }
        }
        let below: &[Rc<Entry>] = match n.kind.as_str() {
            "Switch" => {
                let k = n.number("whichChoice", -1.0);
                let all = n.nodes("choice");
                if k < 0.0 {
                    &[]
                } else {
                    all.get(k as usize).map_or(&[], std::slice::from_ref)
                }
            }
            // The finest comes first.
            "LOD" => n.nodes("level").get(..1).unwrap_or_default(),
            _ => n.nodes("children"),
        };
        let mut out = ModelNode {
            name: n.name.clone(),
            ..ModelNode::default()
        };
        for c in below {
            out.children.extend(self.node(c, &at, depth + 1)?);
        }
        Ok((!out.children.is_empty()).then_some(out))
    }

    /// Node `n` of a 1.0 file: what it adds to `out`, and what it changes for the nodes after
    /// it.
    fn old(
        &mut self,
        n: &Entry,
        state: &mut State,
        out: &mut ModelNode,
        depth: usize,
    ) -> Result<(), String> {
        self.budget.spend(0, depth)?;
        let own = match n.kind.as_str() {
            "Separator" | "WWWAnchor" => {
                let mut inner = state.clone();
                let mut node = ModelNode {
                    name: n.name.clone(),
                    ..ModelNode::default()
                };
                for c in &n.children {
                    self.old(c, &mut inner, &mut node, depth + 1)?;
                }
                if !node.children.is_empty() {
                    out.children.push(node);
                }
                return Ok(());
            }
            "TransformSeparator" => {
                let before = state.at;
                for c in &n.children {
                    self.old(c, state, out, depth + 1)?;
                }
                state.at = before;
                return Ok(());
            }
            "Group" => {
                for c in &n.children {
                    self.old(c, state, out, depth + 1)?;
                }
                return Ok(());
            }
            "LOD" => {
                if let Some(c) = n.children.first() {
                    self.old(c, state, out, depth + 1)?;
                }
                return Ok(());
            }
            "Switch" => {
                let k = n.number("whichChild", -1.0);
                for (i, c) in n.children.iter().enumerate() {
                    // −3 stands for all.
                    if k == -3.0 || k == i as f64 {
                        self.old(c, state, out, depth + 1)?;
                    }
                }
                return Ok(());
            }
            "Coordinate3" => {
                state.corners = Rc::new(n.points("point"));
                return Ok(());
            }
            "Translation" => build::translation(n.vector("translation", 0.0)),
            "Rotation" => n.turn("rotation"),
            "Scale" => build::scaling(n.vector("scaleFactor", 1.0)),
            "MatrixTransform" => match n.numbers("matrix").try_into() {
                // Rows for points standing on the left are columns for those on the right.
                Ok(m) => m,
                Err(_) => return Ok(()),
            },
            "Transform" => {
                let center = n.vector("center", 0.0);
                [
                    build::translation(n.vector("translation", 0.0)),
                    build::translation(center),
                    n.turn("rotation"),
                    build::scaling(n.vector("scaleFactor", 1.0)),
                    build::translation(center * -1.0),
                ]
                .iter()
                .fold(build::IDENTITY, |a, b| build::mul(&a, b))
            }
            "IndexedFaceSet" | "Cube" | "Cylinder" | "Cone" | "Sphere" => {
                let corners = state.corners.clone();
                let mut part = self.geometry(n, &corners)?;
                build::place(&mut part, &state.at);
                part.name.clone_from(&n.name);
                if part.is_part() {
                    out.children.push(part);
                }
                return Ok(());
            }
            _ => return Ok(()),
        };
        state.at = build::mul(&state.at, &own);
        Ok(())
    }
}

/// The file's bodies in millimetres with z upwards, and the kinds of geometry left out; one
/// of its units is `unit` mm. The formats say metres, but CAD systems also write the unit they
/// draw in, and no file says which (HLIB-069).
pub fn read(name: &str, text: &str, unit: f64) -> Result<(ModelNode, Vec<String>), String> {
    let old = text.starts_with("#VRML V1.0");
    if !old && !text.starts_with("#VRML V2.0") {
        return Err("This is no VRML file".into());
    }
    let mut r = Reader {
        words: words(text),
        at: 0,
        names: HashMap::new(),
    };
    let mut roots = Vec::new();
    while r.peek().is_some() {
        if !r.statement()? {
            let n = r.node(0)?;
            roots.push(n);
        }
    }
    let mut scene = Scene {
        budget: Budget::new(),
        missing: Vec::new(),
    };
    let mut file = super::file_node(name, Vec::new());
    let k = unit / 1000.0;
    let upright = build::mul(&build::scaling(v3(k, k, k)), &super::FROM_METRES);
    let mut state = State {
        at: upright,
        corners: Rc::default(),
    };
    for n in &roots {
        if old {
            scene.old(n, &mut state, &mut file, 0)?;
        } else {
            let node = scene.node(n, &upright, 0)?;
            file.children.extend(node);
        }
    }
    Ok((file, scene.missing))
}
