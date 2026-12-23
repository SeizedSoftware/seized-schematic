//! Draws a topic's blocks (UI-004).

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{self, FontFamily, FontId, RichText};

use super::{Block, GLOSSARY, Span, Spans};

/// The widest a line of text gets, for reading.
const TEXT_WIDTH: f32 = 720.0;

/// Draws `blocks`; the address of a clicked link.
pub fn blocks(ui: &mut egui::Ui, address: &str, blocks: &[Block]) -> Option<String> {
    let mut clicked = None;
    for (n, b) in blocks.iter().enumerate() {
        match b {
            Block::Paragraph(s) => {
                clicked = clicked.or(limited(ui, |ui| spans(ui, s)));
                ui.add_space(6.0);
            }
            Block::Note(s) => {
                let hit = limited(ui, |ui| {
                    egui::Frame::group(ui.style())
                        .fill(ui.visuals().faint_bg_color)
                        .show(ui, |ui| spans(ui, s))
                        .inner
                });
                clicked = clicked.or(hit);
                ui.add_space(6.0);
            }
            Block::Code(t) => {
                egui::Frame::group(ui.style())
                    .fill(ui.visuals().extreme_bg_color)
                    .show(ui, |ui| ui.label(RichText::new(t).monospace()));
                ui.add_space(6.0);
            }
            Block::Item {
                number,
                level,
                spans: s,
            } => {
                let hit = limited(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.add_space(8.0 + 20.0 * *level as f32);
                        let mark = number.map_or("•".to_string(), |n| format!("{n}."));
                        ui.label(mark);
                        ui.vertical(|ui| spans(ui, s)).inner
                    })
                    .inner
                });
                clicked = clicked.or(hit);
                // The list ends: the space of a paragraph.
                if !matches!(blocks.get(n + 1), Some(Block::Item { .. })) {
                    ui.add_space(6.0);
                }
            }
            Block::Table { head, rows } => {
                clicked = clicked.or(table(ui, (address, n), head, rows));
                ui.add_space(6.0);
            }
        }
    }
    clicked
}

fn limited<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.set_max_width(ui.available_width().min(TEXT_WIDTH));
        add(ui)
    })
    .inner
}

/// One wrapped run of text. Without a link it is a single label, so it reads and copies as
/// one text.
fn spans(ui: &mut egui::Ui, spans: &Spans) -> Option<String> {
    if !spans.iter().any(|s| matches!(s, Span::Link { .. })) {
        ui.label(job(ui, spans));
        return None;
    }
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for s in spans {
            match s {
                Span::Link { text, target } => {
                    // A glossary term is underlined and lights up under the pointer.
                    let r = if target.starts_with(&format!("{GLOSSARY}#")) {
                        ui.scope(|ui| {
                            let text = RichText::new(text).underline();
                            ui.visuals_mut().hyperlink_color = ui.visuals().strong_text_color();
                            let r = ui.link(text);
                            if r.hovered() {
                                let back = ui.visuals().selection.bg_fill.gamma_multiply(0.35);
                                ui.painter().rect_filled(r.rect, 2.0, back);
                            }
                            r
                        })
                        .inner
                    } else {
                        ui.link(text)
                    };
                    if r.clicked() {
                        clicked = Some(target.clone());
                    }
                }
                other => {
                    ui.label(job(ui, std::slice::from_ref(other)));
                }
            }
        }
    });
    clicked
}

fn job(ui: &egui::Ui, spans: &[Span]) -> LayoutJob {
    let body = egui::TextStyle::Body.resolve(ui.style());
    let visuals = ui.visuals();
    let mut job = LayoutJob::default();
    for s in spans {
        let format = match s {
            Span::Bold(_) => TextFormat::simple(body.clone(), visuals.strong_text_color()),
            Span::Code(_) => TextFormat {
                background: visuals.code_bg_color,
                ..TextFormat::simple(
                    FontId::new(body.size, FontFamily::Monospace),
                    visuals.text_color(),
                )
            },
            _ => TextFormat::simple(body.clone(), visuals.text_color()),
        };
        job.append(s.text(), 0.0, format);
    }
    job
}

/// A table whose columns share the width by the length of their texts. Rows outside the view
/// keep the height they had and are not laid out, so the long generated tables stay fast.
fn table(
    ui: &mut egui::Ui,
    key: (&str, usize),
    head: &[Spans],
    rows: &[Vec<Spans>],
) -> Option<String> {
    const GAP: f32 = 12.0;
    let width = (ui.available_width() - 8.0).max(200.0);
    let length = |s: &Spans| s.iter().map(|x| x.text().chars().count()).sum::<usize>();
    let weights: Vec<f32> = (0..head.len())
        .map(|c| {
            let longest = rows
                .iter()
                .map(|r| length(&r[c]))
                .chain([length(&head[c])])
                .max()
                .unwrap_or(0);
            longest.clamp(8, 60) as f32
        })
        .collect();
    // No column is narrower than the words of its title; the rest goes by the texts' lengths.
    let least: Vec<f32> = head
        .iter()
        .map(|h| {
            let words = h.iter().flat_map(|s| s.text().split_whitespace());
            words.map(|w| w.chars().count()).max().unwrap_or(0) as f32 * 8.0
        })
        .collect();
    let free = (width - GAP * head.len() as f32 - least.iter().sum::<f32>()).max(0.0);
    let widths: Vec<f32> = weights
        .iter()
        .zip(&least)
        .map(|(w, least)| least + free * w / weights.iter().sum::<f32>())
        .collect();
    // The heights hold for one table at one width.
    let id = ui.scope_id().with(("manual_table", key, width as i32));
    let mut heights: Vec<f32> = ui
        .data(|d| d.get_temp(id))
        .filter(|h: &Vec<f32>| h.len() == rows.len())
        .unwrap_or_else(|| vec![0.0; rows.len()]);
    let mut clicked = None;
    let mut line = |ui: &mut egui::Ui, cells: &[Spans], strong: bool| {
        let r = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for (c, w) in cells.iter().zip(&widths) {
                ui.vertical(|ui| {
                    ui.set_width(*w);
                    if strong {
                        for s in c {
                            ui.strong(s.text());
                        }
                    } else if let Some(a) = spans(ui, c) {
                        clicked = Some(a);
                    }
                });
            }
        });
        r.response.rect.height()
    };
    ui.spacing_mut().item_spacing.y = 4.0;
    line(ui, head, true);
    ui.separator();
    for (n, r) in rows.iter().enumerate() {
        let start = ui.cursor().min;
        let rect = egui::Rect::from_min_size(start, egui::vec2(width, heights[n]));
        if heights[n] > 0.0 && !ui.is_rect_visible(rect) {
            ui.allocate_space(rect.size());
            continue;
        }
        if n % 2 == 1 && heights[n] > 0.0 {
            ui.painter().rect_filled(
                rect.expand2(egui::vec2(2.0, 2.0)),
                0.0,
                ui.visuals().faint_bg_color,
            );
        }
        heights[n] = line(ui, r, false);
    }
    ui.data_mut(|d| d.insert_temp(id, heights));
    clicked
}
