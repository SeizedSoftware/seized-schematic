//! The application's actions and menu layout (T0.3, spec UI-025).

use std::path::PathBuf;

use seized_core::PageType;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry};
use seized_core::ribbon::{Command, Entry, Group, Item, QuickAccess, QuickAccessItem, Ribbon, Tab};
use seized_store::project_file::OpenMode;

use crate::curves::Curve;
use crate::state::{AppState, Dialog};
use crate::tools::Tool;

const fn def(
    id: &'static str,
    label: &'static str,
    description: &'static str,
    shortcut: Option<&'static str>,
) -> ActionDef {
    ActionDef::new(id, label, description).shortcut(shortcut)
}

/// The Insert > PLC connection point commands (PLC-011): command, label and starter symbol.
pub(crate) const PLC_POINTS: [(&str, &str, u32); 7] = [
    ("insert.plc_point_di", "Digital input", 35),
    ("insert.plc_point_do", "Digital output", 47),
    ("insert.plc_point_ai", "Analog input", 48),
    ("insert.plc_point_ao", "Analog output", 49),
    ("insert.plc_point_ps", "Power supply", 50),
    ("insert.plc_point_cps", "Card power supply", 51),
    ("insert.plc_bus_port", "Bus port", 52),
];

/// Starts placing the starter library's terminal (TRM-022, TRM-024).
fn start_terminals(s: &mut AppState) -> Result<(), ActionError> {
    start_starter(
        s,
        23,
        seized_core::function_definitions::ReportRole::Terminal,
        "The project's symbols have no terminal",
    )
}

/// Starts placing starter symbol `number`, which must be a function of `role`.
fn start_starter(
    s: &mut AppState,
    number: u32,
    role: seized_core::function_definitions::ReportRole,
    missing: &str,
) -> Result<(), ActionError> {
    let doc = &s
        .session()
        .ok_or_else(|| fail("no project is open".into()))?
        .doc;
    let library = seized_core::symbol_starter::NAME;
    let ok = seized_core::component::symbol(doc, library, number)
        .and_then(|sym| sym.function.clone())
        .and_then(|f| {
            seized_core::function_definitions::library()
                .get(&f)
                .map(|d| d.report)
        })
        == Some(role);
    if !ok {
        return Err(fail(missing.into()));
    }
    s.start_tool(crate::tools::Tool::PlaceSymbol {
        library: library.into(),
        number,
        variant: seized_core::symbol::VariantName::A,
        ctrl_travel: 0.0,
        first: None,
        existing: Vec::new(),
    });
    Ok(())
}

pub(crate) fn fail(e: String) -> ActionError {
    ActionError::Failed(e)
}

/// The parameters of the actions that take some (API-058).
mod params {
    use seized_core::action::Param;

