//! Layout Space and Script Typicals (T12.9; spec BLD-014, BLD-015): a Layout Space Typical's
//! 3D layout macro (one enclosure or mounting panel, at least one mounting rail), its layout
//! space, placement offsets and the function definitions each rail takes; a Script Typical's
//! script with its status and named parameters. Both run once per generation, after the
//! macros.

use serde::{Deserialize, Serialize};

use crate::bld::{Content, Typical, TypicalKind};
use crate::bld_rules::{Binding, Status};
use crate::bld_typicals::{MacroKind, MacroRef};
use crate::object::Object;

/// What a 3D layout macro holds that a Layout Space Typical cares about (BLD-014).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutContent {
    pub enclosures: usize,
    pub panels: usize,
    /// The mounting rails' names, in order.
    pub rails: Vec<String>,
}

impl LayoutContent {
    /// The enclosures, mounting panels and mounting rails among a 3D macro's `objects`.
    pub fn of(objects: &[Object]) -> LayoutContent {
        let mut c = LayoutContent::default();
        for o in objects.iter().filter(|o| crate::placement3d::is_item(o)) {
            if o.get(crate::mechanics3d::ENCLOSURE_SIZE_KEY).is_some() {
                c.enclosures += 1;
            } else if o.get(crate::mechanics3d::PANEL_SIZE_KEYS[0]).is_some() {
                c.panels += 1;
            } else if crate::mechanics3d::length_kind(o)
                == Some(crate::mechanics3d::LengthKind::MountingRail)
            {
                c.rails
                    .push(o.text(crate::placement3d::NAME_KEY).to_string());
            }
        }
        c
    }
}

/// The function definitions a mounting rail takes (BLD-014): a definition, or a category
/// taking every definition below it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RailAssignment {
    pub rail: String,
    #[serde(default)]
    pub definitions: Vec<String>,
}

impl RailAssignment {
    /// The position of what takes function definition `definition`, the definition itself or
    /// its category; none when the rail does not take it.
    pub fn position_of(&self, definition: &str) -> Option<usize> {
        self.definitions.iter().position(|d| {
            definition == d
                || definition
                    .strip_prefix(d.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    }
}

/// A Layout Space Typical's layout (BLD-014). Numbers are written as text, plain or as a
/// formula.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub source: MacroRef,
    #[serde(default)]
    pub status: Status,
    /// The layout space's name and description.
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The first device's distance from a horizontal rail's start (mm).
    #[serde(default)]
    pub x_offset: String,
    /// The first device's distance from a vertical rail's start (mm).
    #[serde(default)]
    pub y_offset: String,
    /// The gap between the terminal strips of different device tags on a rail (mm).
    #[serde(default)]
    pub spacing: String,
    /// Whether the parts' mounting clearances count in the offsets.
    #[serde(default)]
    pub clearance: bool,
    /// One entry per mounting rail of the macro.
    #[serde(default)]
    pub rails: Vec<RailAssignment>,
}

fn find_kind<'a>(
    c: &'a mut Content,
    name: &str,
    kind: TypicalKind,
) -> Result<&'a mut Typical, String> {
    let t = c
        .typicals
        .iter_mut()
        .find(|t| t.name == name)
        .ok_or_else(|| format!("There is no {name}"))?;
    if t.kind != kind {
        return Err(format!("{name} is no {kind:?} Typical"));
    }
    Ok(t)
}

/// Adds or replaces the 3D layout macro of Layout Space Typical `name` (BLD-014): a 3D
/// mounting layout holding exactly one enclosure or mounting panel and at least one mounting
/// rail. A replaced macro keeps the settings and the assignments of the rails it still has.
pub fn set_layout_macro(
    c: &mut Content,
    name: &str,
    source: MacroRef,
    content: &LayoutContent,
) -> Result<(), String> {
    if source.kind != MacroKind::Layout3d {
        return Err(format!("{} is no 3D mounting layout macro", source.file));
    }
    if content.enclosures + content.panels != 1 || content.rails.is_empty() {
        return Err(format!(
            "{} holds {} enclosures, {} mounting panels and {} mounting rails; a layout macro holds exactly one enclosure or mounting panel and at least one mounting rail",
            source.file,
            content.enclosures,
            content.panels,
            content.rails.len()
        ));
    }
    let t = find_kind(c, name, TypicalKind::LayoutSpace)?;
    let rails = |old: &[RailAssignment]| -> Vec<RailAssignment> {
        content
            .rails
            .iter()
            .map(|r| {
                old.iter()
                    .find(|a| &a.rail == r)
                    .cloned()
                    .unwrap_or_else(|| RailAssignment {
                        rail: r.clone(),
                        definitions: Vec::new(),
                    })
            })
            .collect()
    };
    t.layout = Some(match t.layout.take() {
        Some(l) => Layout {
            rails: rails(&l.rails),
            source,
            ..l
        },
        None => Layout {
            name: name.to_string(),
            rails: rails(&[]),
            source,
            status: Status::Always,
            description: String::new(),
            x_offset: "0".into(),
            y_offset: "0".into(),
            spacing: "0".into(),
            clearance: false,
        },
    });
    Ok(())
}

