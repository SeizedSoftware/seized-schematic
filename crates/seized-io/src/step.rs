//! STEP import (T8.3, T14.11; ADR-0120, ADR-0241; spec P3D-048): AP203, AP214 and AP242
//! (ADR-0161) files read into part models with face tags, colours and feature edges, placed
//! as the file's assembly structure places them.
//!
//! [`part21`] reads the file's records, [`structure`] what surrounds the geometry,
//! [`shape`] builds [`curve`]s and [`surface`]s from their entities and [`face`] meshes them.

pub(crate) mod curve;
pub(crate) mod face;
pub(crate) mod part21;
mod shape;
pub(crate) mod structure;
pub(crate) mod surface;

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use seized_geom::model3d::{Model, Rigid};

pub use structure::{Aid, Node};
use structure::{File, strings};

/// The import settings (P3D-048), project settings in the application.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// Degree of detailing, 1 (coarse) to 5 (fine).
    pub detail: u8,
    /// Each solid its own item; ignored for assemblies, which are always separated.
    pub separate: bool,
    /// Closed objects facing inward turned round; not combined with `separate`.
    pub correct_normals: bool,
    /// Surface models that enclose nothing are read too (HLIB-069).
    pub surfaces: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            detail: 3,
            separate: false,
            correct_normals: false,
            surfaces: true,
        }
    }
}

/// The tessellation tolerance as a share of an object's bounding-box diagonal, by degree
/// of detailing (ADR-0120).
pub fn tolerance_share(detail: u8) -> f64 {
    match detail.clamp(1, 5) {
        1 => 0.02,
        2 => 0.01,
        3 => 0.005,
        4 => 0.0025,
        _ => 0.001,
    }
}

/// One item of the import: its model in its own coordinates (mm) and where the file puts it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub model: Model,
    pub placement: Rigid,
    /// The node of [`Imported::nodes`] it belongs to.
    pub node: Option<usize>,
    /// It comes from a surface model.
    pub surface: bool,
}

/// What an import gives: its items, and whether the file was an assembly (P3D-048: then
/// the items are always separate).
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub items: Vec<Item>,
    pub assembly: bool,
    /// The product structure: assemblies and parts, a parent before its children.
    pub nodes: Vec<Node>,
    /// The faces left out because they could not be read, each with the reason.
    pub missing: Vec<String>,
    /// The file's named coordinate systems and planes.
    pub aids: Vec<Aid>,
}

/// How far an import has come, and the wish to end it: shared with the thread it runs on.
#[derive(Debug, Default)]
pub struct Progress {
    permille: AtomicU32,
    cancelled: AtomicBool,
}

/// The error of an import that was cancelled.
pub const CANCELLED: &str = "The import was cancelled";

impl Progress {
    /// The share of the work that reading the records is.
    const PARSED: f64 = 0.2;

