//! Harness 3D documents as one HTML file (T10.82, T14.23; spec HPRJ-051): each document's
//! glTF, its objects' properties, its saved views and its work instructions, embedded with the
//! page that shows them and the viewer's WebGL renderer (ADR-0152), so the file opens offline
//! in a browser and refers to nothing. WebGL rather than WebGPU: the renderer is the one the
//! published viewer already uses, and every current browser runs it; where one has no 3D
//! graphics the 2D canvas draws the model (HDOC-067).

use std::collections::BTreeMap;

use seized_core::harness_rich::Line;
use seized_geom::view3d::{Camera, Vec3};
use serde::Serialize;

/// The viewer's 3D renderer, shared with the server's viewer.
const RENDERER: &str = include_str!("../web/model3d.js");
const PAGE: &str = include_str!("../web/harness.js");
const STYLE: &str = include_str!("../web/harness.css");

/// The texts of the page, which its maker gives in the user's language.
pub const TEXTS: [&str; 33] = [
    "As exported",
    "Bottom",
    "Click a face, an edge or a corner",
    "Click an object to see its properties.",
    "Color scheme",
    "Dark colors",
    "Display",
    "Document",
    "Done",
    "First step",
    "Fit",
    "Front",
    "Hide on click",
    "High",
    "Isometric",
    "Left",
    "Light colors",
    "Low",
    "Next step",
    "Normal",
    "Previous step",
    "Properties",
    "Quality",
    "Rear",
    "Reset",
    "Right",
    "Saved views",
    "Show all",
    "This browser cannot draw 3D (WebGL is off)",
    "Top",
    "Views",
    "Work instructions",
    "Work step",
];

/// One object's properties: its name and (caption, value) rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Properties {
    pub name: String,
    pub rows: Vec<(String, String)>,
}

/// Where a scene is seen from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Eye {
    target: [f64; 3],
    /// Towards the eye.
    dir: [f64; 3],
    up: [f64; 3],
    /// Millimetres per pixel.
    scale: f64,
}

impl From<&Camera> for Eye {
    fn from(c: &Camera) -> Eye {
        let (_, up, forward) = c.basis();
        let of = |v: Vec3| [v.x, v.y, v.z];
        Eye {
            target: of(c.target),
            dir: of(forward * -1.0),
            up: of(up),
            scale: c.scale,
        }
    }
}

/// How a model is shown: as exported, in a saved view or in a step. What is none stays as it
/// is; the objects are numbers in the model's list.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Scene {
    pub name: String,
    pub camera: Option<Eye>,
    pub hidden: Option<Vec<usize>>,
    /// Highlighted objects.
    pub lit: Option<Vec<usize>>,
    /// Cutting planes, each a direction and how far along it all is cut away.
    pub planes: Option<Vec<[f64; 4]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Step {
    pub text: Vec<Line>,
    pub done: bool,
    pub scene: Scene,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Scenario {
    pub name: String,
    pub text: Vec<Line>,
    pub steps: Vec<Step>,
}

/// A 3D document of the page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Model {
    pub name: String,
    /// The variant it belongs to.
    pub group: String,
    pub gltf: String,
    /// For each body of the glTF the number of its object.
    pub owner: Vec<usize>,
    pub objects: Vec<Properties>,
    /// The objects the cutting planes leave whole.
    pub whole: Vec<usize>,
    /// As it was when it was exported.
    pub now: Scene,
    pub views: Vec<Scene>,
    pub scenarios: Vec<Scenario>,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The page `title` with `models`, the navigation cube's table `cube` (the server's
/// `/viewer/cube`) and its texts ([`TEXTS`]) as `text` gives them in `language`; drawn by the
/// 2D canvas where `flat`.
pub fn page(
    title: &str,
    language: &str,
    models: &[Model],
    cube: &serde_json::Value,
    text: impl Fn(&str) -> String,
    flat: bool,
) -> String {
    let texts: BTreeMap<&str, String> = TEXTS.into_iter().map(|t| (t, text(t))).collect();
    let data = serde_json::json!({
        "title": title,
        "flat": flat,
        "cube": cube,
        "texts": texts,
        "models": models,
    });
    // No `</` of the data can end the script it stands in.
    let data = data.to_string().replace("</", "<\\/");
    format!(
        r#"<!DOCTYPE html>
<html lang="{language}"><head><meta charset="utf-8"><title>{title}</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
{STYLE}</style></head>
<body><div id="view"></div><div id="side"></div>
<script>{RENDERER}</script>
<script>const DATA = {data};</script>
<script>{PAGE}</script>
</body></html>
"#,
        title = escape(title),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_holds_everything_it_shows_and_nothing_escapes_its_scripts() {
        // HPRJ-051 AC: one offline file with the model, the renderer and the properties.
        let model = Model {
            name: "Workspace".into(),
            group: "A".into(),
            gltf: "{\"asset\":{}}".into(),
            owner: vec![0],
            objects: vec![Properties {
                name: "X1".into(),
                rows: vec![("Part number".into(), "C-</script>".into())],
            }],
            whole: Vec::new(),
            now: Scene::default(),
            views: Vec::new(),
            scenarios: Vec::new(),
        };
        let cube = serde_json::json!([]);
        let text = |t: &str| {
            if t == "Front" {
                "Vorn".into()
            } else {
                t.into()
            }
        };
        let html = page("Car <A>", "de", &[model], &cube, text, true);
        assert!(html.contains("<title>Car &lt;A&gt;</title>"));
        assert!(html.contains("const Model3d"));
        assert!(html.contains("\"flat\":true") && html.contains("\"X1\""));
        assert!(html.contains("\"Front\":\"Vorn\""));
        assert!(!html.contains("C-</script>"));
        assert!(!html.contains("src=\"http"), "no external reference");
        assert_eq!(html.matches("</script>").count(), 3);
    }

    #[test]
    fn every_text_of_the_page_is_in_the_list() {
        let quoted =
            |s: &str| PAGE.contains(&format!("\"{s}\"")) || RENDERER.contains(&format!("\"{s}\""));
        for t in TEXTS {
            assert!(quoted(t), "{t}");
        }
        // T("…") in the script.
        for rest in PAGE.split("T(\"").skip(1) {
            let t = rest.split('"').next().unwrap();
            assert!(TEXTS.contains(&t), "{t}");
        }
    }

    #[test]
    fn the_eye_looks_as_the_camera_does() {
        let c = Camera {
            view: seized_geom::view3d::Viewpoint::Front.view(),
            scale: 2.0,
            ..Camera::default()
        };
        let e = Eye::from(&c);
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        assert!(near(e.dir, [0.0, -1.0, 0.0]), "{e:?}");
        assert!(near(e.up, [0.0, 0.0, 1.0]));
    }
}