    pub const PROJECT_NEW: &[Param] = &[
        Param::optional("name", "The new project's name", ""),
        Param::optional("dir", "Its folder", "the projects folder"),
        Param::optional(
            "basic",
            "The basic project it is created from; it opens for shared editing",
            "",
        ),
    ];
    pub const PROJECT_OPEN: &[Param] = &[
        Param::optional("path", "The project file", ""),
        Param::optional("mode", "How it opens", "default").one_of(&[
            "default",
            "exclusive",
            "readonly",
        ]),
    ];
    pub const PROJECT_BACKUP: &[Param] = &[
        Param::optional(
            "target",
            "The backup file; without it the Back up dialog opens",
            "",
        ),
        Param::optional("description", "The backup's description", ""),
        Param::optional(
            "referenced",
            "1 also backs up referenced external files",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    pub const EXPORT_FILE: &[Param] = &[
        Param::optional("file", "The output file", ""),
        Param::optional(
            "entire",
            "1 for the whole project, else the selected pages",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    pub const EXPORT_DIR: &[Param] = &[
        Param::optional("dir", "The output folder", ""),
        Param::optional(
            "entire",
            "1 for the whole project, else the selected pages",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    pub const PAGE_NEW: &[Param] = &[
        Param::optional("type", "The page type", "schematic").one_of(&[
            "schematic",
            "single_line",
            "overview",
            "graphics",
            "panel_layout",
            "fluid",
            "pid",
            "title_page",
            "report",
            "external",
            "topology",
            "fluid_overview",
            "pre_planning",
        ]),
        Param::optional("name", "The page name", ""),
        Param::optional("description", "The page description", ""),
        Param::optional("function", "Its function designation", ""),
        Param::optional("location", "Its location designation", ""),
    ];
    pub const REGENERATE: &[Param] =
        &[
            Param::optional("regenerate", "true regenerates every connection", "false")
                .one_of(&["true", "false"]),
        ];
    pub const SETTINGS_SET: &[Param] = &[
        Param::required("path", "The setting's path, e.g. user.gui.language"),
        Param::required("value", "Its new value, as text"),
    ];
    pub const SETTINGS_RESET: &[Param] = &[Param::required(
        "prefix",
        "The settings whose path starts with it",
    )];
    pub const SETTINGS_OPEN: &[Param] = &[Param::optional(
        "search",
        "Text the settings tree is filtered by",
        "",
    )];
    pub const STEPS: &[Param] = &[Param::optional("steps", "How many steps", "1")];
    pub const WORKSPACE: &[Param] = &[Param::optional(
        "apply",
        "A workspace to switch to instead of the dialog",
        "",
    )];
}

fn page_type_arg(args: &ActionContext) -> Result<PageType, ActionError> {
    match args.get("type") {
        None => Ok(PageType::SchematicMultiLine),
        Some(k) => PageType::from_key(k).ok_or_else(|| fail(format!("unknown page type '{k}'"))),
    }
}

fn open_mode_arg(args: &ActionContext) -> Result<OpenMode, ActionError> {
    match args.get("mode") {
        None => Ok(OpenMode::Default),
        Some(m) => OpenMode::from_key(m).ok_or_else(|| fail(format!("unknown open mode '{m}'"))),
    }
}

pub fn build_registry() -> ActionRegistry<AppState> {
    let mut r = ActionRegistry::new();

    // Project
    r.register(
        def(
            "project.new",
            "New project…",
            "Create a new project; without a name the New project page opens",
            Some("Ctrl+N"),
        )
        .params(params::PROJECT_NEW),
        |s: &mut AppState, a| match a.get("name") {
            Some(name) => {
                let dir = a
                    .get("dir")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| s.projects_dir.clone());
                match a.get("basic").filter(|b| !b.is_empty()) {
                    Some(basic) => s
                        .create_project_from_basic(
                            &dir,
                            name,
                            std::path::Path::new(basic),
                            &Default::default(),
                        )
                        .map_err(fail),
                    None => s.create_project(&dir, name).map_err(fail),
                }
            }
            None => {
                let page = s.new_page_state();
                s.open_backstage(Some(page), false);
                Ok(())
            }
        },
    );
    r.register(
        def(
            "project.open",
            "Open project…",
            "Open a project; without a path the Open page opens",
            Some("Ctrl+O"),
        )
        .params(params::PROJECT_OPEN),
        |s: &mut AppState, a| match a.get("path") {
            Some(path) => {
                let mode = open_mode_arg(a)?;
                s.open_project(&PathBuf::from(path), mode).map_err(fail)
            }
            None => {
                let page = s.open_page_state();
                s.open_backstage(Some(page), false);
                Ok(())
            }
        },
    );
    r.register(
        def(
            "project.close",
            "Close project",
            "Close the current project",
            None,
        ),
        |s: &mut AppState, _| {
            s.close_project();
            Ok(())
        },
    );
    r.enabled_when("project.close", AppState::has_project);
    r.register(
        def(
            "project.close_all",
            "Close all projects",
            "Close every open project",
            None,
        ),
        |s: &mut AppState, _| {
            s.close_all_projects();
            Ok(())
        },
    );
    r.enabled_when("project.close_all", |s| !s.others.is_empty());
    r.register(
        def(
            "project.delete",
            "Delete project…",
            "Close the current project and move it to the trash",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_backstage(Some(crate::backstage::Page::Delete { error: None }), false);
            Ok(())
        },
    );
    r.enabled_when("project.delete", AppState::can_edit);
    r.register(
        def(
            "project.save_basic",
            "Create basic project…",
            "Save the project as a basic project, a template for new projects",
            None,
        ),
        |s: &mut AppState, _| {
            let page = s.save_basic_page_state();
            s.open_backstage(Some(page), false);
            Ok(())
        },
    );
    r.enabled_when("project.save_basic", AppState::has_project);
    r.register(
        def(
            "data.structure_identifiers",
            "Structure identifiers…",
            "Manage the structure identifiers of the project: order, names, descriptions",
            None,
        ),
        |s: &mut AppState, _| s.open_identifier_editor().map_err(fail),
    );
    r.enabled_when("data.structure_identifiers", AppState::has_project);
    r.register(
        def(
            "project.copy",
            "Copy project…",
            "Copy the project, entirely or in part",
            None,
        ),
        |s: &mut AppState, _| {
            let source = s
                .project
                .as_ref()
                .ok_or_else(|| fail("no project is open".into()))?
                .path
                .clone();
            s.backstage = None;
            s.dialog = Some(s.copy_project_dialog(&source));
            Ok(())
        },
    );
    r.enabled_when("project.copy", AppState::has_project);
    r.register(
        def(
            "project.backup",
            "Back up project…",
            "Back up the project to a single file, with a description",
            None,
        )
        .params(params::PROJECT_BACKUP),
        |s: &mut AppState, a| {
            let project = s
                .project
                .as_ref()
                .ok_or_else(|| fail("no project is open".into()))?
                .path
                .clone();
            s.backstage = None;
            let mut d = s.backup_dialog(vec![project]);
            match a.get("target") {
                // Without the dialog, e.g. from the command line (API-010).
                Some(target) => {
                    let target = PathBuf::from(target);
                    d.target_dir = target
                        .parent()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    d.file_name = target
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .ok_or_else(|| fail("'target' names no file".into()))?;
                    d.description = a.get("description").unwrap_or_default().to_string();
                    d.copy_referenced = a.get("referenced").is_some_and(|v| v != "0");
                    s.back_up_projects(&d).map_err(fail)
                }
                None => {
                    s.dialog = Some(crate::state::Dialog::Backup(d));
                    Ok(())
                }
            }
        },
    );
    r.enabled_when("project.backup", AppState::has_project);
    r.register(
        def(
            "project.export_pdf",
            "Export PDF…",
            "Export pages to PDF; without a file the PDF dialog opens",
            None,
        )
        .params(params::EXPORT_FILE),
        |s: &mut AppState, a| {
            s.backstage = None;
            let mut d = s.pdf_dialog();
            match a.get("file") {
                // Without the dialog, e.g. from the command line (API-010).
                Some(file) => {
                    d.file = file.to_string();
                    d.entire_project = a.get("entire").is_some_and(|v| v != "0");
                    s.export_pdf(&d).map(drop).map_err(fail)
                }
                None => {
                    s.dialog = Some(crate::state::Dialog::ExportPdf(d));
                    Ok(())
                }
            }
        },
    );
    r.enabled_when("project.export_pdf", AppState::has_project);
    r.register(
        def(
            "project.export_images",
            "Export image files…",
            "Export pages as image files; without a folder the dialog opens",
            None,
        )
        .params(params::EXPORT_DIR),
        |s: &mut AppState, a| {
            s.backstage = None;
            let mut d = s.image_dialog();
            match a.get("dir") {
                // Without the dialog, e.g. from the command line (API-010).
                Some(dir) => {
                    d.dir = dir.to_string();
                    d.entire_project = a.get("entire").is_some_and(|v| v != "0");
                    s.export_images(&d).map(drop).map_err(fail)
                }
                None => {
                    s.dialog = Some(crate::state::Dialog::ExportImages(d));
                    Ok(())
                }
            }
        },
    );
    r.enabled_when("project.export_images", AppState::has_project);
    r.register(
        def("project.print", "Print…", "Print pages", Some("Ctrl+P")),
        |s: &mut AppState, _| {
            s.backstage = None;
            s.dialog = Some(crate::state::Dialog::Print(Box::new(s.print_dialog())));
            Ok(())
        },
    );
    r.enabled_when("project.print", AppState::has_project);
    r.register(
        def(
            "project.export_dxf",
            "Export DXF/DWG…",
            "Export pages as DXF or DWG files; without a folder the dialog opens",
            None,
        )
        .params(params::EXPORT_DIR),
        |s: &mut AppState, a| {
            s.backstage = None;
            let mut d = s.dxf_dialog();
            match a.get("dir") {
                // Without the dialog, e.g. from the command line (API-010).
                Some(dir) => {
                    d.dir = dir.to_string();
                    d.entire_project = a.get("entire").is_some_and(|v| v != "0");
                    s.export_dxf(&d).map(drop).map_err(fail)
                }
                None => {
                    s.dialog = Some(crate::state::Dialog::ExportDxf(Box::new(d)));
                    Ok(())
                }
            }
        },
    );
    r.enabled_when("project.export_dxf", AppState::has_project);
    r.register(
        def(
            "project.import_dxf",
            "Import DXF/DWG…",
            "Import DXF or DWG drawings as new graphics pages",
            None,
        ),
        |s: &mut AppState, _| {
            s.backstage = None;
            s.ask_import_dxf(crate::dxf_import_ui::Target::Pages)
                .map_err(fail)
        },
    );
    r.enabled_when("project.import_dxf", AppState::can_edit);
    r.register(
        def(
            "macros.from_dxf",
            "Macros from DXF/DWG…",
            "Convert DXF or DWG drawings into window macros, one per file",
            None,
        ),
        |s: &mut AppState, _| s.ask_dxf_macros().map_err(fail),
    );
    const DELETE_VARIANT: &[seized_core::action::Param] = &[
        seized_core::action::Param::required(
            "File",
            "The macro file; relative ones below the macro folder",
        ),
        seized_core::action::Param::required("Variant", "The variant's letter"),
    ];
    r.register(
        ActionDef::new(
            "macros.delete_variant",
            "Delete a macro variant",
            "Delete one variant from a macro file; its other variants and placed macros stay",
        )
        .params(DELETE_VARIANT)
        .channels(NOT_ON_RIBBON)
        .effect(seized_core::action::Effect::External),
        |s: &mut AppState, ctx| {
            let path = s.macros_dir.join(ctx.get("File").unwrap_or_default());
            let letter = ctx.get("Variant").and_then(|v| v.trim().chars().next());
            let letter = letter.ok_or_else(|| fail("Name the variant".to_string()))?;
            s.delete_macro_variant(&path, letter.to_ascii_uppercase())
                .map_err(fail)
        },
    );
    r.register(
        def(
            "project.store_files",
            "Store referenced files…",
            "Copy files the project refers to (documents, hyperlinked files, images) into the project folder",
            None,
        ),
        |s: &mut AppState, _| {
            s.backstage = None;
            s.open_referenced_files(None);
            Ok(())
        },
    );
    r.enabled_when("project.store_files", AppState::has_project);
    // Graphical editor commands (T2.4, T2.7; GED-006 default keys).
    let tools: [(ActionDef, fn() -> Tool); 14] = [
        (
            def(
                "draw.point",
                "Point",
                "Draw points, one with each click",
                None,
            ),
            || Tool::Point,
        ),
        (
            def(
                "draw.line",
                "Line",
                "Draw lines: start point, end point; repeats until cancelled",
                Some("Ctrl+F2"),
            ),
            || Tool::Line { start: None },
        ),
        (
            def(
                "draw.polyline",
                "Polyline",
                "Draw a polyline point by point; Space completes it",
                Some("L"),
            ),
            || Tool::Polyline {
                points: Vec::new(),
                closed: false,
            },
        ),
        (
            def(
                "draw.polygon",
                "Polygon",
                "Draw a polygon point by point; Space closes it",
                None,
            ),
            || Tool::Polyline {
                points: Vec::new(),
                closed: true,
            },
        ),
        (
            def(
                "draw.rectangle",
                "Rectangle",
                "Draw a rectangle from two opposite corners",
                Some("R"),
            ),
            || Tool::Rectangle {
                first: None,
                from_center: false,
            },
        ),
        (
            def(
                "draw.rectangle_center",
                "Rectangle through centre",
                "Draw a rectangle from its centre and a corner",
                None,
            ),
            || Tool::Rectangle {
                first: None,
                from_center: true,
            },
        ),
        // Curves (T2.8; GED-034, GED-036).
        (
            def(
                "draw.circle",
                "Circle",
                "Draw circles: centre, then a point on the circle",
                Some("K"),
            ),
            || Tool::Curve(Curve::Circle { center: None }),
        ),
        (
            def(
                "draw.circle3",
                "Circle through three points",
                "Draw circles through three points",
                None,
            ),
            || Tool::Curve(Curve::Circle3 { points: Vec::new() }),
        ),
        (
            def(
                "draw.arc",
                "Arc about centre",
                "Draw arcs: centre, radius, start and end direction",
                Some("Ctrl+G"),
            ),
            || {
                Tool::Curve(Curve::ArcCenter {
                    center: None,
                    radius: None,
                    start: None,
                    sector: false,
                })
            },
        ),
        (
            def(
                "draw.arc3",
                "Arc through three points",
                "Draw arcs: both ends, then pull the arc out",
                None,
            ),
            || Tool::Curve(Curve::Arc3 { points: Vec::new() }),
        ),
        (
            def(
                "draw.sector",
                "Sector",
                "Draw sectors: centre, radius, start and end direction",
                None,
            ),
            || {
                Tool::Curve(Curve::ArcCenter {
                    center: None,
                    radius: None,
                    start: None,
                    sector: true,
                })
            },
        ),
        (
            def(
                "draw.ellipse",
                "Ellipse",
                "Draw ellipses: centre, then pull out the size",
                Some("E"),
            ),
            || Tool::Curve(Curve::Ellipse { center: None }),
        ),
        (
            def(
                "draw.ellipse3",
                "Ellipse through three points",
                "Draw ellipses: both ends of the major axis, then the minor half-axis",
                None,
            ),
            || Tool::Curve(Curve::Ellipse3 { points: Vec::new() }),
        ),
        (
            def(
                "draw.spline",
                "Spline",
                "Draw splines: start, end, then the two control points",
                None,
            ),
            || Tool::Curve(Curve::Spline { points: Vec::new() }),
        ),
    ];
    for (d, make) in tools {
        let id = d.id;
        r.register(d, move |s: &mut AppState, _| {
            s.start_tool(make());
            Ok(())
        });
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // Dimensions (GED-061..064).
    {
        use crate::dimension_ui::DimTool;
        use seized_geom::{Chain, DimKind};
        let dims: [(&'static str, &'static str, &'static str, DimKind, Chain); 7] = [
            (
                "draw.dim_linear",
                "Linear dimension",
                "Dimension horizontally or vertically between two points",
                DimKind::Linear,
                Chain::Single,
            ),
            (
                "draw.dim_aligned",
                "Aligned dimension",
                "Dimension parallel to the line between two points",
                DimKind::Aligned,
                Chain::Single,
            ),
            (
                "draw.dim_continued",
                "Continued dimension",
                "Dimension a chain, each section from the previous point",
                DimKind::Linear,
                Chain::Continued,
            ),
            (
                "draw.dim_incremental",
                "Incremental dimension",
                "Dimension from a common start, all on one line",
                DimKind::Linear,
                Chain::Incremental,
            ),
            (
                "draw.dim_baseline",
                "Baseline dimension",
                "Dimension from a common start, each line a step further out",
                DimKind::Linear,
                Chain::Baseline,
            ),
            (
                "draw.dim_angular",
                "Angular dimension",
                "Dimension the angle from a vertex, counter-clockwise",
                DimKind::Angular,
                Chain::Single,
            ),
            (
                "draw.dim_radius",
                "Radius dimension",
                "Dimension the radius of a circle or an arc",
                DimKind::Radius,
                Chain::Single,
            ),
        ];
        for (id, label, tip, kind, chain) in dims {
            r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
                s.start_tool(Tool::Dimension(DimTool::new(kind, chain)));
                Ok(())
            });
            r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
        }
    }
    r.register(
        def(
            "draw.image",
            "Image",
            "Insert a raster image, referenced or copied into the project",
            None,
        ),
        |s: &mut AppState, _| {
            s.insert_image();
            Ok(())
        },
    );
    r.enabled_when("draw.image", |s| s.can_edit() && !s.open_pages().is_empty());
    // MAC-001, MAC-013 (ADR-0086): window and symbol macros.
    r.register(
        def(
            "insert.macro",
            "Macro…",
            "Insert a window or symbol macro from a file, placed with the mouse",
            None,
        )
        .params(crate::macro_ui::INSERT_MACRO),
        |s: &mut AppState, c| s.insert_macro_action(c),
    );
    r.enabled_when("insert.macro", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    r.register(
        def(
            "master.update_macro_collection",
            "Update macro collection",
            "Read the macros folder again for the insert center's window and symbol macros",
            None,
        ),
        |s: &mut AppState, _| {
            s.update_macro_collection();
            Ok(())
        },
    );
    r.register(
        def(
            "edit.save_macro",
            "Save as macro…",
            "Save the selected elements as a variant of a window or symbol macro",
            None,
        ),
        |s: &mut AppState, _| s.ask_save_macro().map_err(fail),
    );
    r.enabled_when("edit.save_macro", |s| s.has_element_selection());
    r.register(
        def(
            "edit.exchange_macro_variant",
            "Exchange macro variant…",
            "Replace the placed macro of the selection by another variant of it, keeping its DTs",
            None,
        ),
        |s: &mut AppState, _| s.ask_exchange_macro_variant().map_err(fail),
    );
    r.enabled_when("edit.exchange_macro_variant", |s| {
        s.can_edit() && s.has_element_selection()
    });
    r.register(
        def(
            "edit.update_macro",
            "Update macro",
            "Replace the placed macro of the selection by its file's current content, keeping its DTs",
            None,
        ),
        |s: &mut AppState, _| s.update_selected_macro().map_err(fail),
    );
    r.enabled_when("edit.update_macro", |s| {
        s.can_edit() && s.has_element_selection()
    });
    // MAC-009: the macro box commands.
    r.register(
        def(
            "edit.macro_box_select",
            "Select associated objects",
            "Add the content of the selected macro boxes to the selection",
            None,
        ),
        |s: &mut AppState, _| s.select_macro_box_objects().map(|_| ()).map_err(fail),
    );
    r.enabled_when("edit.macro_box_select", AppState::has_selected_macro_box);
    r.register(
        def(
            "edit.macro_box_assign",
            "Assign objects to macro box",
            "The other selected objects become the content of the one selected macro box",
            None,
        ),
        |s: &mut AppState, _| s.assign_to_macro_box().map_err(fail),
    );
    r.enabled_when("edit.macro_box_assign", |s| {
        s.can_edit() && s.has_selected_macro_box()
    });
    r.register(
        def(
            "edit.macro_box_discard",
            "Discard manual assignment",
            "The selected macro boxes hold what lies inside them again",
            None,
        ),
        |s: &mut AppState, _| s.discard_macro_box_assignment().map_err(fail),
    );
    r.enabled_when("edit.macro_box_discard", |s| {
        s.can_edit() && s.has_selected_macro_box()
    });
    r.register(
        def(
            "edit.macro_box_save",
            "Create macro…",
            "Save the selected macro box and its content as its macro again, with the box's name, variant and handle",
            None,
        ),
        |s: &mut AppState, _| s.save_macro_from_box().map_err(fail),
    );
    r.enabled_when("edit.macro_box_save", AppState::has_selected_macro_box);
    // MAC-010: every placed macro updated, and the scheme updates follow.
    r.register(
        def(
            "edit.update_all_macros",
            "Update all macros",
            "Update every placed macro of the project from its file; subordinate and defining boxes are left out",
            None,
        ),
        |s: &mut AppState, _| {
            let n = s.update_all_macros().map_err(fail)?;
            s.status = format!("{} {n}", s.i18n.tr("Macros updated:"));
            Ok(())
        },
    );
    r.enabled_when("edit.update_all_macros", AppState::can_edit);
    r.register(
        def(
            "settings.macro_update",
            "Update macros / Exchange macro variant…",
            "The settings scheme of updating macros and exchanging their variants",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_macro_update_settings();
            Ok(())
        },
    );
    r.enabled_when("settings.macro_update", |s| s.project.is_some());
    // MAC-008: macro projects generate their macros.
    r.register(
        def(
            "macros.generate",
            "Generate macros automatically…",
            "Write a macro file for every prepared macro box and page macro name of the macro project",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_generate_macros();
            Ok(())
        },
    );
    r.enabled_when("macros.generate", AppState::is_macro_project);
    r.register(
        def(
            "macros.prepare",
            "Prepare for automatic generation…",
            "Activate the macro boxes' handles and group the boxes with their content",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_prepare_macros();
            Ok(())
        },
    );
    r.enabled_when("macros.prepare", |s| s.can_edit() && s.is_macro_project());
    r.register(
        def(
            "draw.dxf",
            "DXF/DWG",
            "Insert a DXF or DWG drawing into the page, placed with the mouse",
            None,
        ),
        |s: &mut AppState, _| {
            s.ask_import_dxf(crate::dxf_import_ui::Target::Insert)
                .map_err(fail)
        },
    );
    r.enabled_when("draw.dxf", |s| s.can_edit() && !s.open_pages().is_empty());
    r.register(
        def(
            "draw.hyperlink",
            "Hyperlink",
            "Insert a text that opens a file, a web page or a new mail",
            None,
        ),
        |s: &mut AppState, _| {
            s.insert_hyperlink();
            Ok(())
        },
    );
    r.enabled_when("draw.hyperlink", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    r.register(
        def(
            "draw.qr",
            "QR code",
            "Insert a QR code of a text, an address or page and project properties",
            None,
        ),
        |s: &mut AppState, _| {
            s.insert_qr();
            Ok(())
        },
    );
    r.enabled_when("draw.qr", |s| s.can_edit() && !s.open_pages().is_empty());
    r.register(
        def(
            "edit.open_hyperlink",
            "Open hyperlink",
            "Open what the selected hyperlink or QR code leads to",
            None,
        ),
        |s: &mut AppState, _| {
            if let Some(id) = s.selected_link() {
                s.open_link(id);
            }
            Ok(())
        },
    );
    r.enabled_when("edit.open_hyperlink", |s| s.selected_link().is_some());
    r.register(
        def(
            "draw.text",
            "Text",
            "Insert a free text: enter it and its format, then place it",
            Some("T"),
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::Text(s.new_text_dialog()));
            Ok(())
        },
    );
    r.enabled_when("draw.text", |s| s.can_edit() && !s.open_pages().is_empty());
    // GED-060: a text that gives its schematic path's components their function text.
    r.register(
        def(
            "draw.path_function_text",
            "Path function text",
            "Insert a text that the components of its schematic path take as their function text",
            None,
        ),
        |s: &mut AppState, _| {
            let mut d = s.new_text_dialog();
            d.path_function_text = true;
            s.dialog = Some(crate::state::Dialog::Text(d));
            Ok(())
        },
    );
    r.enabled_when("draw.path_function_text", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    r.register(
        def(
            "draw.special_text",
            "Special text",
            "Insert a text that shows a page or project property and follows its changes",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::SpecialText(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("draw.special_text", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    r.register(
        def(
            "view.base_point",
            "Base point shift",
            "Show and enter coordinates relative to a point you pick; again to switch it off",
            Some("O"),
        ),
        |s: &mut AppState, _| {
            let page = s.selected_page;
            if s.base_point.is_some_and(|(p, _)| Some(p) == page) {
                s.base_point = None;
            } else {
                s.start_tool(Tool::BasePoint);
            }
            Ok(())
        },
    );
    r.enabled_when("view.base_point", |s| s.selected_page.is_some());
    r.register(
        def(
            "view.increment",
            "Select increment…",
            "Set how far the keyboard cursor moves: grid steps or drawing units, X and Y",
            Some("S"),
        ),
        |s: &mut AppState, _| {
            s.open_increment_dialog();
            Ok(())
        },
    );
    r.register(
        def(
            "view.coordinate_input",
            "Coordinate input…",
            "Move the cursor to coordinates you enter; a running command picks the point there",
            Some("P"),
        ),
        |s: &mut AppState, _| s.open_coord_dialog().map_err(fail),
    );
    r.enabled_when("view.coordinate_input", |s| s.selected_page.is_some());
    r.register(
        def(
            "view.relative_input",
            "Relative coordinate input…",
            "Move the cursor by a distance, or an angle and length, from the last point",
            Some("Shift+R"),
        ),
        |s: &mut AppState, _| s.open_relative_dialog().map_err(fail),
    );
    r.enabled_when("view.relative_input", |s| s.selected_page.is_some());
    r.register(
        def(
            "edit.select_area",
            "Highlight area",
            "Select by keyboard: Enter sets a corner, arrows open the area, Tab switches corners, Enter ends",
            // Space in the editor; no global key, as Space also completes polylines.
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::SelectArea { first: None });
            Ok(())
        },
    );
    r.enabled_when("edit.select_area", |s| s.selected_page.is_some());
    r.register(
        def(
            "edit.copy_format",
            "Copy format",
            "Take the format of the selected element",
            None,
        ),
        |s: &mut AppState, _| s.copy_format().map_err(fail),
    );
    r.enabled_when("edit.copy_format", |s| s.element_selection.ids.len() == 1);
    r.register(
        def(
            "edit.assign_format",
            "Assign format",
            "Give the copied format to the selected elements of the same type",
            None,
        ),
        |s: &mut AppState, _| s.assign_format().map(|_| ()).map_err(fail),
    );
    r.enabled_when("edit.assign_format", |s| {
        s.can_edit() && s.format_clipboard.is_some() && s.has_element_selection()
    });
    r.register(
        def(
            "view.edit_background",
            "Edit background",
            "Make elements on background layers selectable and editable; again to stop",
            None,
        ),
        |s: &mut AppState, _| {
            s.edit_background = !s.edit_background;
            s.status = s
                .i18n
                .tr(if s.edit_background {
                    "Editing the background"
                } else {
                    "The background is out of reach again"
                })
                .to_string();
            Ok(())
        },
    );
    r.enabled_when("view.edit_background", AppState::has_project);
    r.register(
        def(
            "edit.align_grid",
            "Align on grid",
            "Move the significant points of the selected elements onto the grid",
            None,
        ),
        |s: &mut AppState, _| {
            let page = s
                .selected_page
                .ok_or_else(|| fail("no page is open".into()))?;
            s.align_elements_to_grid(page).map_err(fail)
        },
    );
    r.enabled_when("edit.align_grid", |s| {
        s.can_edit() && s.has_element_selection()
    });
    r.register(
        def(
            "edit.cut_off",
            "Cut off",
            "Remove the clicked section of an element, up to its crossings, corners and ends",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::CutOff);
            Ok(())
        },
    );
    r.enabled_when("edit.cut_off", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    let construct: [(ActionDef, fn() -> Tool); 3] = [
        (
            def(
                "edit.change_length",
                "Change length",
                "Move one end of a line or arc; the input box takes the difference",
                None,
            ),
            || Tool::ChangeLength { target: None },
        ),
        (
            def(
                "edit.fillet",
                "Fillet",
                "Round corners with an arc; the radius stays for the next corners",
                None,
            ),
            || Tool::Round {
                fillet: true,
                size: None,
                corner: None,
            },
        ),
        (
            def(
                "edit.chamfer",
                "Chamfer",
                "Bevel corners; the width stays for the next corners",
                None,
            ),
            || Tool::Round {
                fillet: false,
                size: None,
                corner: None,
            },
        ),
    ];
    for (d, make) in construct {
        let id = d.id;
        r.register(d, move |s: &mut AppState, _| {
            s.start_tool(make());
            Ok(())
        });
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // Groups and blocks (GED-025, GED-028, GED-056).
    type Run = fn(&mut AppState) -> Result<(), String>;
    let grouped: [(ActionDef, Run); 5] = [
        (
            def("edit.group", "Group", "Group the selected elements", None),
            AppState::group_selection,
        ),
        (
            def(
                "edit.group_device",
                "Group as device",
                "Group a multi-line and a pair cross-reference main function into one device (macro projects)",
                None,
            ),
            AppState::device_group_selection,
        ),
        (
            def(
                "edit.ungroup",
                "Ungroup",
                "Dissolve the selected groups by one level",
                None,
            ),
            AppState::ungroup_selection,
        ),
        (
            def(
                "edit.block",
                "Block",
                "Merge the selected graphics and language-neutral texts into a block",
                None,
            ),
            AppState::block_selection,
        ),
        (
            def(
                "edit.break_up",
                "Break up block",
                "Turn the selected blocks back into their elements",
                None,
            ),
            AppState::break_up_selection,
        ),
    ];
    for (d, run) in grouped {
        let id = d.id;
        r.register(d, move |s: &mut AppState, _| run(s).map_err(fail));
        r.enabled_when(id, |s| s.can_edit() && s.has_element_selection());
    }
    // Arrange (GED-026).
    use crate::groups_ui::Arrange;
    let arranging: [(ActionDef, Run); 6] = [
        (
            def(
                "edit.foreground",
                "Foreground",
                "Put the selected elements on top of the others",
                None,
            ),
            |s| s.restack_selection(seized_core::graphics::Restack::Front),
        ),
        (
            def(
                "edit.background",
                "Background",
                "Put the selected elements beneath the others",
                None,
            ),
            |s| s.restack_selection(seized_core::graphics::Restack::Back),
        ),
        (
            def(
                "edit.space_horizontally",
                "Space horizontally",
                "Space the selected texts evenly between the leftmost and the rightmost",
                None,
            ),
            |s| s.arrange_selection(Arrange::Space { horizontal: true }),
        ),
        (
            def(
                "edit.space_vertically",
                "Space vertically",
                "Space the selected texts evenly between the lowest and the highest",
                None,
            ),
            |s| s.arrange_selection(Arrange::Space { horizontal: false }),
        ),
        (
            def(
                "edit.align_horizontally",
                "Align horizontally",
                "Put the selected texts on one horizontal line",
                None,
            ),
            |s| s.arrange_selection(Arrange::Align { horizontal: true }),
        ),
        (
            def(
                "edit.align_vertically",
                "Align vertically",
                "Put the selected texts on one vertical line",
                None,
            ),
            |s| s.arrange_selection(Arrange::Align { horizontal: false }),
        ),
    ];
    for (d, run) in arranging {
        let id = d.id;
        r.register(d, move |s: &mut AppState, _| run(s).map_err(fail));
        r.enabled_when(id, |s| s.can_edit() && s.has_element_selection());
    }
    r.register(
        def(
            "edit.block_properties",
            "Block properties",
            "Name the selected block, see what it holds, or break it up",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_block_dialog();
            Ok(())
        },
    );
    r.enabled_when("edit.block_properties", |s| s.selected_block().is_some());
    r.register(
        def(
            "edit.dock_text",
            "Dock text",
            "Dock a text to a main text: it then moves with it and takes its angle",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::DockText { text: None });
            Ok(())
        },
    );
    r.enabled_when("edit.dock_text", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    r.register(
        def(
            "edit.undock_text",
            "Undock text",
            "Undock the selected texts: each returns to where it was before",
            None,
        ),
        |s: &mut AppState, _| s.undock_texts().map_err(fail),
    );
    r.enabled_when("edit.undock_text", |s| {
        s.can_edit() && s.has_element_selection()
    });
    r.register(
        def(
            "edit.fit_texts",
            "Fit texts in alignment boxes",
            "Shrink the selected texts, or all texts of the selected pages, to fit their alignment boxes",
            None,
        ),
        |s: &mut AppState, _| {
            let (n, small) = s.fit_texts().map_err(fail)?;
            s.status = format!("{}: {n}", s.i18n.tr("Texts fitted"));
            if small > 0 {
                s.status += &format!(
                    "; {}: {small}",
                    s.i18n.tr("smaller than the minimum font size")
                );
            }
            Ok(())
        },
    );
    r.enabled_when("edit.fit_texts", |s| {
        s.can_edit() && (s.has_element_selection() || s.selected_page.is_some())
    });
    r.register(
        def(
            "draw.complete",
            "Complete polyline",
            "Make the points picked so far a polyline or polygon",
            None,
        ),
        |s: &mut AppState, _| s.complete_tool().map_err(fail),
    );
    r.enabled_when("draw.complete", |s| {
        matches!(s.tools.active, Tool::Polyline { .. })
    });
    r.register(
        def(
            "draw.cancel",
            "Cancel action",
            "End the running command",
            None,
        ),
        |s: &mut AppState, _| {
            s.tools.cancel();
            Ok(())
        },
    );
    r.enabled_when("draw.cancel", |s| s.tools.active.is_running());
    r.register(
        def(
            "project.reorganize",
            "Reorganize project…",
            "Remove the space deleted data left behind and shrink the project database",
            None,
        ),
        |s: &mut AppState, _| {
            let project = s
                .project
                .as_ref()
                .ok_or_else(|| fail("no project is open".into()))?
                .path
                .clone();
            s.backstage = None;
            s.dialog = Some(crate::project_data_ui::reorganize_dialog(vec![project]));
            Ok(())
        },
    );
    r.enabled_when("project.reorganize", AppState::has_project);
    r.register(
        def(
            "project.sync_data",
            "Synchronize project data…",
            "Take settings and schemes from another project into this one",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.sync_dialog().map_err(fail)?;
            s.backstage = None;
            s.dialog = Some(d);
            Ok(())
        },
    );
    r.enabled_when("project.sync_data", AppState::can_edit);
    r.register(
        def(
            "project.restore",
            "Restore project…",
            "Restore projects from backups",
            None,
        ),
        |s: &mut AppState, _| {
            s.backstage = None;
            s.dialog = Some(s.restore_dialog());
            Ok(())
        },
    );
    r.register(
        def(
            "project.management",
            "Project management…",
            "Manage the projects in the project folders",
            None,
        ),
        |s: &mut AppState, _| {
            s.backstage = None;
            if !s.management_open {
                // The user's project filters (PRJ-020), fresh each time the window opens.
                s.project_filter = crate::filter_ui::FilterChoice::new("filter.projects");
                let user = s.env.user();
                for w in seized_store::scheme_store::load(
                    &mut s.project_filter.schemes,
                    &s.config,
                    &user,
                    None,
                ) {
                    s.report_error(w);
                }
            }
            s.management_open = true;
            Ok(())
        },
    );
    // The clipboard holds pages (PAGE-017) or, while the graphical editor has the keys,
    // elements (GED-024).
    r.register(
        def(
            "edit.cut",
            "Cut",
            "Cut the selected elements, pages or harness objects",
            Some("Ctrl+X"),
        ),
        |s: &mut AppState, _| {
            if s.library_part_open() {
                s.copy_library_objects(true)
            } else if s.harness_has_clipboard() {
                s.copy_harness_objects()
                    .and_then(|()| s.delete_harness_selection())
            } else if s.editor_has_keys() && s.has_element_selection() {
                s.copy_elements(true)
            } else {
                s.copy_pages(true)
            }
            .map_err(fail)
        },
    );
    r.enabled_when("edit.cut", |s: &AppState| {
        s.library_part_open()
            || s.can_edit()
                && ((s.harness_has_clipboard() && !s.selection3d.is_empty())
                    || (s.editor_has_keys() && s.has_element_selection())
                    || (s.selection_len() > 0 && s.selection_in_one_project()))
    });
    r.register(
        def(
            "edit.copy",
            "Copy",
            "Copy the selected elements, pages or harness objects",
            Some("Ctrl+C"),
        ),
        |s: &mut AppState, _| {
            if s.library_part_open() {
                s.copy_library_objects(false)
            } else if s.harness_has_clipboard() {
                s.copy_harness_objects()
            } else if s.editor_has_keys() && s.has_element_selection() {
                s.copy_elements(false)
            } else if s.list_has_keys {
                // GED-024: the page list's cells, for spreadsheets.
                s.copy_page_cells()
            } else {
                s.copy_pages(false)
            }
            .map_err(fail)
        },
    );
    r.enabled_when("edit.copy", |s: &AppState| {
        s.library_part_open()
            || (s.harness_has_clipboard() && !s.selection3d.is_empty())
            || (s.editor_has_keys() && s.has_element_selection())
            || (s.selection_len() > 0 && s.selection_in_one_project())
    });
    r.register(
        def(
            "edit.paste",
            "Paste",
            "Insert the copied elements at the cursor, the copied pages or harness objects",
            Some("Ctrl+V"),
        ),
        |s: &mut AppState, _| {
            let pasted = s.pasted_text.take();
            if s.library_part_open() {
                s.paste_library_objects()
            } else if s.harness_has_clipboard() {
                s.paste_harness_objects(pasted).map(drop)
            } else if s.editor_has_keys()
                && let Some(text) =
                    pasted.filter(|t| !t.is_empty() && Some(t) != s.copied_text.as_ref())
            {
                // GED-009: text from another program becomes a text, its lines kept.
                s.place_pasted_text(text);
                Ok(())
            } else if s.editor_has_keys() && !s.clipboards.is_empty() {
                s.paste_elements()
            } else {
                s.open_paste_dialog()
            }
            .map_err(fail)
        },
    );
    r.enabled_when("edit.paste", |s: &AppState| {
        s.library_part_open() && s.library_clip.is_some()
            || s.can_edit()
                && (s.harness_has_clipboard()
                    || (s.editor_has_keys()
                        && (!s.clipboards.is_empty() || s.pasted_text.is_some()))
                    || !s.page_clipboards.is_empty())
    });
    r.register(
        def(
            "edit.delete",
            "Delete",
            "Delete the selected elements; undo restores them",
            Some("Delete"),
        ),
        |s: &mut AppState, _| s.delete_elements().map_err(fail),
    );
    r.enabled_when("edit.delete", |s| {
        s.can_edit() && s.editor_has_keys() && s.has_element_selection()
    });
    // Commands on the selected elements (T2.12; GED-024, GED-029; GED-006 default keys).
    let edits: [(ActionDef, fn() -> Tool); 6] = [
        (
            def(
                "edit.move",
                "Move",
                "Move the selected elements: base point, target; Ctrl copies",
                Some("V"),
            ),
            || Tool::Move { base: None },
        ),
        (
            def(
                "edit.rotate",
                "Rotate",
                "Rotate the selected elements about a pivot; Ctrl copies",
                Some("Ctrl+R"),
            ),
            || Tool::Rotate { pivot: None },
        ),
        (
            def(
                "edit.mirror",
                "Mirror",
                "Mirror the selected elements about an axis through two points; Ctrl copies",
                None,
            ),
            || Tool::Mirror { first: None },
        ),
        (
            def(
                "edit.scale",
                "Scale",
                "Scale the selected elements about an origin by a factor",
                None,
            ),
            || Tool::Scale,
        ),
        (
            def(
                "edit.duplicate",
                "Duplicate",
                "Copy the selected elements several times at equal spacing",
                Some("D"),
            ),
            || Tool::Duplicate { base: None },
        ),
        (
            def(
                "edit.stretch",
                "Stretch",
                "Move the element points inside a window; elements wholly inside move",
                None,
            ),
            || Tool::Stretch {
                corner: None,
                window: None,
                base: None,
            },
        ),
    ];
    for (d, make) in edits {
        let id = d.id;
        let needs_selection = make().edits_selection();
        r.register(d, move |s: &mut AppState, _| {
            s.start_tool(make());
            Ok(())
        });
        // In design mode the command picks its element first (GED-020).
        r.enabled_when(id, move |s| {
            s.can_edit()
                && s.selected_page.is_some()
                && (!needs_selection || s.has_element_selection() || s.design_mode)
        });
    }
    // HDOC-021: a drawn rectangle divided into a grid.
    r.register(
        def(
            "edit.grid",
            "Grid",
            "Divide the selected rectangles into rows and columns of lines",
            None,
        ),
        |s: &mut AppState, _| {
            let page = s
                .selected_page
                .ok_or_else(|| ActionError::Failed("No page is open".into()))?;
            s.ask_grid(page);
            Ok(())
        },
    );
    r.enabled_when("edit.grid", |s| {
        s.can_edit() && s.selected_page.is_some() && s.has_element_selection()
    });
    // HDOC-042: flips about the selection's own middle, horizontally or vertically.
    for (id, label, tip, horizontal) in [
        (
            "edit.flip_horizontal",
            "Flip horizontally",
            "Mirror the selected elements across a vertical axis through their middle",
            true,
        ),
        (
            "edit.flip_vertical",
            "Flip vertically",
            "Mirror the selected elements across a horizontal axis through their middle",
            false,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            let page = s
                .selected_page
                .ok_or_else(|| ActionError::Failed("No page is open".into()))?;
            s.flip_elements(page, horizontal)
                .map_err(ActionError::Failed)
        });
        r.enabled_when(id, |s| {
            s.can_edit() && s.selected_page.is_some() && s.has_element_selection()
        });
    }
    r.register(
        def(
            "page.copy_from_project",
            "Copy pages from project…",
            "Copy pages from another project into this one",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::CopyFromProject(
                crate::page_copy_ui::CopyFromDialog::for_current(s),
            ));
            Ok(())
        },
    );
    r.enabled_when("page.copy_from_project", AppState::can_edit);
    // MAC-013, MAC-015: page macros.
    r.register(
        def(
            "page.save_macro",
            "Save as page macro…",
            "Save the selected pages, or consecutive pages from the open one, as a page macro",
            None,
        ),
        |s: &mut AppState, _| s.ask_save_page_macro().map_err(fail),
    );
    r.enabled_when("page.save_macro", |s| !s.selection().is_empty());
    r.register(
        def(
            "page.insert_macro",
            "Insert page macro…",
            "Insert the pages of page macros, each placed in the structure like copied pages",
            None,
        ),
        |s: &mut AppState, _| {
            s.ask_insert_page_macros();
            Ok(())
        },
    );
    r.enabled_when("page.insert_macro", AppState::can_edit);
    r.register(
        def(
            "project.show_users",
            "Show users…",
            "List who has the project open, with contact details and open mode",
            None,
        ),
        |s: &mut AppState, _| {
            let info = crate::info_page::InfoPage {
                tab: crate::info_page::InfoTab::Users,
                ..Default::default()
            };
            s.open_backstage(Some(crate::backstage::Page::Info(info)), false);
            Ok(())
        },
    );
    r.enabled_when("project.show_users", AppState::has_project);
    r.register(
        def(
            "app.backstage",
            "File",
            "Project and program commands: new, open, close, delete, settings, help",
            Some("Alt+D"),
        ),
        // The shortcut shows the access letters of the command area (UI-014).
        |s: &mut AppState, _| {
            s.open_backstage(None, true);
            Ok(())
        },
    );

    // Pages
    r.register(
        def(
            "page.new",
            "New page…",
            "Create a page; without a name the New page dialog opens",
            None,
        )
        .params(params::PAGE_NEW),
        |s: &mut AppState, a| {
            let ty = page_type_arg(a)?;
            match a.get("name") {
                Some(name) => {
                    let get = |k: &str| a.get(k).unwrap_or("");
                    s.create_page(
                        name,
                        ty,
                        get("description"),
                        get("function"),
                        get("location"),
                    )
                    .map(|_| ())
                    .map_err(fail)
                }
                None => {
                    s.dialog = Some(s.new_page_dialog(ty));
                    Ok(())
                }
            }
        },
    );
    r.enabled_when("page.new", AppState::can_edit);
    r.register(
        def(
            "page.delete",
            "Delete page",
            "Delete the selected page",
            // No default key: shortcuts are global, and Delete will mean "delete the selected
            // objects" in the graphical editor. Users may bind one in the shortcuts dialog.
            None,
        ),
        |s: &mut AppState, _| {
            let ids = s.selection();
            s.confirm_delete_pages(ids);
            Ok(())
        },
    );
    r.enabled_when("page.delete", |s| {
        s.can_edit() && s.selected_page.is_some() && s.selection_in_one_project()
    });

    r.register(
        def(
            "page.properties",
            "Page properties…",
            "Edit the properties of the selected pages",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = s.page_properties_dialog();
            Ok(())
        },
    );
    r.enabled_when("page.properties", |s| {
        s.can_edit() && s.selection_len() > 0 && s.selection_in_one_project()
    });
    r.register(
        def(
            "page.number",
            "Number pages…",
            "Renumber the selected pages",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = s.number_pages_dialog();
            Ok(())
        },
    );
    r.enabled_when("page.number", |s| {
        s.can_edit() && s.selection_len() > 0 && s.selection_in_one_project()
    });
    r.register(
        def(
            "page.update_paths",
            "Update path designations",
            "Number the paths of every page by the project's path numbering settings",
            None,
        ),
        |s: &mut AppState, _| s.update_path_designations().map(drop).map_err(fail),
    );
    r.enabled_when("page.update_paths", AppState::can_edit);
    // PAGE-006: for custom ribbon groups (it has no place in the standard ribbon).
    r.register(
        def(
            "page.count_per_property",
            "Number of pages / Page names per property",
            "Pages compared by the project's counting property learn how many they are, their names and their own counter",
            None,
        ),
        |s: &mut AppState, _| s.count_pages_per_property().map(drop).map_err(fail),
    );
    r.enabled_when("page.count_per_property", AppState::can_edit);
    r.register(
        def(
            "page.rename",
            "Rename page",
            "Rename the selected page in the navigator; in the list, edit the cell under the cursor; in the editor, edit the selected text in place",
            Some("F2"),
        ),
        |s: &mut AppState, _| {
            // GED-070: in the editor, F2 edits the selected text in place.
            if let Some(id) = s.selected_text_for_direct_edit() {
                s.start_direct_edit(id, None);
                return Ok(());
            }
            // UI-027: in the list, F2 edits the cell under the cursor.
            if s.nav.mode.list {
                s.nav.edit_request = true;
                return Ok(());
            }
            let id = s
                .selected_page
                .ok_or_else(|| fail("no page selected".into()))?;
            let name = s
                .session()
                .and_then(|x| x.doc.get(id))
                .map(|o| o.text("page_name").to_string())
                .unwrap_or_default();
            s.nav.renaming = Some((id, name));
            Ok(())
        },
    );
    r.enabled_when("page.rename", |s| {
        s.can_edit() && s.selected_page.is_some() && s.selection_in_one_project()
    });
    r.register(
        def(
            "page.next",
            "Next page",
            "Open the next page in output order",
            Some("PageDown"),
        ),
        |s: &mut AppState, _| s.step_page(1).map_err(fail),
    );
    r.enabled_when("page.next", AppState::has_project);
    r.register(
        def(
            "page.previous",
            "Previous page",
            "Open the previous page in output order",
            Some("PageUp"),
        ),
        |s: &mut AppState, _| s.step_page(-1).map_err(fail),
    );
    r.enabled_when("page.previous", AppState::has_project);
    r.register(
        def(
            "page.open",
            "Open page",
            "Open the selected pages in the graphical editor",
            None,
        ),
        |s: &mut AppState, _| {
            for id in s.selection() {
                s.open_page(id);
            }
            Ok(())
        },
    );
    r.enabled_when("page.open", |s| s.selection_len() > 0);
    r.register(
        def(
            "page.open_in_window",
            "Open in new window",
            "Open the selected pages in the main working window, else in a new undocked editor",
            None,
        ),
        |s: &mut AppState, _| {
            for id in s.selection() {
                s.open_in_new_window(id);
            }
            Ok(())
        },
    );
    r.enabled_when("page.open_in_window", |s| s.selection_len() > 0);
    r.register(
        def(
            "view.preview",
            "Graphical preview",
            "Show or hide page thumbnails",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Preview);
            Ok(())
        },
    );
    // EDT-038: the editor's selection in every navigator.
    r.register(
        def(
            "view.synchronize_selection",
            "Synchronize selection",
            "Select the selected objects in every navigator listing them, and their pages",
            None,
        ),
        |s: &mut AppState, _| {
            let n = s.synchronize_selection();
            s.status = format!("{n} {}", s.i18n.tr("object(s) synchronised"));
            Ok(())
        },
    );
    r.enabled_when("view.synchronize_selection", |s| {
        s.has_project()
            && (!s.element_selection.ids.is_empty() || !s.device_nav.selected.is_empty())
    });
    r.register(
        def("data.devices", "Devices", "Open the device navigator", None),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Devices);
            Ok(())
        },
    );
    r.enabled_when("data.devices", AppState::has_project);
    // TRM-028: the terminal strips navigator.
    r.register(
        def(
            "data.terminal_strips",
            "Terminal strips",
            "Open the terminal strip navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::TerminalStrips,
            );
            Ok(())
        },
    );
    r.enabled_when("data.terminal_strips", AppState::has_project);
    // CAB-029: the cable navigator.
    r.register(
        def("data.cables", "Cables", "Open the cable navigator", None),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Cables);
            Ok(())
        },
    );
    r.enabled_when("data.cables", AppState::has_project);
    // PDAT-023: the bill of materials navigator.
    r.register(
        def("data.parts", "Parts", "Open the bill of materials", None),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Bom);
            Ok(())
        },
    );
    r.enabled_when("data.parts", AppState::has_project);
    // PLC-014: the PLC navigator.
    r.register(
        def("data.plc", "PLC", "Open the PLC navigator", None),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Plc);
            Ok(())
        },
    );
    r.enabled_when("data.plc", AppState::has_project);
    // PLC-026: placed PLC boxes and points take the data of unplaced ones.
    r.register(
        def(
            "data.plc_reuse",
            "Use existing PLC points…",
            "Let the selected PLC boxes and points take over unplaced ones",
            None,
        ),
        |s: &mut AppState, _| match s.reuse_dialog() {
            Ok(d) => {
                s.dialog = Some(Dialog::PlcReuse(d));
                Ok(())
            }
            Err(e) => Err(fail(e)),
        },
    );
    r.enabled_when("data.plc_reuse", AppState::can_edit);
    // PLC-040: the two corrections before a PLC data export, run on request.
    for (id, label, help) in [
        (
            "data.plc_copy_network_names",
            "Copy physical network names",
            "Give the slaves of each logical network the physical network name of its master",
        ),
        (
            "data.plc_fill_data_types",
            "Fill empty data types",
            "Give active I/O points without a data type the one of their kind",
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            let n = s.plc_correction(id).map_err(fail)?;
            s.status = format!("{n} {}", s.i18n.tr("objects changed"));
            Ok(())
        });
        r.enabled_when(id, AppState::can_edit);
    }
    // PLC-019, PLC-022, PLC-058: addressing points, card start addresses, the schemes.
    r.register(
        def(
            "data.plc_address",
            "Address…",
            "Address the selected PLC connection points",
            None,
        ),
        |s: &mut AppState, _| match s.address_dialog() {
            Ok(d) => {
                s.dialog = Some(Dialog::PlcAddress(d));
                Ok(())
            }
            Err(e) => Err(fail(e)),
        },
    );
    r.enabled_when("data.plc_address", AppState::can_edit);
    r.register(
        def(
            "data.plc_start_addresses",
            "Start addresses…",
            "Compute the start addresses of the selected PLC cards from their data lengths",
            None,
        ),
        |s: &mut AppState, _| match s.starts_dialog() {
            Ok(d) => {
                s.dialog = Some(Dialog::PlcStarts(d));
                Ok(())
            }
            Err(e) => Err(fail(e)),
        },
    );
    r.enabled_when("data.plc_start_addresses", AppState::can_edit);
    r.register(
        def(
            "data.plc_schemes",
            "PLC-specific settings…",
            "Edit the schemes of identifiers, data types and address formats",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::PlcSchemes(s.scheme_dialog(None)));
            Ok(())
        },
    );
    r.enabled_when("data.plc_schemes", AppState::has_project);
    // PLC-029: the assignment list.
    r.register(
        def(
            "data.plc_assignment_list",
            "Assignment list…",
            "Edit every PLC address of the project by CPU",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::PlcAssignment(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("data.plc_assignment_list", AppState::has_project);
    // PLC-027: addresses of the assignment list given to the selected points blockwise.
    r.register(
        def(
            "data.plc_use_addresses",
            "Use addresses…",
            "Give the selected PLC points addresses from the assignment list",
            None,
        ),
        |s: &mut AppState, _| match s.use_addresses_dialog() {
            Ok(d) => {
                s.dialog = Some(Dialog::PlcUseAddresses(d));
                Ok(())
            }
            Err(e) => Err(fail(e)),
        },
    );
    r.enabled_when("data.plc_use_addresses", AppState::can_edit);
    // PDAT-035…039, PDAT-051 (ADR-0090): revisions.
    r.register(
        def(
            "data.revision_generate",
            "Generate revision…",
            "Start change tracking: a new revision; changed pages are marked as drafts",
            None,
        ),
        |s: &mut AppState, _| s.ask_generate_revision().map_err(fail),
    );
    r.enabled_when("data.revision_generate", |s| {
        s.project.as_ref().is_some_and(|p| !p.is_read_only())
    });
    r.register(
        def(
            "data.revision_complete_pages",
            "Complete pages…",
            "Give the selected changed pages the revision index and clear their draft mark",
            None,
        ),
        |s: &mut AppState, _| s.ask_complete(false).map_err(fail),
    );
    r.enabled_when("data.revision_complete_pages", AppState::can_edit);
    r.register(
        def(
            "data.revision_complete_project",
            "Complete project…",
            "Complete the changed pages and write-protect the project",
            None,
        ),
        |s: &mut AppState, _| s.ask_complete(true).map_err(fail),
    );
    r.enabled_when("data.revision_complete_project", AppState::can_edit);
    r.register(
        def(
            "data.revision_remove_protection",
            "Remove write protection…",
            "Make a completed project editable again",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::RemoveWriteProtection);
            Ok(())
        },
    );
    r.register(
        def(
            "data.revision_edit",
            "Edit revision data…",
            "Revisions and their pages: names, comments, descriptions and reasons; merge or delete the latest",
            None,
        ),
        |s: &mut AppState, _| s.ask_edit_revisions().map_err(fail),
    );
    r.enabled_when("data.revision_edit", |s| {
        s.project.as_ref().is_some_and(|p| {
            !p.is_read_only() && !seized_core::revision::revisions(&p.session.doc).is_empty()
        })
    });
    // PDAT-041, PDAT-042, PDAT-046 (ADR-0090): reference projects and property comparison.
    r.register(
        def(
            "data.reference_generate",
            "Generate reference project…",
            "A write-protected copy of the project to compare it with later",
            None,
        ),
        |s: &mut AppState, _| s.ask_generate_reference().map_err(fail),
    );
    r.enabled_when("data.reference_generate", |s| {
        s.project.as_ref().is_some_and(|p| !p.is_read_only())
    });
    r.register(
        def(
            "data.compare_projects",
            "Compare projects…",
            "Compare the project's properties with a reference project",
            None,
        ),
        |s: &mut AppState, _| s.ask_compare().map_err(fail),
    );
    r.enabled_when("data.compare_projects", AppState::can_edit);
    r.register(
        def(
            "data.revision_add_markers",
            "Add revision markers",
            "Mark the stored comparison results in the project again",
            None,
        ),
        |s: &mut AppState, _| {
            let n = s.add_comparison_markers().map_err(fail)?;
            s.status = format!("{} {n}", s.i18n.tr("Objects marked:"));
            Ok(())
        },
    );
    r.enabled_when("data.revision_add_markers", AppState::can_edit);
    r.register(
        def(
            "data.revision_delete_markers",
            "Delete revision markers…",
            "Delete revision markers or revision data of the selected pages or the project",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::DeleteRevisionMarkers(
                crate::revision_ui::DeleteMarkersDialog {
                    markers: true,
                    data: false,
                    project: false,
                    error: None,
                },
            ));
            Ok(())
        },
    );
    r.enabled_when("data.revision_delete_markers", AppState::can_edit);
    r.register(
        def(
            "data.revision_deleted_pages",
            "Deleted pages…",
            "The pages deleted in the revision project, with their revision data",
            None,
        ),
        |s: &mut AppState, _| s.ask_deleted_pages().map_err(fail),
    );
    r.enabled_when("data.revision_deleted_pages", |s| s.project.is_some());
    r.register(
        def(
            "data.revision_delete_permanently",
            "Delete permanently",
            "Delete the selected deletion markers with what they store; Delete puts them back",
            None,
        ),
        |s: &mut AppState, _| s.delete_permanently().map_err(fail),
    );
    r.enabled_when("data.revision_delete_permanently", |s| {
        s.can_edit() && !s.selected_deletion_markers().is_empty()
    });
    // TRN-001…011 (ADR-0091): the dictionary.
    r.register(
        def(
            "tools.dictionary",
            "Dictionary…",
            "Create, open and edit the dictionary used for translation",
            None,
        ),
        |s: &mut AppState, _| {
            s.ask_dictionary();
            Ok(())
        },
    );
    // TRN-016, TRN-017, TRN-023, TRN-024, TRN-029: translating projects.
    r.register(
        def(
            "tools.translate",
            "Translate…",
            "Translate project texts",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Translate(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("tools.translate", AppState::can_edit);
    r.register(
        def(
            "tools.remove_translation",
            "Remove translation…",
            "Delete the project's texts in chosen languages",
            None,
        ),
        |s: &mut AppState, _| s.ask_remove_translation().map_err(fail),
    );
    r.enabled_when("tools.remove_translation", AppState::can_edit);
    r.register(
        def(
            "tools.translation_settings",
            "Translation settings…",
            "The project's translation languages, translated page types and extent",
            None,
        ),
        |s: &mut AppState, _| s.ask_translation_settings().map_err(fail),
    );
    r.enabled_when("tools.translation_settings", |s| s.project.is_some());
    r.register(
        def(
            "tools.translation_test",
            "Test translation…",
            "Check what the dictionary translates a text to",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::TranslationTest(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("tools.translation_test", |s| s.project.is_some());
    r.register(
        def(
            "data.comparison_results",
            "Comparison results",
            "The differences of the last property comparison",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::ComparisonResults(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("data.comparison_results", AppState::has_project);
    r.enabled_when("data.revision_remove_protection", |s| {
        s.project.as_ref().is_some_and(|p| {
            !p.is_read_only() && seized_core::revision::is_protected(&p.session.doc)
        })
    });
    // MAC-026…029 (ADR-0089): project options.
    r.register(
        def(
            "data.project_options",
            "Project options",
            "Groups, options and sections: switch machine variants on and off",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_project_options();
            Ok(())
        },
    );
    r.enabled_when("data.project_options", AppState::has_project);
    r.register(
        def(
            "data.project_option_section",
            "Section…",
            "Make a project option section of the selected pages or objects",
            None,
        ),
        |s: &mut AppState, _| s.ask_new_section().map_err(fail),
    );
    r.enabled_when("data.project_option_section", AppState::can_edit);
    // PLC-053 (ADR-0099): pages generated from the unplaced PLC functions through macros.
    r.register(
        def(
            "data.plc_generate_schematic",
            "Generate PLC schematic…",
            "Place the macros of the selected PLC devices on generated pages until their functions are placed",
            None,
        ),
        |s: &mut AppState, _| s.ask_generate_plc_schematic().map_err(fail),
    );
    r.enabled_when("data.plc_generate_schematic", AppState::can_edit);
    // EDT-062, EDT-063: main functions and representations.
    r.register(
        def(
            "edit.assign_main_function",
            "Assign main function",
            "Make the selected functions their devices' main functions",
            None,
        ),
        |s: &mut AppState, _| s.assign_main_functions().map(|_| ()).map_err(fail),
    );
    r.enabled_when("edit.assign_main_function", |s| {
        s.can_edit() && !s.element_selection.ids.is_empty()
    });
    r.register(
        def(
            "data.correct_main_functions",
            "Correct main functions…",
            "Leave every device one main function",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::CorrectMains(crate::global_ui::CorrectDialog {
                priority: seized_core::function::Representation::MultiLine,
            }));
            Ok(())
        },
    );
    r.enabled_when("data.correct_main_functions", AppState::can_edit);
    r.register(
        def(
            "data.sync_representations",
            "Synchronize representations…",
            "Pass the values of one representation type to the others",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::SyncRepresentations(s.sync_representations_dialog()));
            Ok(())
        },
    );
    r.enabled_when("data.sync_representations", AppState::can_edit);
    // FLU-002: a symbol swapped to its counterpart of the other representation type.
    r.register(
        def(
            "edit.swap_representation",
            "Swap representation",
            "Swap the selected components between their single-line and multi-line symbols, keeping DT and function data",
            None,
        ),
        |s: &mut AppState, _| s.swap_representation().map(|_| ()).map_err(ActionError::Failed),
    );
    r.enabled_when("edit.swap_representation", |s| {
        s.can_edit() && !s.swappable_components().is_empty()
    });
    // CAB-017, CAB-023: cables generated for the selection's cable connections.
    r.register(
        def(
            "tools.generate_cables",
            "Generate cables…",
            "Give the cable connections of the selection, or of the project, cables, then number them",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::GenerateCables(s.generate_dialog()));
            Ok(())
        },
    );
    // CAB-022: numbering cable DTs.
    r.register(
        def(
            "tools.number_cables",
            "Number cables…",
            "Number the DTs of the selected cables, or of all, by a scheme",
            None,
        ),
        |s: &mut AppState, _| {
            let dts = s.selected_cables().into_iter().map(|c| c.dt).collect();
            s.dialog = Some(Dialog::NumberCables(s.number_cables_dialog(dts)));
            Ok(())
        },
    );
    // CAB-018: deleting what generation placed.
    r.register(
        def(
            "tools.delete_automatic_cables",
            "Delete automatically generated cables",
            "Remove generated cable definition lines and points of the selection's pages (Shift: of the project)",
            None,
        ),
        |s: &mut AppState, _| {
            let project = s.shift_held;
            let n = s.delete_automatic_cables(project).map_err(fail)?;
            s.status = format!("{} {n}", s.i18n.tr("Objects changed:"));
            Ok(())
        },
    );
    // CAB-017: generated cables made manual.
    r.register(
        def(
            "tools.cables_to_manual",
            "Automatic to manual",
            "Keep the selected generated cables, or all, through later generation runs",
            None,
        ),
        |s: &mut AppState, _| {
            let n = s.cables_to_manual().map_err(fail)?;
            s.status = format!("{} {n}", s.i18n.tr("Objects changed:"));
            Ok(())
        },
    );
    // CAB-028: the selected cable's connections.
    r.register(
        def(
            "edit.cable",
            "Edit cable…",
            "Show the selected cable's data and connections; collect further connections into it",
            None,
        ),
        |s: &mut AppState, _| {
            let cable = s
                .selected_cables()
                .into_iter()
                .next()
                .ok_or_else(|| fail("Select a cable".into()))?;
            let doc = &s
                .session()
                .ok_or_else(|| fail("no project is open".into()))?
                .doc;
            let first = cable
                .main(doc)
                .ok_or_else(|| fail("Select a cable".into()))?;
            let d = s.edit_cable_dialog(first).map_err(fail)?;
            s.dialog = Some(Dialog::EditCable(d));
            Ok(())
        },
    );
    for id in [
        "tools.generate_cables",
        "tools.number_cables",
        "tools.delete_automatic_cables",
        "tools.cables_to_manual",
    ] {
        r.enabled_when(id, |s| s.can_edit());
    }
    r.enabled_when("edit.cable", |s| {
        s.can_edit() && !s.selected_cables().is_empty()
    });
    // TRM-043: the plugs navigator.
    r.register(
        def("data.plugs", "Plugs", "Open the plugs navigator", None),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Plugs);
            Ok(())
        },
    );
    r.enabled_when("data.plugs", AppState::has_project);
    // TRM-044: the plug of the selected pin as a table.
    r.register(
        def(
            "edit.plug",
            "Edit plug…",
            "Edit the plug of the selected pin as a table: order and designations",
            None,
        ),
        |s: &mut AppState, _| {
            let first = s.plug_nav.selected.first().copied();
            let d = s.plug_editor_for(first).map_err(fail)?;
            s.dialog = Some(Dialog::PlugEditor(d));
            Ok(())
        },
    );
    r.enabled_when("edit.plug", |s| {
        s.can_edit() && (!s.selected_pins().is_empty() || !s.plug_nav.selected.is_empty())
    });
    // TRM-034: numbering the selected pins' plugs.
    r.register(
        def(
            "edit.number_pins",
            "Number pins…",
            "Give the pins of the selected plugs new designations in a sequence",
            None,
        ),
        |s: &mut AppState, _| {
            let selected = s.selected_pins();
            s.dialog = Some(Dialog::NumberTerminals(s.number_dialog(selected)));
            Ok(())
        },
    );
    r.enabled_when("edit.number_pins", |s| {
        s.can_edit() && !s.selected_pins().is_empty()
    });
    // TRM-029: the strip of the selected terminal as a table.
    r.register(
        def(
            "edit.terminal_strip",
            "Edit terminal strip…",
            "Edit the strip of the selected terminal as a table: order, designations, jumpers",
            None,
        ),
        |s: &mut AppState, _| {
            let first = s.strip_nav.selected.first().copied();
            let d = s.strip_editor_for(first).map_err(fail)?;
            s.dialog = Some(Dialog::StripEditor(d));
            Ok(())
        },
    );
    r.enabled_when("edit.terminal_strip", |s| {
        s.can_edit() && (!s.selected_terminals().is_empty() || !s.strip_nav.selected.is_empty())
    });
    // CON-039: the connections navigator.
    r.register(
        def(
            "data.connections_navigator",
            "Connections",
            "Open the connections navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Connections);
            Ok(())
        },
    );
    r.enabled_when("data.connections_navigator", AppState::has_project);
    // MAC-011: the macro navigator.
    r.register(
        def(
            "data.macro_navigator",
            "Macros",
            "Open the macro navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Macros);
            Ok(())
        },
    );
    r.enabled_when("data.macro_navigator", AppState::has_project);
    // MAC-023: the placeholder objects navigator.
    r.register(
        def(
            "data.placeholder_navigator",
            "Placeholder objects",
            "Open the placeholder objects navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Placeholders);
            Ok(())
        },
    );
    r.enabled_when("data.placeholder_navigator", AppState::has_project);
    // GED-073: the 2D panel layout navigator.
    r.register(
        def(
            "data.panel_layout_navigator",
            "2D panel layout",
            "Open the 2D panel layout navigator: the parts of the devices, placed and unplaced",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::PanelLayout);
            Ok(())
        },
    );
    r.enabled_when("data.panel_layout_navigator", AppState::has_project);
    // MAC-030: the project options navigator.
    r.register(
        def(
            "data.project_options_navigator",
            "Project options navigator",
            "Open the project options navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::ProjectOptions,
            );
            Ok(())
        },
    );
    r.enabled_when("data.project_options_navigator", AppState::has_project);
    // PRJ-069…075: review comments.
    for (id, label, description, kind) in [
        (
            "insert.comment_text",
            "Comment",
            "Insert text comments on the page, one a click",
            seized_core::comment::Kind::Text,
        ),
        (
            "insert.comment_rectangle",
            "Comment (rectangle)",
            "Draw a rectangle comment from two corners",
            seized_core::comment::Kind::Rectangle,
        ),
        (
            "insert.comment_polygon",
            "Comment (polygon)",
            "Draw a polygon comment point by point; Space completes it",
            seized_core::comment::Kind::Polygon,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| s.ask_new_comment(kind, false).map_err(fail),
        );
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    r.register(
        def(
            "tools.comments_navigator",
            "Comments navigator",
            "Open the comments navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Comments);
            Ok(())
        },
    );
    r.enabled_when("tools.comments_navigator", AppState::has_project);
    r.register(
        def(
            "tools.comments_import",
            "Import PDF comments…",
            "Import the comments reviewers added to a PDF export of the project",
            None,
        ),
        |s: &mut AppState, _| s.ask_import_pdf_comments().map_err(fail),
    );
    r.enabled_when("tools.comments_import", AppState::can_edit);
    // PRJ-040…043: compress project.
    r.register(
        def(
            "tools.compress",
            "Compress project…",
            "Remove data the project no longer uses, by a compression scheme",
            None,
        ),
        |s: &mut AppState, _| s.ask_rules(crate::compress_ui::Run::Compress).map_err(fail),
    );
    r.enabled_when("tools.compress", AppState::can_edit);
    // PRJ-076, PRJ-077: defined working sections.
    for (id, label, admin) in [
        (
            "project.working_sections",
            "Define working sections…",
            false,
        ),
        (
            "project.working_sections_admin",
            "Define working sections as project administrator…",
            true,
        ),
    ] {
        r.register(
            ActionDef::new(
                id,
                label,
                "Choose the working sections you edit, or define them for everyone",
            )
            .channels(NOT_ON_RIBBON),
            move |s: &mut AppState, _| {
                s.dialog = Some(Dialog::WorkingSections(Box::new(s.sections_dialog(admin))));
                Ok(())
            },
        );
        r.enabled_when(id, AppState::has_project);
    }
    // PRJ-010, PRJ-011: the project exchange file.
    r.register(
        ActionDef::new(
            "project.export_xml",
            "Export project…",
            "Write the project to a project exchange file",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            let Some(dir) = s.picker.pick_folder(&s.projects_dir) else {
                return Ok(());
            };
            let file = s.export_project_xml(None, &dir).map_err(fail)?;
            s.status = format!("{} {}", s.i18n.tr("Exported to"), file.display());
            Ok(())
        },
    );
    r.enabled_when("project.export_xml", AppState::has_project);
    r.register(
        ActionDef::new(
            "project.import_xml",
            "Import project…",
            "Make a project from a project exchange file",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::ImportProjectXml(Default::default()));
            Ok(())
        },
    );
    // PRJ-037: project information as HTML; PRJ-023: customer data.
    for (id, label, complete) in [
        (
            "project.info_condensed",
            "Output project information (condensed)",
            false,
        ),
        (
            "project.info_complete",
            "Output project information (complete)",
            true,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, "Show the project's information in the browser")
                .channels(NOT_ON_RIBBON),
            move |s: &mut AppState, _| s.output_project_info(complete).map(drop).map_err(fail),
        );
        r.enabled_when(id, AppState::has_project);
    }
    r.register(
        ActionDef::new(
            "project.read_customer_data",
            "Read customer data…",
            "Copy an address of the parts database into the project's creator, customer or end customer",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::CustomerData(crate::project_info_ui::CustomerDialog {
                target: crate::project_info_ui::CustomerTarget::Customer,
                address: None,
                error: None,
            }));
            Ok(())
        },
    );
    r.enabled_when("project.read_customer_data", AppState::can_edit);
    // PRJ-079: the Subprojects dialog.
    r.register(
        ActionDef::new(
            "project.subprojects",
            "Store / file off subprojects…",
            "File off working sections as subprojects and store them back",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Subprojects(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("project.subprojects", AppState::can_edit);
    // PDAT-040: completing the user's working section.
    r.register(
        ActionDef::new(
            "data.revision_complete_section",
            "Complete working section…",
            "Complete the pages of your working section; the other sections stay editable",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| s.ask_complete_section().map_err(fail),
    );
    r.enabled_when("data.revision_complete_section", AppState::can_edit);
    // PRJ-066, PRJ-067: project verification of the current project.
    r.register(
        ActionDef::new(
            "tools.verify_project",
            "Verify project…",
            "Verify the project against a comparison project: settings, properties, structures, layers and checks",
        )
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Verify(Box::new(s.verify_dialog())));
            Ok(())
        },
    );
    r.enabled_when("tools.verify_project", AppState::can_edit);
    // AUTO-004, AUTO-005: automated processing.
    r.register(
        def(
            "tools.automation_run",
            "Automated processing…",
            "Run the actions of an automated processing scheme on the project or the selected pages",
            None,
        ),
        |s: &mut AppState, _| {
            s.ask_automation(Vec::new());
            Ok(())
        },
    );
    r.enabled_when("tools.automation_run", |s: &AppState| s.project.is_some());
    r.register(
        def(
            "tools.automation_settings",
            "Settings: Automated processing…",
            "Create and edit automated processing schemes",
            None,
        ),
        |s: &mut AppState, _| {
            let last = s
                .settings
                .text(seized_core::automated::LAST_SCHEME_SETTING)
                .to_string();
            let scheme = if s.automation_schemes.get(&last).is_some() {
                last
            } else {
                seized_core::scheme::DEFAULT_SCHEME.to_string()
            };
            s.dialog = Some(crate::state::Dialog::AutomationSettings(Box::new(
                s.automation_settings_dialog(&scheme, None),
            )));
            Ok(())
        },
    );
    // PRJ-044, PRJ-045: clean up project.
    r.register(
        def(
            "tools.clean_up",
            "Clean up project…",
            "Correct terminal and plug data by a clean-up scheme",
            None,
        ),
        |s: &mut AppState, _| s.ask_rules(crate::compress_ui::Run::CleanUp).map_err(fail),
    );
    r.enabled_when("tools.clean_up", AppState::can_edit);
    // MAC-018…021: placeholder objects.
    r.register(
        def(
            "insert.placeholder",
            "Placeholder object",
            "Make a placeholder object binding properties of the selected objects to variables with value sets",
            None,
        ),
        |s: &mut AppState, _| s.create_placeholder().map(|_| ()).map_err(fail),
    );
    r.enabled_when("insert.placeholder", |s| {
        s.can_edit() && s.has_element_selection()
    });
    r.register(
        def(
            "edit.placeholder_assign_set",
            "Assign value set…",
            "Fill the bound properties of the selected placeholder objects from one of their value sets",
            None,
        ),
        |s: &mut AppState, _| {
            let ids = s
                .element_selection
                .page
                .map(|p| s.selected_elements(p))
                .unwrap_or_default()
                .into_iter()
                .filter(seized_core::placeholder::is)
                .map(|o| o.id)
                .collect();
            s.ask_assign_value_set(ids).map_err(fail)
        },
    );
    r.enabled_when("edit.placeholder_assign_set", |s| {
        s.can_edit() && s.has_selected_placeholder()
    });
    r.register(
        def(
            "edit.placeholder_select",
            "Select placeholder objects' objects",
            "Add the associated objects of the selected placeholder objects to the selection",
            None,
        ),
        |s: &mut AppState, _| s.select_placeholder_objects().map(|_| ()).map_err(fail),
    );
    r.enabled_when(
        "edit.placeholder_select",
        AppState::has_selected_placeholder,
    );
    r.register(
        def(
            "edit.placeholder_assign_objects",
            "Assign objects to placeholder object",
            "The other selected objects join the one selected placeholder object's",
            None,
        ),
        |s: &mut AppState, _| s.assign_to_placeholder().map_err(fail),
    );
    r.enabled_when("edit.placeholder_assign_objects", |s| {
        s.can_edit() && s.has_selected_placeholder()
    });
    r.register(
        def(
            "edit.placeholder_assign_macro",
            "Assign all the objects of the macro",
            "Macro projects: everything of the defining macro box or page macro the placeholder object lies in joins it",
            None,
        ),
        |s: &mut AppState, _| s.assign_macro_to_placeholder().map(|_| ()).map_err(fail),
    );
    r.enabled_when("edit.placeholder_assign_macro", |s| {
        s.can_edit() && s.is_macro_project() && s.has_selected_placeholder()
    });
    // CON-020: the interruption points navigator.
    r.register(
        def(
            "data.interruption_points",
            "Interruption points",
            "Open the interruption points navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(
                &mut s.dock,
                &mut s.flyouts,
                crate::dock::Tab::InterruptionPoints,
            );
            Ok(())
        },
    );
    r.enabled_when("data.interruption_points", AppState::has_project);
    // CON-049: potential definition points on lines, potential connection points.
    for (id, label, description, connection_point) in [
        (
            "insert.potential_definition_point",
            "Potential definition point",
            "Name a potential or signal on a line: click a line, or drag across lines for one point on each",
            false,
        ),
        (
            "insert.potential_connection_point",
            "Potential connection point",
            "Feed a potential or signal into the line that ends here",
            true,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| {
                s.start_potential_points(connection_point);
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // CON-050: potential, signal and net tracking.
    use crate::potential_ui::Tracked;
    for (id, label, description, tracked) in [
        (
            "view.potential_tracking",
            "Potential tracking",
            "Click a connection: its potential is highlighted on every page",
            Tracked::Potential,
        ),
        (
            "view.signal_tracking",
            "Signal tracking",
            "Click a connection: its signal is highlighted on every page",
            Tracked::Signal,
        ),
        (
            "view.net_tracking",
            "Net tracking",
            "Click a connection line: its net is highlighted on every page",
            Tracked::Net,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| {
                s.start_tracking(tracked);
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.has_project() && !s.open_pages().is_empty());
    }
    // CON-051: the potentials navigator.
    r.register(
        def(
            "data.potentials",
            "Potentials",
            "Open the potentials navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Potentials);
            Ok(())
        },
    );
    r.enabled_when("data.potentials", AppState::has_project);
    // CON-017: interruption points, one per click.
    r.register(
        def(
            "insert.interruption_point",
            "Interruption point",
            "Continue a connection on another page: points of one name pair up and show where their partner lies",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_interruption_points();
            Ok(())
        },
    );
    r.enabled_when("insert.interruption_point", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // DEV-066/067: protection of the selected functions, pages and devices.
    r.register(
        def(
            "edit.protection",
            "Protection…",
            "Change protection and device protection of the selected functions or pages",
            None,
        ),
        |s: &mut AppState, _| {
            let ids = s.protection_targets();
            s.open_protection(ids).map_err(fail)
        },
    );
    r.enabled_when("edit.protection", |s| {
        s.can_edit() && !s.protection_targets().is_empty()
    });
    for (id, label, help, on) in [
        (
            "edit.device_protection_on",
            "Activate device protection",
            "Protect every function of the selected devices",
            true,
        ),
        (
            "edit.device_protection_off",
            "Deactivate device protection",
            "Remove the protection of the selected devices",
            false,
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            let ids = s.table_edit_source();
            s.set_device_protection(&ids, on).map_err(fail)
        });
        r.enabled_when(id, |s| s.can_edit() && !s.table_edit_source().is_empty());
    }
    r.register(
        def(
            "data.user_properties",
            "User-defined properties…",
            "Create and configure the project's own properties",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_user_properties(crate::property_panel::GridDoc::Project)
                .map_err(fail)
        },
    );
    r.enabled_when("data.user_properties", AppState::has_project);
    r.register(
        def(
            "view.layers",
            "Layer management",
            "Show or hide the layer management panel",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Layers);
            Ok(())
        },
    );

    // Edit
    r.register(
        def("edit.undo", "Undo", "Undo the last change", Some("Ctrl+Z")).params(params::STEPS),
        |s: &mut AppState, a| s.undo(steps(a)?).map_err(fail),
    );
    r.enabled_when("edit.undo", |s| {
        s.undo_session().is_some_and(|x| x.history.can_undo())
    });
    r.register(
        def(
            "edit.redo",
            "Redo",
            "Redo the last undone change",
            Some("Ctrl+Y"),
        )
        .params(params::STEPS),
        |s: &mut AppState, a| s.redo(steps(a)?).map_err(fail),
    );
    r.enabled_when("edit.redo", |s| {
        s.undo_session().is_some_and(|x| x.history.can_redo())
    });
    r.register(
        def(
            "edit.history",
            "Undo history…",
            "Show the list of undoable changes",
            None,
        ),
        |s: &mut AppState, _| {
            s.show_undo_list = true;
            Ok(())
        },
    );
    r.enabled_when("edit.history", AppState::has_project);

    // View
    r.register(
        def(
            "view.navigator",
            "Page navigator",
            "Show or hide the page navigator",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Pages);
            Ok(())
        },
    );
    r.register(
        def(
            "view.properties",
            "Properties",
            "Show or hide the properties panel",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Properties);
            Ok(())
        },
    );
    r.register(
        def(
            "view.next_panel",
            "Next panel",
            "Move focus to the next docked panel",
            Some("Ctrl+F12"),
        ),
        |s: &mut AppState, _| {
            s.focused_tab = crate::dock::focus_next(&mut s.dock, s.focused_tab);
            Ok(())
        },
    );
    r.register(
        def(
            "view.further_navigators",
            "Further navigators",
            "Open the additional navigators of the project groups, or close them when all are open",
            None,
        ),
        |s: &mut AppState, _| s.toggle_further_navigators().map_err(fail),
    );
    r.enabled_when("view.further_navigators", AppState::has_project);
    r.register(
        def(
            "view.workspaces",
            "Workspaces…",
            "Save, select and manage window layouts",
            None,
        )
        .params(params::WORKSPACE),
        |s: &mut AppState, a| match a.get("apply") {
            Some(name) => s.apply_workspace(name).map_err(fail),
            None => {
                s.show_workspaces = true;
                Ok(())
            }
        },
    );
    r.register(
        def(
            "data.sync_function_texts",
            "Synchronize function texts…",
            "Transfer one function text onto every function of the selected device",
            None,
        ),
        |s: &mut AppState, _| {
            let id = s
                .selected_component()
                .ok_or_else(|| fail("Select a component".into()))?;
            s.open_sync_texts(id).map_err(fail)
        },
    );
    r.enabled_when("data.sync_function_texts", |s| {
        s.selected_component().is_some()
    });
    r.register(
        def(
            "data.update_connections",
            "Update connections",
            "Update out-of-date connections; with Shift (or regenerate: true) regenerate all of them",
            None,
        )
        .params(params::REGENERATE),
        |s: &mut AppState, a| {
            let regenerate = s.shift_held || a.get("regenerate") == Some("true");
            let n = s.update_connections(regenerate).map_err(fail)?;
            s.status = format!("{n} {}", s.i18n.tr("connection change(s)"));
            Ok(())
        },
    );
    r.enabled_when("data.update_connections", AppState::can_edit);
    r.register(
        def(
            "data.sync_device",
            "Synchronize device",
            "Give the selected function's device properties to every function of its device",
            None,
        ),
        |s: &mut AppState, _| {
            let id = s
                .selected_component()
                .ok_or_else(|| fail("Select a component".into()))?;
            let n = s.synchronize_device(id).map_err(fail)?;
            s.status = format!("{n} {}", s.i18n.tr("value(s) synchronised"));
            Ok(())
        },
    );
    r.enabled_when("data.sync_device", |s| {
        s.can_edit() && s.selected_component().is_some()
    });
    r.register(
        def(
            "data.exchange_devices",
            "Exchange DTs",
            "Give each of two devices the other's DT",
            None,
        ),
        |s: &mut AppState, _| s.exchange_devices().map_err(fail),
    );
    r.enabled_when("data.exchange_devices", |s| s.exchange_pair().is_some());
    r.register(
        def(
            "edit.properties",
            "Object properties",
            "Open the properties of the selected objects",
            Some("Ctrl+D"),
        ),
        |s: &mut AppState, _| s.edit_selection_properties().map_err(fail),
    );
    r.enabled_when("edit.properties", |s| {
        s.can_edit() && !s.element_selection.ids.is_empty()
    });
    r.register(
        def(
            "edit.properties_global",
            "Properties (global)",
            "Open the selected component's properties; a changed DT changes the whole device",
            None,
        ),
        |s: &mut AppState, _| {
            let id = s
                .selected_component()
                .ok_or_else(|| fail("Select a component".into()))?;
            s.open_component_global(id);
            Ok(())
        },
    );
    r.enabled_when("edit.properties_global", |s| {
        s.selected_component().is_some()
    });
    r.register(
        def(
            "edit.convert_to_graphic",
            "Convert to graphic",
            "Turn the selected components into plain graphics, without logic",
            None,
        ),
        |s: &mut AppState, _| s.convert_to_graphic().map_err(fail),
    );
    r.enabled_when("edit.convert_to_graphic", |s| {
        s.selected_component().is_some()
    });
    r.register(
        def(
            "edit.delete_placement",
            "Delete placement",
            "Return the selected components to unplaced functions, keeping their data",
            None,
        ),
        |s: &mut AppState, _| {
            let page = s
                .element_selection
                .page
                .ok_or_else(|| fail("Select a component".into()))?;
            let ids: Vec<_> = s.selected_elements(page).iter().map(|o| o.id).collect();
            let n = s.delete_placements(&ids).map_err(fail)?;
            s.status = format!("{n} {}", s.i18n.tr("placement(s) returned"));
            Ok(())
        },
    );
    // FUN-055: only when something selected can return.
    r.enabled_when("edit.delete_placement", |s| {
        let (Some(page), Some(doc)) = (s.element_selection.page, s.session().map(|x| &x.doc))
        else {
            return false;
        };
        s.selected_elements(page).iter().any(|o| {
            (o.class == seized_core::function::CLASS
                && seized_core::function::Function(o).can_unplace(doc))
                || o.class == seized_core::definition_point::CLASS
        })
    });
    r.register(
        def(
            "edit.reset_property_arrangement",
            "Reset property arrangement",
            "Return the selected components' property texts to their default arrangement",
            None,
        ),
        |s: &mut AppState, _| {
            let n = s.reset_property_arrangements().map_err(fail)?;
            s.status = format!("{n} component(s) reset");
            Ok(())
        },
    );
    r.enabled_when("edit.reset_property_arrangement", |s| {
        s.selected_component().is_some()
            || (s.mouse_space().is_some() && !s.selected_items_3d().is_empty())
    });
    r.register(
        def("insert.symbol", "Symbol…", "Insert a symbol", None),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::SymbolSelect(Default::default()));
            Ok(())
        },
    );
    // DEV-001, DEV-011: Insert shows the insert center with the focus in Find.
    r.register(
        def(
            "insert.insert_center",
            "Insert center",
            "Browse, find and insert symbols",
            Some("Insert"),
        ),
        |s: &mut AppState, _| {
            use crate::dock::{Side, Tab};
            let docked = crate::dock::contains(&s.dock, Tab::InsertCenter);
            if !docked && !s.flyouts.iter().any(|(t, _)| *t == Tab::InsertCenter) {
                crate::dock::pin(&mut s.dock, &mut s.flyouts, Tab::InsertCenter, Side::Right);
            }
            if !docked {
                s.flyout_open = Some(Tab::InsertCenter);
                s.flyout_held = true;
            }
            s.insert_center.focus_find = true;
            Ok(())
        },
    );
    r.enabled_when("insert.insert_center", AppState::insert_center_available);
    // CON-007, CON-008, CON-011: connection symbols of the special library.
    for c in crate::connection_symbols_ui::COMMANDS {
        let (number, variant) = (c.number, c.variant);
        r.register(
            def(c.id, c.label, c.description, c.shortcut),
            move |s: &mut AppState, _| {
                s.start_connection_symbol(number, variant);
                Ok(())
            },
        );
        r.enabled_when(c.id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    r.enabled_when("insert.symbol", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // CON-027: connection definition points on lines.
    r.register(
        def(
            "insert.connection_definition_point",
            "Connection definition point",
            "Give connections their data: click a line, or drag across lines for one point on each",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::PlaceDefinitionPoint { variant: None });
            Ok(())
        },
    );
    r.enabled_when("insert.connection_definition_point", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // CON-025: exchange source and target of the connections under definition points.
    r.register(
        def(
            "edit.exchange_source_target",
            "Exchange source and target",
            "Turn the connections under the selected connection definition points, or those of the selected pages, round with their end-dependent data",
            None,
        ),
        |s: &mut AppState, _| s.exchange_source_and_target().map_err(fail),
    );
    // CON-030, CON-032: the project's connection tables.
    r.register(
        def(
            "data.connection_tables",
            "Connection colours and cross-sections",
            "Edit the project's table of connection colours and its cross-sections",
            None,
        ),
        |s: &mut AppState, _| {
            s.open_connection_tables();
            Ok(())
        },
    );
    r.enabled_when("data.connection_tables", AppState::can_edit);
    r.enabled_when("edit.exchange_source_target", |s| {
        s.can_edit() && (s.has_selected_definition_points() || !s.selection().is_empty())
    });
    // EDT-024, EDT-029, PLC-011: boxes drawn as rectangles.
    use crate::tools::BoxKind;
    for (id, label, description, kind) in [
        (
            "insert.device_box",
            "Device box",
            "Draw a device box: its DT goes to what lies inside it",
            BoxKind::Device,
        ),
        (
            "insert.plc_box",
            "PLC box",
            "Draw a PLC box: a PLC card whose DT goes to the PLC points inside it",
            BoxKind::Plc,
        ),
        (
            "insert.structure_box",
            "Structure box",
            "Draw a structure box: its identifiers go to what lies inside it",
            BoxKind::Structure,
        ),
        (
            "insert.macro_box",
            "Macro box",
            "Draw a macro box: it delimits a macro and holds its name, variant and description (macro projects)",
            BoxKind::Macro,
        ),
        (
            "insert.drilling_pattern_frame",
            "Drilling pattern frame",
            "Draw a drilling pattern frame around an item's drawing (macro projects)",
            BoxKind::DrillingFrame,
        ),
        (
            "insert.mounting_panel",
            "Mounting panel (2D)",
            "Draw a free mounting panel on a panel layout page; its DT follows",
            BoxKind::MountingPanel,
        ),
        (
            "insert.container_box",
            "Container box",
            "Draw a container of any size on a P&I diagram page",
            BoxKind::Container,
        ),
        (
            "insert.locked_area",
            "Locked area",
            "Draw a locked area on a panel layout page: no part is placed in it",
            BoxKind::LockedArea,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::PlaceBox {
                    kind,
                    first: None,
                    existing: None,
                });
                Ok(())
            },
        );
        // MAC-002: macro boxes are drawn only in macro projects; GED-072: panels and
        // locked areas only on panel layout pages.
        r.enabled_when(id, move |s| {
            s.can_edit()
                && !s.open_pages().is_empty()
                && (!matches!(kind, BoxKind::Macro | BoxKind::DrillingFrame)
                    || s.is_macro_project())
                && (!matches!(kind, BoxKind::MountingPanel | BoxKind::LockedArea)
                    || s.on_panel_layout())
        });
    }
    // P3D-050: the views of layout spaces, drawn as frames on any page.
    use seized_core::model_view::Kind as ViewKind;
    for (id, label, description, kind) in [
        (
            "insert.model_view",
            "Model view",
            "Draw the frame of a model view: a view of a layout space's 3D items",
            ViewKind::ModelView,
        ),
        (
            "insert.drilling_view",
            "2D drilling view",
            "Draw the frame of a 2D drilling view: holes, cut-outs and outlines of a layout space's items",
            ViewKind::DrillingView,
        ),
        (
            "insert.copper_unfold",
            "Copper unfold",
            "Draw the frame of a copper unfold: busbars laid flat with their bending lines",
            ViewKind::CopperUnfold,
        ),
    ] {
        r.register(
            def(id, label, description, None).ui_only(),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::PlaceBox {
                    kind: BoxKind::ModelView(kind),
                    first: None,
                    existing: None,
                });
                Ok(())
            },
        );
        r.enabled_when(id, |s| {
            s.can_edit()
                && !s.open_pages().is_empty()
                && s.session()
                    .is_some_and(|x| !seized_core::layout_space::layout_spaces(&x.doc).is_empty())
        });
    }
    // EDT-026, PLC-011: boxes drawn as polygons, completed with Space.
    for (id, label, description, kind) in [
        (
            "insert.device_box_polygon",
            "Device box (polygon)",
            "Draw a device box point by point; Space completes it",
            BoxKind::Device,
        ),
        (
            "insert.plc_box_polygon",
            "PLC box (polygon)",
            "Draw a PLC box point by point; Space completes it",
            BoxKind::Plc,
        ),
        (
            "insert.structure_box_polygon",
            "Structure box (polygon)",
            "Draw a structure box point by point; Space completes it",
            BoxKind::Structure,
        ),
        (
            "insert.macro_box_polygon",
            "Macro box (polygon)",
            "Draw a macro box point by point; Space completes it (macro projects)",
            BoxKind::Macro,
        ),
        (
            "insert.drilling_pattern_frame_polygon",
            "Drilling pattern frame (polygon)",
            "Draw a drilling pattern frame point by point; Space completes it (macro projects)",
            BoxKind::DrillingFrame,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| {
                s.start_tool(crate::tools::Tool::Polyline {
                    points: Vec::new(),
                    closed: true,
                });
                s.tools.polygon_box = Some(kind);
                Ok(())
            },
        );
        r.enabled_when(id, move |s| {
            s.can_edit()
                && !s.open_pages().is_empty()
                && (!matches!(kind, BoxKind::Macro | BoxKind::DrillingFrame)
                    || s.is_macro_project())
        });
    }
    r.register(
        def(
            "tools.property_arrangements",
            "Property arrangements…",
            "Manage the project's saved property arrangements",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::PropertyArrangements(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("tools.property_arrangements", AppState::has_project);
    r.register(
        def(
            "master.symbol_libraries",
            "Symbol libraries…",
            "Choose the project's symbol libraries, their preceding signs and default variants",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.symbol_libraries_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::SymbolLibraries(d));
            Ok(())
        },
    );
    r.enabled_when("master.symbol_libraries", AppState::has_project);
    // The symbol editor (T3.15, ADR-0027): only with a project open (MD-014).
    r.register(
        def(
            "master.symbols",
            "Open symbol…",
            "Open symbols of a library in the symbol editor",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::OpenSymbol(s.open_symbol_dialog()));
            Ok(())
        },
    );
    r.enabled_when("master.symbols", AppState::has_project);
    r.register(
        def(
            "master.new_symbol",
            "New symbol…",
            "Create a symbol in a library",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::NewSymbol(s.new_symbol_dialog()));
            Ok(())
        },
    );
    r.enabled_when("master.new_symbol", AppState::has_project);
    r.register(
        def(
            "master.save_symbols",
            "Save symbols",
            "Write the open symbols into their library",
            None,
        ),
        |s: &mut AppState, _| s.save_symbols().map(|_| ()).map_err(fail),
    );
    r.enabled_when("master.save_symbols", |s| s.symbol_editor.is_some());
    r.register(
        def(
            "master.symbol_properties",
            "Symbol properties…",
            "Name, description, function definition and logic of the symbol being edited",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.symbol_properties_dialog().map_err(fail)?;
            s.dialog = Some(crate::state::Dialog::SymbolProperties(Box::new(d)));
            Ok(())
        },
    );
    r.enabled_when("master.symbol_properties", |s| s.current_symbol().is_some());
    r.register(
        def(
            "master.check_symbols",
            "Check symbols",
            "Repair connection point numbers and overlaps, and report what differs",
            None,
        ),
        |s: &mut AppState, _| s.check_symbols().map(|_| ()).map_err(fail),
    );
    r.enabled_when("master.check_symbols", |s| s.symbol_editor.is_some());
    r.register(
        def(
            "master.new_variant",
            "New variant…",
            "Add a variant of the symbol made from one it has, turned or flipped",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.new_variant_dialog().map_err(fail)?;
            s.dialog = Some(crate::state::Dialog::NewVariant(d));
            Ok(())
        },
    );
    r.enabled_when("master.new_variant", |s| s.new_variant_dialog().is_ok());
    r.register(
        def(
            "master.delete_variant",
            "Delete variant",
            "Delete the variant shown on the selected page",
            None,
        ),
        |s: &mut AppState, _| s.delete_variant().map_err(fail),
    );
    r.enabled_when("master.delete_variant", |s| {
        s.current_variant()
            .is_some_and(|(_, v)| v != seized_core::symbol::VariantName::A)
    });
    r.register(
        def(
            "master.number_symbol_points",
            "Number connection points…",
            "Number the connection points of the selected variant 1, 2, … by position",
            None,
        ),
        |s: &mut AppState, _| {
            s.current_variant()
                .ok_or_else(|| fail("Open a symbol's page first".to_string()))?;
            s.dialog = Some(crate::state::Dialog::NumberSymbolPoints(
                seized_core::symbol_page::Numbering::default(),
            ));
            Ok(())
        },
    );
    r.enabled_when("master.number_symbol_points", |s| {
        s.current_variant().is_some()
    });
    r.register(
        def(
            "master.close_symbol_editor",
            "Close symbol editor",
            "Close the open symbols and return to the project",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(crate::state::Dialog::CloseSymbolEditor);
            Ok(())
        },
    );
    r.enabled_when("master.close_symbol_editor", |s| s.symbol_editor.is_some());
    r.register(
        def(
            "insert.symbol_point",
            "Connection point",
            "Place connection points of the symbol being edited; Tab turns them",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::SymbolPoint {
                direction: seized_core::symbol::Direction::Up,
            });
            Ok(())
        },
    );
    r.enabled_when("insert.symbol_point", AppState::editing_symbols);
    r.register(
        def(
            "insert.symbol_property",
            "Place property…",
            "Place a property the components of the symbol being edited show, such as the DT",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::PlaceSymbolProperty(
                crate::symbol_editor::PlacePropertyDialog {
                    property: seized_core::symbol_starter::DT_KEY.into(),
                    slot: 0,
                },
            ));
            Ok(())
        },
    );
    r.enabled_when("insert.symbol_property", AppState::editing_symbols);
    // MD-025, MD-035…040, MD-044: the form editor (ADR-0075).
    r.register(
        def(
            "master.forms",
            "Open form…",
            "Open forms of the forms folder in the form editor",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::OpenForm(crate::form_editor::OpenFormDialog {
                names: s.form_names(),
                ..Default::default()
            }));
            Ok(())
        },
    );
    r.enabled_when("master.forms", AppState::has_project);
    r.register(
        def(
            "master.print_forms",
            "Print forms…",
            "Print forms of the forms folder",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::OpenForm(crate::form_editor::OpenFormDialog {
                names: s.form_names(),
                print: true,
                ..Default::default()
            }));
            Ok(())
        },
    );
    r.enabled_when("master.print_forms", AppState::has_project);
    r.register(
        def(
            "master.new_form",
            "New form…",
            "Create a form of a report type and open it",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::NewForm(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("master.new_form", AppState::has_project);
    r.register(
        def(
            "master.copy_form",
            "Copy form…",
            "Copy a form under a new name and open the copy",
            None,
        ),
        |s: &mut AppState, _| {
            let names = s.form_names();
            s.dialog = Some(Dialog::CopyForm(crate::form_editor::CopyFormDialog {
                source: names.first().cloned().unwrap_or_default(),
                names,
                ..Default::default()
            }));
            Ok(())
        },
    );
    r.enabled_when("master.copy_form", AppState::has_project);
    r.register(
        def(
            "master.form_properties",
            "Form properties…",
            "Form type, handling, rows and columns of the form being edited",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.form_properties_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FormProperties(Box::new(d)));
            Ok(())
        },
    );
    r.enabled_when("master.form_properties", |s| {
        s.current_form_page().is_some()
    });
    r.register(
        def(
            "master.save_forms",
            "Save forms",
            "Check the open forms and write them into the forms folder",
            None,
        ),
        |s: &mut AppState, _| {
            let messages = s.save_forms().map_err(fail)?;
            if !messages.is_empty() {
                s.dialog = Some(Dialog::FormMessages(crate::form_editor::FormMessages {
                    messages,
                    error: None,
                }));
            }
            Ok(())
        },
    );
    r.enabled_when("master.save_forms", |s| s.form_editor.is_some());
    r.register(
        def(
            "master.check_form",
            "Check form",
            "Check the form being edited and list what is wrong",
            None,
        ),
        |s: &mut AppState, _| {
            let messages = s.check_current_form().map_err(fail)?;
            s.dialog = Some(Dialog::FormMessages(crate::form_editor::FormMessages {
                messages,
                error: None,
            }));
            Ok(())
        },
    );
    r.enabled_when("master.check_form", |s| s.current_form_page().is_some());
    r.register(
        def(
            "master.close_form_editor",
            "Close form editor",
            "Save the open forms, close them and return to the project",
            None,
        ),
        |s: &mut AppState, _| {
            let messages = s.close_form_editor().map_err(fail)?;
            if !messages.is_empty() {
                s.dialog = Some(Dialog::FormMessages(crate::form_editor::FormMessages {
                    messages,
                    error: None,
                }));
            }
            Ok(())
        },
    );
    r.enabled_when("master.close_form_editor", |s| s.form_editor.is_some());
    r.register(
        def(
            "insert.form_placeholder",
            "Placeholder text…",
            "Place texts the report fills with a property of a data element",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.new_placeholder_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FormPlaceholder(Box::new(d)));
            Ok(())
        },
    );
    r.enabled_when("insert.form_placeholder", |s| {
        s.current_form_page().is_some()
    });
    r.register(
        def(
            "insert.form_special_text",
            "Special text…",
            "Place texts showing a property of the project or the page",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.new_special_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FormSpecial(d));
            Ok(())
        },
    );
    r.enabled_when("insert.form_special_text", |s| {
        s.current_form_page().is_some()
    });
    r.register(
        def(
            "insert.form_next_form",
            "Insertion point of next form…",
            "Place where the report of a next form goes",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.new_next_form_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FormNextForm(Box::new(d)));
            Ok(())
        },
    );
    r.enabled_when("insert.form_next_form", |s| s.current_form_page().is_some());
    {
        use seized_core::form::AreaKind;
        for (kind, insert, insert_label, mark, mark_label) in [
            (
                AreaKind::Header,
                "insert.form_area_header",
                "Header",
                "edit.mark_form_header",
                "Mark header",
            ),
            (
                AreaKind::DataHeader,
                "insert.form_area_data_header",
                "Data header area",
                "edit.mark_form_data_header",
                "Mark data header area",
            ),
            (
                AreaKind::Data,
                "insert.form_area_data",
                "Data area",
                "edit.mark_form_data",
                "Mark data area",
            ),
            (
                AreaKind::DataFooter,
                "insert.form_area_data_footer",
                "Data footer area",
                "edit.mark_form_data_footer",
                "Mark data footer area",
            ),
            (
                AreaKind::Footer,
                "insert.form_area_footer",
                "Footer",
                "edit.mark_form_footer",
                "Mark footer",
            ),
            // MD-042: output between data rows when its condition is met.
            (
                AreaKind::Conditional,
                "insert.form_area_conditional",
                "Conditional area",
                "edit.mark_form_conditional",
                "Mark conditional area",
            ),
        ] {
            r.register(
                def(
                    insert,
                    insert_label,
                    "Draw this dynamic area of the form by two corners",
                    None,
                ),
                move |s: &mut AppState, _| {
                    s.start_tool(crate::tools::Tool::FormArea { kind, first: None });
                    Ok(())
                },
            );
            r.enabled_when(insert, |s| s.current_form_page().is_some());
            r.register(
                def(
                    mark,
                    mark_label,
                    "Select this area of the form with its placeholder texts",
                    None,
                ),
                move |s: &mut AppState, _| s.mark_form_area(kind).map_err(fail),
            );
            r.enabled_when(mark, |s| s.current_form_page().is_some());
        }
    }
    r.register(
        def(
            "edit.assign_to_form_area",
            "Assign objects to area",
            "Move the selected placeholder texts into the selected dynamic area",
            None,
        ),
        |s: &mut AppState, _| s.assign_to_form_area().map_err(fail),
    );
    r.enabled_when("edit.assign_to_form_area", |s| {
        s.current_form_page().is_some()
    });
    r.register(
        def(
            "edit.select_form_area_objects",
            "Select associated objects",
            "Select the placeholder texts of the selected dynamic area",
            None,
        ),
        |s: &mut AppState, _| s.select_area_objects().map_err(fail),
    );
    r.enabled_when("edit.select_form_area_objects", |s| {
        s.current_form_page().is_some()
    });
    // MD-046: the plot frame editor (ADR-0076).
    for (id, label, tip, kind) in [
        (
            "master.plot_frames",
            "Open plot frame…",
            "Open plot frames of the plot frames folder in the plot frame editor",
            crate::plot_frame_editor::FramesKind::Open,
        ),
        (
            "master.new_plot_frame",
            "New plot frame…",
            "Create a plot frame from the standard one and open it",
            crate::plot_frame_editor::FramesKind::New,
        ),
        (
            "master.copy_plot_frame",
            "Copy plot frame…",
            "Copy a plot frame under a new name and open the copy",
            crate::plot_frame_editor::FramesKind::Copy,
        ),
        (
            "master.print_plot_frames",
            "Print plot frames…",
            "Print plot frames of the plot frames folder",
            crate::plot_frame_editor::FramesKind::Print,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            let names = s.plot_frame_files();
            s.dialog = Some(Dialog::Frames(crate::plot_frame_editor::FramesDialog {
                kind,
                chosen: match kind {
                    crate::plot_frame_editor::FramesKind::Copy => {
                        names.first().cloned().into_iter().collect()
                    }
                    _ => Vec::new(),
                },
                names,
                ..Default::default()
            }));
            Ok(())
        });
        r.enabled_when(id, AppState::has_project);
    }
    r.register(
        def(
            "master.plot_frame_properties",
            "Plot frame properties…",
            "Sheet size, columns, rows and reporting direction of the plot frame being edited",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.frame_properties_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FrameProperties(Box::new(d)));
            Ok(())
        },
    );
    r.enabled_when("master.plot_frame_properties", |s| {
        s.current_plot_frame_page().is_some()
    });
    for (id, label, tip, close) in [
        (
            "master.save_plot_frames",
            "Save plot frames",
            "Write the open plot frames into the plot frames folder",
            false,
        ),
        (
            "master.close_plot_frame_editor",
            "Close plot frame editor",
            "Save the open plot frames, close them and return to the project",
            true,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            let messages = if close {
                s.close_plot_frame_editor()
            } else {
                s.save_plot_frames()
            }
            .map_err(fail)?;
            if !messages.is_empty() {
                s.dialog = Some(Dialog::FormMessages(crate::form_editor::FormMessages {
                    messages,
                    error: None,
                }));
            }
            Ok(())
        });
        r.enabled_when(id, |s| s.plot_frame_editor.is_some());
    }
    r.register(
        def(
            "insert.frame_field",
            "Title block field…",
            "Place texts of the title block showing a page or project property, the page name or the sheet",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.new_field_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::FrameField(d));
            Ok(())
        },
    );
    r.enabled_when("insert.frame_field", |s| {
        s.current_plot_frame_page().is_some()
    });
    for (id, label, tip, column) in [
        (
            "insert.frame_column_text",
            "Column text",
            "Place where the designation of the next column stands",
            true,
        ),
        (
            "insert.frame_row_text",
            "Row text",
            "Place where the designation of the next row stands",
            false,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::FormElement(Box::new(
                crate::form_editor::FormItem::FramePathText(column),
            )));
            Ok(())
        });
        r.enabled_when(id, |s| s.current_plot_frame_page().is_some());
    }
    r.register(
        def(
            "edit.replace_path_texts",
            "Place column and row texts again",
            "Replace every column and row text by one per path, at the edges of the paths",
            None,
        ),
        |s: &mut AppState, _| s.replace_path_texts().map_err(fail),
    );
    r.enabled_when("edit.replace_path_texts", |s| {
        s.current_plot_frame_page().is_some()
    });
    // NUM-001…019: connection numbering, its settings and its four commands.
    r.register(
        def(
            "tools.connection_numbering",
            "Connection numbering…",
            "Schemes of filter, placement, format groups and display for numbering connections",
            None,
        ),
        |s: &mut AppState, _| {
            s.connection_settings = Some(s.connection_numbering_settings());
            Ok(())
        },
    );
    r.enabled_when("tools.connection_numbering", |s| s.can_edit());
    for (id, label, description, command) in [
        (
            "data.place_definition_points",
            "Place definition points…",
            "Place connection definition points on the connections of the selection, as the numbering scheme says",
            crate::connection_numbering_ui::Command::Place,
        ),
        (
            "data.designate_connections",
            "Designate connections…",
            "Number the connections of the selection, with a preview",
            crate::connection_numbering_ui::Command::Designate,
        ),
        (
            "data.align_connection_designations",
            "Align and format…",
            "Put the connection definition points of the selection back where the numbering scheme places them",
            crate::connection_numbering_ui::Command::Align,
        ),
        (
            "data.delete_connection_designations",
            "Delete connection designations…",
            "Delete the connection designations, or the empty definition points, of the selection",
            crate::connection_numbering_ui::Command::Delete,
        ),
    ] {
        r.register(
            def(id, label, description, None),
            move |s: &mut AppState, _| {
                s.dialog = Some(Dialog::ConnectionNumbering(
                    s.connection_numbering_dialog(command),
                ));
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.can_edit());
    }
    // TRM-022: placing terminals; each joins the strip in its DT search direction.
    r.register(
        def(
            "insert.terminal",
            "Terminal",
            "Place terminals: one beside a terminal joins its strip, else it starts a strip -X?",
            None,
        ),
        |s: &mut AppState, _| start_terminals(s),
    );
    r.enabled_when("insert.terminal", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // TRM-022: a strip definition placed on a page joins the strip of its DT.
    r.register(
        def(
            "insert.terminal_strip_definition",
            "Terminal strip definition",
            "Place a terminal strip definition: the strip's data, shown on a page",
            None,
        ),
        |s: &mut AppState, _| {
            start_starter(
                s,
                45,
                seized_core::function_definitions::ReportRole::TerminalStrip,
                "The project's symbols have no terminal strip definition",
            )
        },
    );
    r.enabled_when("insert.terminal_strip_definition", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // CAB-003, CAB-005: cable definition lines and shields, drawn across connections.
    r.register(
        def(
            "insert.cable",
            "Cable",
            "Draw a cable definition line across connections: they take its DT on the update",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::CableLine {
                kind: crate::tools::LineKind::Cable,
                start: None,
                existing: None,
            });
            Ok(())
        },
    );
    r.register(
        def(
            "insert.shield",
            "Shield",
            "Draw a shield across connections: they take its name and its cable's DT",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::CableLine {
                kind: crate::tools::LineKind::Shield,
                start: None,
                existing: None,
            });
            Ok(())
        },
    );
    // RTE-010: a phase busbar drawn across the connections it combines.
    r.register(
        def(
            "insert.phase_busbar",
            "Phase busbar",
            "Draw a phase busbar across connections: they become phase busbar connections, left out of wiring",
            None,
        ),
        |s: &mut AppState, _| {
            s.start_tool(crate::tools::Tool::CableLine {
                kind: crate::tools::LineKind::PhaseBusbar,
                start: None,
                existing: None,
            });
            Ok(())
        },
    );
    for id in ["insert.cable", "insert.shield", "insert.phase_busbar"] {
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // TRM-039: pins and plug definitions; a pin beside a pin joins its plug.
    r.register(
        def(
            "insert.pin",
            "Pin",
            "Place pins: one beside a pin joins its plug, else it starts a plug -X?",
            None,
        ),
        |s: &mut AppState, _| {
            start_starter(
                s,
                25,
                seized_core::function_definitions::ReportRole::Pin,
                "The project's symbols have no pin",
            )
        },
    );
    r.register(
        def(
            "insert.plug_definition",
            "Plug definition",
            "Place a plug definition: the plug's data, shown on a page",
            None,
        ),
        |s: &mut AppState, _| {
            start_starter(
                s,
                46,
                seized_core::function_definitions::ReportRole::Plug,
                "The project's symbols have no plug definition",
            )
        },
    );
    for id in ["insert.pin", "insert.plug_definition"] {
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // PLC-011: PLC connection points of every kind, bus ports included; inside a PLC box
    // they take its DT.
    for (id, label, number) in PLC_POINTS {
        r.register(
            def(
                id,
                label,
                "Place PLC connection points: inside a PLC box they take its DT",
                None,
            ),
            move |s: &mut AppState, _| {
                start_starter(
                    s,
                    number,
                    seized_core::function_definitions::ReportRole::PlcPoint,
                    "The project's symbols have no such PLC connection point",
                )
            },
        );
        r.enabled_when(id, |s| s.can_edit() && !s.open_pages().is_empty());
    }
    // TRM-024: distributed terminals, placed like terminals.
    r.register(
        def(
            "insert.distributed_terminal",
            "Distributed terminal",
            "Place distributed terminals: several placed terminals showing one terminal function",
            None,
        ),
        |s: &mut AppState, _| {
            start_terminals(s)?;
            s.placing_distributed = true;
            Ok(())
        },
    );
    r.enabled_when("insert.distributed_terminal", |s| {
        s.can_edit() && !s.open_pages().is_empty()
    });
    // TRM-020: optimizing distributed terminals.
    r.register(
        def(
            "edit.optimize_distributed",
            "Optimize distributed terminals…",
            "Collect distributed terminals into terminal functions and give them designations",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::OptimizeDistributed(
                crate::terminal_ui::OptimizeDialog::default(),
            ));
            Ok(())
        },
    );
    r.enabled_when("edit.optimize_distributed", AppState::can_edit);
    // TRM-007: multi-level terminals from the selected terminals.
    r.register(
        def(
            "edit.multi_level_terminal",
            "Generate multi-level terminal",
            "Make the selected terminals of a strip one multi-level terminal; the first becomes its main terminal",
            None,
        ),
        |s: &mut AppState, _| {
            let sel = s.selected_terminals();
            s.generate_multi_level(&sel, None).map_err(fail)
        },
    );
    r.register(
        def(
            "edit.multi_level_terminals",
            "Generate multi-level terminals…",
            "Make as many multi-level terminals of a number of levels as the selected terminals allow",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::MultiLevel(crate::terminal_ui::MultiLevelDialog {
                levels: 2,
            }));
            Ok(())
        },
    );
    r.register(
        def(
            "edit.disconnect_multi_level",
            "Disconnect multi-level terminals",
            "Make the selected terminals simple terminals again",
            None,
        ),
        |s: &mut AppState, _| {
            let sel = s.selected_terminals();
            s.disconnect_multi_level(&sel).map_err(fail)
        },
    );
    for id in [
        "edit.multi_level_terminal",
        "edit.multi_level_terminals",
        "edit.disconnect_multi_level",
    ] {
        r.enabled_when(id, |s| s.can_edit() && !s.selected_terminals().is_empty());
    }
    // TRM-034: numbering the selected terminals' strips, else all.
    r.register(
        def(
            "edit.number_terminals",
            "Number terminals…",
            "Give the terminals of the selected strips, or of all, new designations in a sequence",
            None,
        ),
        |s: &mut AppState, _| {
            let selected = s.selected_terminals();
            s.dialog = Some(Dialog::NumberTerminals(s.number_dialog(selected)));
            Ok(())
        },
    );
    r.enabled_when("edit.number_terminals", |s| s.can_edit());
    // NUM-033…037: offline device numbering of the selection's range.
    r.register(
        def(
            "tools.numbering",
            "Number devices…",
            "Renumber the devices of the selected components or pages, or of the project, per identifier",
            None,
        ),
        |s: &mut AppState, _| {
            let range = s.numbering_range();
            let d = s.device_numbering_dialog(range).map_err(fail)?;
            s.dialog = Some(Dialog::DeviceNumbering(d));
            Ok(())
        },
    );
    r.enabled_when("tools.numbering", |s| s.can_edit());
    // NUM-038…042: devices, terminals and pins numbered from their PLC points.
    r.register(
        def(
            "tools.number_plc",
            "Number using PLC data…",
            "Number the terminals, pins and devices connected to the selected PLC connection points from their PLC data",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::PlcNumbering(Box::new(s.plc_numbering_dialog())));
            Ok(())
        },
    );
    r.enabled_when("tools.number_plc", |s| s.can_edit());
    // NUM-023, NUM-031: the online numbering formats and the identifier set.
    r.register(
        def(
            "tools.numbering_formats",
            "Numbering formats…",
            "Per device group whether new devices are numbered and their DT format",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::NumberingFormats(s.formats_dialog()));
            Ok(())
        },
    );
    r.enabled_when("tools.numbering_formats", |s| s.can_edit());
    r.register(
        def(
            "tools.identifiers",
            "Identifiers…",
            "Per function definition the identifiers new devices take, the first the default",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Identifiers(s.identifiers_dialog()));
            Ok(())
        },
    );
    r.enabled_when("tools.identifiers", |s| s.can_edit());
    r.register(
        def(
            "tools.identifier_subclasses",
            "Identifier subclasses…",
            "Schemes of identifier subclasses with their task, product examples and comment",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Subclasses(Box::new(s.subclasses_dialog())));
            Ok(())
        },
    );
    r.enabled_when("tools.identifier_subclasses", |s| s.can_edit());
    // PART-004: the parts editor on the central parts database.
    r.register(
        def(
            "master.parts",
            "Parts management",
            "Open parts management",
            None,
        ),
        |s: &mut AppState, _| s.open_parts_editor().map_err(fail),
    );
    // RPT-005: Run check over the selected pages or the project.
    r.register(
        def(
            "tools.check",
            "Check project",
            "Run the project check",
            None,
        ),
        |s: &mut AppState, _| {
            if s.session().is_none() {
                return Err(fail("no project is open".into()));
            }
            s.dialog = Some(Dialog::RunCheck(Box::new(s.run_check_dialog())));
            Ok(())
        },
    );
    r.enabled_when("tools.check", |s| s.can_edit());
    // RPT-007: message management.
    r.register(
        def(
            "tools.messages",
            "Messages",
            "Open message management",
            None,
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Messages);
            Ok(())
        },
    );
    r.enabled_when("tools.messages", AppState::has_project);
    // RPT-022: the Reports dialog.
    r.register(
        def("tools.reports", "Reports…", "Generate reports", None),
        |s: &mut AppState, _| {
            if s.session().is_none() {
                return Err(fail("no project is open".into()));
            }
            s.dialog = Some(Dialog::Reports(Box::default()));
            Ok(())
        },
    );
    // RPT-032: every active template generated and every report updated.
    // RPT-036, RPT-044: manufacturing data export and labeling.
    r.register(
        def(
            "tools.labeling",
            "Labeling…",
            "Export manufacturing data and labels through a scheme",
            None,
        ),
        |s: &mut AppState, _| {
            if s.session().is_none() {
                return Err(fail("no project is open".into()));
            }
            s.dialog = Some(Dialog::Labeling(Box::new(s.labeling_dialog())));
            Ok(())
        },
    );
    r.register(
        def(
            "tools.project_reports",
            "Generate project reports",
            "Generate the reports of all active templates and update all other reports",
            None,
        ),
        |s: &mut AppState, _| {
            let orphans = s.generate_project_reports().map_err(fail)?;
            if !orphans.is_empty() {
                // RPT-032: the Reports dialog offers to delete them.
                s.dialog = Some(Dialog::Reports(Box::new(
                    crate::reports_ui::ReportsDialog {
                        orphans,
                        ..Default::default()
                    },
                )));
            }
            Ok(())
        },
    );
    // FUN-037: device selection for the selected functions' devices.
    r.register(
        def(
            "data.device_selection",
            "Device selection…",
            "Choose parts for the selected devices by their functions",
            None,
        ),
        |s: &mut AppState, _| {
            let mut ids: Vec<seized_core::object::ObjectId> =
                s.element_selection.ids.iter().copied().collect();
            if ids.is_empty() {
                ids = s.selection();
            }
            s.open_device_selection(&ids).map_err(fail)
        },
    );
    r.enabled_when("data.device_selection", |s| s.can_edit());
    // FUN-045, MD-008: the project's parts against the parts database.
    r.register(
        def(
            "data.parts_sync",
            "Synchronize parts…",
            "Compare the project's parts with the parts database and synchronize them",
            None,
        ),
        |s: &mut AppState, _| {
            s.parts_sync_rows().map_err(fail)?;
            s.dialog = Some(Dialog::PartsSync(Default::default()));
            Ok(())
        },
    );
    r.enabled_when("data.parts_sync", |s| s.can_edit());
    // PART-002: the central parts database and its settings.
    r.register(
        def(
            "tools.parts_database",
            "Parts database…",
            "Choose, create or set up the central parts database",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.parts_source_dialog();
            s.dialog = Some(Dialog::PartsSource(Box::new(d)));
            Ok(())
        },
    );
    r.register(
        def(
            "tools.designation_sets",
            "Connection point designations…",
            "Per function definition the designation sets new functions are offered, the first their default",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Designations(s.designations_dialog()));
            Ok(())
        },
    );
    r.enabled_when("tools.designation_sets", |s| s.can_edit());
    r.register(
        def(
            "master.symbol_contact_image",
            "Contact image…",
            "The contact image the components of the variant shown show: in their path, on them, or none",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.contact_image_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::SymbolContactImage(d));
            Ok(())
        },
    );
    r.enabled_when("master.symbol_contact_image", |s| {
        s.editing_symbols() && s.current_variant().is_some()
    });
    r.register(
        def(
            "master.symbol_arrangements",
            "Arrangements…",
            "Named sets of placed properties of the variant shown: show, add, delete, default",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.arrangements_dialog().map_err(fail)?;
            s.dialog = Some(Dialog::SymbolArrangements(d));
            Ok(())
        },
    );
    r.register(
        def(
            "master.copy_symbols",
            "Copy symbols…",
            "Copy symbols into their own or another library, with or without their variants",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.copy_symbols_dialog();
            s.dialog = Some(Dialog::CopySymbols(d));
            Ok(())
        },
    );
    r.enabled_when("master.copy_symbols", AppState::has_project);
    // EDT-035, EDT-036, EDT-039: find, the results, and paging through them.
    r.register(
        def(
            "edit.find",
            "Find…",
            "Find texts, device tags and properties",
            Some("Ctrl+F"),
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::Find(Box::default()));
            Ok(())
        },
    );
    r.enabled_when("edit.find", AppState::has_project);
    r.register(
        def(
            "edit.show_results",
            "Search results",
            "Show or hide the search results",
            None,
        ),
        |s: &mut AppState, _| {
            s.results.open = !s.results.open;
            Ok(())
        },
    );
    r.enabled_when("edit.show_results", AppState::has_project);
    for (id, label, help, step) in [
        (
            "edit.next_result",
            "Next entry",
            "Go to the next search result on a page",
            1,
        ),
        (
            "edit.previous_result",
            "Previous entry",
            "Go to the previous search result on a page",
            -1,
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            s.step_list(step).map_err(fail)
        });
        r.enabled_when(id, |s| match s.results.list {
            crate::find_ui::List::Results => !s.results.hits.is_empty(),
            crate::find_ui::List::GoTo => !s.results.go_to.is_empty(),
        });
    }
    // EDT-036, EDT-038: the Go to list and the counterpiece of the selected function.
    for (id, label, help, which) in [
        (
            "edit.go_to_cross_referenced",
            "Go to (cross-referenced)",
            "List the cross-referenced functions of the selected function's device",
            seized_core::find::GoTo::CrossReferenced,
        ),
        (
            "edit.go_to_all_representations",
            "Go to (all representation types)",
            "List the selected function's device in every representation type",
            seized_core::find::GoTo::AllRepresentations,
        ),
        (
            "edit.go_to_part_assemblies",
            "Go to (part assemblies)",
            "List where the parts of the selected function's device appear in reports",
            seized_core::find::GoTo::PartAssemblies,
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            let f = s
                .go_to_source()
                .ok_or_else(|| fail("Select a function".into()))?;
            s.fill_go_to(f, which).map(|_| ()).map_err(fail)
        });
        r.enabled_when(id, |s| s.go_to_source().is_some());
    }
    r.register(
        def(
            "edit.go_to_counterpiece",
            "Go to (counterpiece)",
            "Go to the main function of an auxiliary function, or to a main function's pair partner",
            None,
        ),
        |s: &mut AppState, _| {
            let f = s.go_to_source().ok_or_else(|| fail("Select a function".into()))?;
            s.go_to_counterpiece(f).map_err(fail)
        },
    );
    r.enabled_when("edit.go_to_counterpiece", |s| s.go_to_source().is_some());
    r.register(
        def(
            "edit.insert_into_results",
            "Insert into search results",
            "Add the selected objects to the result list",
            None,
        ),
        |s: &mut AppState, _| {
            let ids = s.insertable();
            s.insert_into_results(&ids).map(|_| ()).map_err(fail)
        },
    );
    r.enabled_when("edit.insert_into_results", |s| !s.insertable().is_empty());
    // EDT-045: the selected functions in a table.
    r.register(
        def(
            "edit.edit_in_table",
            "Edit in table",
            "Edit the selected functions in a table",
            None,
        ),
        |s: &mut AppState, _| {
            let ids = s.table_edit_source();
            s.open_table_edit(ids).map_err(fail)
        },
    );
    r.enabled_when("edit.edit_in_table", |s| !s.table_edit_source().is_empty());
    // EDT-043: the objects of one type, on the page or within the selection.
    r.register(
        def(
            "edit.select_same_type",
            "Select same type",
            "Select the objects of the type of the one pointed at or selected: on the page, or within the selection",
            None,
        ),
        |s: &mut AppState, _| s.select_same_type().map(|_| ()).map_err(fail),
    );
    r.enabled_when("edit.select_same_type", |s| s.selected_page.is_some());
    r.register(
        def(
            "master.tags",
            "Tag management…",
            "Tags of symbols: create, rename, copy, merge, delete, import and export",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::TagManagement(Box::default()));
            Ok(())
        },
    );
    r.register(
        def(
            "master.update_symbol_libraries",
            "Update symbol libraries…",
            "Compare the project's symbol libraries with their files and take over changed graphics",
            None,
        ),
        |s: &mut AppState, _| {
            // The delivered libraries are compared like any other.
            seized_store::symbol_store::install_delivered(&s.symbols_dir).map_err(fail)?;
            let rows = s.library_updates(|_| true);
            s.dialog = Some(Dialog::UpdateSymbolLibraries(
                crate::symbol_libraries_ui::UpdateDialog { rows, error: None },
            ));
            Ok(())
        },
    );
    r.enabled_when("master.update_symbol_libraries", AppState::can_edit);
    // MD-009, PRJ-039: the project's master data against the pool.
    r.register(
        def(
            "master.complete_project",
            "Complete project",
            "Copy the master data the project references but does not store from the master data folders",
            None,
        ),
        |s: &mut AppState, _| s.complete_project().map(|_| ()).map_err(fail),
    );
    r.register(
        def(
            "master.update_project",
            "Update project",
            "Replace the project's master data by newer items of the master data folders",
            None,
        ),
        |s: &mut AppState, _| s.update_project().map(|_| ()).map_err(fail),
    );
    r.register(
        def(
            "master.synchronize_project",
            "Synchronize project…",
            "Compare the project's master data with the master data folders and transfer items either way",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::MasterDataSync(Box::default()));
            Ok(())
        },
    );
    for (id, label, help) in [
        (
            "master.backup_master_data",
            "Back up master data…",
            "Back up chosen master data of one type into a backup file",
        ),
        (
            "master.restore_master_data",
            "Restore master data…",
            "Restore master data of one type from a backup file",
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            s.dialog = Some(if id == "master.backup_master_data" {
                Dialog::BackupMasterData(Box::default())
            } else {
                Dialog::RestoreMasterData(Box::default())
            });
            Ok(())
        });
    }
    r.register(
        def(
            "master.synchronize_system",
            "Synchronize system master data…",
            "Compare the master data folders with the master data shipped with the program and take over shipped items",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::ShippedMasterData(Box::default()));
            Ok(())
        },
    );
    for id in [
        "master.complete_project",
        "master.update_project",
        "master.synchronize_project",
    ] {
        r.enabled_when(id, |s: &AppState| {
            s.can_edit() && !s.master_data_editor_open()
        });
    }
    for (id, label, help, step) in [
        (
            "master.next_symbol",
            "Next symbol",
            "Show the same variant of the next open symbol",
            1,
        ),
        (
            "master.previous_symbol",
            "Previous symbol",
            "Show the same variant of the previous open symbol",
            -1,
        ),
    ] {
        r.register(def(id, label, help, None), move |s: &mut AppState, _| {
            s.step_symbol(step).map_err(fail)
        });
        r.enabled_when(id, AppState::editing_symbols);
    }
    // MD-015, MD-016, MD-022 (ADR-0029): libraries and symbols as files.
    r.register(
        def(
            "master.new_symbol_library",
            "New symbol library…",
            "Create a symbol library in the symbols folder",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::NewSymbolLibrary(Default::default()));
            Ok(())
        },
    );
    r.register(
        def(
            "master.symbol_library_properties",
            "Library properties…",
            "Description, version and the facts of a symbol library; export it",
            None,
        ),
        |s: &mut AppState, _| {
            let d = s.library_properties_dialog(None);
            s.dialog = Some(Dialog::SymbolLibraryProperties(d));
            Ok(())
        },
    );
    r.register(
        def(
            "master.import_symbol_library",
            "Import symbol library…",
            "Read a symbol library exchange file into a new library",
            None,
        ),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::SymbolLibrary)
            else {
                return Ok(());
            };
            let name = file
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            s.dialog = Some(Dialog::ImportSymbolLibrary(
                crate::library_files::ImportLibraryDialog {
                    file,
                    name,
                    error: None,
                },
            ));
            Ok(())
        },
    );
    r.register(
        def(
            "master.print_symbol_library",
            "Print symbol library…",
            "Print a symbol library's symbols laid out on overview pages",
            None,
        ),
        |s: &mut AppState, _| {
            let libraries = s.editable_libraries();
            let library = libraries.first().cloned().unwrap_or_default();
            s.dialog = Some(Dialog::PrintSymbolLibrary(
                crate::library_files::PrintLibraryDialog {
                    libraries,
                    library,
                    error: None,
                },
            ));
            Ok(())
        },
    );
    r.enabled_when("master.print_symbol_library", AppState::has_project);
    r.register(
        def(
            "master.scale_symbol_library",
            "Copy and scale library…",
            "Copy a symbol library onto another grid, its texts kept or scaled",
            None,
        ),
        |s: &mut AppState, _| {
            let libraries = s.editable_libraries();
            let source = libraries.first().cloned().unwrap_or_default();
            s.dialog = Some(Dialog::ScaleSymbolLibrary(
                crate::library_files::ScaleDialog {
                    target: format!("{source} 2 mm"),
                    source,
                    libraries,
                    grid_mm: 2.0,
                    factor: 1,
                    ..Default::default()
                },
            ));
            Ok(())
        },
    );
    r.register(
        def(
            "master.export_symbols",
            "Export symbols…",
            "Write symbols into a folder, one exchange file each with all variants",
            None,
        ),
        |s: &mut AppState, _| {
            let libraries = s.editable_libraries();
            let library = libraries.first().cloned().unwrap_or_default();
            s.dialog = Some(Dialog::ExportSymbols(
                crate::library_files::ExportSymbolsDialog {
                    symbols: s.symbol_rows(&library),
                    library,
                    libraries,
                    ..Default::default()
                },
            ));
            Ok(())
        },
    );
    r.register(
        def(
            "master.import_symbol",
            "Import symbol…",
            "Add a symbol exchange file to a library",
            None,
        ),
        |s: &mut AppState, _| {
            let Some(file) = s
                .picker
                .open_file(&s.projects_dir, crate::picker::FileKind::Symbol)
            else {
                return Ok(());
            };
            let d = s.import_symbol_dialog(&file).map_err(fail)?;
            s.dialog = Some(Dialog::ImportSymbol(d));
            Ok(())
        },
    );
    r.enabled_when("master.symbol_arrangements", |s| {
        s.current_variant().is_some()
    });
    r.register(
        def(
            "master.function_definitions",
            "Function definitions",
            "Browse the function definitions and add your own",
            None,
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::FunctionDefinitions(Default::default()));
            Ok(())
        },
    );
    r.register(
        def(
            "view.reset_layout",
            "Reset window layout",
            "Restore the default panel arrangement",
            None,
        ),
        |s: &mut AppState, _| {
            s.dock = crate::dock::default_layout();
            Ok(())
        },
    );
    // GED-022: display toggles, kept as user settings.
    for (id, label, tip, key, path) in [
        (
            "view.insertion_points",
            "Insertion points",
            "Show or hide the insertion points of texts",
            Some("I"),
            "user.graphics.show_insertion_points",
        ),
        (
            "view.empty_texts",
            "Empty texts",
            "Show or hide texts without content",
            None,
            "user.graphics.show_empty_texts",
        ),
        (
            "edit.grouping",
            "Grouping",
            "Pick groups as a whole; off, every element is on its own",
            None,
            seized_core::groups::GROUPING_SETTING,
        ),
        (
            "edit.global_editing",
            "Global editing",
            "A DT changed in the properties dialog changes every function of the device",
            None,
            crate::component_ui::GLOBAL_EDITING_SETTING,
        ),
        (
            "edit.direct_editing",
            "Direct editing",
            "Double-clicking a text edits it in place instead of opening its properties",
            None,
            "user.graphics.direct_editing",
        ),
        (
            "view.cable_connection_points",
            "Cable connection points",
            "Mark the cable connection points with an arrow",
            None,
            crate::panels::SHOW_CABLE_POINTS_SETTING,
        ),
        (
            "view.external_targets",
            "External targets",
            "Mark the external connection points with an arrow",
            None,
            crate::panels::SHOW_EXTERNAL_TARGETS_SETTING,
        ),
        (
            "view.invisible",
            "Invisible elements",
            "Show or hide invisible elements",
            Some("U"),
            "user.graphics.show_invisible",
        ),
        // MD-020: the symbol editor's views of placed properties.
        (
            "view.rotated_placements",
            "Rotated placements",
            "Show the rotated placements of placed properties on symbol pages instead of the normal ones",
            None,
            seized_core::symbol_page::SHOW_ROTATED_SETTING,
        ),
        (
            "view.properties_as_numbers",
            "Properties as numbers",
            "Show placed properties on symbol pages and placeholder texts on form pages as numbers, printed so too",
            None,
            seized_core::symbol_page::NUMBERS_SETTING,
        ),
        // MD-044: the form editor's display aids.
        (
            "view.hide_placeholders",
            "Hide placeholder texts",
            "Hide the placeholder texts on form pages, for editing the graphics",
            None,
            seized_core::form_page::HIDE_PLACEHOLDERS_SETTING,
        ),
        (
            "view.form_paths",
            "Form rows and columns",
            "Draw the division of form pages into rows and columns",
            None,
            seized_core::form_page::PATHS_SETTING,
        ),
    ] {
        r.register(def(id, label, tip, key), move |s: &mut AppState, _| {
            let on = s.settings.bool(path);
            s.set_setting(path, seized_core::value::Value::Bool(!on))
                .map_err(fail)
        });
    }
    r.register(
        def("view.grid", "Grid", "Show or hide the grid", None),
        |s: &mut AppState, _| {
            // HDOC-010: a harness drawing keeps its own switch.
            if let Some((page, grid)) = s.selected_page.and_then(|p| Some((p, s.board_grid(p)?))) {
                let key = seized_core::harness_board_layers::GLOBAL_GRID_KEY;
                return s
                    .set_board_grid(page, &[(key, !grid.shown)])
                    .map_err(ActionError::Failed);
            }
            s.canvas.show_grid = !s.canvas.show_grid;
            Ok(())
        },
    );
    // GED-008: zooming; GED-007: back and forward through views.
    let in_editor = |s: &AppState| s.selected_page.is_some() && !s.open_pages().is_empty();
    r.register(
        def(
            "view.zoom_page",
            "Entire page",
            "Fit the whole page in the window",
            Some("Alt+3"),
        ),
        |s: &mut AppState, _| {
            s.canvas.request_fit();
            Ok(())
        },
    );
    r.enabled_when("view.zoom_page", in_editor);
    r.register(
        def(
            "view.zoom_window",
            "Zoom window",
            "Show an area as large as it fits: pick two corners (the running command waits)",
            Some("Z"),
        ),
        |s: &mut AppState, _| {
            s.tools.interrupt(Tool::ZoomWindow { first: None });
            s.status = s.i18n.tr("Zoom window").to_string();
            Ok(())
        },
    );
    r.enabled_when("view.zoom_window", in_editor);
    for (id, label, tip, factor) in [
        (
            "view.zoom_in",
            "Zoom in",
            "Magnify the view by 10 percent",
            crate::canvas::ZOOM_STEP,
        ),
        (
            "view.zoom_out",
            "Zoom out",
            "Reduce the view by 10 percent",
            1.0 / crate::canvas::ZOOM_STEP,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            s.canvas.zoom_by(factor);
            Ok(())
        });
        r.enabled_when(id, in_editor);
    }
    for (id, label, tip, back) in [
        ("view.back", "Back", "Show the previous view or page", true),
        (
            "view.forward",
            "Forward",
            "Show the next view or page again",
            false,
        ),
    ] {
        r.register(def(id, label, tip, None), move |s: &mut AppState, _| {
            s.step_view(back).map_err(fail)
        });
    }
    r.enabled_when("view.back", |s| s.views.can_back());
    r.enabled_when("view.forward", |s| s.views.can_forward());
    r.register(
        def(
            "view.system_messages",
            "System messages…",
            "Show the messages about internal problems of this session",
            None,
        ),
        |s: &mut AppState, _| {
            s.show_messages = true;
            Ok(())
        },
    );
    r.register(
        def(
            "view.minimize_ribbon",
            "Minimize the ribbon",
            "Show only the tab headers; a tab's commands open on click",
            Some("Ctrl+F1"),
        ),
        |s: &mut AppState, _| s.toggle_ribbon_minimized().map_err(fail),
    );
    r.register(
        def(
            "view.customize_ribbon",
            "Customize ribbon…",
            "Edit the quick access toolbar and the ribbon tabs",
            None,
        ),
        |s: &mut AppState, _| {
            s.ribbon.open_customize();
            Ok(())
        },
    );

    // Settings (also used by scripts and the command line, AUTO-013)
    r.register(
        def(
            "settings.open",
            "Settings…",
            "Open the settings dialog",
            Some("Ctrl+Comma"),
        )
        .params(params::SETTINGS_OPEN),
        |s: &mut AppState, a| {
            s.settings_ui.open = true;
            if let Some(q) = a.get("search") {
                s.settings_ui.search = q.to_string();
            }
            Ok(())
        },
    );
    r.register(
        def(
            "settings.keys",
            "Keyboard shortcuts…",
            "Assign keyboard shortcuts to commands",
            None,
        ),
        |s: &mut AppState, _| {
            s.keys_ui.open = true;
            Ok(())
        },
    );
    r.register(
        def("settings.set", "Set setting", "Change a setting", None)
            .params(params::SETTINGS_SET)
            .channels(NOT_ON_RIBBON),
        |s: &mut AppState, a| {
            let path = a.get("path").ok_or_else(|| fail("missing 'path'".into()))?;
            let text = a
                .get("value")
                .ok_or_else(|| fail("missing 'value'".into()))?;
            let d = s
                .settings
                .registry
                .get(path)
                .ok_or_else(|| fail(format!("unknown setting '{path}'")))?;
            let v = d.parse_text(text).map_err(|e| fail(e.to_string()))?;
            s.set_setting(path, v).map_err(fail)
        },
    );
    r.register(
        def(
            "settings.reset",
            "Reset settings",
            "Reset settings to defaults",
            None,
        )
        .params(params::SETTINGS_RESET)
        .channels(NOT_ON_RIBBON),
        |s: &mut AppState, a| {
            let prefix = a
                .get("prefix")
                .ok_or_else(|| fail("missing 'prefix'".into()))?;
            s.reset_settings(prefix).map_err(fail)
        },
    );

    // Application
    r.register(
        def("app.exit", "Exit", "Close Seized Schematic", None),
        |s: &mut AppState, _| {
            s.exit_requested = true;
            Ok(())
        },
    );
    r.register(
        def(
            "help.about",
            "About Seized Schematic",
            "Version information",
            None,
        ),
        |s: &mut AppState, _| {
            s.show_about = true;
            Ok(())
        },
    );
    // UI-004: the manual, and the topic of the active dialog or panel.
    r.register(
        def(
            crate::help::OPEN_ACTION,
            "User manual",
            "Open the user manual",
            None,
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.open_manual(None);
            Ok(())
        },
    );
    r.register(
        def(
            crate::help::CONTEXT_ACTION,
            "Context help",
            "Open the manual at the topic of the active dialog or panel",
            Some("F1"),
        )
        .ui_only(),
        |s: &mut AppState, _| {
            s.ask_context_help();
            Ok(())
        },
    );
    // API-006: which action the last button, menu item or shortcut ran.
    r.register(
        def(
            LAST_ACTION,
            "Last action",
            "Show the last action run, with its parameters, as a command line",
            Some("Ctrl+Shift+F12"),
        ),
        |s: &mut AppState, _| {
            s.dialog = Some(Dialog::LastAction);
            Ok(())
        },
    );
    // T6.25: the settings, property and selection API.
    crate::automation::register(&mut r);
    crate::scripting::register(&mut r);
    crate::plugins::register(&mut r);
    crate::plugin_contributions::register(&mut r);
    crate::addons::register(&mut r);
    crate::external_edit_ui::register(&mut r);
    crate::management_database_ui::register(&mut r);
    crate::bld_ui::register(&mut r);
    crate::prod_order_ui::register(&mut r);
    crate::sql_server_ui::register(&mut r);
    crate::property_editor_ui::register(&mut r);
    crate::data_actions::register(&mut r);
    crate::part_request_ui::register(&mut r);
    crate::format_actions::register(&mut r);
    crate::panel_layout_ui::register(&mut r);
    crate::bundle_ui::register(&mut r);
    crate::interconnect_ui::register(&mut r);
    crate::fluid_ui::register(&mut r);
    crate::hose_ui::register(&mut r);
    crate::topology_ui::register(&mut r);
    crate::routing_ui::register(&mut r);
    crate::preplanning_ui::register(&mut r);
    crate::topology_nav::register(&mut r);
    crate::harness_nav::register(&mut r);
    crate::segment_template_ui::register(&mut r);
    crate::piping_ui::register(&mut r);
    crate::piping_tools_ui::register(&mut r);
    crate::layout_space_ui::register(&mut r);
    crate::import3d_ui::register(&mut r);
    crate::interpret3d_ui::register(&mut r);
    crate::logic3d_ui::register(&mut r);
    crate::mounting_nav::register(&mut r);
    crate::tools3d_ui::register(&mut r);
    crate::routing3d_ui::register(&mut r);
    crate::routing3d_ui::register_routing(&mut r);
    crate::routing_aids_ui::register(&mut r);
    crate::busbar3d_ui::register(&mut r);
    crate::wiring_commands3d_ui::register(&mut r);
    crate::net3d_ui::register(&mut r);
    crate::bundling3d_ui::register(&mut r);
    crate::wiring3d_ui::register(&mut r);
    crate::wirefab_ui::register(&mut r);
    crate::standard_change_ui::register(&mut r);
    crate::sequence_ui::register(&mut r);
    crate::viewport3d::register(&mut r);
    crate::saved_views_ui::register(&mut r);
    crate::rights_ui::register(&mut r);
    crate::net_ui::register(&mut r);
    crate::placeholder_actions::register(&mut r);
    crate::preplanning_import_ui::register(&mut r);
    crate::list_import_ui::register(&mut r);
    crate::model_view_ui::register(&mut r);
    crate::outline_ui::register(&mut r);
    crate::drilling_frame_ui::register(&mut r);
    crate::legend_ui::register(&mut r);
    crate::machining_ui::register(&mut r);
    crate::copper_ui::register(&mut r);
    crate::thermal_ui::register(&mut r);
    crate::plc_exchange_ui::register(&mut r);
    crate::cloud_ui::register(&mut r);
    crate::cloud_services::register(&mut r);
    crate::assistant_ui::register(&mut r);
    crate::network_ui::register(&mut r);
    crate::seats_ui::register(&mut r);
    crate::seat_admin_ui::register(&mut r);
    crate::cloud_library::register(&mut r);
    crate::cloud_parts_upload::register(&mut r);
    crate::catalog_ui::register(&mut r);
    crate::viewer_publish::register(&mut r);
    crate::viewer_window::register(&mut r);
    crate::harness_library_ui::register(&mut r);
    crate::harness_project_ui::register(&mut r);
    crate::harness_place_ui::register(&mut r);
    crate::harness_draw_ui::register(&mut r);
    crate::harness_attach_ui::register(&mut r);
    crate::harness_points_ui::register(&mut r);
    crate::harness_replace_ui::register(&mut r);
    crate::harness_cable_units_ui::register(&mut r);
    crate::harness_prototypes_ui::register(&mut r);
    crate::harness_tasks_ui::register(&mut r);
    crate::harness_background_ui::register(&mut r);
    crate::harness_files_ui::register(&mut r);
    crate::harness_bend_ui::register(&mut r);
    crate::harness_align_ui::register(&mut r);
    crate::harness_measure_ui::register(&mut r);
    crate::harness_auxiliary_ui::register(&mut r);
    crate::harness_reconnect_ui::register(&mut r);
    crate::harness_cutting_ui::register(&mut r);
    crate::harness_menu_ui::register(&mut r);
    crate::harness_translation_ui::register(&mut r);
    crate::harness_display_ui::register(&mut r);
    crate::config_workbench_ui::register(&mut r);
    crate::config_tools_ui::register(&mut r);
    crate::config_exchange_ui::register(&mut r);
    crate::config_generate_ui::register(&mut r);
    crate::config_resource_edit::register(&mut r);
    crate::config_text_ui::register(&mut r);
    crate::config_import_ui::register(&mut r);
    crate::config_tutorial::register(&mut r);
    crate::config_parts_ui::register(&mut r);
    crate::config_io_ui::register(&mut r);
    crate::config_layout3d_ui::register(&mut r);
    crate::config_commands_ui::register(&mut r);
    crate::job_worker_ui::register(&mut r);
    crate::support_ui::register(&mut r);
    crate::updates_ui::register(&mut r);
    crate::model_vars_ui::register(&mut r);
    crate::mcp::register(&mut r);
    crate::remote::register(&mut r);
    crate::harness_html_ui::register(&mut r);
    crate::harness_instructions_ui::register(&mut r);
    crate::harness_hub_ui::register(&mut r);
    crate::harness_group_ui::register(&mut r);
    crate::harness_nailboard_ui::register(&mut r);
    crate::harness_keys_ui::register(&mut r);
    crate::harness_report_ui::register(&mut r);
    crate::export3d_ui::register(&mut r);
    crate::production_package_ui::register(&mut r);
    crate::subprojects_ui::register(&mut r);
    crate::project_actions::register(&mut r);
    crate::output_actions::register(&mut r);
    crate::engineering_actions::register(&mut r);
    crate::maintenance_actions::register(&mut r);
    crate::template_conversion::register(&mut r);
    crate::delivered_content::register(&mut r);

    r
}