/// Removes the 3D layout macro of Layout Space Typical `name`.
pub fn remove_layout_macro(c: &mut Content, name: &str) -> Result<(), String> {
    find_kind(c, name, TypicalKind::LayoutSpace)?.layout = None;
    Ok(())
}

/// The layout of Layout Space Typical `name`, to edit its name, offsets and status.
pub fn layout_mut<'a>(c: &'a mut Content, name: &str) -> Result<&'a mut Layout, String> {
    find_kind(c, name, TypicalKind::LayoutSpace)?
        .layout
        .as_mut()
        .ok_or_else(|| format!("{name} has no layout macro"))
}

/// Assigns function definitions `definitions` to mounting rail `rail` of Layout Space
/// Typical `name` (BLD-014).
pub fn assign_rail(
    c: &mut Content,
    name: &str,
    rail: &str,
    definitions: Vec<String>,
) -> Result<(), String> {
    let l = layout_mut(c, name)?;
    let a = l
        .rails
        .iter_mut()
        .find(|a| a.rail == rail)
        .ok_or_else(|| format!("{} has no mounting rail {rail}", l.source.file))?;
    a.definitions = definitions;
    Ok(())
}

/// A script parameter: its name and value, static or a variable or formula (BLD-015).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptParam {
    pub name: String,
    pub value: Binding,
}

/// A Script Typical's script (BLD-015): its file, status and parameters, in order. The
/// project's name is passed without being declared.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Script {
    pub file: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub parameters: Vec<ScriptParam>,
}

/// The parameter the project's name is passed in.
pub const PROJECT_NAME_PARAMETER: &str = "ProjectName";

/// Sets or replaces the script of Script Typical `name`; a replaced script keeps its status
/// and parameters.
pub fn set_script(c: &mut Content, name: &str, file: &str) -> Result<(), String> {
    let t = find_kind(c, name, TypicalKind::Script)?;
    match &mut t.script {
        Some(s) => s.file = file.to_string(),
        None => {
            t.script = Some(Script {
                file: file.to_string(),
                status: Status::Always,
                parameters: Vec::new(),
            })
        }
    }
    Ok(())
}

/// The script of Script Typical `name`, to edit its status.
pub fn script_mut<'a>(c: &'a mut Content, name: &str) -> Result<&'a mut Script, String> {
    find_kind(c, name, TypicalKind::Script)?
        .script
        .as_mut()
        .ok_or_else(|| format!("{name} has no script"))
}

fn check_parameter(s: &Script, pname: &str) -> Result<String, String> {
    let n = pname.trim();
    if n.is_empty() {
        return Err("Name the parameter".into());
    }
    if let Some(ch) = n.chars().find(|c| r#"\/:*?"<>|"#.contains(*c)) {
        return Err(format!("A parameter name cannot contain {ch}"));
    }
    if n == PROJECT_NAME_PARAMETER || s.parameters.iter().any(|p| p.name == n) {
        return Err(format!("The script has a parameter {n}"));
    }
    Ok(n.to_string())
}

/// Adds parameter `pname` with `value` to Script Typical `name`'s script (BLD-015): names
/// are unique and hold none of `\ / : * ? " < > |`.
pub fn add_parameter(
    c: &mut Content,
    name: &str,
    pname: &str,
    value: Binding,
) -> Result<(), String> {
    let s = script_mut(c, name)?;
    let n = check_parameter(s, pname)?;
    s.parameters.push(ScriptParam { name: n, value });
    Ok(())
}

/// Renames parameter `old` of Script Typical `name`'s script.
pub fn rename_parameter(c: &mut Content, name: &str, old: &str, new: &str) -> Result<(), String> {
    let s = script_mut(c, name)?;
    let at = s
        .parameters
        .iter()
        .position(|p| p.name == old)
        .ok_or_else(|| format!("The script has no parameter {old}"))?;
    let n = check_parameter(s, new)?;
    s.parameters[at].name = n;
    Ok(())
}

