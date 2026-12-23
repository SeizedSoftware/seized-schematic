//! Project information (PRJ-037) and customer data (PRJ-023): the project's properties as
//! an HTML overview, and address records of the parts database copied into the project's
//! creator, customer or end customer properties.

use eframe::egui;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::parts::{self as pt, AddressKind};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// Who the customer data fills (PRJ-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerTarget {
    Creator,
    Customer,
    EndCustomer,
}

impl CustomerTarget {
    pub const ALL: [CustomerTarget; 3] = [
        CustomerTarget::Creator,
        CustomerTarget::Customer,
        CustomerTarget::EndCustomer,
    ];

    /// The prefix of the project properties it fills.
    pub fn prefix(self) -> &'static str {
        match self {
            CustomerTarget::Creator => "creator",
            CustomerTarget::Customer => "customer",
            CustomerTarget::EndCustomer => "end_customer",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CustomerTarget::Creator => "Creator",
            CustomerTarget::Customer => "Customer",
            CustomerTarget::EndCustomer => "End customer",
        }
    }

    /// The addresses it chooses from: manufacturers and suppliers for the creator,
    /// customers for the others.
    fn kind(self) -> AddressKind {
        match self {
            CustomerTarget::Creator => AddressKind::ManufacturerSupplier,
            _ => AddressKind::Customer,
        }
    }
}

/// The Read customer data dialog (PRJ-023).
#[derive(Debug, Clone, PartialEq)]
pub struct CustomerDialog {
    pub target: CustomerTarget,
    pub address: Option<ObjectId>,
    pub error: Option<String>,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl AppState {
    /// The project's information as HTML (PRJ-037): condensed (storage location, name,
    /// description, job number, supplementary fields) or complete (every project property).
    pub fn project_info_html(&self, complete: bool) -> Result<String, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let root = doc.get(p.root).ok_or("the project has no project object")?;
        let lang = self.source_lang();
        let text = |v: &Value| match v {
            Value::MlText(m) => m.get(&lang, &lang).unwrap_or_default().to_string(),
            other => seized_core::settings::value_text(other),
        };
        let mut rows: Vec<(String, String)> = Vec::new();
        if complete {
            for (key, slot, value) in root.props.iter() {
                let name = p
                    .session
                    .registry
                    .get(&root.class, key)
                    .map_or_else(|| key.to_string(), |d| d.name.clone());
                let name = if slot > 0 {
                    format!("{name} [{slot}]")
                } else {
                    name
                };
                rows.push((name, text(value)));
            }
        } else {
            rows.push((
                self.i18n.tr("Storage location").to_string(),
                p.path.display().to_string(),
            ));
            rows.push((self.i18n.tr("Project name").to_string(), p.name()));
            for (label, key) in [
                ("Project description", "project_description"),
                ("Job number", "job_number"),
            ] {
                rows.push((
                    self.i18n.tr(label).to_string(),
                    root.get(key).map(text).unwrap_or_default(),
                ));
            }
            let fields: Vec<String> = root
                .props
                .iter()
                .filter(|(k, _, _)| *k == "supplementary_field")
                .map(|(_, slot, v)| format!("{slot}: {}", text(v)))
                .collect();
            rows.push((
                self.i18n.tr("Supplementary fields").to_string(),
                fields.join("; "),
            ));
        }
        let mut out = format!(
            "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{}</title></head><body>\n<h1>{}</h1>\n<table border=\"1\" cellpadding=\"4\">\n",
            html_escape(&p.name()),
            html_escape(&p.name())
        );
        for (k, v) in rows {
            out.push_str(&format!(
                "<tr><th align=\"left\">{}</th><td>{}</td></tr>\n",
                html_escape(&k),
                html_escape(&v).replace('\n', "<br>")
            ));
        }
        out.push_str("</table>\n</body></html>\n");
        Ok(out)
    }

    /// Writes the information to `PrjInfo.htm` in the temporary folder and shows it in the
    /// browser (PRJ-037). Returns the file.
    pub fn output_project_info(&mut self, complete: bool) -> Result<std::path::PathBuf, String> {
        let html = self.project_info_html(complete)?;
        let file = std::env::temp_dir().join("PrjInfo.htm");
        std::fs::write(&file, html).map_err(|e| format!("{}: {e}", file.display()))?;
        self.launch = Some(crate::state::file_url(&file));
        Ok(file)
    }

