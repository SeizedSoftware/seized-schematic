//! The icons of segment definitions (PRE-006): the basic kind's, another delivered one, or
//! an image of the user's, stored in the definition as a small PNG.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui;
use seized_core::format::Choice;
use seized_core::segments::{Basic, Definition};

use crate::i18n::I18n;
use crate::icons;
use crate::picker::FileKind;
use crate::state::AppState;

/// How a stored image begins in [`seized_core::segments::Configuration::icon`].
const IMAGE: &str = "data:";
/// Side of a stored image in pixels: twice a tree row's icon, for dense screens.
const SIDE: u32 = 48;

/// The delivered icons a definition may take.
fn delivered() -> impl Iterator<Item = &'static str> {
    use icons::ui as u;
    Basic::ALL.iter().map(|b| u::segment(*b)).chain([
        u::DEVICE,
        u::MAIN_FUNCTION,
        u::PROJECT,
        u::FOLDER,
        u::FAVORITE,
        u::SAFETY,
        u::BLOCK_FUNCTIONAL_ASSIGNMENT,
        u::BLOCK_FUNCTION_DESIGNATION,
        u::BLOCK_INSTALLATION_SITE,
        u::BLOCK_LOCATION,
        u::BLOCK_USER_DEFINED,
        u::PAGE_FLUID,
        u::PAGE_PID,
        u::PAGE_PANEL_LAYOUT,
    ])
}

/// The user images decoded so far, by their text, kept with the egui context their
/// textures belong to. None for a text that is no image.
#[derive(Default)]
struct Cache(Mutex<HashMap<String, Option<egui::TextureHandle>>>);

fn texture(ctx: &egui::Context, text: &str) -> Option<egui::TextureHandle> {
    let cache = ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Arc<Cache>>(egui::Id::NULL)
            .clone()
    });
    let mut known = cache.0.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(t) = known.get(text) {
        return t.clone();
    }
    let t = seized_core::base64::decode(text)
        .ok()
        .and_then(|b| image::load_from_memory(&b).ok())
        .map(|img| {
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture(
                "segment_icon",
                egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
    known.insert(text.to_string(), t.clone());
    t
}

/// `bytes`, an image file's content, as the icon text of a definition.
fn stored(bytes: &[u8]) -> Result<String, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .thumbnail(SIDE, SIDE);
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "{IMAGE}{}",
        seized_core::base64::encode(png.get_ref())
    ))
}

/// The icon of definition `d` in a row, its basic kind as tooltip.
pub fn show(ui: &mut egui::Ui, i: &I18n, d: &Definition) -> egui::Response {
    let tip = i.tr(d.basic().name()).to_string();
    let icon = d.config.icon.as_str();
    if let Some(t) = icon.strip_prefix(IMAGE).and_then(|t| texture(ui.ctx(), t)) {
        let side = (ui.text_style_height(&egui::TextStyle::Body) * 1.25).round();
        let img = egui::Image::from_texture(egui::load::SizedTexture::new(
            t.id(),
            egui::Vec2::splat(side),
        ));
        return ui.add(img.alt_text(&tip)).on_hover_text(tip);
    }
    let key = delivered()
        .find(|k| *k == icon)
        .unwrap_or(icons::ui::segment(d.basic()));
    icons::badge(ui, key, &tip)
}

/// The icon field of the definitions dialog: the icon, the delivered ones to choose from,
/// and an image file.
pub fn chooser(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut Definition,
    label: egui::Id,
) -> Result<(), String> {
    show(ui, i, d);
    ui.menu_button("…", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.set_max_width(240.0);
            for key in delivered() {
                let name = key.trim_start_matches("ui/").replace('-', " ");
                if icons::icon_button(ui, key, &name).clicked() {
                    d.config.icon = key.to_string();
                    ui.close();
                }
            }
        });
        if ui.button(i.tr("The basic definition's icon")).clicked() {
            d.config.icon.clear();
            ui.close();
        }
    })
    .response
    .labelled_by(label);
    if ui.button(i.tr("From file…")).clicked()
        && let Some(file) = state.picker.open_file(&state.projects_dir, FileKind::Image)
    {
        let read = |f: &std::path::Path| {
            let bytes = std::fs::read(f).map_err(|e| e.to_string())?;
            stored(&bytes)
        };
        d.config.icon = read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_users_image_is_stored_small() {
        // PRE-006: PNG, JPEG, BMP and ICO files become the definition's icon.
        let big = image::DynamicImage::new_rgb8(400, 200);
        for f in [
            image::ImageFormat::Png,
            image::ImageFormat::Jpeg,
            image::ImageFormat::Bmp,
        ] {
            let mut bytes = std::io::Cursor::new(Vec::new());
            big.write_to(&mut bytes, f).unwrap();
            let text = stored(bytes.get_ref()).unwrap();
            let png = seized_core::base64::decode(text.strip_prefix(IMAGE).unwrap()).unwrap();
            let img = image::load_from_memory(&png).unwrap();
            assert_eq!((img.width(), img.height()), (48, 24), "{f:?}");
        }
        assert!(stored(b"no image").is_err());
    }
}
