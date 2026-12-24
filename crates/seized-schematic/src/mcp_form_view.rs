//! Form pages for agents (MCP-006): a page of a configurator component drawn by the form
//! editor's own code in an egui context without a window, and painted by the processor.

use std::collections::HashMap;

use egui::epaint::{ImageData, Mesh, Primitive, Vertex};
use egui::{ColorImage, TextureId, TexturesDelta};
use serde_json::{Value as J, json};

use crate::state::AppState;

/// The largest side in pixels.
const MAX_SIDE: u64 = 4000;
/// How often the page is laid out before it is painted: egui needs a pass to learn the sizes
/// of what it places, and one more where a size depends on another.
const PASSES: usize = 3;

pub fn input() -> J {
    json!({
        "type": "object",
        "properties": {
            "component": {"type": "string", "description": "Id or dotted name"},
            "page": {"type": "string", "description": "The page's id; the first page when not given"},
            "width": {"type": "integer", "minimum": 200, "maximum": MAX_SIDE, "description": "Pixels; 1000 when not given"},
            "height": {"type": "integer", "minimum": 200, "maximum": MAX_SIDE, "description": "The most pixels; the image ends with the page. 1600 when not given"}
        },
        "required": ["component"]
    })
}

pub fn render(s: &mut AppState, a: &J) -> Result<J, String> {
    let doc = crate::mcp_config::model(s)?;
    let name = a["component"].as_str().unwrap_or("");
    let id = crate::mcp_config::component(doc, name)?;
    let pages: Vec<String> = crate::config_form_ui::pages(doc, id)?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let page = match a["page"].as_str() {
        None => pages
            .first()
            .ok_or_else(|| format!("{name} has no form page"))?,
        Some(p) => pages
            .iter()
            .find(|x| *x == p)
            .ok_or_else(|| format!("{name} has no form page {p}; it has: {}", pages.join(", ")))?,
    }
    .clone();
    let key = seized_core::config_form::page_key(&page);
    let side = |k: &str, default: u64| a[k].as_u64().unwrap_or(default).clamp(200, MAX_SIDE) as u32;
    let theme = s.settings.text("user.gui.theme").to_string();
    // What drawing keeps between frames is the user's, not the agent's.
    let forms = s.config_workbench.as_ref().map(|w| w.forms.clone());
    let image = paint(side("width", 1000), side("height", 1600), &theme, |ui| {
        crate::config_form_ui::show(s, ui, id, key);
    });
    if let (Some(w), Some(f)) = (s.config_workbench.as_mut(), forms) {
        w.forms = f;
    }
    let png = seized_io::raster3d::png(&image)?;
    Ok(json!({
        "component": id.0.to_string(),
        "page": page,
        "pages": pages,
        "width": image.width(),
        "height": image.height(),
        crate::mcp_view::IMAGE: seized_core::base64::encode(&png),
    }))
}

/// What `draw` puts into a window `width` pixels wide and at most `height` high, cut off
/// below what it drew.
fn paint(
    width: u32,
    height: u32,
    theme: &str,
    mut draw: impl FnMut(&mut egui::Ui),
) -> image::RgbaImage {
    let ctx = egui::Context::default();
    crate::app::apply_theme(&ctx, theme);
    let mut textures = HashMap::new();
    let mut last = None;
    for n in 0..PASSES {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width as f32, height as f32),
            )),
            // Later passes a second apart: nothing is caught half faded in.
            time: Some(n as f64),
            ..Default::default()
        };
        let mut used = 0.0;
        let out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                used = ui.scope(&mut draw).response.rect.bottom();
            });
        });
        take(&mut textures, out.textures_delta);
        last = Some((out.shapes, out.pixels_per_point, used));
    }
    let Some((shapes, ppp, used)) = last else {
        return image::RgbaImage::new(1, 1);
    };
    let margin = 8.0;
    let height = ((used + margin).ceil() as u32).clamp(1, height);
    let back = ctx.global_style().visuals.panel_fill;
    let mut image =
        image::RgbaImage::from_pixel(width, height, image::Rgba(back.to_srgba_unmultiplied()));
    for p in ctx.tessellate(shapes, ppp) {
        if let Primitive::Mesh(mesh) = p.primitive
            && let Some(texture) = textures.get(&mesh.texture_id)
        {
            fill(&mut image, &mesh, texture, p.clip_rect);
        }
    }
    image
}