/// The diagnostics action (API-006); it does not record itself as the last action.
pub const LAST_ACTION: &str = "help.last_action";

fn steps(a: &ActionContext) -> Result<usize, ActionError> {
    a.get("steps")
        .map(|v| v.parse().map_err(|_| fail(format!("bad step count '{v}'"))))
        .unwrap_or(Ok(1))
}

/// Actions for the command line and scripts that have no place on the ribbon (AUTO-017):
/// the Customize dialog does not offer them, the find-command field those that need no
/// arguments ([`found_only`]).
pub(crate) const NOT_ON_RIBBON: seized_core::action::Channels =
    seized_core::action::Channels::new(true, true, false);

/// Whether the find-command field offers `d` although it cannot be put on the ribbon: it runs
/// without arguments, and many such commands open a dialog that nothing else in the window
/// opens.
pub(crate) fn found_only(d: &ActionDef) -> bool {
    d.channels == NOT_ON_RIBBON && d.params.is_empty()
}

/// Category of a command, shown in the Customize dialog and in find-command hints (UI-028).
pub fn category(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or("") {
        "project" | "app" => "File",
        "page" => "Page",
        "edit" => "Edit",
        "view" => "View",
        "insert" => "Insert",
        "data" => "Project data",
        "tools" => "Tools",
        "master" => "Master data",
        "settings" => "Settings",
        "help" => "Help",
        _ => "Other",
    }
}

