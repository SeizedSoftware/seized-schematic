//! Annotations (BLD-032 to BLD-034): the instructions' marks, and the dialog with an order's or
//! an item's comments, tags, instructions and additional information.

use eframe::egui;
use seized_core::mail::MailFile;
use seized_core::prod_notes::{self as pn, Indicator, Level};
use seized_core::prod_order::Order;
use seized_core::prod_work::ItemRef;

use crate::i18n::I18n;
use crate::state::AppState;

type Done = Result<(), String>;

/// The annotations dialog's tabs (BLD-033).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Comments,
    Tags,
    Instructions,
    Information,
}

pub(super) fn indicator_label(i: Indicator) -> &'static str {
    match i {
        Indicator::None => "",
        Indicator::Plain => "(instructions)",
        Indicator::NeedsConfirmation => "(to confirm)",
        Indicator::AllConfirmed => "(confirmed)",
    }
}

/// The mark of instructions (BLD-032): plain, some to confirm, or all confirmed.
pub(super) fn mark(ui: &mut egui::Ui, i: &I18n, of: Indicator) {
    let (icon, colour, tip) = match of {
        Indicator::None => return,
        Indicator::Plain => (
            crate::icons::ui::FILE_TEXT,
            ui.visuals().text_color(),
            "Instructions",
        ),
        Indicator::NeedsConfirmation => (
            crate::icons::ui::WARNING,
            egui::Color32::from_rgb(0xd0, 0x82, 0x00),
            "Instructions to confirm",
        ),
        Indicator::AllConfirmed => (
            crate::icons::ui::FILE_TEXT,
            egui::Color32::from_rgb(0x2e, 0x8b, 0x57),
            "Instructions, all confirmed",
        ),
    };
    crate::icons::marker(ui, icon, i.tr(tip), colour);
}

/// A file as a comment carries it.
pub fn file(path: &std::path::Path) -> Result<MailFile, String> {
    Ok(MailFile {
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "attachment".into()),
        data: std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?,
    })
}

/// The dialog for the order or the item it was opened for.
pub(super) fn dialog(state: &mut AppState, ctx: &egui::Context, result: &mut Done) {
    let i = state.i18n.clone();
    let (Some(p), Some(v)) = (state.production_client.as_mut(), state.production.as_ref()) else {
        return;
    };
    let Some(target) = p.annotations else { return };
    let order = v.order.clone();
    let info = target
        .map(|r| pn::additional_info(&order, r))
        .unwrap_or_default();
    let mut tabs = vec![(Tab::Comments, "Comments")];
    if target.is_some() && !p.workflow.tags.is_empty() {
        tabs.push((Tab::Tags, "Tags"));
    }
    tabs.push((Tab::Instructions, "Instructions"));
    if !info.is_empty() {
        tabs.push((Tab::Information, "Additional information"));
    }
    if !tabs.iter().any(|(t, _)| *t == p.notes_tab) {
        p.notes_tab = Tab::Comments;
    }
    let mut open = true;
    let mut saved = false;
    egui::Window::new(i.tr("Annotations"))
        .id(egui::Id::unique("production_annotations"))
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .open(&mut open)
        .default_width(460.0)
        .show(ctx, |ui| {
            ui.strong(target.map_or_else(|| order.name.clone(), |r| pn::item_label(&order, r)));
            ui.horizontal(|ui| {
                if let Some(p) = state.production_client.as_mut() {
                    for (t, label) in &tabs {
                        ui.selectable_value(&mut p.notes_tab, *t, i.tr(label));
                    }
                }
            });
            ui.separator();
            let tab = state
                .production_client
                .as_ref()
                .map(|p| p.notes_tab)
                .unwrap_or_default();
            match (tab, target) {
                (Tab::Comments, _) => saved = comments(state, ui, &order, target, result),
                (Tab::Tags, Some(r)) => tags(state, ui, &order, r, result),
                (Tab::Instructions, _) => instructions(state, ui, &order, target, result),
                (Tab::Information, _) => {
                    egui::Grid::new("production_information")
                        .striped(true)
                        .show(ui, |ui| {
                            for (k, x) in &info {
                                ui.label(k);
                                ui.label(x);
                                ui.end_row();
                            }
                        });
                }
                (Tab::Tags, None) => {}
            }
        });
    if (!open || saved)
        && let Some(p) = state.production_client.as_mut()
    {
        p.annotations = None;
        p.comment.clear();
        p.files.clear();
    }
}

