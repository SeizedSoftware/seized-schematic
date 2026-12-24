//! Feature modules (T11.61, ADR-0200; spec ECC-047, ECA-002, ECA-016): the parts of the
//! configurator an installation switches on and off. A module owns commands, given by id or by
//! an id prefix ending in `.`; a command of a module switched off is neither shown nor run.
//! The core configurator (libraries, components, formulas, forms, projects, editors) is no
//! module: it is always there.

//!
//! Above them lies the module catalogue of the seat server and the module policy (T14.32,
//! ADR-0307; spec SYS-018): the systems and extensions an organization may allow or refuse its
//! people. Without either, every module is available to everyone (SYS-017).

/// One feature module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Feature {
    pub key: &'static str,
    /// The company setting switching it on (the whole installation).
    pub setting: &'static str,
    pub label: &'static str,
    /// On in a new installation.
    pub default: bool,
    /// Its commands: ids, or prefixes ending in `.`.
    pub commands: &'static [&'static str],
}

impl Feature {
    /// Whether it owns command `id`.
    pub fn owns(&self, id: &str) -> bool {
        self.commands.iter().any(|c| {
            if c.ends_with('.') {
                id.starts_with(c)
            } else {
                id == *c
            }
        })
    }
}

pub const TEXT_GENERATION: &str = "text_generation";
pub const FORM_EDITOR: &str = "form_editor";
pub const JOB_SERVER: &str = "job_server";
pub const SCHEMATIC_GENERATION: &str = "schematic_generation";
pub const LAYOUT3D_GENERATION: &str = "layout3d_generation";
pub const SCRIPTING: &str = "scripting";

/// The modules of ECC-047 beside the core configurator. The job server is an add-on (ECA-016):
/// off until an installation switches it on; the others come with a stand-alone install.
pub const FEATURES: [Feature; 6] = [
    Feature {
        key: TEXT_GENERATION,
        setting: "company.features.text_generation",
        label: "Text generation",
        default: true,
        commands: &["textdiscipline."],
    },
    Feature {
        key: FORM_EDITOR,
        setting: "company.features.form_editor",
        label: "Form UI editor",
        default: true,
        commands: &[],
    },
    Feature {
        key: JOB_SERVER,
        setting: "company.features.job_server",
        label: "Job server",
        default: false,
        commands: &[
            "JobWorkerStart",
            "JobWorkerStop",
            "JobServerOpen",
            "JobServerBrowser",
            "jobserver.",
        ],
    },
    Feature {
        key: SCHEMATIC_GENERATION,
        setting: "company.features.schematic_generation",
        label: "Schematic generation",
        default: true,
        commands: &["config.generate"],
    },
    Feature {
        key: LAYOUT3D_GENERATION,
        setting: "company.features.layout3d_generation",
        label: "3D layout generation",
        default: true,
        commands: &["config.generate_layout3d"],
    },
    Feature {
        key: SCRIPTING,
        setting: "company.features.scripting",
        label: "Scripting",
        default: true,
        commands: &[
            "ExecuteScript",
            "RegisterScript",
            "UnregisterScript",
            "script.",
            "config.run_external_script",
        ],
    },
];

/// The module of key `key`.
pub fn feature(key: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.key == key)
}

/// The module owning command `id`, if any.
pub fn owner(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.owns(id))
}

/// What a module of the catalogue is (SYS-018).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ModuleKind {
    /// A main capability of the program.
    System,
    /// Something added to a system.
    Extension,
    /// A language of the user interface.
    Language,
}

impl ModuleKind {
    pub fn label(self) -> &'static str {
        match self {
            ModuleKind::System => "System",
            ModuleKind::Extension => "Extension",
            ModuleKind::Language => "Language",
        }
    }
}

/// A module an organization can allow or refuse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Module {
    pub key: &'static str,
    pub kind: ModuleKind,
    pub label: &'static str,
    /// Its commands: ids, or prefixes ending in `.`.
    pub commands: &'static [&'static str],
    /// Those of its commands that only look: they stay without the module, so that its data in
    /// a project can still be read.
    pub viewing: &'static [&'static str],
}

fn names(list: &[&str], id: &str) -> bool {
    list.iter()
        .any(|c| *c == id || (c.ends_with('.') && id.starts_with(c)))
}