    /// The parts database's addresses `target` chooses from, by short name.
    pub fn customer_addresses(
        &mut self,
        target: CustomerTarget,
    ) -> Result<Vec<(ObjectId, String)>, String> {
        let db = self.parts_database()?;
        let mut v: Vec<(ObjectId, String)> = db
            .session
            .doc
            .of_class(pt::ADDRESS_CLASS)
            .filter(|o| {
                o.get(pt::ADDRESS_KIND_KEY).and_then(Value::as_int) == Some(target.kind().code())
            })
            .map(|o| (o.id, o.text(pt::SHORT_NAME_KEY).to_string()))
            .collect();
        v.sort_by(|a, b| a.1.cmp(&b.1));
        Ok(v)
    }

    /// Copies address `address` into the project's `target` properties (PRJ-023): the
    /// short and long name, and every other address property the project has under the
    /// target's prefix; existing values are overwritten. Returns how many were set.
    pub fn read_customer_data(
        &mut self,
        target: CustomerTarget,
        address: ObjectId,
    ) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let record = self
            .parts_database()?
            .session
            .doc
            .get(address)
            .cloned()
            .ok_or("the address is not in the parts database")?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let root = p.root;
        let prefix = target.prefix();
        let mut changes = Vec::new();
        for (key, _, value) in record.props.iter() {
            let Some(field) = key.strip_prefix("address.") else {
                continue;
            };
            let fields: Vec<&str> = match field {
                "short_name" => vec!["short_name"],
                "long_name" => vec!["full_name", "name_1"],
                "kind" => Vec::new(),
                other => vec![other],
            };
            for f in fields {
                let k = format!("{prefix}_{f}");
                if p.session
                    .registry
                    .get(seized_core::props::class::PROJECT, &k)
                    .is_some()
                {
                    changes.push(Change::set(root, &k, value.clone()));
                }
            }
        }
        let n = changes.len();
        p.session
            .commit("Read customer data", changes)
            .map_err(|e| e.to_string())?;
        Ok(n)
    }
}

/// The Read customer data dialog; true when it closes.
pub fn customer_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut CustomerDialog,
) -> bool {
    ui.horizontal(|ui| {
        for t in CustomerTarget::ALL {
            if ui
                .selectable_label(d.target == t, i.tr(t.label()))
                .clicked()
            {
                d.target = t;
                d.address = None;
            }
        }
    });
    match state.customer_addresses(d.target) {
        Ok(list) => {
            if list.is_empty() {
                ui.weak(i.tr("The parts database has no such address."));
            }
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for (id, name) in list {
                        ui.selectable_value(&mut d.address, Some(id), name);
                    }
                });
        }
        Err(e) => d.error = Some(e),
    }
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match d.address {
            Some(a) => match state.read_customer_data(d.target, a) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            },
            None => {
                d.error = Some(i.tr("Choose an address").to_string());
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_condensed_overview_holds_its_five_items() {
        // PRJ-037 acceptance.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let html = s.project_info_html(false).unwrap();
        let rows = html.matches("<tr>").count();
        assert_eq!(rows, 5, "{html}");
        for item in [
            "Storage location",
            "Project name",
            "Project description",
            "Job number",
            "Supplementary fields",
        ] {
            assert!(html.contains(item), "{item}");
        }
        let complete = s.project_info_html(true).unwrap();
        assert!(complete.matches("<tr>").count() >= 1);
    }

    #[test]
    fn a_customer_address_fills_the_customer_properties() {
        // PRJ-023 acceptance: the project's customer name equals the record's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (id, c) = pt::new_address(
            &db.session.doc,
            db.root,
            AddressKind::Customer,
            "ACME",
            "Acme Industries",
        )
        .unwrap();
        db.session.commit("a", vec![c]).unwrap();
        let list = s.customer_addresses(CustomerTarget::Customer).unwrap();
        assert_eq!(list, [(id, "ACME".to_string())]);
        assert!(
            s.customer_addresses(CustomerTarget::Creator)
                .unwrap()
                .is_empty()
        );
        s.read_customer_data(CustomerTarget::Customer, id).unwrap();
        let p = s.project.as_ref().unwrap();
        let root = p.session.doc.get(p.root).unwrap();
        assert_eq!(root.text("customer_short_name"), "ACME");
        assert_eq!(root.text("customer_full_name"), "Acme Industries");
    }
}
