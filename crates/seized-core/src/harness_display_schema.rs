//! The settings of a display configuration set (T10.70, T14.24, ADR-0283; spec HDOC-012,
//! HDOC-013, HDOC-014): one list for nailboards and cable drawings, built from the kinds of
//! object a drawing shows. A kind has a line (colour, type, thickness), a text (font, size,
//! colour, angle), or both, and the settings that are its own.

use std::sync::LazyLock;

use crate::format::{Choice, LineType};
use crate::harness_display::Setting;

/// The drawings a setting is for (HDOC-011: nailboards and cable drawings have different
/// lists).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    Both,
    Nailboard,
    CableDrawing,
}

impl On {
    pub fn applies(self, cable_drawing: bool) -> bool {
        match self {
            On::Both => true,
            On::Nailboard => !cable_drawing,
            On::CableDrawing => cable_drawing,
        }
    }
}

/// One setting: its key (`kind.setting`), the kind it belongs to, its label, its default,
/// the switch it shows only under, and the texts it takes when it is a choice.
#[derive(Debug, Clone)]
pub struct Def {
    pub key: String,
    pub group: &'static str,
    pub label: &'static str,
    pub default: Setting,
    pub shown_when: Option<&'static str>,
    pub choices: Vec<&'static str>,
    pub on: On,
}

/// The shapes of a text box (HDOC-012, HDOC-022).
pub const BOXES: [&str; 5] = ["Rectangle", "Corners", "Circle", "Ellipse", "Line"];
/// The shapes of a pointer (HDOC-012, HDOC-022).
pub const POINTERS: [&str; 7] = ["None", "Point", "Square", "Plus", "Cross", "Star", "Arrow"];
/// Where an automatic dimension of a tie, clip, label or splice is attached (HDOC-014).
pub const ATTACH: [&str; 3] = ["Center", "Left edge", "Right edge"];
/// How a cable drawing shows the wires at a connectable object (HDOC-014).
pub const WIRES: [&str; 2] = ["As one path", "Individually"];
pub const SIDES: [&str; 2] = ["Above", "Below"];
/// Where a balloon's quantifier stands.
pub const QUANTIFIER: [&str; 4] = ["Right", "Left", "Above", "Below"];
/// A pin note's text (HDOC-013, HDOC-040).
pub const NOTES: [&str; 4] = ["Object and pin", "Pin", "Wire", "Pin and wire"];
/// Where notes stand against the line they belong to (HDOC-013).
pub const ALIGNMENTS: [&str; 3] = ["Middle", "Top", "Bottom"];

/// The kinds of object with a tag of their own (HDOC-013, HDOC-014: per organizer).
pub const ORGANIZERS: [&str; 3] = ["bundle", "cable", "protection"];

struct Builder(Vec<Def>);

struct Kind<'a> {
    b: &'a mut Builder,
    key: &'static str,
    group: &'static str,
    on: On,
}

fn color(c: i64) -> Setting {
    Setting::Color(c)
}
fn on(b: bool) -> Setting {
    Setting::Bool(b)
}
fn number(x: f64) -> Setting {
    Setting::Number(x)
}
fn text(t: &str) -> Setting {
    Setting::Text(t.into())
}

impl Builder {
    fn kind(&mut self, key: &'static str, group: &'static str, on: On) -> Kind<'_> {
        Kind {
            b: self,
            key,
            group,
            on,
        }
    }
}

impl Kind<'_> {
    fn set(self, setting: &str, label: &'static str, default: Setting) -> Self {
        self.b.0.push(Def {
            key: format!("{}.{setting}", self.key),
            group: self.group,
            label,
            default,
            shown_when: None,
            choices: Vec::new(),
            on: self.on,
        });
        self
    }

    /// The setting just added is for `on` only.
    fn only(self, on: On) -> Self {
        self.b.0.last_mut().expect("a setting").on = on;
        self
    }

    /// Whether a cable drawing places the part's other 2D windows too (HDOC-014).
    fn views(self) -> Self {
        self.set("views", "Place additional views", on(false))
            .only(On::CableDrawing)
    }

    /// The setting just added shows while the switch `key` is on.
    fn under(self, key: &'static str) -> Self {
        self.b.0.last_mut().expect("a setting").shown_when = Some(key);
        self
    }

    fn choice(self, setting: &str, label: &'static str, choices: &[&'static str]) -> Self {
        let k = self.set(setting, label, text(choices[0]));
        k.b.0.last_mut().expect("a setting").choices = choices.to_vec();
        k
    }

    fn line(self) -> Self {
        let types: Vec<&'static str> = LineType::ALL.iter().map(|t| t.name()).collect();
        self.set("color", "Color", color(0))
            .choice("line_type", "Line type", &types)
            // 0: the layer's.
            .set("thickness", "Line thickness", number(0.0))
    }

    fn text(self) -> Self {
        self.set("font", "Font", number(1.0))
            .set("text_size", "Text size", number(3.5))
            .set("text_color", "Text color", color(0))
            .set("text_angle", "Text rotation", number(0.0))
    }

    fn place(self) -> Self {
        self.set("place", "Place", on(true))
    }

    /// The tag of a bundle, cable or protection.
    fn tag(self) -> Self {
        self.set("apply_color", "Apply color of the 3D document", on(false))
            .set("place", "Place tag", on(false))
            .set("distance", "Distance", number(12.0))
            .set("leader_angle", "Leader line angle", number(60.0))
            .set("show_leader", "Show leader line", on(true))
            .set("spacing", "Spacing", number(2.0))
            // A hatch of the project's style library in place of the object's own.
            .set("hatch", "Hatch", text(""))
    }
}

