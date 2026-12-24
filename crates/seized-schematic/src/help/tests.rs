//! What keeps the manual true: both languages say the same things, links lead somewhere,
//! every dialog and panel of the source has a topic, and texts of the interface are named as
//! the interface shows them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::*;

const LANGUAGES: [&str; 2] = ["en", "de"];

/// Runs `f` with what the running program resolves `{cmd:…}` with, in `lang`.
fn with<T>(lang: &str, f: impl FnOnce(&Commands) -> T) -> T {
    let dir = tempfile::tempdir().unwrap();
    let env = seized_store::project_file::FixedEnv {
        user: "test".into(),
        host: "box".into(),
    };
    let state = AppState::with_env(Box::new(env), dir.path().to_path_buf());
    let i18n = I18n::new(lang);
    f(&Commands {
        actions: &state.actions,
        ribbon: &crate::actions::default_ribbon(),
        keys: &Keymap::from_defs(state.actions.defs()),
        i18n: &i18n,
    })
}

fn load(lang: &str) -> Manual {
    with(lang, Manual::load).unwrap_or_else(|e| panic!("docs/manual/{lang}: {e}"))
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// The program's source files (path below `src`) without their tests.
fn sources_without_tests() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }
    let mut files = Vec::new();
    walk(&src(), &mut files);
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let name = p.strip_prefix(src()).unwrap().to_string_lossy();
            let text = std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            // A module in the file, not the declaration of one beside it.
            let end = text
                .match_indices("#[cfg(test)]\nmod ")
                .map(|(n, _)| n)
                .find(|n| text[*n..].lines().nth(1).unwrap().ends_with('{'))
                .unwrap_or(text.len());
            (name.replace('\\', "/"), text[..end].to_string())
        })
        // F1 passes over the manual's own windows.
        .filter(|(name, _)| !name.contains("tests") && name != "help.rs")
        .collect()
}

/// The text between `from` and the next `to` in source file `name`.
fn section(name: &str, from: &str, to: &str) -> String {
    let text = std::fs::read_to_string(src().join(name))
        .unwrap()
        .replace("\r\n", "\n");
    let start = text
        .find(from)
        .unwrap_or_else(|| panic!("{name}: no `{from}`"));
    let rest = &text[start..];
    rest[..rest.find(to).unwrap_or(rest.len())].to_string()
}

/// The texts a `match` gives: `=> "text"`, and lines that hold nothing but a text.
fn match_texts(code: &str) -> Vec<String> {
    code.lines()
        .filter_map(|l| {
            let l = l.trim().trim_end_matches(',');
            let value = l.split_once("=> ").map_or(l, |(_, v)| v);
            let text = value.strip_prefix('"')?.strip_suffix('"')?;
            (!text.contains('"')).then(|| text.to_string())
        })
        .collect()
}

/// The first text literal after `marker` in `code`.
fn literal_after(code: &str, marker: &str) -> Option<String> {
    let rest = &code[code.find(marker)? + marker.len()..];
    Some(rest[..rest.find('"')?].to_string())
}

