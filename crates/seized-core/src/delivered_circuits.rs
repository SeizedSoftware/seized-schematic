//! The delivered circuits (T14.7, ADR-0234; spec PRJ-004): drawings described as data, from
//! which both the delivered macros and the pages of the sample basic projects are drawn.
//!
//! `content/circuits.toml` holds the circuits, `content/samples.toml` the sample projects.
//! They are placed through the same functions as the editor's commands, so a delivered
//! drawing is what a user would have drawn, and a test can check it like one.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use seized_geom::{ArcSpan, Point, Shape, pt};
use serde::Deserialize;

use crate::command::{Change, Session};
use crate::device_tag::Completion;
use crate::identifier::Block;
use crate::object::{Object, ObjectId};
use crate::symbol::{Direction, SymbolLibrary, VariantName};
use crate::value::{Lang, MlText, Value};

/// A symbol of a circuit: its function definition's own key (the last part), with `@` and a
/// direction for the variant whose first connection point faces there; its place; the
/// displayed DT; the connection point designations, separated by spaces (a terminal's
/// designation); its function text.
#[derive(Debug, Clone, Deserialize)]
pub struct Placed(
    pub String,
    pub f64,
    pub f64,
    #[serde(default)] pub String,
    #[serde(default)] pub String,
    #[serde(default)] pub String,
);

/// An angle, T-node or double junction by the sides its connection points face (`udr`: up,
/// down and right).
#[derive(Debug, Clone, Deserialize)]
pub struct Junction(pub String, pub f64, pub f64);

/// An interruption point: its name, its place, the side its line leaves to, and whether it
/// is the source of a star.
#[derive(Debug, Clone, Deserialize)]
pub struct Link(
    pub String,
    pub f64,
    pub f64,
    pub String,
    #[serde(default)] pub bool,
);

/// A potential connection point: the potential, its place, the side its line leaves to and
/// the potential type.
#[derive(Debug, Clone, Deserialize)]
pub struct Infeed(pub String, pub f64, pub f64, pub String, pub String);

/// A definition line: from, to and the DT.
#[derive(Debug, Clone, Deserialize)]
pub struct DefinitionLine(
    pub f64,
    pub f64,
    pub f64,
    pub f64,
    #[serde(default)] pub String,
);

/// A text: content, place and size, centred with `true`.
#[derive(Debug, Clone, Deserialize)]
pub struct Text(
    pub String,
    pub f64,
    pub f64,
    pub f64,
    #[serde(default)] pub bool,
);

/// What a circuit is saved as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroKind {
    #[default]
    Window,
    Symbol,
}

/// A delivered circuit.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Circuit {
    /// The macro's file name.
    pub name: String,
    /// The variant it is in the file of its name.
    #[serde(default = "first_letter")]
    pub letter: char,
    /// The subfolder of the macros folder.
    pub folder: String,
    pub description: String,
    #[serde(default)]
    pub kind: MacroKind,
    /// The page it is drawn on (a page type's key).
    #[serde(default = "multi_line")]
    pub page: String,
    #[serde(default = "iec")]
    pub library: String,
    /// The handle; without one, the first symbol's insertion point.
    pub handle: Option<(f64, f64)>,
    #[serde(default)]
    pub symbols: Vec<Placed>,
    #[serde(default)]
    pub junctions: Vec<Junction>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub infeeds: Vec<Infeed>,
    #[serde(default)]
    pub cables: Vec<DefinitionLine>,
    #[serde(default)]
    pub pipings: Vec<DefinitionLine>,
    #[serde(default)]
    pub hoses: Vec<DefinitionLine>,
    /// Polylines, a list of coordinates each; one ending where it starts is closed.
    #[serde(default)]
    pub lines: Vec<Vec<f64>>,
    /// Circles: centre and radius.
    #[serde(default)]
    pub circles: Vec<(f64, f64, f64)>,
    /// Arcs: centre, radius, start angle and sweep.
    #[serde(default)]
    pub arcs: Vec<(f64, f64, f64, f64, f64)>,
    #[serde(default)]
    pub texts: Vec<Text>,
}

fn first_letter() -> char {
    'A'
}

fn multi_line() -> String {
    crate::PageType::SchematicMultiLine.key().into()
}

fn iec() -> String {
    crate::symbol_starter::NAME.into()
}