/// Drawing schematics: every program needs it, so every bundle has to hold it.
pub const BASE: &str = "schematics";
pub const FLUID: &str = "fluid_power";
pub const PREPLANNING: &str = "preplanning";
pub const PANEL3D: &str = "panel3d";
pub const HARNESS: &str = "harness";
pub const CONFIGURATOR: &str = "configurator";
pub const GENERATOR: &str = "generator";
pub const AGENTS: &str = "agents";
/// The languages of the interface beside English, which belongs to [`BASE`], are modules
/// `language_` and their code.
const LANGUAGE: &str = "language_";

const SYSTEMS: [Module; 9] = [
    Module {
        key: BASE,
        kind: ModuleKind::System,
        label: "Schematic design",
        commands: &[],
        viewing: &[],
    },
    Module {
        key: FLUID,
        kind: ModuleKind::System,
        label: "Fluid power",
        commands: &[
            "NumberFluidItems",
            "SetFluidCircuit",
            "data.configure_hose_lines",
        ],
        viewing: &[],
    },
    Module {
        key: PREPLANNING,
        kind: ModuleKind::System,
        label: "Pre-planning and P&I diagrams",
        commands: &[
            "ExportSegmentsTemplate",
            "ImportPrePlanningData",
            "ImportSegmentsTemplate",
            "SetSubordinateTemplates",
            "UpdateDetailEngineering",
            "UpdateSegmentsFilling",
            "data.segment_definitions",
            "data.segment_template_navigator",
            "edit.linked_segment",
            "edit.piping_route",
            "insert.cable_planning_object",
            "insert.container",
            "insert.container_box",
            "insert.container_connection_point",
            "insert.piping_definition_point",
            "insert.piping_interruption",
            "insert.piping_junction",
            "insert.piping_junction_angular",
            "insert.piping_planning_object",
            "insert.planning_object_box",
            "insert.planning_object_polygon",
            "insert.structure_routing_point",
            "insert.structure_segment_box",
            "insert.structure_segment_polygon",
        ],
        viewing: &[],
    },
    Module {
        key: PANEL3D,
        kind: ModuleKind::System,
        label: "3D panel layout",
        commands: &[
            "ExportEnclosureMachiningAml",
            "ExportNCData",
            "GenerateModelViewPages",
            "InsertModelView",
            "UpdateModelViews",
            "CalcEnclosureWeight",
            "edit.copper_rail",
            "edit.generate_drilling_patterns",
            "edit.model_view_center",
            "edit.model_view_move",
            "edit.model_view_properties",
            "edit.model_view_reset_texts",
            "edit.model_view_update",
            "edit.model_view_visibility",
            "edit.update_copper_lengths",
            "export3D",
            "file.export_3d",
            "file.export_3d_pdf",
            "import3d",
            "insert.copper_busbar",
            "insert.copper_unfold",
            "insert.drilling_view",
            "insert.model_view",
            "insert.phase_busbar",
            "layout_space.",
            "macros.from_step",
            "routing3d.",
            "tools.copper_unfolds",
            "tools.drilling_views",
            "tools.enclosure_weight",
            "tools.machining_export",
            "tools.model_views",
            "tools.power_dissipation",
            "view3d.",
        ],
        // The camera, what is shown, and measuring.
        viewing: &[
            "routing3d.filter",
            "view3d.bottom",
            "view3d.fit",
            "view3d.front",
            "view3d.home",
            "view3d.left",
            "view3d.measure",
            "view3d.ne",
            "view3d.nw",
            "view3d.only_copper",
            "view3d.only_doors",
            "view3d.only_mounting_panels",
            "view3d.rear",
            "view3d.right",
            "view3d.saved_view_1",
            "view3d.saved_view_2",
            "view3d.saved_view_3",
            "view3d.saved_view_4",
            "view3d.saved_view_5",
            "view3d.saved_view_6",
            "view3d.saved_view_7",
            "view3d.saved_view_8",
            "view3d.saved_view_9",
            "view3d.saved_view_10",
            "view3d.se",
            "view3d.show_all",
            "view3d.simplified",
            "view3d.sw",
            "view3d.top",
            "view3d.track_network",
            "view3d.turn_ccw",
            "view3d.turn_cw",
            "view3d.zoom_in",
            "view3d.zoom_out",
        ],
    },
    Module {
        key: HARNESS,
        kind: ModuleKind::System,
        label: "Wire harness design",
        commands: &["harness."],
        viewing: &[
            "harness.display_configurations",
            "harness.hide",
            "harness.hide_others",
            "harness.highlight",
            "harness.interactive_visibility",
            "harness.isolate",
            "harness.project_structure",
            "harness.remove_highlight",
            "harness.remove_highlights",
            "harness.select_all",
            "harness.show",
            "harness.show_all",
            "harness.show_auxiliary",
            "harness.toggle_cutting",
            "harness.zoom_area",
        ],
    },
    Module {
        key: CONFIGURATOR,
        kind: ModuleKind::System,
        label: "Rule-based configurator",
        commands: &["config.", "configurator.", "textdiscipline."],
        // Whoever loses the module keeps their work.
        viewing: &["config.save"],
    },
    Module {
        key: GENERATOR,
        kind: ModuleKind::System,
        label: "Project generator and production",
        commands: &[
            "file.export_production_planning",
            "generator.",
            "production.",
            "tools.production_client",
            "tools.project_generator",
        ],
        viewing: &[],
    },
    Module {
        key: AGENTS,
        kind: ModuleKind::Extension,
        label: "AI agents and assistant",
        commands: &["mcp.", "tools.assistant"],
        viewing: &[],
    },
    Module {
        key: "language_de",
        kind: ModuleKind::Language,
        label: "German user interface",
        commands: &[],
        viewing: &[],
    },
];

