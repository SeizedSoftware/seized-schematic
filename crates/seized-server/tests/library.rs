//! The cloud parts library driven through the client, in-process (T9.11, ADR-0150).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    CollectionEdit, Duplicate, ElementContent, ElementKind, ElementState, LibraryEntry,
    LibrarySearch, LibrarySettings, NewAccount, NewElement, SavedFilter, Transport,
};
use seized_core::cloud_access::Role;
use seized_server::InProcess;

struct Org {
    _tmp: tempfile::TempDir,
    work: std::path::PathBuf,
    designer: Client,
    user: Client,
}

fn org() -> Org {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let work = tmp.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &token);
    let member = |email: &str, role: Role| {
        let a = admin
            .add_account(&NewAccount {
                email: email.into(),
                name: email.into(),
                role,
            })
            .unwrap();
        Client::with(
            server.clone(),
            &admin.token_for(&a.id, None).unwrap().secret,
        )
    };
    Org {
        designer: member("d@example.com", Role::Designer),
        user: member("u@example.com", Role::User),
        work,
        _tmp: tmp,
    }
}

fn props(pairs: &[(&str, &str)]) -> ElementContent {
    ElementContent {
        properties: pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
        ..Default::default()
    }
}

fn part(number: &str, content: ElementContent) -> NewElement {
    NewElement {
        kind: ElementKind::Part,
        key: number.into(),
        variant: String::new(),
        content,
    }
}