/// A circuit on a page of a sample project: its name, how far it is moved, and the DTs and
/// interruption points and function texts it shows under another name there.
#[derive(Debug, Clone, Deserialize)]
pub struct Use(
    pub String,
    pub f64,
    pub f64,
    #[serde(default)] pub BTreeMap<String, String>,
);

/// A page of a sample project.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub name: String,
    #[serde(default)]
    pub function: String,
    #[serde(default)]
    pub location: String,
    pub description: String,
    /// Its page type's key.
    #[serde(default = "multi_line")]
    pub page: String,
    #[serde(default)]
    pub circuits: Vec<Use>,
    #[serde(default)]
    pub hoses: Vec<HoseLine>,
}

/// A hose line on a page of a sample project, with everything the configurator sets
/// (FLU-041): its definition line, its DT and its data in the units of DIN 20066.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoseLine {
    pub line: (f64, f64, f64, f64),
    pub tag: String,
    /// Bar.
    pub pressure: f64,
    pub diameter: f64,
    pub hose_type: String,
    /// Millimetres.
    pub length: f64,
    pub manufacturer: String,
    /// Year and month.
    pub date: (i64, i64),
    /// Construction type and series of each fitting.
    pub left: (String, String),
    pub right: (String, String),
    pub torsion: Option<f64>,
}

impl HoseLine {
    /// Draws it on `page` of `session`, configured after `scheme` with the parts of
    /// `central`.
    pub fn draw(
        &self,
        session: &mut Session,
        page: ObjectId,
        scheme: &crate::hose::Scheme,
        central: &crate::object::Document,
        c: &Completion,
    ) -> Result<(), String> {
        let named = |e: String| format!("{}: {e}", self.tag);
        let (x1, y1, x2, y2) = self.line;
        let ends = (pt(x1, y1), pt(x2, y2));
        let kind = Some(crate::cable::ConduitKind::HoseLine);
        let (id, changes) =
            definition_line(session, page, ends, &self.tag, kind, c).map_err(named)?;
        session
            .commit("Draw", changes)
            .map_err(|e| named(e.to_string()))?;
        let mut rows = crate::hose::read(&session.doc, &[id], c);
        let row = rows
            .first_mut()
            .ok_or_else(|| named("no hose line".into()))?;
        row.pressure = Some(self.pressure);
        row.diameter = Some(self.diameter);
        row.hose_type.clone_from(&self.hose_type);
        row.length = Some(self.length);
        row.manufacturer.clone_from(&self.manufacturer);
        row.date = Some(self.date);
        (row.left, row.left_series) = self.left.clone();
        (row.right, row.right_series) = self.right.clone();
        row.torsion = self.torsion;
        let (changes, _) = crate::hose::write_back(&session.doc, Some(central), &rows, scheme, c)
            .map_err(named)?;
        session
            .commit("Draw", changes)
            .map_err(|e| named(e.to_string()))?;
        Ok(())
    }
}

/// A sample basic project (PRJ-004).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub name: String,
    pub description: String,
    /// Its plot frame.
    pub frame: String,
    #[serde(default = "iec")]
    pub library: String,
    /// Its project settings, as text or switch.
    #[serde(default)]
    pub settings: BTreeMap<String, toml::Value>,
    /// Letters of the circuits' DTs shown under other ones (GOST's), after the page's names.
    #[serde(default)]
    pub letters: BTreeMap<String, String>,
    /// PRE-036: with the function lists' properties and forms, sample planning objects and
    /// their automation scheme on a P&I page.
    #[serde(default)]
    pub building_automation: bool,
    /// The delivered forms it carries besides those of every sample project.
    #[serde(default)]
    pub forms: Vec<String>,
    pub pages: Vec<Page>,
}

#[derive(Deserialize)]
struct Circuits {
    circuit: Vec<Circuit>,
}

#[derive(Deserialize)]
struct Samples {
    /// The delivered forms every sample project carries.
    forms: Vec<String>,
    sample: Vec<Sample>,
}

static CIRCUITS: LazyLock<Vec<Circuit>> = LazyLock::new(|| {
    toml::from_str::<Circuits>(include_str!("../content/circuits.toml"))
        .expect("content/circuits.toml")
        .circuit
});

static SAMPLES: LazyLock<Samples> = LazyLock::new(|| {
    toml::from_str(include_str!("../content/samples.toml")).expect("content/samples.toml")
});

/// The delivered circuits.
pub fn circuits() -> &'static [Circuit] {
    &CIRCUITS
}

