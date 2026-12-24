//! Bending exports (T8.27 part 2, ADR-0141; spec MFG-032, MFG-033, MFG-047): what the copper
//! NC (XML), copper DXF and pipe-bending exports write, and their schemes. The files
//! themselves are written in `seized-io`.

use serde::{Deserialize, Serialize};

use crate::bending::{self, Unfold};
use crate::copper as cu;
use crate::copper_rail::Rail;
use crate::drilling::{Cutout, DrillType};
use crate::format::Choice;
use crate::free_route3d as fr;
use crate::logic3d as lg;
use crate::machining::{DxfLayer, DxfScheme, Feature, Naming, Output};
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use seized_geom::view3d::{Vec3, v3};

/// A stamping tool of the machine's tool list (MFG-032): a drill type and its dimensions
/// (0 matches any).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StampTool {
    pub kind: i64,
    pub dimensions: [f64; 3],
}

impl StampTool {
    fn fits(&self, c: &Cutout) -> bool {
        self.kind == c.kind.code()
            && self
                .dimensions
                .iter()
                .zip(c.dimensions)
                .all(|(want, have)| *want == 0.0 || (want - have).abs() < 1e-6)
    }
}

/// The copper NC scheme (MFG-032).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopperNcScheme {
    pub output: Output,
    pub material: String,
    /// The name the machine stores an item's steps under.
    pub item_naming: Naming,
    /// The stamping tools the machine has; a cut-out without one is not exported.
    pub tools: Vec<StampTool>,
}

impl Default for CopperNcScheme {
    fn default() -> Self {
        CopperNcScheme {
            output: Output::default(),
            material: "Cu".into(),
            item_naming: Naming::ItemDesignation,
            tools: Vec::new(),
        }
    }
}

/// The copper DXF scheme (MFG-033): the NC-DXF scheme's layers for the rectangle and the
/// cut-outs, and the bending groups'.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CopperDxfScheme {
    pub dxf: DxfScheme,
    pub bend_lines: DxfLayer,
    pub bend_extents: DxfLayer,
    pub bend_notes: DxfLayer,
}

impl Default for CopperDxfScheme {
    fn default() -> Self {
        let mut dxf = DxfScheme::default();
        dxf.field.layer = "CU_OUTLINE".into();
        // Only the bending notes carry text by default.
        dxf.hole_text.on = false;
        dxf.thread_text.on = false;
        CopperDxfScheme {
            dxf,
            bend_lines: DxfLayer {
                on: true,
                layer: "CU_BEND_LINES".into(),
                color: 1,
            },
            bend_extents: DxfLayer {
                on: true,
                layer: "CU_BEND_EXTENTS".into(),
                color: 8,
            },
            bend_notes: DxfLayer {
                on: true,
                layer: "CU_BEND_NOTES".into(),
                color: 3,
            },
        }
    }
}

/// The pipe-bending scheme (MFG-047): output and file names only.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PipeScheme {
    pub output: Output,
}

/// One copper item for the XML (MFG-032).
#[derive(Debug, Clone, PartialEq)]
pub struct CopperItem {
    pub name: String,
    pub material: String,
    pub width: f64,
    pub thickness: f64,
    pub unfold: Unfold,
    /// The punchings with their stamping tools.
    pub punchings: Vec<Cutout>,
}

/// The rails a copper export takes (MFG-032): the selected busbars and the busbars of
/// selected bundles; every busbar for the whole project. Unbent ones come for sawing.
pub fn rails(doc: &Document, selected: &[ObjectId], whole_project: bool) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    let mut push = |id: ObjectId| {
        if !out.contains(&id) {
            out.push(id);
        }
    };
    if whole_project {
        doc.of_class(crate::function::CLASS)
            .filter(|o| cu::is(o) || unbent(o))
            .for_each(|o| push(o.id));
    } else {
        for id in selected {
            let Some(o) = doc.get(*id) else { continue };
            if cu::is(o) || unbent(o) {
                push(o.id);
            } else if o.class == cu::BUNDLE_CLASS {
                cu::rails_of(doc, o.id).iter().for_each(|r| push(r.id));
            } else if let Some(b) = cu::bundle_of(o) {
                cu::rails_of(doc, b).iter().for_each(|r| push(r.id));
            }
        }
    }
    out
}

/// Whether `o` is a busbar that was never bent: a rail of a busbar system or a placed part.
fn unbent(o: &Object) -> bool {
    o.text(crate::function::DEFINITION_KEY) == cu::DEFINITION
        && !cu::is(o)
        && Rail::read(o).is_none_or(|r| r.bends().is_empty())
}

/// Busbar `o` laid flat, with its thickness (MFG-030, MFG-032).
pub fn unfolded(doc: &Document, o: &Object) -> Result<(Unfold, f64), String> {
    if let Some(rail) = cu::rail(o) {
        let u = bending::unfold(doc, o).ok_or(
            "No unfolded length: the bending table lacks an entry (run Update part placements)",
        )?;
        return Ok((u, rail.thickness));
    }
    let flat = unbent(o).then(|| lies_flat(doc, o)).flatten();
    flat.ok_or("Neither a bent busbar nor a straight one with a mounting surface".into())
}