/// One button for command `main` with `more` in its menu.
fn split(main: &str, more: &[&str]) -> Item {
    Item::Split {
        main: Entry::new(main),
        more: more.iter().map(|id| Entry::new(id)).collect(),
    }
}

fn button(id: &str) -> Item {
    Item::Button(Entry::new(id))
}

fn labelled(id: &str, label: &str) -> Item {
    Item::Button(Entry {
        command: Command::new(id),
        label: Some(label.to_string()),
        look: Default::default(),
    })
}

fn group(id: &str, title: &str, items: Vec<Item>) -> Group {
    Group {
        id: id.to_string(),
        title: title.to_string(),
        items,
    }
}

fn tab(id: &str, title: &str, context: bool, groups: Vec<Group>) -> Tab {
    Tab {
        id: id.to_string(),
        title: title.to_string(),
        context,
        hidden: false,
        groups,
    }
}

/// New-page variants, one per page type (PAGE-012).
fn new_page_types() -> Vec<Entry> {
    [
        ("schematic", "Schematic multi-line…"),
        ("single_line", "Schematic single-line…"),
        ("overview", "Overview…"),
        ("graphics", "Graphics…"),
        ("panel_layout", "Panel layout…"),
        ("fluid", "Fluid power schematic…"),
        ("fluid_overview", "Function overview (fluid power)…"),
        ("pid", "P&ID…"),
    ]
    .into_iter()
    .map(|(ty, label)| Entry::with("page.new", &[("type", ty)], label))
    .collect()
}