/// The delivered sample projects.
pub fn samples() -> &'static [Sample] {
    &SAMPLES.sample
}

/// The names of the delivered forms a sample project carries.
pub fn sample_forms() -> &'static [String] {
    &SAMPLES.forms
}

/// The circuit `name`.
pub fn circuit(name: &str) -> Option<&'static Circuit> {
    circuits().iter().find(|c| c.name == name)
}

/// How a circuit is drawn: moved by `offset`, with symbols of `library`, its names changed
/// as `names` and then `letters` say.
pub struct Drawing<'a> {
    pub circuit: &'a Circuit,
    pub library: &'a str,
    pub offset: Point,
    pub names: &'a BTreeMap<String, String>,
    pub letters: &'a BTreeMap<String, String>,
}

fn direction(side: char) -> Result<Direction, String> {
    Ok(match side {
        'u' => Direction::Up,
        'd' => Direction::Down,
        'l' => Direction::Left,
        'r' => Direction::Right,
        _ => return Err(format!("no side {side}")),
    })
}

fn sides(text: &str) -> Result<Vec<Direction>, String> {
    let mut v = text.chars().map(direction).collect::<Result<Vec<_>, _>>()?;
    v.sort_by_key(|d| *d as u8);
    Ok(v)
}

/// The variant of symbol `number` whose connection points face `text`'s sides.
fn facing(lib: &SymbolLibrary, number: u32, text: &str) -> Result<VariantName, String> {
    let wanted = sides(text)?;
    lib.symbols[&number]
        .variants
        .iter()
        .find(|(_, v)| {
            let mut d: Vec<Direction> = v.points.iter().map(|p| p.direction).collect();
            d.sort_by_key(|d| *d as u8);
            d == wanted
        })
        .map(|(name, _)| *name)
        .ok_or_else(|| format!("symbol {number} has no variant facing {text}"))
}

/// The number of the symbol of `lib` whose function definition's own key is `name`, and the
/// variant: A, or the first one whose first point faces the side after `@`.
fn symbol_of(lib: &SymbolLibrary, name: &str) -> Result<(u32, VariantName), String> {
    let (key, side) = name.split_once('@').unwrap_or((name, ""));
    let s = lib
        .symbols
        .values()
        .find(|s| {
            s.function
                .as_deref()
                .is_some_and(|f| f.rsplit('/').next() == Some(key))
        })
        .ok_or_else(|| format!("{} has no symbol of {key}", lib.name))?;
    let Some(side) = side.chars().next() else {
        return Ok((s.number, VariantName::A));
    };
    let side = direction(side)?;
    let v = s
        .variants
        .iter()
        .find(|(_, v)| v.points.first().is_some_and(|p| p.direction == side))
        .ok_or_else(|| format!("{name}: no such variant"))?;
    Ok((s.number, *v.0))
}

fn english(text: &str) -> Value {
    Value::MlText(MlText::single(Lang::new("en"), text.to_string()))
}

