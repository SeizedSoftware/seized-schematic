//! How form elements look (ADR-0177; spec ECU-018, ECU-023, ECU-025): their fonts and colours,
//! their size attributes, and the images before captions.

use super::*;

/// What a character of the size attributes measures in `ui`: the width of a digit and the
/// height of a line.
pub(super) fn character(ui: &egui::Ui) -> egui::Vec2 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    egui::vec2(
        ui.fonts_mut(|f| f.glyph_width(&font, '0')),
        ui.text_style_height(&egui::TextStyle::Body),
    )
}

/// Draws `add` in the size its element's attributes give: at least the size or minimum, at
/// most the size or maximum, text that has no room cut off.
pub(super) fn sized<R>(
    ui: &mut egui::Ui,
    size: &cfm::Size,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    if *size == cfm::Size::default() {
        return add(ui);
    }
    let unit = character(ui);
    let room = ui.available_size();
    // The least comes from an element of no size, the most from one that takes all it can.
    let least = egui::vec2(size.width.of(0.0, unit.x), size.height.of(0.0, unit.y));
    let most = |e: &cfm::Extent, unit: f32, room: f32| {
        if e.size.is_some() || e.max.is_some() {
            e.of(f32::INFINITY, unit)
        } else {
            room.max(e.of(0.0, unit))
        }
    };
    let most = egui::vec2(
        most(&size.width, unit.x, room.x),
        most(&size.height, unit.y, room.y),
    );
    let place = egui::Rect::from_min_size(ui.available_rect_before_wrap().min, most);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(place).layout(*ui.layout()));
    child.set_min_size(least);
    if size.width.size.is_some() || size.width.max.is_some() {
        child.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
    }
    if size.height.size.is_some() || size.height.max.is_some() {
        child.shrink_clip_rect(place);
    }
    let r = add(&mut child);
    // What is cut off takes no room.
    let taken = child.min_rect().intersect(place);
    ui.advance_cursor_after_rect(taken);
    r
}

/// A named font face: its family, bold, italic.
pub(super) type Face = (String, bool, bool);

/// The font attribute of `look` read, with the family to draw it in. A family the computer has
/// is asked for once and drawn from the next frame on; until then, and for one it does not
/// have, the program's font stands in.
fn face(
    p: &mut Page,
    look: &Look,
) -> Result<Option<(cfm::Font, Option<egui::FontFamily>)>, String> {
    let Some(text) = look.font.as_deref() else {
        return Ok(None);
    };
    let f = cfm::font(text)?;
    let family = match f.name.as_deref() {
        None => None,
        Some(n) if n.eq_ignore_ascii_case("monospace") || n.eq_ignore_ascii_case("courier") => {
            Some(egui::FontFamily::Monospace)
        }
        Some(n) => {
            let key: Face = (n.to_string(), f.bold, f.italic);
            let found = p.faces.get(&key).cloned();
            if found.is_none() {
                p.wanted_faces.insert(key);
            }
            found
        }
    };
    Ok(Some((f, family)))
}

/// Text `text` in look `look` (ECU-018): its font, its colours.
pub(super) fn styled(p: &mut Page, text: &str, look: &Look) -> Result<egui::RichText, String> {
    let mut r = egui::RichText::new(text.replace("\\n", "\n"));
    if let Some((f, family)) = face(p, look)? {
        if f.bold {
            r = r.strong();
        }
        if f.italic {
            r = r.italics();
        }
        if let Some(size) = f.size {
            r = r.size(size);
        }
        if let Some(family) = family {
            r = r.family(family);
        }
    }
    if let Some(c) = look.fcolor.as_deref() {
        r = r.color(color32(c)?);
    }
    if let Some(c) = look.bcolor.as_deref() {
        r = r.background_color(color32(c)?);
    }
    Ok(r)
}

/// The font a text field in look `look` types in.
pub(super) fn field_font(
    ui: &egui::Ui,
    p: &mut Page,
    look: &Look,
) -> Result<Option<egui::FontId>, String> {
    let Some((f, family)) = face(p, look)? else {
        return Ok(None);
    };
    let body = egui::TextStyle::Body.resolve(ui.style());
    Ok(Some(egui::FontId::new(
        f.size.unwrap_or(body.size),
        family.unwrap_or(body.family),
    )))
}

/// An image read from its file with its transformations, ready to be painted.
#[derive(Clone)]
pub(super) struct Picture {
    texture: egui::TextureId,
    /// Its size once scaled and turned.
    pub size: egui::Vec2,
    spec: cfm::ImageSpec,
}