/// Keeps the textures as egui changed them.
fn take(textures: &mut HashMap<TextureId, ColorImage>, mut delta: TexturesDelta) {
    let changes = std::mem::take(&mut delta.set)
        .into_iter()
        .flat_map(|(id, all)| all.into_iter().map(move |d| (id, d)));
    for (id, d) in changes {
        let ImageData::Color(new) = d.image;
        match (d.pos, textures.get_mut(&id)) {
            (Some([x, y]), Some(old)) => {
                for row in 0..new.height() {
                    let to = (y + row) * old.width() + x;
                    let from = row * new.width();
                    old.pixels[to..to + new.width()]
                        .copy_from_slice(&new.pixels[from..from + new.width()]);
                }
            }
            _ => {
                textures.insert(id, (*new).clone());
            }
        }
    }
    // egui wants to know that nothing of it was forgotten; each run has its own context, so
    // the textures it frees go with it.
    delta.clear();
}

/// Fills `mesh`'s triangles into `image` inside `clip`, their colours and `texture` between
/// the corners, as egui's painters on the graphics card do: premultiplied, in gamma space.
fn fill(image: &mut image::RgbaImage, mesh: &Mesh, texture: &ColorImage, clip: egui::Rect) {
    let clip = clip.intersect(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(image.width() as f32, image.height() as f32),
    ));
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| &mesh.vertices[i as usize]);
        let area = cross(a, b, c.pos);
        if area == 0.0 {
            continue;
        }
        // One turning direction, so that an edge two triangles share is drawn by one.
        let (b, c) = if area > 0.0 { (b, c) } else { (c, b) };
        let area = area.abs();
        let low = a.pos.min(b.pos).min(c.pos).max(clip.min);
        let high = a.pos.max(b.pos).max(c.pos).min(clip.max);
        for y in low.y.floor() as i32..high.y.ceil() as i32 {
            for x in low.x.floor() as i32..high.x.ceil() as i32 {
                let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                if !clip.contains(p) {
                    continue;
                }
                let sides =
                    [(b, c), (c, a), (a, b)].map(|(from, to)| (cross(from, to, p), from, to));
                if sides
                    .iter()
                    .any(|(w, from, to)| *w < 0.0 || (*w == 0.0 && !owns(from, to)))
                {
                    continue;
                }
                let [wa, wb, wc] = sides.map(|(w, ..)| w / area);
                let mix = |f: &dyn Fn(&Vertex) -> f32| wa * f(a) + wb * f(b) + wc * f(c);
                let texel = sample(texture, mix(&|v| v.uv.x), mix(&|v| v.uv.y));
                let source: [f32; 4] = std::array::from_fn(|k| {
                    mix(&|v| f32::from(v.color.to_array()[k])) * texel[k] / 255.0
                });
                let under = image.get_pixel_mut(x as u32, y as u32);
                for (k, s) in source.iter().enumerate() {
                    let u = f32::from(under.0[k]);
                    under.0[k] = (s + u * (1.0 - source[3] / 255.0)).round().min(255.0) as u8;
                }
            }
        }
    }
}

/// Twice the area of the triangle `a`, `b`, `p`, negative when it turns the other way.
fn cross(a: &Vertex, b: &Vertex, p: egui::Pos2) -> f32 {
    (b.pos.x - a.pos.x) * (p.y - a.pos.y) - (b.pos.y - a.pos.y) * (p.x - a.pos.x)
}

/// Whether a triangle owns the pixels exactly on its side from `a` to `b`.
fn owns(a: &Vertex, b: &Vertex) -> bool {
    let d = b.pos - a.pos;
    d.y > 0.0 || (d.y == 0.0 && d.x < 0.0)
}

/// `texture` at `u`, `v` (0..1), between its four nearest texels.
fn sample(texture: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = texture.size;
    let (x, y) = (u * w as f32 - 0.5, v * h as f32 - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: f32, dy: f32| {
        let i = ((x.floor() + dx).max(0.0) as usize).min(w - 1);
        let j = ((y.floor() + dy).max(0.0) as usize).min(h - 1);
        texture.pixels[j * w + i].to_array().map(f32::from)
    };
    let (p, q, r, s) = (at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.0, 1.0));
    std::array::from_fn(|k| {
        (p[k] * (1.0 - fx) + q[k] * fx) * (1.0 - fy) + (r[k] * (1.0 - fx) + s[k] * fx) * fy
    })
}