impl Drawing<'_> {
    /// `name` as it shows here.
    pub fn renamed(&self, name: &str) -> String {
        let name = self.names.get(name).map_or(name, String::as_str);
        let (sign, rest) = match name.strip_prefix('-') {
            Some(r) => ("-", r),
            None => return name.to_string(),
        };
        let digits = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (letter, number) = rest.split_at(digits);
        match self.letters.get(letter) {
            Some(l) => format!("{sign}{l}{number}"),
            None => name.to_string(),
        }
    }

    fn at(&self, x: f64, y: f64) -> Point {
        pt(x + self.offset.x, y + self.offset.y)
    }

    /// The handle of the macro made of it.
    pub fn handle(&self) -> Point {
        let first = self.circuit.symbols.first().map(|s| (s.1, s.2));
        let (x, y) = self.circuit.handle.or(first).unwrap_or_default();
        self.at(x, y)
    }

    /// Draws it on `page` of `session`, step by step as the editor's commands do, so each
    /// element sees what the ones before it made.
    pub fn draw(
        &self,
        session: &mut Session,
        page: ObjectId,
        c: &Completion,
    ) -> Result<(), String> {
        use crate::connection_symbol as cs;
        let named = |e: String| format!("{}: {e}", self.circuit.name);
        let commit = |s: &mut Session, changes: Vec<Change>| {
            s.commit("Draw", changes).map_err(|e| named(e.to_string()))
        };
        let lib = crate::symbol_starter::catalogue::named(self.library)
            .ok_or_else(|| named(format!("no library {}", self.library)))?;
        for s in &self.circuit.symbols {
            let changes = self.symbol(session, page, &lib, s, c).map_err(named)?;
            commit(session, changes)?;
        }
        let special = cs::library();
        for Junction(to, x, y) in &self.circuit.junctions {
            let number = match to.len() {
                2 => cs::ANGLE,
                3 => cs::T_NODE,
                _ => cs::DOUBLE_JUNCTION,
            };
            let p = cs::Placement {
                number,
                variant: facing(&special, number, to).map_err(named)?,
                target_variant: 1,
                specify_targets: true,
                draw_as_point: false,
            };
            let (_, changes) = cs::place(&session.doc, page, &p, self.at(*x, *y)).map_err(named)?;
            commit(session, changes)?;
        }
        for Infeed(name, x, y, side, kind) in &self.circuit.infeeds {
            use crate::point_logic::Potential;
            let kind = Potential::ALL
                .iter()
                .find(|p| p.label() == *kind)
                .ok_or_else(|| named(format!("no potential type {kind}")))?;
            let data = [
                (crate::potential::NAME_KEY, Value::Text(name.clone())),
                (crate::potential::TYPE_KEY, Value::Int(kind.code())),
            ];
            let (_, changes) = crate::potential::place_point(
                &session.doc,
                page,
                self.at(*x, *y),
                facing(&special, cs::POTENTIAL_CONNECTION_POINT, side).map_err(named)?,
                &data,
            )
            .map_err(named)?;
            commit(session, changes)?;
        }
        for Link(name, x, y, side, star) in &self.circuit.links {
            let mut p = crate::interruption::Placement::new(
                facing(&special, cs::INTERRUPTION_POINT, side).map_err(named)?,
                vec![(Block::Device, self.renamed(name))],
            );
            p.star_source = *star;
            let (_, changes) = crate::interruption::place(&session.doc, page, self.at(*x, *y), &p)
                .map_err(named)?;
            commit(session, changes)?;
        }
        use crate::cable::ConduitKind;
        for (lines, kind) in [
            (&self.circuit.cables, None),
            (&self.circuit.pipings, Some(ConduitKind::Piping)),
            (&self.circuit.hoses, Some(ConduitKind::HoseLine)),
        ] {
            for DefinitionLine(x1, y1, x2, y2, tag) in lines {
                let ends = (self.at(*x1, *y1), self.at(*x2, *y2));
                let tag = self.renamed(tag);
                let (_, changes) =
                    definition_line(session, page, ends, &tag, kind, c).map_err(named)?;
                commit(session, changes)?;
            }
        }
        let graphics = self.graphics(page);
        if !graphics.is_empty() {
            commit(session, graphics)?;
        }
        Ok(())
    }

    fn symbol(
        &self,
        session: &Session,
        page: ObjectId,
        lib: &SymbolLibrary,
        Placed(name, x, y, tag, points, text): &Placed,
        c: &Completion,
    ) -> Result<Vec<Change>, String> {
        let (number, variant) = symbol_of(lib, name)?;
        let (_, mut changes) = crate::component::place(
            &session.doc,
            page,
            &lib.name,
            &lib.symbols[&number],
            variant,
            self.at(*x, *y),
            c,
        )
        .map_err(|e| format!("{name} at {x}, {y}: {e}"))?;
        if let Some(Change::Insert(o)) = changes.first_mut() {
            if !tag.is_empty() {
                set_tag(o, &self.renamed(tag));
            }
            if crate::terminal::is_terminal(o) {
                o.props.insert_raw(
                    crate::terminal::DESIGNATION_KEY,
                    0,
                    Value::Text(points.clone()),
                );
            } else {
                for (k, d) in points.split_whitespace().enumerate() {
                    o.props.insert_raw(
                        crate::symbol::POINT_DESIGNATION,
                        k as u16 + 1,
                        Value::Text(d.into()),
                    );
                }
            }
            // Placed with a tag of its own, it was the main function of that device.
            if !tag.is_empty() {
                let key = crate::function::Function(o).device_key(c);
                let has_main = crate::function::devices(&session.doc, c)
                    .iter()
                    .any(|d| d.tag == key && d.main.is_some());
                if has_main {
                    o.props
                        .insert_raw(crate::function::MAIN_KEY, 0, Value::Bool(false));
                }
            }
            if !text.is_empty() {
                o.props.insert_raw(
                    crate::function::FUNCTION_TEXT_KEY,
                    0,
                    english(&self.renamed(text)),
                );
            }
        }
        Ok(changes)
    }

    fn graphics(&self, page: ObjectId) -> Vec<Change> {
        use crate::format::Choice;
        let k = self.circuit;
        let mut shapes = Vec::new();
        for line in &k.lines {
            let mut points: Vec<Point> = line
                .as_chunks()
                .0
                .iter()
                .map(|[x, y]| self.at(*x, *y))
                .collect();
            let closed = points.len() > 2 && points.first() == points.last();
            if closed {
                points.pop();
            }
            shapes.push(match points[..] {
                [a, b] => Shape::Line { a, b },
                _ => Shape::Polyline {
                    points,
                    closed,
                    bulges: Vec::new(),
                },
            });
        }
        shapes.extend(k.circles.iter().map(|(x, y, radius)| Shape::Circle {
            center: self.at(*x, *y),
            radius: *radius,
        }));
        shapes.extend(k.arcs.iter().map(|(x, y, radius, start, sweep)| {
            Shape::Arc(ArcSpan {
                center: self.at(*x, *y),
                radius: *radius,
                start: *start,
                sweep: *sweep,
            })
        }));
        let texts = k.texts.iter().map(|Text(content, x, y, size, centred)| {
            use crate::text::{ALIGNMENT_KEY, Alignment, CONTENT_KEY, SIZE_KEY, new_text};
            let align = if *centred {
                Alignment::MiddleCentre
            } else {
                Alignment::MiddleLeft
            };
            new_text(
                page,
                self.at(*x, *y),
                [
                    (CONTENT_KEY, english(content)),
                    (SIZE_KEY, Value::Coord(*size)),
                    (ALIGNMENT_KEY, Value::Int(align.code())),
                ],
            )
            .1
        });
        shapes
            .into_iter()
            .map(|s| crate::graphics::new_element(page, s).1)
            .chain(texts)
            .collect()
    }
}