/// The delivered ribbon (UI-008). Tab and group names follow the spec; Insert, Edit and View
/// exist only while an editor is open. Every id must be registered (checked by a test).
pub fn default_ribbon() -> Ribbon {
    Ribbon {
        tabs: vec![
            tab(
                "home",
                "Home",
                false,
                vec![
                    group(
                        "home.clipboard",
                        "Clipboard",
                        vec![
                            button("edit.cut"),
                            button("edit.copy"),
                            button("edit.paste"),
                        ],
                    ),
                    group(
                        "home.page",
                        "Page",
                        vec![
                            labelled("view.navigator", "Navigator"),
                            Item::Split {
                                main: Entry {
                                    command: Command::new("page.new"),
                                    label: Some("New".into()),
                                    look: Default::default(),
                                },
                                more: new_page_types(),
                            },
                            labelled("page.open", "Open"),
                            labelled("page.properties", "Properties"),
                            labelled("page.rename", "Rename"),
                            labelled("page.number", "Number"),
                            labelled("page.delete", "Delete"),
                            labelled("page.copy_from_project", "Copy from project"),
                            labelled("page.insert_macro", "Insert page macro"),
                            labelled("page.save_macro", "Save as page macro"),
                            labelled("page.previous", "Previous"),
                            labelled("page.next", "Next"),
                        ],
                    ),
                    group(
                        "home.preview",
                        "Graphical preview",
                        vec![
                            labelled("view.preview", "Preview"),
                            labelled("view.synchronize_selection", "Synchronize selection"),
                        ],
                    ),
                    group(
                        "home.edit",
                        "Edit",
                        vec![labelled("view.properties", "Properties panel")],
                    ),
                    group(
                        "home.view3d",
                        "3D",
                        vec![
                            labelled("view.view3d", "3D view"),
                            labelled("data.layout_spaces_navigator", "Layout spaces"),
                            button("view.layout_space_views"),
                            labelled("layout_space.import_step", "Import 3D data"),
                            labelled("macros.from_step", "Macros from STEP"),
                            labelled("layout_space.import_design_space", "Import design space"),
                        ],
                    ),
                ],
            ),
            tab(
                "insert",
                "Insert",
                true,
                vec![
                    group(
                        "insert.graphics",
                        "Graphics",
                        vec![
                            button("draw.point"),
                            button("draw.line"),
                            button("draw.polyline"),
                            button("draw.polygon"),
                            button("draw.rectangle"),
                            button("draw.rectangle_center"),
                            button("draw.circle"),
                            button("draw.circle3"),
                            button("draw.arc"),
                            button("draw.arc3"),
                            button("draw.sector"),
                            button("draw.ellipse"),
                            button("draw.ellipse3"),
                            button("draw.spline"),
                        ],
                    ),
                    group(
                        "insert.images",
                        "Images",
                        vec![
                            button("draw.image"),
                            button("draw.hyperlink"),
                            button("draw.qr"),
                        ],
                    ),
                    group("insert.external", "External", vec![button("draw.dxf")]),
                    group(
                        "insert.dimensions",
                        "Dimensions",
                        vec![
                            button("draw.dim_linear"),
                            button("draw.dim_aligned"),
                            button("draw.dim_continued"),
                            button("draw.dim_incremental"),
                            button("draw.dim_baseline"),
                            button("draw.dim_angular"),
                            button("draw.dim_radius"),
                        ],
                    ),
                    group(
                        "insert.text",
                        "Text",
                        vec![
                            button("draw.text"),
                            button("draw.special_text"),
                            button("draw.path_function_text"),
                            Item::Split {
                                main: Entry::new("insert.comment_text"),
                                more: vec![
                                    Entry::new("insert.comment_rectangle"),
                                    Entry::new("insert.comment_polygon"),
                                    Entry::new("tools.comments_navigator"),
                                    Entry::new("tools.comments_import"),
                                ],
                            },
                        ],
                    ),
                    group(
                        "insert.symbols",
                        "Symbols",
                        vec![
                            button("insert.insert_center"),
                            button("insert.symbol"),
                            // FLU-007: the gallery of bundle connection point symbols.
                            Item::Dropdown {
                                label: "Bundle connection points".into(),
                                items: crate::bundle_ui::GALLERY
                                    .iter()
                                    .map(|(n, label)| {
                                        Entry::with(
                                            crate::bundle_ui::GALLERY_ACTION,
                                            &[("Symbol", n)],
                                            label,
                                        )
                                    })
                                    .collect(),
                            },
                            button("insert.macro"),
                            button("edit.save_macro"),
                            button("edit.exchange_macro_variant"),
                            button("edit.update_macro"),
                            button("insert.macro_box"),
                            button("insert.macro_box_polygon"),
                            button("insert.drilling_pattern_frame"),
                            button("insert.drilling_pattern_frame_polygon"),
                            button("edit.generate_drilling_patterns"),
                            button("edit.macro_box_select"),
                            button("edit.macro_box_assign"),
                            button("edit.macro_box_discard"),
                            button("edit.macro_box_save"),
                            button("edit.update_all_macros"),
                            button("settings.macro_update"),
                            button("macros.generate"),
                            button("macros.prepare"),
                            button("data.macro_navigator"),
                            button("insert.placeholder"),
                            button("data.placeholder_navigator"),
                            button("edit.placeholder_assign_set"),
                            button("edit.placeholder_select"),
                            button("edit.placeholder_assign_objects"),
                            button("edit.placeholder_assign_macro"),
                            button("data.project_options"),
                            button("data.project_options_navigator"),
                            button("data.project_option_section"),
                            button("insert.device_box"),
                            button("insert.device_box_polygon"),
                            button("insert.structure_box"),
                            button("insert.symbol_point"),
                            button("insert.symbol_property"),
                            button("insert.structure_box_polygon"),
                            Item::Split {
                                main: Entry::new("insert.model_view"),
                                more: vec![
                                    Entry::new("insert.drilling_view"),
                                    Entry::new("insert.copper_unfold"),
                                ],
                            },
                            button("insert.mounting_panel"),
                            button("insert.locked_area"),
                            button("data.panel_layout_navigator"),
                            button("insert.window_legends"),
                            button("insert.cut_out_legends"),
                            button("edit.legend_items"),
                            button("edit.update_main_elements"),
                            button("edit.swap_representation"),
                            button("insert.routing_point"),
                            button("insert.structure_routing_point"),
                            Item::Split {
                                main: Entry::new("insert.routing_path"),
                                more: vec![
                                    Entry::new("insert.partial_routing_path_up"),
                                    Entry::new("insert.partial_routing_path_down"),
                                ],
                            },
                            button("insert.topology_function"),
                            button("topology.route"),
                            button("topology.change_route"),
                            button("data.topology_navigator"),
                            button("data.harness_navigator"),
                            button("data.preplanning_navigator"),
                            button("data.segment_definitions"),
                            button("edit.linked_segment"),
                            button("data.segment_template_navigator"),
                            button("data.pipings_navigator"),
                            button("insert.structure_segment_box"),
                            button("insert.planning_object_box"),
                            button("insert.connected_functions"),
                        ],
                    ),
                    group(
                        "insert.connections",
                        "Connections",
                        crate::connection_symbols_ui::COMMANDS
                            .iter()
                            .filter(|c| c.number < seized_core::connection_symbol::DIRECTION_ARROW)
                            .map(|c| button(c.id))
                            .chain([
                                button("insert.connection_definition_point"),
                                button("insert.interruption_point"),
                                button("insert.potential_definition_point"),
                                button("insert.potential_connection_point"),
                                button("insert.net_definition_point"),
                            ])
                            .collect(),
                    ),
                    // PRE-042, PRE-046…052: the P&I commands.
                    group(
                        "insert.pandi",
                        "P&I diagram",
                        vec![
                            Item::Split {
                                main: Entry::new("insert.piping_definition_point"),
                                more: vec![
                                    Entry::new("edit.piping_route"),
                                    Entry::new("insert.direction_arrow"),
                                    Entry::new("insert.junction_gap"),
                                    Entry::new("insert.piping_interruption"),
                                ],
                            },
                            Item::Split {
                                main: Entry::new("insert.piping_junction"),
                                more: vec![Entry::new("insert.piping_junction_angular")],
                            },
                            Item::Split {
                                main: Entry::new("insert.container"),
                                more: vec![
                                    Entry::new("insert.container_box"),
                                    Entry::new("insert.container_connection_point"),
                                ],
                            },
                        ],
                    ),
                    group(
                        "insert.plc",
                        "PLC",
                        vec![
                            button("insert.plc_box"),
                            button("insert.plc_box_polygon"),
                            Item::Dropdown {
                                label: "PLC connection point".into(),
                                items: PLC_POINTS.iter().map(|(id, ..)| Entry::new(id)).collect(),
                            },
                        ],
                    ),
                    group(
                        "insert.cables",
                        "Cables",
                        vec![
                            // FLU-009: the cable's Edit drop-down.
                            Item::Split {
                                main: Entry::new("insert.cable"),
                                more: vec![
                                    Entry::with(
                                        "edit.overwrite_bundle_points",
                                        &[("With", "Colours")],
                                        "Overwrite bundle connection points with the colours",
                                    ),
                                    Entry::with(
                                        "edit.overwrite_bundle_points",
                                        &[("With", "Numbers")],
                                        "Overwrite bundle connection points with the numbers",
                                    ),
                                ],
                            },
                            button("insert.shield"),
                            button("insert.phase_busbar"),
                        ],
                    ),
                    group(
                        "insert.terminals",
                        "Terminals",
                        vec![
                            button("insert.terminal"),
                            button("insert.distributed_terminal"),
                            button("insert.terminal_strip_definition"),
                            button("edit.terminal_strip"),
                            button("edit.optimize_distributed"),
                            button("edit.multi_level_terminal"),
                            button("edit.multi_level_terminals"),
                            button("edit.disconnect_multi_level"),
                        ],
                    ),
                    group(
                        "insert.plugs",
                        "Plugs",
                        vec![
                            button("insert.pin"),
                            button("insert.plug_definition"),
                            button("edit.plug"),
                        ],
                    ),
                ],
            ),
            tab(
                "edit",
                "Edit",
                true,
                vec![
                    group(
                        "edit.clipboard",
                        "Clipboard",
                        vec![
                            button("edit.cut"),
                            button("edit.copy"),
                            button("edit.paste"),
                            button("edit.delete"),
                        ],
                    ),
                    group(
                        "edit.find_group",
                        "Find",
                        vec![
                            button("edit.find"),
                            button("edit.show_results"),
                            button("edit.previous_result"),
                            button("edit.next_result"),
                            button("edit.insert_into_results"),
                            button("edit.go_to_cross_referenced"),
                            button("edit.go_to_all_representations"),
                            button("edit.go_to_part_assemblies"),
                            button("edit.go_to_counterpiece"),
                        ],
                    ),
                    group(
                        "edit.block_group",
                        "Block editing",
                        vec![
                            button("edit.select_same_type"),
                            button("edit.edit_in_table"),
                        ],
                    ),
                    group(
                        "edit.protection_group",
                        "Protection",
                        vec![
                            button("edit.protection"),
                            button("edit.device_protection_on"),
                            button("edit.device_protection_off"),
                        ],
                    ),
                    group(
                        "edit.elements",
                        "Graphics",
                        vec![
                            button("edit.move"),
                            button("edit.duplicate"),
                            button("edit.rotate"),
                            button("edit.mirror"),
                            button("edit.flip_horizontal"),
                            button("edit.flip_vertical"),
                            button("edit.grid"),
                            button("edit.scale"),
                            button("edit.stretch"),
                            button("edit.align_grid"),
                            button("edit.grouping"),
                            button("edit.group"),
                            button("edit.ungroup"),
                            button("edit.block"),
                            button("edit.break_up"),
                            button("edit.block_properties"),
                            button("edit.foreground"),
                            button("edit.background"),
                            button("edit.space_horizontally"),
                            button("edit.space_vertically"),
                            button("edit.align_horizontally"),
                            button("edit.align_vertically"),
                            button("edit.cut_off"),
                            button("edit.change_length"),
                            button("edit.fillet"),
                            button("edit.chamfer"),
                            button("edit.fit_texts"),
                            button("edit.open_hyperlink"),
                            button("edit.direct_editing"),
                            button("edit.global_editing"),
                            button("edit.properties"),
                            button("edit.properties_global"),
                            button("edit.dock_text"),
                            button("edit.undock_text"),
                            button("edit.reset_property_arrangement"),
                            Item::Split {
                                main: Entry::new("edit.model_view_properties"),
                                more: vec![
                                    Entry::new("edit.model_view_update"),
                                    Entry::new("edit.model_view_center"),
                                    Entry::new("edit.model_view_move"),
                                    Entry::new("edit.model_view_visibility"),
                                    Entry::new("edit.model_view_reset_texts"),
                                ],
                            },
                            button("edit.delete_placement"),
                            button("edit.convert_to_graphic"),
                            button("edit.copy_format"),
                            button("edit.assign_format"),
                        ],
                    ),
                    group(
                        "edit.undo",
                        "Undo",
                        vec![
                            button("edit.undo"),
                            button("edit.redo"),
                            button("edit.history"),
                        ],
                    ),
                ],
            ),
            tab(
                "view",
                "View",
                true,
                vec![
                    group(
                        "view.display",
                        "Display",
                        vec![
                            button("view.grid"),
                            button("view.increment"),
                            button("view.base_point"),
                            button("view.edit_background"),
                            button("view.insertion_points"),
                            button("view.empty_texts"),
                            button("view.cable_connection_points"),
                            button("view.external_targets"),
                            button("view.invisible"),
                            button("view.rotated_placements"),
                            button("view.properties_as_numbers"),
                            button("view.hide_placeholders"),
                            button("view.form_paths"),
                            button("view.layers"),
                            button("view.coordinate_input"),
                            button("view.relative_input"),
                        ],
                    ),
                    group(
                        "view.zoom",
                        "Zoom",
                        vec![
                            button("view.zoom_window"),
                            button("view.zoom_page"),
                            button("view.zoom_in"),
                            button("view.zoom_out"),
                            button("view.back"),
                            button("view.forward"),
                        ],
                    ),
                    group(
                        "view.view3d",
                        "3D view",
                        vec![
                            split(
                                "view3d.front",
                                &[
                                    "view3d.rear",
                                    "view3d.left",
                                    "view3d.right",
                                    "view3d.top",
                                    "view3d.bottom",
                                ],
                            ),
                            split("view3d.sw", &["view3d.se", "view3d.ne", "view3d.nw"]),
                            split("view3d.rotate_mode", &["view3d.turn_cw", "view3d.turn_ccw"]),
                            split(
                                "view3d.home",
                                &["view3d.set_home", "view3d.zoom_in", "view3d.zoom_out"],
                            ),
                        ],
                    ),
                    group(
                        "view.workspace",
                        "Workspace",
                        vec![
                            button("view.workspaces"),
                            button("view.reset_layout"),
                            button("view.next_panel"),
                            button("view.further_navigators"),
                        ],
                    ),
                ],
            ),
            tab(
                "data",
                "Project data",
                false,
                vec![
                    group(
                        "data.devices",
                        "Devices",
                        vec![
                            button("data.devices"),
                            button("data.user_properties"),
                            button("data.parts"),
                            button("data.sync_function_texts"),
                            // EDT-062, EDT-063: one button, so the tab keeps its width.
                            Item::Split {
                                main: Entry::new("data.sync_device"),
                                more: vec![
                                    Entry::new("data.sync_representations"),
                                    Entry::new("data.correct_main_functions"),
                                    Entry::new("edit.assign_main_function"),
                                    // FLU-013: Extras > Interconnect devices.
                                    Entry::new("data.interconnect_devices"),
                                ],
                            },
                            button("data.exchange_devices"),
                        ],
                    ),
                    group(
                        "data.connections",
                        "Connections",
                        vec![
                            button("data.connections_navigator"),
                            button("data.interruption_points"),
                            button("data.potentials"),
                            button("view.potential_tracking"),
                            // One button, so the tab keeps its width.
                            Item::Split {
                                main: Entry::new("view.signal_tracking"),
                                more: vec![Entry::new("view.net_tracking")],
                            },
                            button("data.update_connections"),
                            button("edit.exchange_source_target"),
                            button("data.connection_tables"),
                            button("data.terminal_strips"),
                            button("data.plugs"),
                            button("data.cables"),
                        ],
                    ),
                    group(
                        "data.plc",
                        "PLC",
                        vec![Item::Split {
                            main: Entry::new("data.plc"),
                            more: vec![
                                Entry::new("data.plc_reuse"),
                                Entry::new("data.plc_address"),
                                Entry::new("data.plc_start_addresses"),
                                Entry::new("data.plc_assignment_list"),
                                Entry::new("data.plc_use_addresses"),
                                Entry::new("data.plc_generate_schematic"),
                                Entry::new("data.plc_schemes"),
                            ],
                        }],
                    ),
                    group(
                        "data.structure",
                        "Structure",
                        vec![labelled("data.structure_identifiers", "Identifiers")],
                    ),
                    group(
                        "data.check",
                        "Check",
                        vec![
                            labelled("tools.check", "Check project data"),
                            labelled("tools.messages", "Messages"),
                        ],
                    ),
                    // File > Extras > Organize > Project in the tools this follows (PRJ-012,
                    // PRJ-013).
                    group(
                        "data.project",
                        "Project",
                        vec![
                            labelled("project.sync_data", "Synchronize"),
                            labelled("project.reorganize", "Reorganize"),
                        ],
                    ),
                ],
            ),
            tab(
                "tools",
                "Tools",
                false,
                vec![
                    group(
                        "tools.generator",
                        "Generator",
                        vec![
                            button("tools.project_generator"),
                            button("tools.production_client"),
                        ],
                    ),
                    group(
                        "tools.reports",
                        "Reports",
                        vec![
                            button("tools.reports"),
                            button("tools.project_reports"),
                            button("tools.labeling"),
                            Item::Split {
                                main: Entry::new("tools.model_views"),
                                more: vec![
                                    Entry::new("tools.drilling_views"),
                                    Entry::new("tools.copper_unfolds"),
                                ],
                            },
                            Item::Split {
                                main: Entry::new("tools.machining_export"),
                                more: vec![
                                    Entry::new("tools.wire_fabrication"),
                                    Entry::new("tools.wire_removal_list"),
                                ],
                            },
                            Item::Split {
                                main: Entry::new("tools.automation_run"),
                                more: vec![Entry::new("tools.automation_settings")],
                            },
                        ],
                    ),
                    group(
                        "tools.numbering",
                        "Numbering",
                        vec![
                            button("tools.numbering"),
                            button("tools.number_plc"),
                            button("edit.number_terminals"),
                            button("edit.number_pins"),
                            button("tools.numbering_formats"),
                            button("tools.identifiers"),
                            button("tools.identifier_subclasses"),
                            button("tools.parts_database"),
                            button("tools.designation_sets"),
                        ],
                    ),
                    group(
                        "tools.connection_numbering",
                        "Connection numbering",
                        vec![
                            button("data.place_definition_points"),
                            button("data.designate_connections"),
                            button("data.align_connection_designations"),
                            button("data.delete_connection_designations"),
                            labelled("tools.connection_numbering", "Settings…"),
                        ],
                    ),
                    group(
                        "tools.cables",
                        "Cables",
                        vec![
                            button("tools.generate_cables"),
                            button("tools.number_cables"),
                            button("edit.cable"),
                            button("tools.cables_to_manual"),
                            button("tools.delete_automatic_cables"),
                        ],
                    ),
                    group(
                        "tools.translation",
                        "Translation",
                        vec![Item::Split {
                            main: Entry::new("tools.translate"),
                            more: vec![
                                Entry::new("tools.dictionary"),
                                Entry::new("tools.remove_translation"),
                                Entry::new("tools.translation_settings"),
                                Entry::new("tools.translation_test"),
                            ],
                        }],
                    ),
                    group(
                        "tools.management",
                        "Management",
                        vec![
                            button("tools.property_arrangements"),
                            Item::Split {
                                main: Entry::new("data.revision_complete_pages"),
                                more: vec![
                                    Entry::new("data.revision_generate"),
                                    Entry::new("data.revision_complete_project"),
                                    Entry::new("data.revision_edit"),
                                    Entry::new("data.reference_generate"),
                                    Entry::new("data.compare_projects"),
                                    Entry::new("data.comparison_results"),
                                    Entry::new("data.revision_add_markers"),
                                    Entry::new("data.revision_delete_markers"),
                                    Entry::new("data.revision_deleted_pages"),
                                    Entry::new("data.revision_delete_permanently"),
                                    Entry::new("tools.compress"),
                                    Entry::new("tools.clean_up"),
                                    Entry::new("data.revision_remove_protection"),
                                ],
                            },
                        ],
                    ),
                    group(
                        "tools.system",
                        "System",
                        vec![
                            button("view.system_messages"),
                            button("data.dashboard"),
                            button("tools.assistant"),
                            button("tools.network"),
                            Item::Split {
                                main: Entry::new("tools.seats"),
                                more: vec![
                                    Entry::new("tools.seat_administration"),
                                    Entry::new("tools.seat_monitor"),
                                ],
                            },
                        ],
                    ),
                    group(
                        "tools.scripts",
                        "Scripts",
                        vec![
                            button("script.run"),
                            button("script.load"),
                            button("script.scripts"),
                            button("plugin.manage"),
                        ],
                    ),
                    // ECC-041, ECA-030: the job server's worker and administration page.
                    group(
                        "tools.job_server",
                        "Job server",
                        vec![
                            button("JobWorkerStart"),
                            button("JobWorkerStop"),
                            button("JobServerOpen"),
                            button("JobServerBrowser"),
                        ],
                    ),
                ],
            ),
            tab(
                "master",
                "Master data",
                false,
                vec![
                    // MD-006, PART-038, CLD-065: what is kept in the cloud too.
                    group(
                        "master.cloud",
                        "Cloud",
                        vec![
                            button("data.cloud_master_data"),
                            button("parts.cloud_sync"),
                            button("parts.cloud_upload"),
                            button("parts.library_update"),
                            button("data.cloud_delete_local"),
                        ],
                    ),
                    group(
                        "master.symbols",
                        "Symbols",
                        vec![
                            button("master.symbols"),
                            button("master.new_symbol"),
                            button("master.copy_symbols"),
                            button("master.save_symbols"),
                            button("master.symbol_properties"),
                            button("master.symbol_arrangements"),
                            button("master.symbol_contact_image"),
                            button("master.previous_symbol"),
                            button("master.next_symbol"),
                            button("master.check_symbols"),
                            button("master.new_variant"),
                            button("master.delete_variant"),
                            button("master.number_symbol_points"),
                            button("master.close_symbol_editor"),
                            button("insert.symbol_point"),
                            button("insert.symbol_property"),
                        ],
                    ),
                    group(
                        "master.symbol_library_files",
                        "Symbol libraries",
                        vec![
                            button("master.symbol_libraries"),
                            button("master.update_symbol_libraries"),
                            button("master.complete_project"),
                            button("master.update_project"),
                            button("master.synchronize_project"),
                            button("master.synchronize_system"),
                            button("master.install_examples"),
                            button("master.backup_master_data"),
                            button("master.restore_master_data"),
                            button("master.new_symbol_library"),
                            button("master.symbol_library_properties"),
                            button("master.import_symbol_library"),
                            button("master.scale_symbol_library"),
                            button("master.print_symbol_library"),
                            button("master.export_symbols"),
                            button("master.import_symbol"),
                            button("master.tags"),
                        ],
                    ),
                    group(
                        "master.functions",
                        "Functions",
                        vec![button("master.function_definitions")],
                    ),
                    group(
                        "master.macros",
                        "Macros",
                        vec![button("master.update_macro_collection")],
                    ),
                    group(
                        "master.forms",
                        "Forms",
                        vec![
                            button("master.forms"),
                            button("master.new_form"),
                            button("master.copy_form"),
                            button("master.form_properties"),
                            button("master.save_forms"),
                            button("master.check_form"),
                            button("master.print_forms"),
                            button("master.close_form_editor"),
                            button("insert.form_placeholder"),
                            button("insert.form_special_text"),
                            button("insert.form_next_form"),
                            button("insert.form_area_header"),
                            button("insert.form_area_data_header"),
                            button("insert.form_area_data"),
                            button("insert.form_area_data_footer"),
                            button("insert.form_area_footer"),
                            button("insert.form_area_conditional"),
                            button("edit.assign_to_form_area"),
                            button("edit.select_form_area_objects"),
                            button("edit.mark_form_header"),
                            button("edit.mark_form_data_header"),
                            button("edit.mark_form_data"),
                            button("edit.mark_form_data_footer"),
                            button("edit.mark_form_footer"),
                            button("edit.mark_form_conditional"),
                        ],
                    ),
                    group(
                        "master.plot_frame_files",
                        "Plot frames",
                        vec![
                            button("master.plot_frames"),
                            button("master.new_plot_frame"),
                            button("master.copy_plot_frame"),
                            button("master.plot_frame_properties"),
                            button("master.save_plot_frames"),
                            button("master.print_plot_frames"),
                            button("master.close_plot_frame_editor"),
                            button("insert.frame_field"),
                            button("insert.frame_column_text"),
                            button("insert.frame_row_text"),
                            button("edit.replace_path_texts"),
                        ],
                    ),
                    group(
                        "master.outline_files",
                        "Outlines",
                        vec![
                            button("master.outlines"),
                            button("master.new_outline"),
                            button("master.copy_outline"),
                            button("master.import_nc_file"),
                            button("master.outline_properties"),
                            button("master.check_outline"),
                            button("master.clean_up_outline"),
                            button("master.save_outlines"),
                            button("master.close_outline_editor"),
                            button("edit.move_outline_origin"),
                            button("insert.outline_guide_rail"),
                            button("insert.outline_guide_rail_aligned"),
                            button("insert.outline_mounting_surface"),
                            button("insert.outline_mounting_surface_nc"),
                            button("insert.outline_field_size"),
                            button("insert.outline_comb_front"),
                            button("insert.outline_comb_rear"),
                            button("insert.nc_record"),
                            button("insert.nc_drill"),
                            button("insert.nc_fin"),
                            button("view.previous_nc_record"),
                            button("view.next_nc_record"),
                        ],
                    ),
                    group(
                        "master.parts",
                        "Parts",
                        vec![
                            button("master.parts"),
                            button("data.device_selection"),
                            button("data.parts_sync"),
                        ],
                    ),
                ],
            ),
            tab(
                "help",
                "Help",
                false,
                vec![group(
                    "help.info",
                    "Info",
                    vec![
                        button(crate::help::OPEN_ACTION),
                        button(crate::help::CONTEXT_ACTION),
                        button("help.about"),
                        // ECC-037: the online information site.
                        button("InformationPortal"),
                        // UI-002, ECA-016: updates, tools and add-ons.
                        button("UpdatesOpen"),
                        button(LAST_ACTION),
                    ],
                )],
            ),
        ],
    }
}