/// The module catalogue: the systems, then the extensions and languages.
pub fn modules() -> impl Iterator<Item = Module> {
    let features = FEATURES.iter().map(|f| Module {
        key: f.key,
        kind: ModuleKind::Extension,
        label: f.label,
        commands: f.commands,
        viewing: &[],
    });
    let (systems, added) = SYSTEMS.split_at(7);
    systems
        .iter()
        .copied()
        .chain(features)
        .chain(added.iter().copied())
}

/// The module of key `key`.
pub fn module(key: &str) -> Option<Module> {
    modules().find(|m| m.key == key)
}

/// The modules command `id` needs beside [`BASE`].
pub fn needed(id: &str) -> impl Iterator<Item = &'static str> {
    modules()
        .filter(move |m| names(m.commands, id) && !names(m.viewing, id))
        .map(|m| m.key)
}

/// The module of interface language `code`; none for English.
pub fn language(code: &str) -> Option<&'static str> {
    modules()
        .find(|m| m.key.strip_prefix(LANGUAGE) == Some(code))
        .map(|m| m.key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_needs_its_systems_and_extensions() {
        let of = |id| needed(id).collect::<Vec<_>>();
        assert_eq!(of("page.new"), Vec::<&str>::new());
        assert_eq!(of("view3d.move"), [PANEL3D]);
        assert_eq!(of("view3d.home"), Vec::<&str>::new(), "looking stays");
        assert_eq!(of("config.generate"), [CONFIGURATOR, SCHEMATIC_GENERATION]);
        assert_eq!(of("config.save"), Vec::<&str>::new());
        assert_eq!(of("harness.move"), [HARNESS]);
        assert_eq!(language("de"), Some("language_de"));
        assert_eq!(language("en"), None);
        let keys: std::collections::BTreeSet<_> = modules().map(|m| m.key).collect();
        assert_eq!(keys.len(), modules().count(), "keys are unique");
        assert!(keys.contains(BASE) && module("nothing").is_none());
        for m in modules() {
            for v in m.viewing {
                assert!(names(m.commands, v), "{v} is no command of {}", m.key);
            }
        }
    }

    #[test]
    fn commands_belong_to_at_most_one_module() {
        assert_eq!(owner("JobWorkerStart").map(|f| f.key), Some(JOB_SERVER));
        assert_eq!(
            owner("jobserver.put_result").map(|f| f.key),
            Some(JOB_SERVER)
        );
        assert_eq!(
            owner("textdiscipline.generate_code").map(|f| f.key),
            Some(TEXT_GENERATION)
        );
        assert_eq!(
            owner("config.generate").map(|f| f.key),
            Some(SCHEMATIC_GENERATION)
        );
        assert_eq!(
            owner("config.generate_layout3d").map(|f| f.key),
            Some(LAYOUT3D_GENERATION)
        );
        assert_eq!(owner("config.save"), None, "the core configurator");
        assert_eq!(
            feature(JOB_SERVER).unwrap().setting,
            "company.features.job_server"
        );
        for f in &FEATURES {
            assert_eq!(f.setting, format!("company.features.{}", f.key));
            for c in f.commands {
                let id = if c.ends_with('.') {
                    format!("{c}x")
                } else {
                    (*c).to_string()
                };
                assert_eq!(owner(&id).map(|o| o.key), Some(f.key), "{c}");
            }
        }
    }
}