/// A cable's definition line between `ends`, or that of a conduit, piping or hose line of
/// `kind`; without a `tag`, with the next free DT.
fn definition_line(
    session: &Session,
    page: ObjectId,
    ends: (Point, Point),
    tag: &str,
    kind: Option<crate::cable::ConduitKind>,
    c: &Completion,
) -> Result<(ObjectId, Vec<Change>), String> {
    let (id, mut changes) = crate::cable::new_line(&session.doc, page, ends.0, ends.1, false, c)?;
    if let Some(Change::Insert(o)) = changes.first_mut() {
        if !tag.is_empty() {
            set_tag(o, tag);
        }
        if let Some(kind) = kind {
            o.props.insert_raw(
                crate::function::DEFINITION_KEY,
                0,
                Value::Text(kind.definition_key()),
            );
        }
    }
    Ok((id, changes))
}

/// Gives function `o` the displayed DT `tag`, a device identifier with its sign.
fn set_tag(o: &mut Object, tag: &str) {
    o.props.insert_raw(
        Block::Device.key(),
        0,
        Value::Text(tag.trim_start_matches('-').into()),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_names_and_sample_names_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for c in circuits() {
            assert!(seen.insert((&c.name, c.letter)), "{} {}", c.name, c.letter);
            assert!(crate::PageType::from_key(&c.page).is_some(), "{}", c.name);
            assert!(
                !c.name.contains(['/', '\\', ':']),
                "{}: a file name",
                c.name
            );
        }
        let names: std::collections::BTreeSet<_> = samples().iter().map(|s| &s.name).collect();
        assert_eq!(names.len(), samples().len());
    }

    #[test]
    fn samples_use_circuits_forms_and_frames_that_exist() {
        for s in samples() {
            assert!(
                crate::plot_frame::built_in()
                    .iter()
                    .any(|f| f.name == s.frame),
                "{}: no frame {}",
                s.name,
                s.frame
            );
            for u in s.pages.iter().flat_map(|p| &p.circuits) {
                assert!(circuit(&u.0).is_some(), "{}: no circuit {}", s.name, u.0);
            }
        }
        for f in sample_forms() {
            assert!(crate::form_starter::named(f).is_some(), "no form {f}");
        }
    }
}