/// Image `spec` (ECU-023) from the model or its file in `images`, in shades of grey when it is
/// disabled.
pub(super) fn picture(
    ui: &egui::Ui,
    doc: &Document,
    images: &crate::prefs_ui::ImageFolders,
    spec: &cfm::ImageSpec,
) -> Result<Picture, String> {
    use seized_core::config_resource as cr;
    let grey = spec.disabled || !ui.is_enabled();
    let stored = spec
        .object
        .and_then(|o| doc.get(o))
        .map(|o| o.text(cr::CONTENT_KEY))
        .filter(|t| !t.is_empty());
    let found = match (stored, spec.object) {
        // Known by its content, which an import or an undo may change.
        (Some(content), Some(object)) => image_texture(ui, ("config_image", content), grey, || {
            let bytes = cr::internal(doc, object)?.ok()?;
            image::load_from_memory(&bytes).ok()
        }),
        _ => {
            let path = images.file(&spec.file);
            image_texture(ui, ("config_form_page_image", &path), grey, || {
                image::open(&path).ok()
            })
        }
    };
    let (texture, size) = found.ok_or_else(|| match stored {
        Some(_) => format!("{} in the model cannot be read", spec.file),
        None => format!("{} cannot be read", images.file(&spec.file).display()),
    })?;
    let mut size = size * spec.scale as f32;
    if (spec.rotation.rem_euclid(360) / 90) % 2 == 1 {
        size = egui::vec2(size.y, size.x);
    }
    Ok(Picture {
        texture,
        size,
        spec: spec.clone(),
    })
}

impl Picture {
    /// Paints it into `rect`: flipped, then turned clockwise, greyed when disabled.
    pub(super) fn paint(&self, ui: &egui::Ui, rect: egui::Rect) {
        let turns = (self.spec.rotation.rem_euclid(360) / 90) as usize;
        // The corners top left, top right, bottom right, bottom left, and their texture
        // coordinates: flipped in the image, then turned with it.
        let mut uv = [
            egui::pos2(0.0, 0.0),
            egui::pos2(1.0, 0.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(0.0, 1.0),
        ];
        for c in &mut uv {
            if self.spec.flip_h {
                c.x = 1.0 - c.x;
            }
            if self.spec.flip_v {
                c.y = 1.0 - c.y;
            }
        }
        let corners = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
        let tint = if self.spec.disabled || !ui.is_enabled() {
            egui::Color32::WHITE.gamma_multiply(0.6)
        } else {
            egui::Color32::WHITE
        };
        let mut mesh = egui::Mesh::with_texture(self.texture);
        for (k, c) in corners.iter().enumerate() {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: *c,
                uv: uv[(k + 4 - turns) % 4],
                color: tint,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

/// The image before a caption.
#[derive(Clone)]
pub(super) enum Icon {
    /// The action image, in the caption's colour.
    Action,
    Picture(Picture),
}

/// The image formula `img` gives, if there is one.
pub(super) fn icon(ui: &egui::Ui, p: &Page, img: Option<&str>) -> Result<Option<Icon>, String> {
    img.map(|src| {
        let spec = cfm::image(p.doc, &p.scope().eval(src)?)?;
        picture(ui, p.doc, &p.images, &spec).map(Icon::Picture)
    })
    .transpose()
}

/// The icon the actions of form pages show when they name no image of their own.
const ACTION_ICON: &str = "StartInteraction";

impl Icon {
    /// Its size and what paints it in the caption's colour.
    fn size(&self, ui: &egui::Ui) -> egui::Vec2 {
        match self {
            Icon::Action => {
                egui::Vec2::splat(ui.text_style_height(&egui::TextStyle::Button).round())
            }
            Icon::Picture(pic) => pic.size,
        }
    }

    fn paint(&self, ui: &egui::Ui, rect: egui::Rect, colour: egui::Color32) {
        match self {
            Icon::Action => {
                if let Some(img) = crate::icons::image(ui.ctx(), ACTION_ICON, rect.height(), colour)
                {
                    img.paint_at(ui, rect);
                }
            }
            Icon::Picture(pic) => pic.paint(ui, rect),
        }
    }
}

/// How an element that is pressed is shown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Press {
    Link,
    Button,
    /// A button that stays pressed.
    Latched(bool),
    /// A label that takes double clicks.
    Text,
}

/// A link, button or label with `caption` and the image before it, in the size `look` gives.
pub(super) fn pressable(
    ui: &mut egui::Ui,
    press: Press,
    caption: impl Into<egui::WidgetText>,
    icon: Option<Icon>,
    look: &Look,
    enabled: bool,
) -> egui::Response {
    let caption = caption.into();
    let draw = |ui: &mut egui::Ui| match press {
        Press::Button | Press::Latched(_) => {
            let mut atoms = egui::Atoms::default();
            if let Some(icon) = icon {
                atoms.push_right(egui::Atom::paint(icon.size(ui), move |ui, args| {
                    icon.paint(ui, args.rect, args.fallback_text_color);
                }));
            }
            atoms.push_right(caption);
            let b = match press {
                Press::Latched(on) => egui::Button::selectable(on, atoms),
                _ => egui::Button::new(atoms),
            };
            ui.add(b.min_size(ui.min_size()))
        }
        Press::Link | Press::Text => {
            let text = |ui: &mut egui::Ui| {
                if press == Press::Link {
                    ui.add(egui::Link::new(caption))
                } else {
                    ui.add(egui::Label::new(caption).sense(egui::Sense::click()))
                }
            };
            let Some(icon) = icon else {
                return text(ui);
            };
            ui.horizontal(|ui| {
                let (rect, before) = ui.allocate_exact_size(icon.size(ui), egui::Sense::click());
                let colour = if press == Press::Link {
                    ui.visuals().hyperlink_color
                } else {
                    ui.visuals().text_color()
                };
                icon.paint(ui, rect, colour);
                text(ui) | before
            })
            .inner
        }
    };
    sized(ui, &look.size, |ui| ui.add_enabled_ui(enabled, draw).inner)
}
