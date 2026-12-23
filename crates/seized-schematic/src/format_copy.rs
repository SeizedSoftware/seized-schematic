//! Copy and assign format (T2.13; spec GED-032): the whole format of one element goes to
//! the selected elements of the same type; others are left as they are.

use seized_core::command::Change;
use seized_core::format::{self, format_type};
use seized_core::graphics;
use seized_core::value::Value;

use crate::state::AppState;

/// A copied format: the element type it came from and every format property's value.
#[derive(Debug, Clone, PartialEq)]
pub struct CopiedFormat {
    pub kind: &'static str,
    pub values: Vec<(&'static str, Option<Value>)>,
}

impl AppState {
    /// Copy format: the format of the one selected element.
    pub fn copy_format(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let [id] = self
            .element_selection
            .ids
            .iter()
            .copied()
            .collect::<Vec<_>>()[..]
        else {
            return Err("select the one element to copy the format from".into());
        };
        let o = doc.get(id).ok_or("the element no longer exists")?;
        let shape = graphics::shape_of(o).ok_or("the element has no geometry")?;
        let copied = CopiedFormat {
            kind: format_type(shape),
            values: format::KEYS
                .iter()
                .map(|k| (*k, o.get(k).cloned()))
                .collect(),
        };
        self.status = format!(
            "{} ({})",
            self.i18n.tr("Format copied"),
            self.i18n.tr(graphics::kind_name(o))
        );
        self.format_clipboard = Some(copied);
        Ok(())
    }

    /// Assign format: the copied format to every selected element of its type, as one step.
    /// Returns how many took it.
    pub fn assign_format(&mut self) -> Result<usize, String> {
        let copied = self.format_clipboard.clone().ok_or("copy a format first")?;
        let page = self
            .element_selection
            .page
            .ok_or("select the elements first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        let mut matching = 0;
        for id in &self.element_selection.ids {
            let Some(o) = doc.get(*id) else { continue };
            if graphics::shape_of(o).map(format_type) != Some(copied.kind) {
                continue;
            }
            matching += 1;
            for (key, value) in &copied.values {
                if o.get(key) != value.as_ref() {
                    changes.push(Change::SetProp {
                        id: *id,
                        key: (*key).into(),
                        slot: 0,
                        value: value.clone(),
                    });
                }
            }
        }
        let label = self.i18n.tr("Assign format").to_string();
        self.commit_on_page(page, label, changes)?;
        let skipped = self.element_selection.ids.len() - matching;
        self.status = format!(
            "{matching} {}, {skipped} {}",
            self.i18n.tr("element(s) took the format"),
            self.i18n.tr("of another type left as they are")
        );
        Ok(matching)
    }
}