/// The delivered quick access toolbar (UI-011).
pub fn default_quick_access() -> QuickAccess {
    QuickAccess {
        below: false,
        items: [
            "page.previous",
            "page.next",
            "edit.undo",
            "edit.redo",
            "edit.history",
        ]
        .into_iter()
        .map(|id| QuickAccessItem::new(Command::new(id)))
        .collect(),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::{AppState, Dialog};
    use seized_store::project_file::FixedEnv;

    /// App state that fails the test if any internal error was reported. Boxed, because an
    /// unoptimised test keeps every copy of the large state it moves in one stack frame, and
    /// a test's thread has 2 MB.
    pub struct Checked(Box<AppState>);

    impl std::ops::Deref for Checked {
        type Target = AppState;
        fn deref(&self) -> &AppState {
            &self.0
        }
    }

    impl std::ops::DerefMut for Checked {
        fn deref_mut(&mut self) -> &mut AppState {
            &mut self.0
        }
    }

    impl Drop for Checked {
        fn drop(&mut self) {
            if !std::thread::panicking() {
                assert!(
                    self.0.errors.is_empty(),
                    "internal errors reported: {:?}",
                    self.0.errors
                );
            }
        }
    }

    /// `path` as a text in a formula: a Windows path's backslashes are escapes there.
    pub(crate) fn path_literal(path: &std::path::Path) -> String {
        use seized_core::{config_component::Datum, config_formula::literal_formula};
        let formula = literal_formula(&Datum::Str(path.display().to_string())).unwrap();
        formula.trim_start_matches('=').to_string()
    }

    pub fn test_state(dir: &std::path::Path) -> Checked {
        let mut s = AppState::with_env(
            Box::new(FixedEnv {
                user: "tester".into(),
                host: "box".into(),
            }),
            dir.to_path_buf(),
        );
        // No test opens a browser.
        s.open_page = |_, _| Ok(());
        Checked(Box::new(s))
    }

    /// A second user on another computer, with a settings folder of their own, for the
    /// multi-user tests.
    pub fn other_user(dir: &std::path::Path) -> AppState {
        let mut s = AppState::with_env(
            Box::new(FixedEnv {
                user: "bert".into(),
                host: "other".into(),
            }),
            dir.to_path_buf(),
        );
        s.settings
            .set(
                "user.identity.email",
                seized_core::value::Value::Text("bert@x.org".into()),
            )
            .unwrap();
        s
    }

    fn args(pairs: &[(&str, &str)]) -> ActionContext {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn every_ribbon_command_is_registered() {
        let reg = build_registry();
        let known = |id: &str| reg.get(id).is_some();
        assert!(default_ribbon().unknown_actions(known).is_empty());
        assert!(crate::backstage::backstage_actions().all(known));
        assert!(default_quick_access().items.iter().all(|q| known(&q.id)));
        let ribbon = default_ribbon();
        let mut ids: Vec<&str> = ribbon
            .tabs
            .iter()
            .flat_map(|t| {
                std::iter::once(t.id.as_str()).chain(t.groups.iter().map(|g| g.id.as_str()))
            })
            .collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n, "tab and group ids are unique");
    }

    #[test]
    fn project_and_page_lifecycle_through_actions() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        assert!(!reg.is_enabled(&s, "page.new"));
        reg.execute(&mut s, "project.new", &mut args(&[("name", "Plant")]))
            .unwrap();
        for (n, t) in [("1", "overview"), ("2", "schematic"), ("3", "graphics")] {
            reg.execute(
                &mut s,
                "page.new",
                &mut args(&[("name", n), ("type", t), ("function", "A1")]),
            )
            .unwrap();
        }
        assert!(
            reg.execute(
                &mut s,
                "page.new",
                &mut args(&[("name", "2"), ("function", "A1")])
            )
            .is_err()
        );
        reg.execute(&mut s, "page.delete", &mut ActionContext::new())
            .unwrap();
        let ids = match s.dialog.take() {
            Some(Dialog::ConfirmDeletePages { ids }) => ids,
            other => panic!("page.delete must ask first, got {other:?}"),
        };
        assert_eq!(ids.len(), 1);
        s.delete_pages(&ids).unwrap();
        reg.execute(&mut s, "edit.undo", &mut ActionContext::new())
            .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        reg.execute(&mut s, "project.close", &mut ActionContext::new())
            .unwrap();

        // Reopen: pages persisted, history starts empty.
        reg.execute(
            &mut s,
            "project.open",
            &mut args(&[("path", path.to_str().unwrap())]),
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let names: Vec<_> =
            seized_core::page::pages(doc, &seized_core::page::PageStructure::default())
                .iter()
                .map(|p| p.full_name(&seized_core::page::PageStructure::default()))
                .collect();
        assert_eq!(names, ["=A1/1", "=A1/2", "=A1/3"]);
        assert!(!reg.is_enabled(&s, "edit.undo"));
    }

    #[test]
    fn read_only_disables_editing() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        reg.execute(&mut s, "project.new", &mut args(&[("name", "P")]))
            .unwrap();
        let path = s.project.as_ref().unwrap().path.display().to_string();
        reg.execute(
            &mut s,
            "project.open",
            &mut args(&[("path", &path), ("mode", "readonly")]),
        )
        .unwrap();
        assert!(!reg.is_enabled(&s, "page.new"));
        assert!(!reg.is_enabled(&s, "page.delete"));
    }

    #[test]
    fn settings_actions_persist_per_layer() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        reg.execute(
            &mut s,
            "settings.set",
            &mut args(&[("path", "user.gui.language"), ("value", "de")]),
        )
        .unwrap();
        assert_eq!(s.lang.0, "de");
        assert!(
            reg.execute(
                &mut s,
                "settings.set",
                &mut args(&[("path", "project.page.subpage_mode"), ("value", "number")])
            )
            .is_err(),
            "project setting needs an open project"
        );
        reg.execute(&mut s, "project.new", &mut args(&[("name", "P")]))
            .unwrap();
        reg.execute(
            &mut s,
            "settings.set",
            &mut args(&[("path", "project.page.subpage_mode"), ("value", "number")]),
        )
        .unwrap();
        let path = s.project.as_ref().unwrap().path.display().to_string();

        // A fresh state with the same config sees both layers.
        let mut s2 = test_state(tmp.path());
        let inner: &mut AppState = &mut s2;
        let w = seized_store::settings_store::load_file_layers(
            &mut inner.settings,
            &inner.config,
            inner.env.as_ref(),
        );
        assert!(w.is_empty());
        assert_eq!(s2.settings.text("user.gui.language"), "de");
        reg.execute(
            &mut s2,
            "project.open",
            &mut args(&[("path", &path), ("mode", "readonly")]),
        )
        .unwrap();
        assert_eq!(s2.settings.text("project.page.subpage_mode"), "number");
        reg.execute(&mut s2, "project.close", &mut ActionContext::new())
            .unwrap();
        assert_eq!(
            s2.settings.text("project.page.subpage_mode"),
            "lower",
            "project layer unloaded"
        );

        reg.execute(
            &mut s,
            "settings.reset",
            &mut args(&[("prefix", "user.gui")]),
        )
        .unwrap();
        assert_eq!(s.lang.0, "en");
    }

    #[test]
    fn projects_in_sync_folders_need_confirmation() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let synced = tmp.path().join("Dropbox");
        let mut s = test_state(&synced);
        reg.execute(&mut s, "project.new", &mut args(&[("name", "P")]))
            .unwrap();
        let path = s.project.as_ref().unwrap().path.display().to_string();
        reg.execute(&mut s, "project.close", &mut ActionContext::new())
            .unwrap();
        reg.execute(&mut s, "project.open", &mut args(&[("path", &path)]))
            .unwrap();
        assert!(s.project.is_none());
        assert!(matches!(s.dialog, Some(Dialog::ConfirmOpen { .. })));
    }

    #[test]
    fn page_new_without_name_opens_dialog_with_suggestion() {
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        reg.execute(&mut s, "project.new", &mut args(&[("name", "P")]))
            .unwrap();
        reg.execute(&mut s, "page.new", &mut args(&[("name", "7")]))
            .unwrap();
        reg.execute(&mut s, "page.new", &mut args(&[("type", "overview")]))
            .unwrap();
        match &s.dialog {
            Some(Dialog::NewPage {
                name, page_type, ..
            }) => {
                assert_eq!(name, "8");
                assert_eq!(*page_type, PageType::Overview);
            }
            other => panic!("expected new-page dialog, got {other:?}"),
        }
    }

    #[test]
    fn the_action_catalogue_is_current() {
        // API-058 acceptance: the catalogue generated from the registry lists every built-in
        // action; docs/actions.md is that catalogue.
        let reg = build_registry();
        let text = reg.catalogue();
        for d in reg.defs() {
            assert!(text.contains(&format!("## `{}`", d.id)), "{}", d.id);
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/actions.md");
        if std::env::var_os("SEIZED_BLESS").is_some() {
            std::fs::write(path, &text).unwrap();
        }
        assert!(
            std::fs::read_to_string(path).unwrap_or_default() == text,
            "docs/actions.md is out of date: run SEIZED_BLESS=1 cargo test -p seized-schematic catalogue"
        );
    }

    #[test]
    fn documented_parameter_values_are_accepted() {
        // API-058: the catalogue's allowed values are the ones the actions read.
        let page_types = params::PAGE_NEW.iter().find(|p| p.name == "type").unwrap();
        for k in page_types.allowed {
            assert!(PageType::from_key(k).is_some(), "{k}");
        }
        assert_eq!(page_types.allowed.len(), PageType::ALL.len());
        let modes = params::PROJECT_OPEN
            .iter()
            .find(|p| p.name == "mode")
            .unwrap();
        for k in modes.allowed {
            assert!(OpenMode::from_key(k).is_some(), "{k}");
        }
    }
}