/// Everything the program opens that F1 can meet, as a topic's `help:` line names it.
fn contexts_of_the_program() -> BTreeSet<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    // The dialogs of `AppState::dialog` share one window; its title is chosen by a match.
    out.extend(match_texts(&section(
        "app.rs",
        "let title = match &dialog {",
        "egui::Window::new(i.tr(title))",
    )));
    for (file, titles) in [
        ("element_edit.rs", "fn title("),
        ("component_ui.rs", "pub fn title("),
        ("connection_symbols_ui.rs", "pub fn dialog_title("),
        ("connection_numbering_ui.rs", "pub fn title("),
        ("drilling3d_ui.rs", "pub fn title("),
        ("outline_ui.rs", "pub fn title("),
    ] {
        out.extend(match_texts(&section(file, titles, "\n}\n")));
    }
    out.extend(
        match_texts(&section("bld_edit_ui.rs", "fn window_id(", "\n    }\n"))
            .iter()
            .map(|id| format!("#{id}")),
    );
    out.extend(
        match_texts(&section("dock.rs", "pub fn title(", "\n}\n"))
            .iter()
            .map(|t| format!("panel:{t}")),
    );
    // The production client covers the window and is not a dock panel.
    out.insert("panel:Production".into());
    out.extend(crate::backstage::page_labels().map(|l| format!("backstage:{l}")));
    for (name, text) in sources_without_tests() {
        for new in ["egui::Window::new(", "egui::Modal::new("] {
            for (at, _) in text.match_indices(new) {
                let rest = &text[at + new.len()..];
                let rest = &rest[..rest.find(".show(").unwrap_or(rest.len())];
                if name == "app.rs" && rest.starts_with("i.tr(title)") {
                    continue;
                }
                // The generator's questions share a window; their ids are taken above.
                if name == "bld_edit_ui.rs" && rest.contains("Id::unique(id)") {
                    continue;
                }
                // The part chooser's id is its caller's, below.
                if name == "parts_editor.rs" && rest.contains("Id::unique(id)") {
                    continue;
                }
                let before = &text[text.floor_char_boundary(at.saturating_sub(300))..at];
                let line = text[..at].lines().count();
                let context = if let Some(id) = literal_after(rest, "Id::unique(\"") {
                    format!("#{id}")
                } else if rest.starts_with("i.tr(\"") && !rest.contains(".id(") {
                    literal_after(rest, "i.tr(\"").unwrap()
                } else if let Some(call) = before.rfind("name_dialog(") {
                    format!("#{}", literal_after(&before[call..], "\"").unwrap())
                } else {
                    panic!(
                        "{name}:{line}: F1 cannot tell this window: give it a fixed id, \
                         `.id(egui::Id::unique(\"…\"))`, or call `help::name_dialog` before it"
                    )
                };
                out.insert(context);
            }
        }
        for call in ["chooser_window(", "choose_part("] {
            for (at, _) in text.match_indices(call) {
                let args = text[at..].split("&mut ").next().unwrap_or_default();
                let args = args.split(';').next().unwrap_or_default();
                // The last text before the slot is the id; a title has spaces.
                let id = args.rsplit('"').nth(1);
                out.extend(id.filter(|t| !t.contains(' ')).map(|t| format!("#{t}")));
            }
        }
    }
    out
}

#[test]
fn every_dialog_and_panel_has_a_topic() {
    let mut topics: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in load("en").topics() {
        for c in &t.contexts {
            topics.entry(c.clone()).or_default().push(t.address.clone());
        }
    }
    let twice: Vec<_> = topics.iter().filter(|(_, t)| t.len() > 1).collect();
    assert!(twice.is_empty(), "documented by two topics: {twice:#?}");
    let documented: BTreeSet<String> = topics.into_keys().collect();
    let program = contexts_of_the_program();
    assert!(program.len() > 400, "the scan finds the dialogs");
    let missing: Vec<_> = program.difference(&documented).collect();
    assert!(
        missing.is_empty(),
        "without a topic; describe them in docs/manual and name them in the topic's \
         `<!-- help: … -->` line: {missing:#?}"
    );
    let gone: Vec<_> = documented.difference(&program).collect();
    assert!(gone.is_empty(), "no longer in the program: {gone:#?}");
}

#[test]
fn the_languages_hold_the_same_topics() {
    let outline = |lang| -> Vec<(String, Part)> {
        load(lang)
            .topics()
            .map(|t| (t.address.clone(), t.part))
            .collect()
    };
    let english = outline("en");
    assert!(english.len() > 200, "the manual is there");
    for lang in &LANGUAGES[1..] {
        pretty(&english, &outline(lang), lang);
    }
    // Contexts stand in the English files only, so they cannot differ.
    for (lang, name, text) in MANUAL {
        assert!(
            *lang == "en" || !text.contains("<!-- help:"),
            "{lang}/{name}.md has a help line"
        );
    }
}