/// The comments with their files, and a new one; whether it was saved, which closes the
/// dialog.
fn comments(
    state: &mut AppState,
    ui: &mut egui::Ui,
    o: &Order,
    target: Option<ItemRef>,
    result: &mut Done,
) -> bool {
    let i = state.i18n.clone();
    let time = state.display_format().date_time;
    let all: Vec<usize> = (0..o.comments.len())
        .filter(|k| o.comments[*k].target == target)
        .collect();
    let mut send = None;
    egui::ScrollArea::vertical()
        .max_height(200.0)
        .id_salt("production_comments")
        .show(ui, |ui| {
            for k in &all {
                let c = &o.comments[*k];
                ui.horizontal_wrapped(|ui| {
                    ui.weak(format!("{}, {}", c.author, time.date_time(c.at)));
                    if ui.small_button(i.tr("Send this comment")).clicked() {
                        send = Some(vec![*k]);
                    }
                });
                ui.label(&c.text);
                for f in &c.files {
                    if ui
                        .link(&f.name)
                        .on_hover_text(i.tr("Save the file"))
                        .clicked()
                        && let Some(to) = state.picker.save_file(
                            &state.projects_dir,
                            &f.name,
                            crate::picker::FileKind::Document,
                        )
                    {
                        *result = std::fs::write(&to, &f.data)
                            .map_err(|e| format!("{}: {e}", to.display()));
                    }
                }
                ui.separator();
            }
        });
    if !all.is_empty() {
        ui.horizontal(|ui| {
            if let Some(p) = state.production_client.as_mut() {
                let l = ui.label(i.tr("Mail to"));
                ui.text_edit_singleline(&mut p.mail_to).labelled_by(l.id);
            }
            if ui.button(i.tr("Send all comments")).clicked() {
                send = Some(all.clone());
            }
        });
    }
    if let Some(which) = send {
        let to = state
            .production_client
            .as_ref()
            .map(|p| p.mail_to.clone())
            .unwrap_or_default();
        *result = state.production_mail_comments(which, &to);
        if result.is_ok()
            && let Some(p) = state.production_client.as_mut()
        {
            p.message = Some(format!("{} {to}", i.tr("The comments go to")));
        }
    }
    let picture = state.production3d_shown();
    let mut attach: Option<Result<MailFile, String>> = None;
    if let Some(p) = state.production_client.as_mut() {
        let l = ui.label(i.tr("New comment"));
        ui.add(crate::widgets::multiline(&mut p.comment))
            .labelled_by(l.id);
        let mut remove = None;
        for (k, f) in p.files.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(&f.name);
                if ui.small_button(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            p.files.remove(k);
        }
    }
    let mut saved = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Attach file…")).clicked()
            && let Some(path) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Document)
        {
            attach = Some(file(&path));
        }
        if ui
            .add_enabled(picture, egui::Button::new(i.tr("Attach the 3D view")))
            .clicked()
        {
            attach = Some(state.production_picture());
        }
        let (text, files) = state
            .production_client
            .as_ref()
            .map(|p| (p.comment.clone(), p.files.clone()))
            .unwrap_or_default();
        let something = !text.trim().is_empty() || !files.is_empty();
        if ui
            .add_enabled(something, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            *result = state.production_comment(target, &text, files);
            saved = result.is_ok();
        }
    });
    match attach {
        Some(Ok(f)) => {
            if let Some(p) = state.production_client.as_mut() {
                p.files.push(f);
            }
        }
        Some(Err(e)) => *result = Err(e),
        None => {}
    }
    saved
}

fn tags(state: &mut AppState, ui: &mut egui::Ui, o: &Order, r: ItemRef, result: &mut Done) {
    let have = pn::tags_of(o, r);
    let tags = state
        .production_client
        .as_ref()
        .map(|p| p.workflow.tags.clone())
        .unwrap_or_default();
    for t in tags {
        ui.horizontal(|ui| {
            let mut on = have.contains(&t.name);
            let changed = ui.checkbox(&mut on, &t.name).changed();
            let colour = ui.visuals().text_color();
            if let Some(img) = crate::icons::image(ui.ctx(), &t.graphic, 16.0, colour) {
                ui.add(img);
            }
            if changed {
                *result = state.production_tag(vec![r], &t.name, on);
            }
        });
    }
}

/// The instructions that apply where the dialog was opened (BLD-032), each with the account's
/// read mark; one needing a confirmation is read once confirmed.
fn instructions(
    state: &mut AppState,
    ui: &mut egui::Ui,
    o: &Order,
    target: Option<ItemRef>,
    result: &mut Done,
) {
    let i = state.i18n.clone();
    let account = o.in_use_by.clone().unwrap_or_default();
    let view = state.production.as_ref();
    let step = view.and_then(|v| v.step);
    let enclosure = view.and_then(|v| v.filter.enclosure.clone().or(v.enclosure.clone()));
    let shown: Vec<usize> = (0..o.instructions.len())
        .filter(|k| {
            let ins = &o.instructions[*k];
            match (target, ins.level) {
                (None, Level::Order) => true,
                (None, Level::Step) => step.is_some() && ins.step == step,
                // Without a choice of enclosure every one's show, named below.
                (None, Level::Enclosure) => enclosure.as_ref().is_none_or(|e| *e == ins.enclosure),
                (Some(r), Level::Item) => {
                    ins.step == Some(r.step) && ins.item == pn::item_label(o, r)
                }
                _ => false,
            }
        })
        .collect();
    if shown.is_empty() {
        ui.label(i.tr("There are no instructions here."));
    }
    for k in shown {
        let ins = &o.instructions[k];
        ui.horizontal_wrapped(|ui| {
            match ins.level {
                Level::Enclosure => drop(ui.weak(&ins.enclosure)),
                Level::Step => {
                    if let Some(s) = ins.step {
                        ui.weak(i.tr(super::step_label(s)));
                    }
                }
                Level::Order | Level::Item => {}
            }
            ui.label(&ins.text);
        });
        ui.horizontal(|ui| {
            if ins.read.contains(&account) {
                ui.weak(i.tr(if ins.confirmed.contains(&account) {
                    "Confirmed and read"
                } else {
                    "Read"
                }));
            } else if ins.confirmation {
                if ui.button(i.tr("Confirm and mark read")).clicked() {
                    *result = state.production_read_instruction(k, true);
                }
            } else if ui.button(i.tr("Mark read")).clicked() {
                *result = state.production_read_instruction(k, false);
            }
        });
        ui.separator();
    }
}
