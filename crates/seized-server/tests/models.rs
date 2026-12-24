//! Configurator models kept on the server, driven through the client in-process (ECM-002,
//! ADR-0289).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{MOVED_ON, NewAccount, NewRevisionedFile, Transport};
use seized_core::cloud_access::Role;
use seized_server::InProcess;
use seized_store::config_model_store::ModelDb;

#[test]
fn a_model_is_kept_in_revisions_and_an_outdated_one_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &token);
    let a = admin
        .add_account(&NewAccount {
            email: "u@example.com".into(),
            name: "U".into(),
            role: Role::User,
        })
        .unwrap();
    let secret = admin.token_for(&a.id, None).unwrap().secret;
    let user = Client::with(server.clone(), &secret);
    let new = NewRevisionedFile {
        name: "Plant".into(),
        description: String::new(),
    };
    let made = admin.create_config_model(&new).unwrap();
    assert_eq!(made.revision, 1);
    assert!(
        admin.create_config_model(&new).is_err(),
        "the name is taken"
    );
    // What is created is a model that opens.
    let file = tmp.path().join("plant.sscm");
    admin.download_config_model(&made.id, 1, &file).unwrap();
    drop(ModelDb::open(&file, false).unwrap());
    // An upload names the revision it is based on.
    let next = admin.upload_config_model(&made.id, 1, &file).unwrap();
    assert_eq!(next.revision, 2);
    let stale = admin.upload_config_model(&made.id, 1, &file).unwrap_err();
    assert!(stale.contains(MOVED_ON), "{stale}");
    // Users read, but do not change.
    assert_eq!(user.config_models().unwrap()[0].revision, 2);
    assert!(user.upload_config_model(&made.id, 2, &file).is_err());
    // Neither another kind of file nor a parts database is taken for a model.
    let other = tmp.path().join("other.bin");
    std::fs::write(&other, b"not a model").unwrap();
    assert!(admin.upload_config_model(&made.id, 2, &other).is_err());
    let parts = admin.create_parts_database(&new).unwrap();
    assert!(admin.download_config_model(&parts.id, 1, &other).is_err());
    let db = tmp.path().join("parts.spdb");
    admin.download_parts_database(&parts.id, 1, &db).unwrap();
    assert!(admin.upload_config_model(&made.id, 2, &db).is_err());
    assert_eq!(admin.config_models().unwrap().len(), 1);
}
