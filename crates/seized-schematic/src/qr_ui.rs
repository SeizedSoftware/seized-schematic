//! QR codes in the editor (T2.20; spec GED-047): the content dialog with property
//! placeholders, the square they are placed in, and their modules.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::props::class;
use seized_core::qr;
use seized_core::text::Link;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The QR code dialog (GED-047): its content, with page and project properties as
/// placeholders.
#[derive(Debug, Clone, PartialEq)]
pub struct QrDialog {
    /// The code being changed; `None`: a new one, its square dragged after OK.
    pub id: Option<ObjectId>,
    pub content: String,
    /// Inserting a placeholder: of the project, else of the page.
    pub project: bool,
}

impl AppState {
    /// What QR code `id` encodes now (placeholders replaced).
    pub fn qr_text(&self, id: ObjectId) -> Option<String> {
        let doc = &self.session()?.doc;
        let o = doc.get(id).filter(|o| o.class == class::QR_CODE)?;
        let project = self.project.as_ref()?.root;
        Some(qr::content(doc, o, project, &self.display_format()))
    }

    /// The web or mail address QR code `id` holds, which "Open hyperlink" opens (GED-047).
    pub fn qr_link(&self, id: ObjectId) -> Option<String> {
        let t = self.qr_text(id)?;
        matches!(Link::of(&t), Link::Web(_) | Link::Mail(_)).then_some(t)
    }

    /// Whether QR codes are encoded as Shift JIS (GED-048).
    pub fn qr_shift_jis(&self) -> bool {
        self.settings.text(qr::ENCODING_SETTING) == "Shift JIS"
    }

    pub fn insert_qr(&mut self) {
        self.dialog = Some(crate::state::Dialog::Qr(QrDialog {
            id: None,
            content: String::new(),
            project: false,
        }));
    }

    /// The QR code dialog on QR code `id` (double-click).
    pub fn open_qr(&mut self, id: ObjectId) {
        let Some(o) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| o.class == class::QR_CODE)
        else {
            return;
        };
        self.dialog = Some(crate::state::Dialog::Qr(QrDialog {
            id: Some(id),
            content: o.text(qr::CONTENT_KEY).to_string(),
            project: false,
        }));
    }

    /// The square dragged from `a` to `b`: as large as the drag's larger side.
    pub fn qr_square(a: seized_geom::Point, b: seized_geom::Point) -> Option<seized_geom::Shape> {
        let side = (b.x - a.x).abs().max((b.y - a.y).abs());
        (side > 1e-6).then(|| {
            let corner = seized_geom::pt(
                if b.x < a.x { a.x - side } else { a.x },
                if b.y < a.y { a.y - side } else { a.y },
            );
            seized_geom::Shape::Rectangle {
                corner,
                width: side,
                height: side,
                angle: 0.0,
            }
        })
    }

    pub(crate) fn place_qr(
        &mut self,
        page: ObjectId,
        frame: seized_geom::Shape,
        content: &str,
    ) -> Result<(), String> {
        let (_, change) = qr::new_qr(page, frame, content);
        let label = self.i18n.tr("QR code").to_string();
        self.commit_on_page(page, label, vec![change])
    }
}

/// The QR code dialog's contents; true when it closes.
pub fn qr_dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut QrDialog) -> bool {
    let l = ui.label(i.tr("Content"));
    ui.add(
        crate::widgets::multiline(&mut d.content)
            .desired_rows(3)
            .desired_width(320.0),
    )
    .labelled_by(l.id);
    // A property's placeholder at the end (GED-047: a format built from properties).
    let mut chosen = None;
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Insert property"));
        ui.radio_value(&mut d.project, false, i.tr("Page property"));
        ui.radio_value(&mut d.project, true, i.tr("Project property"));
        let class = if d.project {
            class::PROJECT
        } else {
            class::PAGE
        };
        let mut defs: Vec<(String, String)> = state
            .session()
            .map(|s| {
                s.registry
                    .listed(class)
                    .filter(|def| def.value_type != seized_core::value::ValueType::Shape)
                    .map(|def| (i.tr(&def.name).to_string(), def.key.clone()))
                    .collect()
            })
            .unwrap_or_default();
        defs.sort();
        egui::ComboBox::from_id_salt("qr_placeholder")
            .selected_text("")
            .width(160.0)
            .height(300.0)
            .show_ui(ui, |ui| {
                for (name, key) in &defs {
                    if ui.selectable_label(false, name).clicked() {
                        chosen = Some(key.clone());
                    }
                }
            })
            .response
            .labelled_by(l.id);
    });
    if let Some(key) = chosen {
        d.content.push_str(&qr::placeholder(d.project, &key));
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            match d.id {
                None => state.start_tool(crate::tools::Tool::PlaceQr {
                    content: d.content.clone(),
                    first: None,
                }),
                Some(id) => {
                    let page = state
                        .session()
                        .and_then(|s| s.doc.get(id))
                        .and_then(|o| o.parent);
                    if let Some(page) = page {
                        let change = seized_core::command::Change::set(
                            id,
                            qr::CONTENT_KEY,
                            Value::Text(d.content.clone()),
                        );
                        let label = i.tr("QR code").to_string();
                        if let Err(e) = state.commit_on_page(page, label, vec![change]) {
                            state.status = e;
                        }
                    }
                }
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}