/// Every setting, in the order it is shown.
pub static SCHEMA: LazyLock<Vec<Def>> = LazyLock::new(|| {
    use On::{Both, CableDrawing, Nailboard};
    let mut b = Builder(Vec::new());
    b.kind("annotation", "Annotations", Both)
        .line()
        .text()
        .set("box_visible", "Show text box", on(true))
        .choice("box", "Text box", &BOXES)
        .choice("pointer", "Pointer", &POINTERS)
        .set("pointer_size", "Pointer size", number(2.0));
    b.kind("balloon", "Balloons", Both)
        .line()
        .text()
        .set("distance", "Distance", number(17.0))
        .set("angle", "Leader line angle", number(45.0))
        .set("box_visible", "Show text box", on(true))
        .choice(
            "box",
            "Text box",
            &["Circle", "Rectangle", "Corners", "Ellipse", "Line"],
        )
        .choice("pointer", "Pointer", &POINTERS)
        .set("pointer_size", "Pointer size", number(2.0))
        .set("show_accessory", "A balloon per accessory", on(false))
        .choice(
            "accessory_box",
            "Accessory text box",
            &["Circle", "Rectangle", "Corners", "Ellipse", "Line"],
        )
        .under("balloon.show_accessory")
        .set("aggregate", "Aggregate accessories", on(false))
        .choice("quantifier_position", "Quantifier position", &QUANTIFIER)
        .under("balloon.aggregate")
        .set("quantifier_angle", "Quantifier rotation", number(0.0))
        .under("balloon.aggregate")
        .set("quantifier_font", "Quantifier font", number(1.0))
        .under("balloon.aggregate")
        .set("quantifier_color", "Quantifier color", color(0))
        .under("balloon.aggregate");
    b.kind("dimension", "Dimensions", Both)
        .line()
        .set("font", "Font", number(1.0))
        .set("text_size", "Text size", number(3.5))
        .set("prefix", "Prefix", text(""))
        .set("suffix", "Suffix", text(""))
        .set("show_units", "Show units", on(false))
        .set("text_distance", "Text distance", number(1.0));
    b.kind("control_point", "Control points", Both)
        .line()
        .set("size", "Size", number(2.0))
        .set("show", "Show symbol", on(true))
        .set("round_radii", "Round bending radii", on(true))
        .only(Nailboard);
    b.kind("pin", "Pins", Both)
        .line()
        .set("size", "Size", number(3.0))
        .set("show_terminal", "Show wire terminal", on(false))
        .only(Nailboard)
        .set("notes", "Default note", on(true))
        .choice("note", "Note type", &NOTES)
        .set("font", "Font", number(1.0))
        .set("text_size", "Text size", number(3.5));
    b.kind("bundle", "Bundles", Both).line().tag();
    b.kind("cable", "Cables", Both)
        .line()
        .tag()
        .set("insulation", "Show insulation", on(true))
        .only(CableDrawing)
        .set("shield", "Show shield", on(true))
        .only(CableDrawing)
        .set("twist", "Show twist", on(true))
        .only(CableDrawing);
    b.kind("wire", "Wires", Both).line().set(
        "apply_color",
        "Apply color of the 3D document",
        on(false),
    );
    b.kind("protection", "Surface protections", Both)
        .line()
        .tag();
    b.kind("cable_tie", "Cable ties", Both)
        .place()
        .line()
        .set("drawing", "Show drawing", on(true))
        .set("symbol", "Show symbol", on(true))
        .views();
    b.kind("clip", "Clips", Both)
        .place()
        .line()
        .set("drawing", "Show drawing", on(true))
        .set("symbol", "Show symbol", on(true))
        .views();
    b.kind("label", "Labels", Both)
        .place()
        .line()
        .text()
        .set("height", "Height", number(6.0))
        .set("drawing", "Show drawing", on(true))
        .set("symbol", "Show symbol", on(true))
        .views();
    b.kind("special", "Special components", Both)
        .place()
        .line()
        .set("drawing", "Show drawing", on(true))
        .set("symbol", "Show symbol", on(true))
        .set("pins", "Show 2D pins", on(true))
        .set("diagram", "Place special component diagrams", on(false))
        .set("diagram_color", "Diagram color", color(0))
        .set("leg_length", "Leg length", number(30.0))
        .set("leg_font", "Leg font", number(1.0))
        .choice(
            "leg_text",
            "Leg text",
            &["Pin and wire", "Pin", "Wire", "Color"],
        )
        .views();
    b.kind("connectable_symbol", "Connectable object symbols", Both)
        .place()
        .line()
        .set("pins", "Show 2D pins", on(true))
        .views();
    b.kind("connectable", "Connectable object drawings", CableDrawing)
        .choice("wires", "Show wires", &WIRES)
        .set("name", "Show name", on(true));
    b.kind("wire_symbol", "Wire symbols", Both)
        .set("place", "Place", on(false))
        .set("part", "Part number", text(""));
    b.kind("fan_point", "Fan points", Nailboard)
        .line()
        .text()
        .set("place", "Place", on(false))
        .set("fan_in", "Fan in", on(false))
        .set("span", "Wire span", number(40.0))
        .set("length", "Size", number(20.0))
        .set("pin_symbol", "Show pin symbol", on(true))
        .set("pin_size", "Pin size", number(1.5))
        .set("pin_notes", "Pin notes", on(true))
        .choice(
            "note",
            "Note type",
            &["Pin", "Wire", "Pin and wire", "Object and pin"],
        )
        .choice("align", "Note alignment", &ALIGNMENTS)
        .set("inner_notes", "Inner pin notes", on(false))
        .choice(
            "inner_note",
            "Inner note type",
            &["Length", "Wire", "Pin", "Color"],
        )
        .under("fan_point.inner_notes")
        .set("inner_prefix", "Inner note prefix", text(""))
        .under("fan_point.inner_notes")
        .set("inner_offset", "Inner note offset", number(1.0))
        .under("fan_point.inner_notes")
        .set(
            "structureless",
            "Structureless reference designation",
            on(false),
        );
    b.kind("loop", "Loops", Both)
        .set("place", "Place", on(true))
        .line()
        .choice("position", "Position", &SIDES)
        .set("diameter", "Loop diameter", number(10.0));
    b.kind("coating", "Coatings", CableDrawing)
        .place()
        .line()
        // 0: the 3D document's.
        .set("length", "Length", number(0.0))
        .set("width", "Width", number(4.0));
    b.kind("shrink", "Shrink tubing overlaps", CableDrawing)
        .place()
        .line()
        // Below 0: the 3D document's.
        .set("outer", "Outer overlap", number(-1.0))
        .set("inner", "Inner overlap", number(-1.0))
        .set("show_inner", "Show inner line", on(true));
    b.kind("auto", "Automatic dimensions", CableDrawing)
        .set("branches", "Branch lengths", on(true))
        .set("total", "Total length", on(true))
        .set(
            "total_other",
            "Total length in the other connector mode",
            on(false),
        )
        .set("protections", "Surface protections and bundles", on(false))
        .set("cables", "Cables, insulation, shield and twist", on(false))
        .set("exposed", "Exposed wire lengths", on(false))
        .set("marks", "Labels, clips, cable ties and splices", on(false))
        .choice("attach", "Attached at", &ATTACH)
        .under("auto.marks");
    b.kind("wire_harness", "Wire harnesses", Nailboard).set(
        "retain_positions",
        "Retain positions",
        on(false),
    );
    b.0
});

/// Setting `key`'s definition.
pub fn def(key: &str) -> Option<&'static Def> {
    SCHEMA.iter().find(|d| d.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_there_once_and_its_switch_exists() {
        for (k, d) in SCHEMA.iter().enumerate() {
            assert!(
                !SCHEMA[..k].iter().any(|x| x.key == d.key),
                "{} is there twice",
                d.key
            );
            if let Some(s) = d.shown_when {
                assert_eq!(
                    def(s).map(|d| matches!(d.default, Setting::Bool(_))),
                    Some(true),
                    "{s}"
                );
            }
            if !d.choices.is_empty() {
                assert_eq!(d.default, Setting::Text(d.choices[0].into()), "{}", d.key);
            }
        }
        // HDOC-011: nailboards and cable drawings have different lists.
        let keys = |cable| {
            SCHEMA
                .iter()
                .filter(|d| d.on.applies(cable))
                .map(|d| d.key.as_str())
                .collect::<Vec<_>>()
        };
        assert!(keys(false).contains(&"fan_point.span") && !keys(true).contains(&"fan_point.span"));
        assert!(keys(true).contains(&"coating.width") && !keys(false).contains(&"coating.width"));
    }
}
