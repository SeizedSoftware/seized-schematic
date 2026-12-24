//! The schematic pages of an order (BLD-036, BLD-037): drawn when the order is made from the
//! open project, kept on the server as pictures beside the 3D models, and shown to the workshop
//! in a window that zooms and pans.

use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::prod_order::{OrderData, OrderPage, WorkStep};
use seized_core::prod_work::ItemRef;

use crate::cloud_ui::WorkDir;
use crate::state::AppState;

/// The pictures' width in pixels: the smallest texts of an A3 page stay readable enlarged.
const WIDTH: u32 = 2400;

/// The page looked at.
pub struct SchematicPage {
    name: String,
    coming: Option<Receiver<Result<Vec<u8>, String>>>,
    picture: Option<Result<egui::TextureHandle, String>>,
    /// The part of the picture shown.
    shown: egui::Rect,
}

impl AppState {
    /// Draws the pages of `data`, which the open project's items are on, names them as the
    /// project does and sends the server the pictures it lacks.
    pub(crate) fn send_order_pages(
        &mut self,
        client: &seized_cloud::Client,
        data: &mut OrderData,
    ) -> Result<(), String> {
        use sha2::Digest;
        let work = WorkDir::new()?;
        for page in &mut data.pages {
            let id = ObjectId(page.id.parse().map_err(|_| "the page is gone")?);
            let prepared = self.prepare_output(&[id], false)?;
            let p = prepared.first().ok_or("the page is gone")?;
            let png = self.page_png(p, WIDTH)?;
            page.name.clone_from(&p.full_name);
            page.picture = sha2::Sha256::digest(&png)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let file = work.path().join(&page.picture);
            std::fs::write(&file, png).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        let hashes: Vec<&str> = data.pages.iter().map(|p| p.picture.as_str()).collect();
        if hashes.is_empty() {
            return Ok(());
        }
        for hash in client.missing_order_models(&hashes)? {
            client.send_order_model(&hash, &work.path().join(&hash))?;
        }
        Ok(())
    }

    /// The page item `r` of the open order is drawn on, when the order has its picture.
    pub(crate) fn production_schematic(&self, r: ItemRef) -> Option<&OrderPage> {
        let data = &self.production.as_ref()?.order.data;
        let id = match r.step {
            WorkStep::Components => &data.components.get(r.index)?.page,
            WorkStep::Connections => &data.connections.get(r.index)?.page,
            WorkStep::RailsAndDucts | WorkStep::Modifications => return None,
        };
        data.pages
            .iter()
            .find(|p| p.id == *id && !p.picture.is_empty())
    }

    /// Shows the page item `r` is drawn on; its picture comes from the server beside the work.
    pub fn production_show_schematic(&mut self, r: ItemRef) -> Result<(), String> {
        let page = self
            .production_schematic(r)
            .ok_or("The order has no picture of the page")?
            .clone();
        let client = self.production_client_of()?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let read = || {
                let work = WorkDir::new()?;
                let file = work.path().join("page.png");
                client.order_model(&page.picture, &file)?;
                std::fs::read(&file).map_err(|e| e.to_string())
            };
            // Nobody listens once the window is closed.
            let _ = tx.send(read());
        });
        self.production_schematic = Some(SchematicPage {
            name: page.name,
            coming: Some(rx),
            picture: None,
            shown: egui::Rect::ZERO,
        });
        Ok(())
    }
}

/// The window of the page looked at.
pub(super) fn window(state: &mut AppState, ctx: &egui::Context) {
    let i = state.i18n.clone();
    let Some(v) = state.production_schematic.as_mut() else {
        return;
    };
    if let Some(rx) = &v.coming {
        match rx.try_recv() {
            Ok(png) => {
                v.picture = Some(png.and_then(|png| {
                    crate::image_ui::png_texture(ctx, "production_schematic", &png)
                        .ok_or_else(|| "The picture cannot be read".to_string())
                }));
                v.coming = None;
            }
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            Err(TryRecvError::Disconnected) => {
                v.picture = Some(Err("The picture cannot be read".to_string()));
                v.coming = None;
            }
        }
    }
    let mut open = true;
    egui::Window::new(format!("{} {}", i.tr("Page"), v.name))
        .id(egui::Id::unique("production_schematic"))
        .open(&mut open)
        .default_size(ctx.content_rect().size() * 0.8)
        .default_pos(ctx.content_rect().center())
        .pivot(egui::Align2::CENTER_CENTER)
        .show(ctx, |ui| match &v.picture {
            None => {
                ui.spinner();
            }
            Some(Err(e)) => {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            Some(Ok(t)) => {
                if ui.button(i.tr("Whole page")).clicked() {
                    v.shown = egui::Rect::ZERO;
                }
                egui::Scene::new()
                    .zoom_range(0.1..=8.0)
                    .show(ui, &mut v.shown, |ui| {
                        ui.image((t.id(), t.size_vec2()));
                    });
            }
        });
    if !open {
        state.production_schematic = None;
    }
}