    /// The share done, 0 to 1.
    pub fn share(&self) -> f32 {
        self.permille.load(Ordering::Relaxed) as f32 / 1000.0
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    /// `share` of the stretch `from..to` is done; an error when the import shall end.
    fn step(&self, from: f64, to: f64, share: f64) -> Result<(), String> {
        let done = from + (to - from) * share;
        self.permille
            .store((done * 1000.0) as u32, Ordering::Relaxed);
        if self.cancelled.load(Ordering::Relaxed) {
            Err(CANCELLED.into())
        } else {
            Ok(())
        }
    }
}

/// Imports STEP file text (P3D-048). An error says why the file is refused: its schema, its
/// unit, or that nothing in it can be read. Single faces that cannot be read are left out
/// and named in [`Imported::missing`].
pub fn import(text: &str, settings: &Settings) -> Result<Imported, String> {
    import_with(text, settings, &Progress::default())
}

/// [`import`], reporting to and cancelled through `progress`.
pub fn import_with(
    text: &str,
    settings: &Settings,
    progress: &Progress,
) -> Result<Imported, String> {
    let data = part21::parse(text, |s| progress.step(0.0, Progress::PARSED, s)).map_err(|e| {
        if e == CANCELLED {
            e
        } else {
            format!("This is not a readable STEP file: {e}")
        }
    })?;
    let file = File::new(data)?;
    check_schema(&file)?;
    let mut solids = file.solids();
    if solids.is_empty() {
        return Err("The STEP file has no solid or surface model".into());
    }
    if !settings.surfaces {
        solids.retain(|s| !s.surface);
        if solids.is_empty() {
            return Err(
                "The STEP file has only surfaces, which the settings leave out of imports".into(),
            );
        }
    }
    let structure::Placements {
        of: placements,
        nodes,
        assembly,
        aids,
    } = file.placements(&mut solids)?;
    let mut shapes = shape::Shapes::new(&file);
    let models = shapes.models(&solids, tolerance_share(settings.detail), progress)?;
    let mut items = Vec::new();
    for (solid, model) in solids.iter().zip(models) {
        // A solid none of whose faces could be read is among the missing.
        if model.triangles.is_empty() {
            continue;
        }
        for (placement, node) in placements.get(&solid.id).into_iter().flatten() {
            items.push(Item {
                name: solid.name.clone(),
                model: model.clone(),
                placement: *placement,
                node: *node,
                surface: solid.surface,
            });
        }
    }
    if settings.correct_normals {
        for item in &mut items {
            if item.model.signed_volume() < 0.0 {
                item.model.flip();
            }
        }
    }
    if !settings.separate && !assembly && items.len() > 1 {
        let mut merged = Model::default();
        for i in &items {
            merged.append(&i.model.transformed(&i.placement));
        }
        let name = file.product_name().unwrap_or_else(|| items[0].name.clone());
        items = vec![Item {
            name,
            model: merged,
            placement: Rigid::IDENTITY,
            node: None,
            surface: false,
        }];
    }
    Ok(Imported {
        items,
        assembly,
        nodes,
        missing: shapes.missing,
        aids,
    })
}

fn check_schema(file: &File) -> Result<(), String> {
    let schema = file
        .header("FILE_SCHEMA")
        .map(|r| {
            r.params
                .iter()
                .flat_map(strings)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let upper = schema.to_ascii_uppercase();
    // AP242 shares the Part 42 geometry and topology we read (ADR-0161).
    if upper.contains("AUTOMOTIVE_DESIGN")
        || upper.contains("CONFIG_CONTROL_DESIGN")
        || upper.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING")
    {
        Ok(())
    } else {
        Err(format!(
            "The STEP schema {} is not supported: only AP203, AP214 and AP242 files are imported",
            if schema.is_empty() { "(none)" } else { &schema }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::model3d::FaceKind;
    use seized_geom::view3d::v3;

    const CYLINDER: &str = include_str!("../tests/data/step/cylinder.step");
    const PAIR: &str = include_str!("../tests/data/step/two_solids.step");
    const ASSEMBLY: &str = include_str!("../tests/data/step/assembly.step");

    #[test]
    fn a_vendor_style_ap214_part_is_tessellated_with_face_tags() {
        // P3D-048: an AP214 file renders; ADR-0120: its faces tagged from the B-rep.
        let i = import(CYLINDER, &Settings::default()).unwrap();
        assert!(!i.assembly);
        let [item] = &i.items[..] else { panic!() };
        assert_eq!(item.name, "Spacer");
        let (lo, hi) = item.model.bounds().unwrap();
        assert!(
            (hi.z - 10.0).abs() < 1e-3 && lo.z.abs() < 1e-3,
            "{lo:?} {hi:?}"
        );
        assert!((hi.x - 5.0).abs() < 1e-3);
        let kinds: Vec<FaceKind> = item.model.faces.iter().map(|f| f.kind).collect();
        assert!(kinds.iter().any(|k| matches!(
            k,
            FaceKind::Cylinder { radius, .. } if (*radius - 5.0).abs() < 1e-9
        )));
        assert_eq!(
            kinds
                .iter()
                .filter(|k| matches!(k, FaceKind::Plane { .. }))
                .count(),
            2
        );
        assert!(!item.model.edges.is_empty());
        // Finer detailing, more triangles.
        let fine = import(
            CYLINDER,
            &Settings {
                detail: 5,
                ..Settings::default()
            },
        )
        .unwrap();
        assert!(fine.items[0].model.triangles.len() > item.model.triangles.len());
    }

    #[test]
    fn separate_items_off_gives_one_item_on_gives_one_per_solid() {
        // P3D-048 AC.
        let one = import(PAIR, &Settings::default()).unwrap();
        assert_eq!(one.items.len(), 1);
        assert_eq!(one.items[0].name, "Bracket");
        let two = import(
            PAIR,
            &Settings {
                separate: true,
                ..Settings::default()
            },
        )
        .unwrap();
        let names: Vec<&str> = two.items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, ["Block", "Pin"]);
        // A solid without a name is called after its product.
        let unnamed =
            only(&CYLINDER.replace("MANIFOLD_SOLID_BREP('Spacer'", "MANIFOLD_SOLID_BREP(''"));
        assert_eq!(unnamed.name, "Spacer");
        let merged = one.items[0].model.triangles.len();
        let parts: usize = two.items.iter().map(|i| i.model.triangles.len()).sum();
        assert_eq!(merged, parts);
    }

    #[test]
    fn assemblies_are_separated_and_placed() {
        // P3D-048: assemblies are always separate; each occurrence placed by its
        // item-defined transformation.
        let a = import(ASSEMBLY, &Settings::default()).unwrap();
        assert!(a.assembly);
        assert_eq!(a.items.len(), 2);
        let mut xs: Vec<f64> = a
            .items
            .iter()
            .map(|i| i.placement.apply(v3(0.0, 0.0, 0.0)).x)
            .collect();
        xs.sort_by(f64::total_cmp);
        assert!(
            (xs[0] - 0.0).abs() < 1e-9 && (xs[1] - 20.0).abs() < 1e-9,
            "{xs:?}"
        );
        // The second occurrence is turned upside down.
        let up = a
            .items
            .iter()
            .map(|i| i.placement.apply_direction(v3(0.0, 0.0, 1.0)).z)
            .fold(f64::INFINITY, f64::min);
        assert!((up + 1.0).abs() < 1e-9);
    }

    #[test]
    fn unsupported_files_are_refused_naming_why() {
        // A surface nobody knows leaves its face out, by name; nothing readable is refused.
        let i = import(
            &CYLINDER.replace("PLANE('',#25)", "BLOBBY_SURFACE('',#25)"),
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(i.missing.len(), 1);
        assert!(
            i.missing[0].contains("BLOBBY_SURFACE (#54)"),
            "{:?}",
            i.missing
        );
        assert_eq!(i.items[0].model.faces.len(), 2);
        let e = import(
            &CYLINDER.replace("ADVANCED_FACE", "BLOBBY_FACE"),
            &Settings::default(),
        )
        .unwrap_err();
        assert!(e.contains("BLOBBY_FACE"), "{e}");
        // AP209 (structural analysis) is a schema we do not read; AP242 we do (ADR-0161).
        let e = import(
            &CYLINDER.replace(
                "AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }",
                "STRUCTURAL_ANALYSIS_DESIGN",
            ),
            &Settings::default(),
        )
        .unwrap_err();
        assert!(e.contains("STRUCTURAL_ANALYSIS_DESIGN"), "{e}");
        assert!(
            import(
                &CYLINDER.replace(
                    "AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }",
                    "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF",
                ),
                &Settings::default(),
            )
            .is_ok()
        );
        let e = import(
            &CYLINDER.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT(.PICO.,.METRE.)"),
            &Settings::default(),
        )
        .unwrap_err();
        assert!(e.contains("PICOMETRE"), "{e}");
        assert!(import("not a step file", &Settings::default()).is_err());
        // A record number or an integer too large for any type is an error, not a panic.
        let huge = "99999999999999999999";
        for (from, to) in [
            ("#59 =", format!("#{huge} =")),
            ("#58);", format!("#{huge});")),
        ] {
            assert!(CYLINDER.contains(from));
            let _ = import(&CYLINDER.replace(from, &to), &Settings::default());
        }
        let line = format!("#{huge}=CARTESIAN_POINT('',(0.,0.,0.));");
        let e = import(
            &CYLINDER.replace("ENDSEC;\nEND-ISO", &format!("{line}\nENDSEC;\nEND-ISO")),
            &Settings::default(),
        )
        .unwrap_err();
        assert!(e.contains("line"), "{e}");
    }

    #[test]
    fn units_convert_to_millimetres_and_inward_normals_are_corrected() {
        let metres = import(
            &CYLINDER.replace("SI_UNIT(.MILLI.,.METRE.)", "SI_UNIT($,.METRE.)"),
            &Settings::default(),
        )
        .unwrap();
        let (_, hi) = metres.items[0].model.bounds().unwrap();
        assert!((hi.z - 10_000.0).abs() < 1e-2, "{hi:?}");
        let plain = import(CYLINDER, &Settings::default()).unwrap();
        assert!(plain.items[0].model.signed_volume() > 0.0);
        // Every face turned round: the solid faces inward until corrected (P3D-048).
        let inward = CYLINDER.replace(
            "#56 = CLOSED_SHELL('',(#45,#50,#55));",
            "#56 = CLOSED_SHELL('',(#901,#902,#903));\n#901 = ORIENTED_FACE('',*,#45,.F.);\n\
             #902 = ORIENTED_FACE('',*,#50,.F.);\n#903 = ORIENTED_FACE('',*,#55,.F.);",
        );
        let raw = import(&inward, &Settings::default()).unwrap();
        assert!(raw.items[0].model.signed_volume() < 0.0);
        let corrected = import(
            &inward,
            &Settings {
                correct_normals: true,
                ..Settings::default()
            },
        )
        .unwrap();
        let m = &corrected.items[0].model;
        assert!(m.signed_volume() > 0.0);
        // The bottom plane's normal points down again after the correction.
        assert!(m.faces.iter().any(|f| matches!(
            f.kind,
            FaceKind::Plane { normal, origin } if normal.z < -0.5 && origin.z.abs() < 1e-9
        )));
    }

    /// The cylinder with `from` written as `to`, and `more` records after it.
    fn edited(from: &str, to: &str, more: &str) -> String {
        assert!(CYLINDER.contains(from), "{from}");
        CYLINDER
            .replace(from, to)
            .replace("ENDSEC;\nEND-ISO", &format!("{more}\nENDSEC;\nEND-ISO"))
    }

    fn only(text: &str) -> Item {
        let mut i = import(text, &Settings::default()).unwrap();
        assert!(i.missing.is_empty(), "{:?}", i.missing);
        assert_eq!(i.items.len(), 1);
        i.items.remove(0)
    }

    /// A box's shell of flat facets, its records numbered from `n`; the shell is `#n`.
    fn facets(n: usize, lo: f64, hi: f64) -> String {
        let mut out = String::new();
        for i in 0..8 {
            let c = |bit: usize| if i >> bit & 1 == 1 { hi } else { lo };
            out += &format!(
                "#{} = CARTESIAN_POINT('',({:?},{:?},{:?}));\n",
                n + 1 + i,
                c(0),
                c(1),
                c(2)
            );
        }
        let sides = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        for (i, s) in sides.iter().enumerate() {
            let k = n + 10 + 3 * i;
            let at = s.map(|c| format!("#{}", n + 1 + c)).join(",");
            out += &format!(
                "#{k} = POLY_LOOP('',({at}));\n#{} = FACE_OUTER_BOUND('',#{k},.T.);\n\
                 #{} = FACE('',(#{}));\n",
                k + 1,
                k + 2,
                k + 1
            );
        }
        let faces: Vec<String> = (0..6).map(|i| format!("#{}", n + 12 + 3 * i)).collect();
        out + &format!("#{n} = CLOSED_SHELL('',({}));", faces.join(","))
    }

    #[test]
    fn offset_surfaces_and_trimmed_curves_are_the_shapes_they_stand_for() {
        let plain = only(CYLINDER).model.signed_volume();
        // The top as the bottom plane moved up; the seam as a stretch of its line.
        let offset = only(&edited(
            "PLANE('',#25)",
            "OFFSET_SURFACE('',#901,10.,.F.)",
            "#901 = PLANE('',#21);",
        ));
        assert!((offset.model.signed_volume() - plain).abs() < 1e-6);
        let trimmed = only(&edited(
            "EDGE_CURVE('',#28,#29,#36,.T.)",
            "EDGE_CURVE('',#28,#29,#901,.T.)",
            "#901 = TRIMMED_CURVE('',#36,(PARAMETER_VALUE(0.)),(PARAMETER_VALUE(10.)),.T.,.PARAMETER.);",
        ));
        assert!((trimmed.model.signed_volume() - plain).abs() < 1e-6);
    }

    #[test]
    fn faceted_breps_and_voids_are_read() {
        let solid = "MANIFOLD_SOLID_BREP('Spacer',#56)";
        let cube = only(&edited(
            solid,
            "FACETED_BREP('Cube',#900)",
            &facets(900, 0.0, 10.0),
        ));
        assert!((cube.model.signed_volume() - 1000.0).abs() < 1e-6);
        assert_eq!(cube.model.faces.len(), 6);
        // The void's shell is turned round, so its faces look into the hollow.
        let hollow = only(&edited(
            solid,
            "BREP_WITH_VOIDS('Hollow',#900,(#999))",
            &format!(
                "{}\n{}\n#999 = ORIENTED_CLOSED_SHELL('',*,#950,.F.);",
                facets(900, 0.0, 10.0),
                facets(950, 2.0, 4.0)
            ),
        ));
        assert!((hollow.model.signed_volume() - 992.0).abs() < 1e-6);
    }

    #[test]
    fn a_faces_own_colour_goes_before_its_solids() {
        let style = |n: usize, rgb: &str, item: usize| {
            format!(
                "#{n} = STYLED_ITEM('',(#{}),#{item});\n\
                 #{} = PRESENTATION_STYLE_ASSIGNMENT((#{}));\n\
                 #{} = SURFACE_STYLE_USAGE(.BOTH.,#{});\n#{} = SURFACE_SIDE_STYLE('',(#{}));\n\
                 #{} = SURFACE_STYLE_FILL_AREA(#{});\n#{} = FILL_AREA_STYLE('',(#{}));\n\
                 #{} = FILL_AREA_STYLE_COLOUR('',#{});\n#{} = COLOUR_RGB('',{rgb});",
                n + 1,
                n + 1,
                n + 2,
                n + 2,
                n + 3,
                n + 3,
                n + 4,
                n + 4,
                n + 5,
                n + 5,
                n + 6,
                n + 6,
                n + 7,
                n + 7,
            )
        };
        let m = only(&edited(
            "ENDSEC;\nEND-ISO",
            "ENDSEC;\nEND-ISO",
            &format!(
                "{}\n{}",
                style(900, "1.,0.,0.", 57),
                style(950, "0.,0.,1.", 55)
            ),
        ));
        let colors: Vec<_> = m.model.faces.iter().map(|f| f.color).collect();
        let (red, blue) = (Some([255, 0, 0, 255]), Some([0, 0, 255, 255]));
        assert_eq!(colors, [red, red, blue]);
        // A file without colours has none, so the viewer's own colour is used.
        assert!(only(CYLINDER).model.faces.iter().all(|f| f.color.is_none()));
    }

    #[test]
    fn a_mapped_solid_stands_where_it_is_mapped() {
        let text = edited(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#17,#57),#3)",
            "ADVANCED_BREP_SHAPE_REPRESENTATION('',(#17,#901,#902),#3)",
            "#900 = REPRESENTATION_MAP(#17,#903);\n#901 = MAPPED_ITEM('',#900,#17);\n\
             #902 = MAPPED_ITEM('',#900,#904);\n\
             #903 = SHAPE_REPRESENTATION('',(#17,#57),#3);\n\
             #904 = AXIS2_PLACEMENT_3D('',#905,#15,#16);\n\
             #905 = CARTESIAN_POINT('',(30.,0.,0.));",
        );
        let i = import(&text, &Settings::default()).unwrap();
        let bounds: Vec<_> = i
            .items
            .iter()
            .filter_map(|i| i.model.transformed(&i.placement).bounds())
            .collect();
        let lo = bounds.iter().map(|b| b.0.x).fold(f64::INFINITY, f64::min);
        let hi = bounds.iter().map(|b| b.1.x).fold(0.0, f64::max);
        assert!(
            (lo + 5.0).abs() < 0.2 && (hi - 35.0).abs() < 1e-3,
            "{bounds:?}"
        );
    }

    #[test]
    fn an_import_reports_its_progress_and_can_be_cancelled() {
        let p = Progress::default();
        import_with(CYLINDER, &Settings::default(), &p).unwrap();
        assert!(p.share() > 0.99, "{}", p.share());
        let p = Progress::default();
        p.cancel();
        let e = import_with(CYLINDER, &Settings::default(), &p).unwrap_err();
        assert_eq!(e, CANCELLED);
    }

    #[test]
    fn damaged_files_never_panic() {
        // Every tenth byte lost, doubled or turned into another record's number or sign.
        for text in [CYLINDER, ASSEMBLY] {
            for at in (0..text.len()).step_by(10) {
                for with in ["", "9", "-", "#", ",", "$"] {
                    let bad = format!("{}{with}{}", &text[..at], &text[at + 1..]);
                    let _ = import(&bad, &Settings::default());
                }
                let _ = import(&text[..at], &Settings::default());
            }
        }
    }
}
