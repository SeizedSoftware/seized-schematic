//! What the graphical editor draws of a page (T2.2, ADR-0007, ADR-0015): its content from
//! `seized_io::scene`, gathered once per document revision rather than every frame.

use std::rc::Rc;

use seized_core::object::ObjectId;
use seized_core::options::FADED_COLOR_SETTING;
use seized_io::scene::{PageContent, SceneOptions};

use crate::state::AppState;

impl AppState {
    /// The elements of `page` of the current project, rebuilt when the document changed.
    /// Invisible elements are left out unless the user shows them (GED-049): then nothing
    /// hits, snaps to or selects them either. Elements on background layers come first,
    /// and are out of reach unless the background is being edited (GED-027).
    pub fn page_content(&self, page: ObjectId) -> Option<Rc<PageContent>> {
        let doc = &self.session()?.doc;
        doc.get(page)?;
        let show_invisible = self.settings.bool("user.graphics.show_invisible");
        let show_empty = self.settings.bool("user.graphics.show_empty_texts");
        // Any setting may change what a page shows (colours, box recesses, display
        // options): the content is derived again after each change of one.
        let key = (
            doc.revision(),
            self.settings.revision(),
            self.edit_background,
            self.board_view.clone(),
        );
        let mut cache = self.content_cache.borrow_mut();
        if let Some((k, c)) = cache.get(&page)
            && *k == key
        {
            return Some(c.clone());
        }
        let display = self.display_format();
        let placeholder = self.i18n.tr("(empty text)");
        let mut content = seized_io::scene::content_of(
            doc,
            page,
            &SceneOptions {
                settings: &self.settings,
                languages: &self.display_languages(),
                project: self.project.as_ref().map(|p| p.root),
                display: &display,
                show_invisible,
                hidden_color: self
                    .board_reveals(page)
                    .then(|| self.settings.int(FADED_COLOR_SETTING).clamp(0, 255) as u8),
                empty_text: show_empty.then_some(placeholder),
                edit_background: self.edit_background,
            },
        )?;
        self.isolate_on_page(doc, page, &mut content);
        let content = Rc::new(content);
        // Pages of a document all change revision together: keep the cache to this one.
        cache.retain(|_, (k, _)| *k == key);
        cache.insert(page, (key, content.clone()));
        Some(content)
    }
}