/// Deletes parameter `pname` of Script Typical `name`'s script.
pub fn delete_parameter(c: &mut Content, name: &str, pname: &str) -> Result<(), String> {
    let s = script_mut(c, name)?;
    let before = s.parameters.len();
    s.parameters.retain(|p| p.name != pname);
    if s.parameters.len() == before {
        return Err(format!("The script has no parameter {pname}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bld_typicals::create;

    fn layout_ref() -> MacroRef {
        MacroRef {
            file: "cabinet.ema3".into(),
            kind: MacroKind::Layout3d,
            variant: 'A',
            placeholders: Vec::new(),
        }
    }

    fn content(enclosures: usize, panels: usize, rails: &[&str]) -> LayoutContent {
        LayoutContent {
            enclosures,
            panels,
            rails: rails.iter().map(|r| r.to_string()).collect(),
        }
    }

    #[test]
    fn a_layout_macro_holds_one_enclosure_or_panel_and_rails() {
        // BLD-014 AC: a macro with two enclosures is refused.
        let mut c = Content::default();
        create(&mut c, TypicalKind::LayoutSpace, "Cabinet").unwrap();
        let err =
            set_layout_macro(&mut c, "Cabinet", layout_ref(), &content(2, 0, &["R1"])).unwrap_err();
        assert!(err.contains("2 enclosures"), "{err}");
        assert!(
            set_layout_macro(&mut c, "Cabinet", layout_ref(), &content(1, 1, &["R1"])).is_err()
        );
        assert!(set_layout_macro(&mut c, "Cabinet", layout_ref(), &content(0, 1, &[])).is_err());
        let mut window = layout_ref();
        window.kind = MacroKind::Window;
        assert!(set_layout_macro(&mut c, "Cabinet", window, &content(1, 0, &["R1"])).is_err());
        set_layout_macro(
            &mut c,
            "Cabinet",
            layout_ref(),
            &content(0, 1, &["R1", "R2"]),
        )
        .unwrap();
        assign_rail(&mut c, "Cabinet", "R2", vec!["terminals".into()]).unwrap();
        assert!(assign_rail(&mut c, "Cabinet", "R9", vec![]).is_err());
        layout_mut(&mut c, "Cabinet").unwrap().x_offset = "20".into();
        // Replaced: settings and the rails it keeps stay.
        set_layout_macro(
            &mut c,
            "Cabinet",
            layout_ref(),
            &content(1, 0, &["R2", "R3"]),
        )
        .unwrap();
        let l = c.typicals[0].layout.as_ref().unwrap();
        assert_eq!(l.x_offset, "20");
        assert_eq!(l.rails[0].definitions, ["terminals"]);
        assert!(l.rails[1].definitions.is_empty());
        // Synchronized: the rail that is gone is told with what was assigned to it.
        let messages = crate::bld_typicals::sync_macros(&mut c.clone(), &|m| Ok(m.clone()), &|m| {
            Ok((m.clone(), content(1, 0, &["R3"])))
        });
        assert_eq!(
            messages,
            ["Cabinet: cabinet.ema3 no longer has the rail R2"]
        );
        let l = c.typicals[0].layout.as_ref().unwrap();
        assert_eq!(l.rails[0].position_of("terminals/feed_through"), Some(0));
        assert_eq!(l.rails[0].position_of("terminals"), Some(0));
        assert_eq!(l.rails[0].position_of("terminalsX"), None);
        // Only on Layout Space Typicals.
        create(&mut c, TypicalKind::Macro, "M").unwrap();
        assert!(set_layout_macro(&mut c, "M", layout_ref(), &content(1, 0, &["R"])).is_err());
    }

    #[test]
    fn script_parameters_have_unique_valid_names() {
        // BLD-015 AC: a second parameter of an existing name is refused.
        let mut c = Content::default();
        create(&mut c, TypicalKind::Script, "Finish").unwrap();
        assert!(add_parameter(&mut c, "Finish", "Mode", Binding::Fixed("1".into())).is_err());
        set_script(&mut c, "Finish", "finish.rhai").unwrap();
        add_parameter(&mut c, "Finish", "Mode", Binding::Fixed("1".into())).unwrap();
        let err = add_parameter(&mut c, "Finish", "Mode", Binding::Fixed("2".into())).unwrap_err();
        assert!(err.contains("Mode"), "{err}");
        assert!(add_parameter(&mut c, "Finish", "a/b", Binding::Fixed("2".into())).is_err());
        assert!(
            add_parameter(
                &mut c,
                "Finish",
                PROJECT_NAME_PARAMETER,
                Binding::Fixed("x".into())
            )
            .is_err()
        );
        add_parameter(&mut c, "Finish", "Site", Binding::Variable("Site".into())).unwrap();
        assert!(rename_parameter(&mut c, "Finish", "Site", "Mode").is_err());
        rename_parameter(&mut c, "Finish", "Site", "Location").unwrap();
        delete_parameter(&mut c, "Finish", "Mode").unwrap();
        assert!(delete_parameter(&mut c, "Finish", "Mode").is_err());
        set_script(&mut c, "Finish", "finish2.rhai").unwrap();
        let s = c.typicals[0].script.as_ref().unwrap();
        assert_eq!(s.file, "finish2.rhai");
        assert_eq!(s.parameters[0].name, "Location", "kept on replace");
    }
}