fn pretty(english: &[(String, Part)], other: &[(String, Part)], lang: &str) {
    for (e, o) in english.iter().zip(other) {
        assert_eq!(e, o, "{lang} leaves the English order here");
    }
    assert_eq!(english.len(), other.len(), "{lang}: number of topics");
}

#[test]
fn every_file_is_part_of_the_manual() {
    for lang in LANGUAGES {
        let m = load(lang);
        let shown: BTreeSet<&str> = m.chapters.iter().map(|c| c.key.as_str()).collect();
        for (name, _) in sources(lang) {
            assert!(
                name == "synonyms" || shown.contains(name),
                "{lang}/{name}.md is not listed in {lang}/{START}.md"
            );
        }
        for (key, _) in GENERATED {
            let topics = &m.chapters.iter().find(|c| c.key == key).unwrap().topics;
            assert!(topics.len() > 1, "{lang}: the {key} table is empty");
        }
    }
}

#[test]
fn every_link_leads_to_a_topic() {
    for lang in LANGUAGES {
        let m = load(lang);
        let mut dead = Vec::new();
        for t in m.topics() {
            for s in t.blocks.iter().flat_map(Block::spans).flatten() {
                if let Span::Link { target, .. } = s
                    && !target.contains("://")
                    && m.topic(target).is_none()
                {
                    dead.push(format!("{lang}, {}: {target}", t.address));
                }
            }
        }
        assert!(dead.is_empty(), "dead links: {dead:#?}");
    }
}

/// The bold texts of each written topic.
fn interface_texts(m: &Manual) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut out: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for c in &m.chapters {
        if GENERATED.iter().any(|(k, _)| *k == c.key) {
            continue;
        }
        for t in &c.topics {
            for s in t.blocks.iter().flat_map(Block::spans).flatten() {
                if let Span::Bold(b) = s {
                    out.entry(&t.address).or_default().insert(b);
                }
            }
        }
    }
    out
}

