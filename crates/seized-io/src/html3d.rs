//! Harness 3D documents as one HTML file (T10.82; spec HPRJ-051): the document's glTF, its
//! objects' properties and the navigation cube's table embedded with the viewer's WebGL
//! renderer (ADR-0152), so the file opens offline in a browser, refers to nothing, and shows
//! an object's properties when it is clicked. WebGL rather than WebGPU: the renderer is the
//! one the published viewer already uses, and every current browser runs it; where one has no
//! 3D graphics the 2D canvas draws the model (HDOC-067).

/// The viewer's 3D renderer, shared with the server's viewer.
const RENDERER: &str = include_str!("../web/model3d.js");

/// One object's properties: its name, as its glTF node is named, and (caption, value) rows.
#[derive(Debug, Clone, PartialEq)]
pub struct Properties {
    pub name: String,
    pub rows: Vec<(String, String)>,
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// JSON safe inside a `<script>` element: no `</` can end it early.
fn script_json(v: &serde_json::Value) -> String {
    v.to_string().replace("</", "<\\/")
}

/// The page: `title`, the model `gltf`, the objects' `properties`, and the navigation cube
/// `cube` (the server's `/viewer/cube` table); drawn by the 2D canvas where `flat`.
pub fn page(
    title: &str,
    gltf: &str,
    properties: &[Properties],
    cube: &serde_json::Value,
    flat: bool,
) -> String {
    let props: Vec<serde_json::Value> = properties
        .iter()
        .map(|o| serde_json::json!({"name": o.name, "rows": o.rows}))
        .collect();
    format!(
        r#"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><title>{t}</title>
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
body{{margin:0;font:14px system-ui,sans-serif;display:flex;height:100vh}}
#view{{flex:1;position:relative}} canvas.view{{width:100%;height:100%;display:block}}
canvas.cube{{position:absolute;right:8px;top:8px;width:96px;height:96px}}
#side{{width:280px;overflow:auto;border-left:1px solid #ccc;padding:8px}}
table{{border-collapse:collapse;width:100%}} td{{border-bottom:1px solid #eee;padding:2px 4px;vertical-align:top}}
</style></head>
<body><div id="view"><canvas class="view"></canvas><canvas class="cube"></canvas></div>
<div id="side"><h3>{t}</h3><p><button id="reset">Reset view</button> <button id="all">Show all</button>
<label><input type="checkbox" id="hide"> Hide on click</label></p><div id="props"><p>Click an object to see its properties.</p></div></div>
<script>{r}</script>
<script>
const GLTF = {g};
const PROPS = {p};
const CUBE = {c};
const box = document.getElementById("props");
const show = (name) => {{
  const o = PROPS.find((x) => x.name === name);
  box.textContent = "";
  if (!o) {{ box.innerHTML = "<p>No properties.</p>"; return; }}
  const h = document.createElement("h4"); h.textContent = o.name; box.appendChild(h);
  const t = document.createElement("table");
  for (const [k, v] of o.rows) {{
    const tr = t.insertRow(); tr.insertCell().textContent = k; tr.insertCell().textContent = v;
  }}
  box.appendChild(t);
}};
const view = Model3d.open(document.querySelector("canvas.view"), document.querySelector("canvas.cube"), GLTF, CUBE, show, {flat});
document.getElementById("reset").onclick = () => view.reset();
document.getElementById("all").onclick = () => view.showAll();
document.getElementById("hide").onchange = (e) => view.setHideMode(e.target.checked);
</script></body></html>
"#,
        t = escape(title),
        r = RENDERER.replace("</script", "<\\/script"),
        g = script_json(&serde_json::Value::String(gltf.to_string())),
        p = script_json(&serde_json::Value::Array(props)),
        c = script_json(cube),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_holds_everything_it_shows_and_nothing_escapes_its_scripts() {
        // HPRJ-051 AC: one offline file with the model, the renderer and the properties.
        let props = vec![Properties {
            name: "X1".into(),
            rows: vec![("Part number".into(), "C-</script>".into())],
        }];
        let html = page(
            "Car <A>",
            "{\"asset\":{}}",
            &props,
            &serde_json::json!([]),
            true,
        );
        assert!(html.contains("Car &lt;A&gt;"));
        assert!(html.contains("const Model3d"));
        assert!(html.contains("CUBE, show, true)"));
        assert!(html.contains("\"X1\""));
        assert!(!html.contains("C-</script>"));
        assert!(!html.contains("src=\"http"), "no external reference");
        assert_eq!(html.matches("</script>").count(), 2);
    }
}
