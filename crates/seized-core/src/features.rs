//! Feature modules (T11.61, ADR-0200; spec ECC-047, ECA-002, ECA-016): the parts of the
//! configurator an installation switches on and off. A module owns commands, given by id or by
//! an id prefix ending in `.`; a command of a module switched off is neither shown nor run.
//! The core configurator (libraries, components, formulas, forms, projects, editors) is no
//! module: it is always there.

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

#[cfg(test)]
mod tests {
    use super::*;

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