#[test]
fn parts_go_from_draft_to_release_and_back() {
    let o = org();
    let d = &o.designer;
    // CLD-062: a new part is a Draft; the first variant is "1".
    let p = d
        .create_element(&part(
            "SIE.1",
            props(&[("part.type_number", "T1"), ("part.manufacturer", "SIE")]),
        ))
        .unwrap();
    assert_eq!((p.state, p.variant.as_str()), (ElementState::Draft, "1"));
    assert!(
        d.create_element(&part(" ", ElementContent::default()))
            .is_err()
    );
    assert!(
        o.user
            .create_element(&part("X", ElementContent::default()))
            .is_err()
    );
    // Users never see drafts.
    let everything = LibrarySearch::default();
    assert!(o.user.search_library(&everything).unwrap().is_empty());
    let released = d.release_element(&p.id, false).unwrap();
    assert_eq!(released.state, ElementState::Released);
    assert_eq!(o.user.search_library(&everything).unwrap().len(), 1);
    // CLD-063 AC: removing a property turns the part to Draft; a User keeps seeing the
    // release meanwhile.
    let edited = d
        .edit_element(&p.id, &props(&[("part.manufacturer", "SIE")]))
        .unwrap();
    assert_eq!(edited.state, ElementState::Draft);
    assert!(!edited.content.properties.contains_key("part.type_number"));
    let seen = o.user.search_library(&everything).unwrap().remove(0);
    assert_eq!(seen.state, ElementState::Released);
    assert_eq!(seen.content.properties["part.type_number"], "T1");
    // Discard goes back to the release.
    let back = d.discard_draft(&p.id).unwrap();
    assert_eq!(back.state, ElementState::Released);
    assert_eq!(back.content.properties["part.type_number"], "T1");
    // CLD-064: an unknown unit is Invalid, and an Invalid element is not released.
    let odd = d
        .create_element(&part(
            "SIE.2",
            props(&[("part.active_power", "3 furlongs")]),
        ))
        .unwrap();
    assert!(!odd.problems.is_empty());
    assert!(d.release_element(&odd.id, false).is_err());
    let invalid = d
        .search_library(&LibrarySearch {
            valid: Some(false),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(invalid.len(), 1);
    // Variants: at most three characters.
    assert!(
        d.create_element(&NewElement {
            variant: "LONG".into(),
            ..part("SIE.1", ElementContent::default())
        })
        .is_err()
    );
    // Duplicate: a Draft under the new number.
    let copy = d
        .duplicate_element(
            &p.id,
            &Duplicate {
                key: "SIE.1B".into(),
                keep_collections: false,
            },
        )
        .unwrap();
    assert_eq!(
        (copy.key.as_str(), copy.state),
        ("SIE.1B", ElementState::Draft)
    );
}

#[test]
fn collections_hide_drafts_from_users_and_hold_their_parts() {
    let o = org();
    let d = &o.designer;
    let released = d
        .create_element(&part("A", props(&[("part.type_number", "TA")])))
        .unwrap();
    d.release_element(&released.id, false).unwrap();
    let draft = d
        .create_element(&part("B", props(&[("part.type_number", "TB")])))
        .unwrap();
    let k = d
        .create_collection(&CollectionEdit {
            name: "Contactors".into(),
            description: String::new(),
            shared: true,
            parts: vec!["A".into(), "B".into()],
        })
        .unwrap();
    assert_eq!(k.parts, vec!["A", "B"]);
    // CLD-066 AC: a shared collection hides Draft parts from Users.
    let seen = o.user.collections().unwrap();
    assert_eq!(seen[0].parts, vec!["A"]);
    let in_it = o
        .user
        .search_library(&LibrarySearch {
            collection: Some(k.id.clone()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(in_it.len(), 1);
    // A collection not shared is the Designers' only.
    d.create_collection(&CollectionEdit {
        name: "Private".into(),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(o.user.collections().unwrap().len(), 1);
    // CLD-062 AC: deleting a collection member is refused until it is removed.
    let refused = d.delete_element(&draft.id).unwrap_err();
    assert!(refused.contains("collection"), "{refused}");
    d.edit_collection(
        &k.id,
        &CollectionEdit {
            parts: vec!["A".into()],
            ..CollectionEdit {
                name: "Contactors".into(),
                shared: true,
                ..Default::default()
            }
        },
    )
    .unwrap();
    d.delete_element(&draft.id).unwrap();
    // Releasing a collection releases its parts.
    d.create_element(&part("C", props(&[("part.type_number", "TC")])))
        .unwrap();
    d.edit_collection(
        &k.id,
        &CollectionEdit {
            name: "Contactors".into(),
            shared: true,
            parts: vec!["A".into(), "C".into()],
            ..Default::default()
        },
    )
    .unwrap();
    d.release_collection(&k.id).unwrap();
    assert_eq!(o.user.collections().unwrap()[0].parts, vec!["A", "C"]);
}

#[test]
fn accessories_references_documents_filters_and_settings() {
    let o = org();
    let d = &o.designer;
    let clip = d
        .create_element(&part("CLIP", props(&[("part.part_is_accessory", "yes")])))
        .unwrap();
    let main = d
        .create_element(&NewElement {
            content: ElementContent {
                entries: vec![LibraryEntry {
                    part: "CLIP".into(),
                    variant: "1".into(),
                }],
                ..Default::default()
            },
            ..part("MAIN", ElementContent::default())
        })
        .unwrap();
    // CLD-063: an accessory owns no accessories.
    let refused = d
        .edit_element(
            &clip.id,
            &ElementContent {
                entries: vec![LibraryEntry {
                    part: "MAIN".into(),
                    variant: "1".into(),
                }],
                ..props(&[("part.part_is_accessory", "yes")])
            },
        )
        .unwrap_err();
    assert!(refused.contains("cannot have accessories"), "{refused}");
    // CLD-069 AC: only accessories go into a list.
    let refused = d
        .create_element(&NewElement {
            kind: ElementKind::AccessoryList,
            key: "Mounting".into(),
            variant: String::new(),
            content: ElementContent {
                entries: vec![LibraryEntry {
                    part: "MAIN".into(),
                    variant: "1".into(),
                }],
                ..Default::default()
            },
        })
        .unwrap_err();
    assert!(refused.contains("not an accessory"), "{refused}");
    // CLD-062: releasing what refers to a draft names it; release all releases both.
    let refused = d.release_element(&main.id, false).unwrap_err();
    assert!(refused.contains("CLIP"), "{refused}");
    d.release_element(&main.id, true).unwrap();
    assert_eq!(
        o.user
            .search_library(&LibrarySearch::default())
            .unwrap()
            .len(),
        2
    );
    // CLD-068: documents, names checked (AC: ? is rejected), Draft until released.
    let sheet = o.work.join("sheet.pdf");
    std::fs::write(&sheet, b"%PDF sheet").unwrap();
    assert!(d.upload_document("data?sheet.pdf", &sheet).is_err());
    let doc = d.upload_document("sheets//motor.pdf", &sheet).unwrap();
    assert_eq!(
        (doc.key.as_str(), doc.state),
        ("sheets/motor.pdf", ElementState::Draft)
    );
    let back = o.work.join("back.pdf");
    assert!(
        o.user.download_document(&doc.id, &back).is_err(),
        "a draft is hidden"
    );
    d.release_element(&doc.id, false).unwrap();
    o.user.download_document(&doc.id, &back).unwrap();
    assert_eq!(std::fs::read(&back).unwrap(), b"%PDF sheet");
    // CLD-061: saved filters and sorting.
    let by_maker = SavedFilter {
        name: "Accessories".into(),
        search: LibrarySearch {
            kind: Some(ElementKind::Part),
            text: "clip".into(),
            ..Default::default()
        },
    };
    d.save_filter(&by_maker).unwrap();
    let saved = d.saved_filters().unwrap();
    assert_eq!(saved, vec![by_maker.clone()]);
    let found = d.search_library(&saved[0].search).unwrap();
    assert_eq!(found.len(), 1);
    let names: Vec<String> = d
        .search_library(&LibrarySearch {
            kind: Some(ElementKind::Part),
            descending: true,
            ..Default::default()
        })
        .unwrap()
        .into_iter()
        .map(|e| e.key)
        .collect();
    assert_eq!(names, vec!["MAIN", "CLIP"]);
    // CLD-060: the member's settings.
    assert_eq!(d.library_settings().unwrap(), LibrarySettings::default());
    let comma = LibrarySettings {
        comma: true,
        places: 1,
        columns: vec!["part.type_number".into()],
    };
    d.set_library_settings(&comma).unwrap();
    assert_eq!(d.library_settings().unwrap(), comma);
    assert_eq!(
        seized_core::cloud_library::format_number(1.5, &d.library_settings().unwrap()),
        "1,5"
    );
}
