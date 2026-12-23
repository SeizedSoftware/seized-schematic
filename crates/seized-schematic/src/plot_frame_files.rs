//! Plot frames as master data in the app (T5.17, ADR-0076): the frames a page can take, and
//! the project's copy of a frame from the plot frames folder, made when a page or the
//! project's standard first uses it.

use seized_core::command::Change;
use seized_core::plot_frame;
use seized_store::plot_frames_store;

use crate::state::AppState;

impl AppState {
    /// The frames a page can take (PRJ-007): the project's and built-in ones, then those of
    /// the plot frames folder the project does not have yet.
    pub fn plot_frame_names(&self) -> Vec<String> {
        let mut names = self
            .session()
            .map(|s| plot_frame::frames(&s.doc))
            .unwrap_or_else(|| {
                plot_frame::built_in()
                    .iter()
                    .map(|f| f.name.clone())
                    .collect()
            });
        for n in plot_frames_store::list(&self.plot_frames_dir) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        names
    }

    /// Stores the plot frame of file `path`, from any folder, in the project (PRJ-007,
    /// PAGE-024: the standard plot frame is browsed for); its name.
    pub fn adopt_plot_frame_file(&mut self, path: &std::path::Path) -> Result<String, String> {
        self.adopt_master_data_file(path)
    }

    /// The changes storing frame `name` of the plot frames folder in the project when the
    /// project has no copy of it yet (ADR-0076); none for an empty name, a frame the project
    /// has, or a name the folder lacks (a built-in frame needs no copy).
    pub fn adopt_plot_frame(&self, name: &str) -> Result<Vec<Change>, String> {
        let name = name.trim();
        let Some(s) = self.session() else {
            return Ok(Vec::new());
        };
        if name.is_empty()
            || plot_frame::project_copy(&s.doc, name).is_some()
            || !plot_frames_store::file(&self.plot_frames_dir, name).exists()
        {
            return Ok(Vec::new());
        }
        // ADR-0085: the copy is dated as its file.
        match self
            .master_data_folders()
            .load(seized_core::master_data::Category::PlotFrame, name)?
        {
            Some(item) => self.store_item(&s.doc, &item),
            None => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn a_frame_of_the_folder_is_copied_into_the_project_when_a_page_takes_it() {
        // ADR-0076: pages use the project's copy; the folder's frame is copied on first use.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let dir = tmp.path().join("frames");
        s.set_setting(
            "user.plot_frames_dir",
            Value::Text(dir.display().to_string()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        assert_eq!(s.plot_frames_dir, dir, "never the home folder");
        plot_frames_store::install_delivered(&dir).unwrap();
        let mut wide = plot_frames_store::load(&dir, "A3 landscape").unwrap();
        wide.name = "Wide".into();
        wide.columns.count = 16;
        plot_frames_store::save(&dir, &wide).unwrap();
        assert!(s.plot_frame_names().contains(&"Wide".to_string()));
        s.set_setting(
            plot_frame::STANDARD_FRAME_SETTING,
            Value::Text("Wide".into()),
        )
        .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            plot_frame::of(doc, doc.get(page).unwrap()).columns.count,
            16
        );
        assert!(
            s.adopt_plot_frame("Wide").unwrap().is_empty(),
            "copied once"
        );
        // Page properties copy a frame of the folder too.
        let mut a4 = plot_frames_store::load(&dir, "A4 portrait").unwrap();
        a4.name = "Tall".into();
        plot_frames_store::save(&dir, &a4).unwrap();
        s.apply_page_properties(
            &[page],
            "1",
            seized_core::PageType::SchematicMultiLine,
            "",
            "Tall",
            "",
            &[],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            plot_frame::of(doc, doc.get(page).unwrap()).size_mm,
            (210.0, 297.0)
        );
        assert!(plot_frame::project_copy(doc, "Tall").is_some());
    }

    #[test]
    fn a_frame_file_from_any_folder_becomes_the_projects() {
        // PRJ-007, PAGE-024: browsing for the standard plot frame in any folder.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.set_setting(
            "user.plot_frames_dir",
            Value::Text(tmp.path().join("frames").display().to_string()),
        )
        .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let mut f = plot_frame::built_in()[1].clone();
        f.name = "Elsewhere".into();
        let path = plot_frames_store::save(&tmp.path().join("other"), &f).unwrap();
        assert_eq!(s.adopt_plot_frame_file(&path).unwrap(), "Elsewhere");
        let doc = &s.session().unwrap().doc;
        assert!(plot_frame::project_copy(doc, "Elsewhere").is_some());
        assert!(s.plot_frame_names().contains(&"Elsewhere".to_string()));
    }
}