/// Bold marks a text of the interface: the German manual names it as the German interface
/// shows it, so a changed translation or label breaks this test and not the reader.
#[test]
fn interface_texts_are_named_as_the_program_shows_them() {
    let paths =
        |lang| -> Vec<String> { with(lang, |c| c.actions.defs().map(|d| c.name(d)).collect()) };
    let commands: HashMap<String, String> = paths("en").into_iter().zip(paths("de")).collect();
    let i = I18n::new("de");
    let (en, de) = (load("en"), load("de"));
    let german = interface_texts(&de);
    let mut wrong = Vec::new();
    for (address, texts) in interface_texts(&en) {
        let mut expected = BTreeSet::new();
        for t in texts {
            if let Some(path) = commands.get(t) {
                expected.insert(path.as_str());
            } else if i.has(t) {
                expected.insert(i.tr(t));
            } else {
                wrong.push(format!("{address}: \"{t}\" is not a text of the program"));
            }
        }
        let shown = german.get(address).cloned().unwrap_or_default();
        for t in expected.symmetric_difference(&shown) {
            wrong.push(format!("{address}: \"{t}\" is in one language only"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_help_window_speaks_german() {
    let i = I18n::new("de");
    let mut texts: Vec<String> = Part::HEADED.iter().map(|p| p.label().into()).collect();
    texts.push(Part::Overview.label().into());
    texts.extend(GENERATED.iter().map(|(_, t)| t.to_string()));
    texts.extend(
        [
            COMMANDS_INTRO,
            SHORTCUTS_INTRO,
            SETTINGS_INTRO,
            MESSAGES_INTRO,
            PROPERTIES_INTRO,
        ]
        .map(String::from),
    );
    with("en", |c| {
        texts.extend(c.actions.defs().map(|d| d.description.to_string()));
        for tables in [
            command_tables(c),
            shortcut_tables(c),
            message_tables(c.i18n),
            setting_tables(c.i18n),
            property_tables(c.i18n),
        ] {
            let Some((_, _, Block::Table { head, .. })) = tables.first() else {
                panic!("a table without columns");
            };
            texts.extend(head.iter().flatten().map(|s| s.text().to_string()));
        }
    });
    for file in ["help.rs", "help/search.rs"] {
        let code = section(file, "", "#[cfg(test)]\nmod tests {");
        for call in ["tr(\"", "tr(\n                \""] {
            for (at, _) in code.match_indices(call) {
                let rest = &code[at + call.len()..];
                let end = rest.find("\",\n").into_iter().chain(rest.find("\")")).min();
                texts.push(rest[..end.unwrap()].replace("\\\"", "\""));
            }
        }
    }
    let missing: BTreeSet<_> = texts.iter().filter(|t| !i.has(t)).collect();
    assert!(missing.is_empty(), "lack German: {missing:#?}");
}

#[test]
fn synonyms_are_single_words() {
    for lang in LANGUAGES {
        let (_, text) = sources(lang).find(|(n, _)| *n == "synonyms").unwrap();
        for line in text.lines().filter_map(|l| l.strip_prefix("* ")) {
            let words: Vec<&str> = line.split(", ").collect();
            assert!(
                words.len() > 1 && words.iter().all(|w| w.chars().all(char::is_alphanumeric)),
                "{lang}/synonyms.md: {line}"
            );
        }
    }
}

fn first(m: &Manual, query: &str) -> String {
    let hits = m.index.search(query, &Category::All);
    hits.into_iter().next().unwrap_or_default()
}

/// UI-005: words, their beginnings, synonyms and typing mistakes find a topic.
#[test]
fn the_search_finds_what_a_user_types() {
    let en = load("en");
    assert_eq!(first(&en, "filter"), "application#filter");
    assert_eq!(
        first(&en, "number connections"),
        first(&en, "nummber conections")
    );
    assert!(!en.index.search("breaker", &Category::All).is_empty());
    let all = en.index.search("macro", &Category::All);
    let without = en.index.search("macro -variant", &Category::All);
    assert!(without.len() < all.len() && !without.is_empty());
    let phrase = en.index.search("\"placeholder object\"", &Category::All);
    assert!(phrase.contains(&"glossary#placeholder".to_string()));
    let german = load("de").index.search("Artikel zuweisen", &Category::All);
    assert!(
        german.iter().take(3).any(|a| a.starts_with("parts#")),
        "{german:?}"
    );
}

/// UI-005's acceptance: a partial term gives suggestions; one picked with a category returns
/// only hits of the category.
#[test]
fn a_picked_suggestion_and_category_restrict_the_hits() {
    let m = load("en");
    let category = Category::Chapter("cables".into());
    let ideas = m.index.suggestions("term", &category);
    assert!(ideas.contains(&"terminal".to_string()), "{ideas:?}");
    let hits = m
        .index
        .search(&search::complete("term", "terminal"), &category);
    assert!(!hits.is_empty() && hits.iter().all(|a| a.starts_with("cables")));
    assert!(m.index.search("terminal", &Category::All).len() > hits.len());
}

#[test]
fn an_address_names_language_and_topic() {
    let a = parse_address(" seized-help:/de/cables#numbering ");
    assert_eq!(a, Some(("de", "cables#numbering")));
    assert_eq!(parse_address("cables"), None);
}

#[test]
fn a_chapter_that_is_not_understood_names_its_line() {
    with("en", |c| {
        let error = |text: &str| parse("x", text, c).unwrap_err();
        assert!(error("# X\n\n## Other\n").starts_with("x.md:3: not a part"));
        assert!(error("# X\n\n## Basics\n\n### T\n").starts_with("x.md:5: a topic without"));
        assert!(error("# X\n\n{cmd:no.such}\n").contains("no command no.such"));
        // The manual sends nobody to a command that only scripts can call.
        assert!(error("# X\n\n{cmd:SetFluidCircuit}\n").contains("no command SetFluid"));
        assert!(error("# X\n\n**open\n").contains("unclosed **"));
        assert!(error("text\n").contains("before the title"));
    });
}