/// A straight busbar as its upper mounting surface shows it, with its thickness.
fn lies_flat(doc: &Document, o: &Object) -> Option<(Unfold, f64)> {
    let up = v3(0.0, 0.0, 1.0);
    let top = lg::of_item(doc, o.id).into_iter().find(|s| {
        lg::kind(s) == Some(lg::Kind::MountingSurface)
            && p3::placement(s).apply_direction(up).dot(up) > 0.999
    })?;
    let points = lg::outline(top);
    let range = |v: fn(&(f64, f64)) -> f64| {
        let all = points.iter().map(v);
        let (lo, hi) = (
            all.clone().fold(f64::MAX, f64::min),
            all.fold(f64::MIN, f64::max),
        );
        (lo, hi - lo)
    };
    let ((x0, along), (y0, across)) = (range(|p| p.0), range(|p| p.1));
    let turned = across > along;
    let cutouts = doc
        .children(top.id)
        .filter_map(|c| Some(crate::drilling::cutout_of(c)?.0))
        .map(|mut cutout| {
            let (x, y) = (cutout.at.0 - x0, cutout.at.1 - y0);
            cutout.at = if turned { (y, along - x) } else { (x, y) };
            if turned && cutout.kind.turns() {
                cutout.angle = (cutout.angle - 90.0).rem_euclid(360.0);
            }
            Feature {
                cutout,
                item: None,
                mirrored: false,
            }
        })
        .collect();
    let unfold = Unfold {
        length: along.max(across),
        width: along.min(across),
        bends: Vec::new(),
        cutouts,
    };
    (unfold.width > 0.0).then(|| (unfold, p3::placement(top).translation.z.abs()))
}

/// The XML item of rail `o` (MFG-032), and why it or its punchings were not exported: no
/// stored unfold, or no stamping tool for a cut-out.
pub fn copper_item(
    doc: &Document,
    o: &Object,
    name: &str,
    s: &CopperNcScheme,
) -> Result<(CopperItem, Vec<String>), String> {
    let (unfold, thickness) = unfolded(doc, o)?;
    let mut punchings = Vec::new();
    let mut left_out = Vec::new();
    for f in &unfold.cutouts {
        let c = &f.cutout;
        if s.tools.iter().any(|t| t.fits(c)) {
            punchings.push(c.clone());
        } else {
            left_out.push(format!(
                "{} {} at {:.1}, {:.1}: no stamping tool",
                c.kind.name(),
                dimensions(c),
                c.at.0,
                c.at.1
            ));
        }
    }
    Ok((
        CopperItem {
            name: name.to_string(),
            material: s.material.clone(),
            width: unfold.width,
            thickness,
            unfold,
            punchings,
        },
        left_out,
    ))
}

fn dimensions(c: &Cutout) -> String {
    let n = c.kind.dimensions().len().max(1);
    c.dimensions[..n]
        .iter()
        .map(|d| format!("{d}"))
        .collect::<Vec<_>>()
        .join(" x ")
}

/// One pipe for the pipe-bending XML (MFG-047).
#[derive(Debug, Clone, PartialEq)]
pub struct PipeItem {
    pub name: String,
    pub points: Vec<Vec3>,
    /// Each elbow's radius; 0 for the default.
    pub radii: Vec<f64>,
    /// Of the pipe's part, mm, where it has them.
    pub diameter: Option<f64>,
    pub wall: Option<f64>,
}

/// The piping runs a pipe-bending export takes (MFG-047): runs selected or of selected
/// connections; every run for the whole project.
pub fn pipes<'a>(doc: &'a Document, selected: &[ObjectId], whole_project: bool) -> Vec<&'a Object> {
    doc.of_class(fr::RUN_CLASS)
        .filter(|r| {
            whole_project
                || selected.contains(&r.id)
                || selected
                    .iter()
                    .any(|s| r.text(fr::CONNECTION_KEY) == s.to_string())
        })
        .collect()
}

/// The pipe-bending item of run `r` named `name` (MFG-047).
pub fn pipe_item(doc: &Document, r: &Object, name: &str) -> PipeItem {
    let run = fr::Run::of(r);
    let connection = ObjectId::parse(r.text(fr::CONNECTION_KEY)).and_then(|id| doc.get(id));
    let measure = |key| crate::route3d::wire_measure(doc, connection?, key);
    PipeItem {
        name: name.to_string(),
        points: run.points,
        radii: run.radii,
        diameter: measure("part.outside_diameter"),
        wall: measure("part.wall_thickness"),
    }
}

/// Whether `c` is a drill or thread hole (round punchings in the XML).
pub fn round(c: &Cutout) -> bool {
    matches!(c.kind, DrillType::Drill | DrillType::Thread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drilling::Subtype;

    #[test]
    fn a_hole_without_its_stamping_tool_is_left_out() {
        // MFG-032 AC (the core half): a 9 mm hole with only a 13 mm tool is not punched.
        let hole = |d| Cutout {
            kind: DrillType::Drill,
            subtype: Subtype::Square,
            at: (50.0, 15.0),
            angle: 0.0,
            dimensions: [d, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let tool = StampTool {
            kind: DrillType::Drill.code(),
            dimensions: [13.0, 0.0, 0.0],
        };
        assert!(tool.fits(&hole(13.0)));
        assert!(!tool.fits(&hole(9.0)));
        let any = StampTool {
            kind: DrillType::Drill.code(),
            dimensions: [0.0; 3],
        };
        assert!(any.fits(&hole(9.0)));
    }
}
