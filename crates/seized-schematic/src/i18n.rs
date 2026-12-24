//! The program's translations ([`seized_i18n`]), and the check that its labels have them.

pub use seized_i18n::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_and_action_labels_are_translated_in_german() {
        let de = I18n::new("de");
        let ribbon = crate::actions::default_ribbon();
        let mut texts = vec!["File"];
        for t in &ribbon.tabs {
            texts.push(&t.title);
            for g in &t.groups {
                texts.push(&g.title);
            }
        }
        for (_, _, e) in ribbon.entries() {
            texts.extend(e.label.as_deref());
        }
        let missing: Vec<_> = texts.into_iter().filter(|t| !de.has(t)).collect();
        assert!(missing.is_empty(), "ribbon texts lack German: {missing:?}");
        let reg = crate::actions::build_registry();
        let missing: Vec<_> = reg
            .defs()
            .filter(|d| !de.has(d.label))
            .map(|d| d.label)
            .collect();
        assert!(
            missing.is_empty(),
            "untranslated action labels: {missing:?}"
        );
    }
}
