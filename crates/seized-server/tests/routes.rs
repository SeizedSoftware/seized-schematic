//! Every route of the server, and whom it answers (T14.33).

mod people;

use std::collections::BTreeMap;

use people::{Browser, Server, id};
use regex::Regex;
use seized_core::cloud_accounts::{Product, ProductRole};
use serde_json::{Value, json};

/// Asked without a sign-in, on purpose: signing in, share links and what a job's id opens, the
/// server's health and usage data, and constants of the viewer.
const ANYONE: &str = "
    GET ../jobs/request/{definition}
    POST ../jobs/request/{definition}
    GET ../jobs/status/{id}
    GET ../jobs/{id}/downloads/{n}
    GET /link
    GET /link/view
    GET /link/content
    GET /viewer/cube
    GET /viewer/shortcuts
    GET /identity/entrance
    POST /identity/register
    POST /identity/confirm
    POST /identity/create
    POST /identity/reset
    POST /identity/sign-in
    POST /identity/external
    GET /identity/external/callback
    POST /identity/devices
    POST /identity/devices/poll
    POST /usage
    GET /health
";

/// For whoever is signed in, about themselves; [`ANYONE`] else is asked to sign in.
const SIGNED_IN: &str = "
    GET /me
    GET /catalog/access
    POST /identity/sign-in/code
    DELETE /identity/external/{id}
    GET /identity/devices/{code}
    POST /identity/devices/{code}
    GET /identity
    POST /identity/organization
    POST /identity/prove
    PUT /identity/profile
    GET /identity/picture
    PUT /identity/picture
    PUT /identity/settings
    POST /identity/email
    POST /identity/email/confirm
    PUT /identity/password
    POST /identity/native
    DELETE /identity/native
    POST /identity/two-factor
    POST /identity/two-factor/confirm
    POST /identity/two-factor/disable
    GET /identity/tokens
    POST /identity/tokens
    DELETE /identity/tokens/{id}
    POST /identity/invitations/accept
    POST /organizations
    POST /organizations/join
    POST /organizations/{id}/rename
    POST /organizations/{id}/restore
    GET /organization/tiles
    GET /notices
    POST /notices/read
    DELETE /identity
    DELETE /organizations/{id}
    POST /organizations/{id}/leave
    POST /identity/sign-out
";

/// For members with a role in any product.
const MEMBERS: &str = "
    GET /accounts
    GET /teams
    GET /assistant
    POST /assistant/chats
    GET /assistant/chats/{id}
    PUT /assistant/chats/{id}
    DELETE /assistant/chats/{id}
    POST /assistant/chats/{id}/messages
    POST /assistant/chats/{id}/results
    POST /assistant/chats/{id}/stop
";

/// For members with a role in the product; what they may do with an item or a viewer project is
/// its own question (`allowed`), so one who may not see it reads 404.
const GUESTS: &str = "
    GET /documentations
    POST /documentations/scan
    PUT /documentations/read-code
    GET /documentations/inbox
    DELETE /documentations/inbox/{id}
    GET /documentations/{id}
    GET /jobs
    GET /jobs/{id}
    GET /jobs/{id}/downloads
    GET /jobs/{id}/log
    GET /jobs/log
    GET /jobs/definitions
    GET /jobs/settings
    GET /jobs/workers
    GET /folders
    GET /items
    DELETE /items/{id}
    GET /items/{id}/content
    POST /items/{id}/publish
    POST /items/{id}/older
    GET /items/{id}/publish
    GET /items/{id}/view
    POST /items/{id}/move
    POST /items/{id}/invite
    GET /items/{id}/shares
    PUT /items/{id}/shares
    GET /config-models
    GET /config-models/{id}/content
    GET /parts-databases
    GET /parts-databases/{id}/content
    GET /parts-databases/{id}/parts
    GET /parts-databases/{id}/sheet
    GET /parts-databases/{id}/placements
    GET /function-definitions
    GET /viewer/projects
    PUT /viewer/items/{item}/versions
    DELETE /viewer/projects/{id}
    DELETE /viewer/projects/{id}/versions/{number}
    GET /viewer/projects/{id}/versions/{number}/form
    GET /viewer/projects/{id}/search
    GET /viewer/projects/{id}/versions/{number}/markups
    POST /viewer/projects/{id}/versions/{number}/read
    POST /viewer/projects/{id}/versions/{number}/delete-markups
    POST /viewer/projects/{id}/versions/{number}/redlinings
    PUT /viewer/projects/{id}/versions/{number}/redlinings/{mid}
    DELETE /viewer/projects/{id}/versions/{number}/redlinings/{mid}
    POST /viewer/projects/{id}/versions/{number}/redlinings/{mid}/status
    POST /viewer/projects/{id}/versions/{number}/redlinings/{mid}/read
    GET /viewer/projects/{id}/versions/{number}/redlinings/{mid}/attachments/{file}
    PUT /viewer/projects/{id}/versions/{number}/redlinings/{mid}/attachments/{file}
    POST /viewer/projects/{id}/versions/{number}/greenlinings
    PUT /viewer/projects/{id}/versions/{number}/greenlinings/{mid}
    DELETE /viewer/projects/{id}/versions/{number}/greenlinings/{mid}
    GET /viewer/projects/{id}/notifiers
    POST /viewer/projects/{id}/notifiers
    POST /viewer/projects/{id}/notifiers/remove
    POST /viewer/projects/{id}/block
    POST /viewer/projects/{id}/unblock/{account}
    GET /viewer/templates
    GET /viewer/settings
    PUT /viewer/settings
    GET /viewer/tier
    GET /schemes
    GET /schemes/{id}/files
    GET /schemes/{id}/files/{*path}
";

/// For users of the product and better.
const USERS: &str = "
    GET /documentations/{id}/archive
    GET /documentations/{id}/files/{file}
    GET /documentations/{id}/files/{file}/versions/{number}
    POST /documentations/{id}/files/{file}/open
    POST /jobs
    POST /jobs/{id}
    DELETE /jobs/{id}
    POST /jobs/request/{definition}
    POST /jobs/{id}/stop
    POST /jobs/{id}/cancel
    PUT /jobs/{id}/note
    GET /orders
    GET /order-models/{hash}
    GET /orders/{id}
    POST /orders/{id}/open
    POST /orders/{id}/close
    POST /orders/{id}/work
    POST /orders/{id}/tags
    POST /orders/{id}/holders
    POST /orders/{id}/comments/mail
    POST /orders/{id}/steps
    POST /orders/{id}/steps/leave
    GET /production/help
    GET /production/workflow
    POST /production/sign_in
    GET /library/elements/{id}/document
    GET /library/elements/{id}/sheet
    GET /library/elements/{id}/history
    GET /library/properties
    GET /library/fields
    GET /library/portal
    DELETE /library/filters
    POST /library/search
    GET /library/collections
    GET /library/settings
    PUT /library/settings
    GET /library/filters
    PUT /library/filters
    POST /viewer/templates
    PUT /viewer/templates/{id}
    DELETE /viewer/templates/{id}
    GET /downloads/releases.json
    GET /downloads/files/{name}
    POST /catalog/search
    GET /catalog/parts/{id}
    GET /catalog/filters
    GET /catalog/named
    GET /catalog/dxf
    GET /catalog/commercial
    GET /catalog/parts/{id}/graphics
    GET /catalog/selectors
    POST /catalog/selectors/{id}
    GET /catalog/parts/{id}/package
    GET /catalog/parts/{id}/macro
    GET /catalog/parts/{id}/dxf
    POST /catalog/parts/{id}/feedback
    GET /catalog/download-list
    PUT /catalog/download-list
    GET /catalog/requests
    POST /catalog/requests
    GET /generator/libraries
    GET /generator/libraries/{id}/configurators
    POST /generator/libraries/{id}/questions
    POST /generator/libraries/{id}/export
    POST /generator/libraries/{id}/generate
    GET /generator/run
";

/// For designers of the product and better.
const DESIGNERS: &str = "
    POST /documentations
    PUT /documentations/import
    POST /documentations/shares
    POST /documentations/locations
    PUT /documentations/locations/{id}
    DELETE /documentations/locations/{id}
    GET /documentations/templates
    PUT /documentations/templates
    DELETE /documentations/templates/{id}
    POST /documentations/inbox/{id}
    PUT /documentations/{id}
    DELETE /documentations/{id}
    PUT /documentations/{id}/information
    PUT /documentations/{id}/sticker
    GET /documentations/{id}/shares
    GET /documentations/{id}/recipients
    POST /documentations/{id}/recipients
    DELETE /documentations/{id}/recipients/{sending}
    POST /documentations/{id}/enclosures
    DELETE /documentations/{id}/enclosures/{enclosure}
    POST /documentations/{id}/enclosures/{enclosure}/components
    DELETE /documentations/{id}/enclosures/{enclosure}/components/{part}
    POST /documentations/{id}/folders
    PUT /documentations/{id}/folders/{folder}
    DELETE /documentations/{id}/folders/{folder}
    PUT /documentations/{id}/files
    POST /documentations/{id}/projects
    PUT /documentations/{id}/files/{file}
    DELETE /documentations/{id}/files/{file}
    POST /documentations/{id}/files/{file}/comments
    PUT /documentations/{id}/files/{file}/versions
    DELETE /documentations/{id}/files/{file}/versions/{number}
    POST /orders
    POST /order-models/missing
    PUT /order-models/{hash}
    POST /orders/series
    POST /orders/bulk
    POST /orders/{id}/update
    GET /orders/{id}/report
    GET /monitoring
    POST /orders/{id}/instructions
    POST /orders/{id}/instructions/delete
    POST /orders/{id}/settings
    POST /production/unlock
    POST /production/settings/read
    PUT /production/settings
    POST /production/cleanup
    POST /folders
    DELETE /folders/{id}
    POST /folders/{id}/rename
    POST /folders/{id}/move
    PUT /folders/{folder}/{kind}/{name}
    POST /config-models
    PUT /config-models/{id}/content
    POST /parts-databases
    PUT /parts-databases/{id}/content
    POST /parts-databases/{id}/parts
    PUT /parts-databases/{id}/parts
    DELETE /parts-databases/{id}/parts
    PUT /parts-databases/{id}/accessories
    PUT /parts-databases/{id}/sheet
    POST /parts-databases/{id}/placements
    PUT /parts-databases/{id}/placements
    DELETE /parts-databases/{id}/placements
    POST /library/elements
    PUT /library/elements/{id}
    PUT /library/elements/{id}/sheet
    GET /library/elements/{id}/unreleased
    POST /library/properties
    POST /library/packages
    GET /library/catalog/{id}
    POST /library/catalog/{id}
    DELETE /library/elements/{id}
    POST /library/elements/{id}/release
    POST /library/elements/{id}/discard
    POST /library/elements/{id}/duplicate
    PUT /library/documents/{*name}
    POST /library/collections
    PUT /library/collections/{id}
    DELETE /library/collections/{id}
    POST /library/collections/{id}/release
    PUT /schemes/by-name/{name}/files/{*path}
    PUT /generator/libraries
    DELETE /generator/libraries/{id}
    GET /generator/libraries/{id}/package
";

/// For job workers.
const WORKERS: &str = "
    GET /jobs/workers/{id}/stops
    POST /jobs/workers/{id}/progress/{job}
    POST /jobs/workers
    POST /jobs/workers/{id}/take
    POST /jobs/workers/{id}/finish/{job}
";

/// For those who manage the users.
const MANAGERS: &str = "
    POST /accounts
    GET /accounts/{id}/tokens
    POST /accounts/{id}/tokens
    DELETE /accounts/{id}/tokens/{token}
    POST /teams
    PUT /accounts/{id}/portal
    GET /assistant/settings
    PUT /assistant/settings
    GET /organization/policy
    GET /organization/storage
    PUT /organization/policy
    GET /organization/teams
    POST /organization/teams
    PUT /organization/teams/{id}
    DELETE /organization/teams/{id}
    PUT /organization/teams/{id}/members
    GET /organization/role-templates
    POST /organization/role-templates
    PUT /organization/role-templates/{id}
    DELETE /organization/role-templates/{id}
    GET /organization/directory/users
    POST /organization/directory/users
    GET /organization/directory/groups
    POST /organization/directory/groups
    POST /organization/directory/refresh
    GET /organization/directory/consent
    GET /members
    POST /members/invite
    POST /members/roles
    DELETE /members/{id}
    POST /members/{id}/invite
    PUT /members/{id}/teams
";

/// For the main administrator.
const MAIN: &str = "
    GET /mails
    POST /members/{id}/hand-over
";

/// The routes in the server's source: the method and path of each, as registered. Paths
/// outside the API start with `..`.
fn registered() -> Vec<(String, String)> {
    let constants = [
        ("{LINK}", seized_core::cloud::LINK),
        ("seized_core::assistant::PATH", seized_core::assistant::PATH),
        ("seized_core::usage::PATH", seized_core::usage::PATH),
        ("seized_core::cloud::HEALTH", seized_core::cloud::HEALTH),
    ];
    let path =
        Regex::new(r#"^\s*(?:&(?:format!|at)\()?\s*(?:"([^"]*)"|([a-z_]+(?:::\w+)+))"#).unwrap();
    let method =
        Regex::new(r"\b(get|post|put|patch|delete|any|head|options|trace|connect|on)\(").unwrap();
    let source = include_str!("../src/lib.rs");
    let mut all = Vec::new();
    for route in source.split(".route(").skip(1) {
        let route = route.split("Router::new()").next().unwrap();
        let found = path
            .captures(route)
            .unwrap_or_else(|| panic!("which path is {route}"));
        let mut p = found.get(1).or(found.get(2)).unwrap().as_str().to_string();
        for (name, value) in constants {
            p = p.replace(name, value);
        }
        p = p
            .replace("{API}", "~")
            .replace("{{", "{")
            .replace("}}", "}");
        let api = p.starts_with('~') || route.trim_start().starts_with("&at(");
        let p = if api {
            p.trim_start_matches('~').to_string()
        } else {
            format!("..{p}")
        };
        let rest = &route[found.get(0).unwrap().end()..];
        let rest = rest.split(";\n").next().unwrap();
        let mut methods = method.captures_iter(rest).peekable();
        assert!(methods.peek().is_some(), "which method has {route}");
        for m in methods {
            all.push((m[1].to_uppercase(), p.clone()));
        }
    }
    all
}

/// Answers with status 403 that are not about the caller's rights.
const NOT_ABOUT_RIGHTS: [&str; 3] = [
    "The access code is wrong",
    "Workplaces are switched off",
    "Reading the directory is not permitted",
];

/// Whether `b` is let through to what `route` does, told by the answer to a request for
/// something that is not there.
fn admits(b: &Browser, caller: char, route: &Asked) -> bool {
    // Everybody makes files of their own.
    let path = route.path.replace("CALLER", &caller.to_string());
    let (status, said) = b.call(&route.method, &path, route.body.clone());
    let reason = said["error"].as_str().unwrap_or_default();
    match status {
        401 => false,
        403 => NOT_ABOUT_RIGHTS.iter().any(|m| reason.starts_with(m)),
        200..300 | 303 | 400 | 404 | 409 => true,
        _ => panic!("{} {}: {status} {said}", route.method, route.path),
    }
}

/// A request for a route: placeholders filled in, with a body it takes.
struct Asked {
    method: String,
    path: String,
    body: Value,
}

/// Only the browser's pages, which are files anybody may load, are registered elsewhere, and
/// the seat server, a service of its own whose routes `tests/seats.rs` tries.
#[test]
fn the_routes_are_all_in_one_place() {
    let mut dirs = vec![std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src"
    ))];
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        for file in std::fs::read_dir(dir).unwrap() {
            let file = file.unwrap().path();
            if file.file_stem().unwrap() == "seats" {
                continue;
            } else if file.is_dir() {
                dirs.push(file);
            } else if std::fs::read_to_string(&file).unwrap().contains(".route(") {
                found.push(file.file_name().unwrap().to_owned());
            }
        }
    }
    found.sort();
    assert_eq!(found, ["lib.rs", "pages.rs"]);
}

/// Every route names whom it answers in one of the lists above, and answers nobody else. A new
/// route goes into the list of those who may ask it.
#[test]
fn every_route_answers_only_whom_it_is_for() {
    let s = Server::open();
    let boss = s.company_of("Acme", "boss@example.com");
    let person = |name: &str, roles: &[(Product, ProductRole)]| {
        let mail = format!("{name}@example.com");
        let b = s.member(&boss, &mail);
        let mut all: serde_json::Map<_, _> = Product::ALL
            .iter()
            .map(|p| (p.key().to_string(), Value::Null))
            .collect();
        for (p, r) in roles {
            all.insert(p.key().into(), json!(r.label()));
        }
        let member = id(&boss.member(&mail));
        boss.ok(
            "POST",
            "/members/roles",
            json!({"members": [member], "roles": all}),
        );
        b
    };
    let up_to = |most: ProductRole| -> Vec<(Product, ProductRole)> {
        Product::ALL
            .into_iter()
            .filter(|p| !matches!(p, Product::UserManagement | Product::Worker))
            .filter_map(|p| Some((p, *p.roles().iter().filter(|r| **r <= most).max()?)))
            .collect()
    };
    // Who may ask, by the letters of the lists below.
    let callers = [
        ('n', person("nobody", &[])),
        ('g', person("guest", &up_to(ProductRole::Guest))),
        ('u', person("user", &up_to(ProductRole::User))),
        ('d', person("designer", &up_to(ProductRole::Designer))),
        ('a', person("admin", &up_to(ProductRole::Admin))),
        (
            'w',
            person("worker", &[(Product::Worker, ProductRole::User)]),
        ),
        (
            'm',
            person("manager", &[(Product::UserManagement, ProductRole::Manage)]),
        ),
        ('b', boss),
    ];
    // Some of it asks for the password first.
    callers.iter().for_each(|(_, b)| b.prove());
    let lists = [
        (ANYONE, ""),
        (SIGNED_IN, ""),
        (MEMBERS, "gudawmb"),
        (GUESTS, "gudab"),
        (USERS, "udab"),
        (DESIGNERS, "dab"),
        (WORKERS, "wb"),
        (MANAGERS, "mb"),
        (MAIN, "b"),
    ];
    let mut named = BTreeMap::new();
    for (list, who) in lists {
        for line in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let twice = named.insert(line, (list, who));
            assert!(twice.is_none(), "{line} is listed twice");
        }
    }
    let folder = id(&callers[7]
        .1
        .ok("POST", "/folders", json!({"name": "Plans"})));
    let mut wrong = Vec::new();
    for (method, path) in registered() {
        let route = format!("{method} {path}");
        let Some((list, who)) = named.remove(route.as_str()) else {
            wrong.push(format!("{route} is in no list: who may ask it?"));
            continue;
        };
        if list == ANYONE {
            continue;
        }
        let asked = sample(&s.browser(), method, &path, &folder);
        if admits(&s.browser(), '-', &asked) {
            wrong.push(format!("{route} answers without a sign-in"));
        }
        if list == SIGNED_IN {
            continue;
        }
        let admitted: String = callers
            .iter()
            .filter(|(letter, b)| admits(b, *letter, &asked))
            .map(|(letter, _)| letter)
            .collect();
        if admitted != who {
            wrong.push(format!("{route} is for {who:?}, but answers {admitted:?}"));
        }
    }
    wrong.extend(named.keys().map(|r| format!("{r} is listed, but no route")));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Requests whose query [`sample`] cannot guess.
const QUERIES: &[(&str, &str)] = &[
    ("PUT /documentations/read-code", "width=1"),
    ("PUT /documentations/{id}/files", "name=x.txt"),
    ("PUT /config-models/{id}/content", "base=1"),
    ("PUT /parts-databases/{id}/content", "base=1"),
    ("DELETE /parts-databases/{id}/parts", "number=x"),
    ("GET /parts-databases/{id}/sheet", "number=x"),
    ("DELETE /parts-databases/{id}/placements", "name=x"),
    ("DELETE /library/filters", "name=x"),
    ("GET /catalog/named", "parts=x"),
    ("GET /catalog/dxf", "parts=x"),
    ("GET /catalog/commercial", "parts=x"),
    ("GET /viewer/projects/{id}/search", "q=x"),
    ("GET /organization/directory/users", "q=x"),
    ("GET /organization/directory/groups", "q=x"),
    ("GET /organization/directory/consent", "tenant=x"),
];

/// A request for `method` of `path`, about something that is not there.
fn sample(b: &Browser, method: String, path: &str, folder: &str) -> Asked {
    let filled = path
        .replace("{folder}", folder)
        .replace("{kind}/{name}", "files/CALLER");
    let mut filled = Regex::new(r"\{\*?\w+\}")
        .unwrap()
        .replace_all(&filled, "0")
        .into_owned();
    let route = format!("{method} {path}");
    if let Some((_, q)) = QUERIES.iter().find(|(r, _)| *r == route) {
        filled = format!("{filled}?{q}");
    }
    let body = BODIES
        .iter()
        .find(|(r, _)| *r == route)
        .map(|(_, b)| serde_json::from_str(b).unwrap())
        .unwrap_or_else(|| fitting(b, &method, &filled));
    Asked {
        method,
        path: filled,
        body,
    }
}

/// Bodies [`fitting`] cannot find, because the errors do not say where they are.
const BODIES: &[(&str, &str)] = &[
    ("POST /documentations/scan", r#""x""#),
    ("PUT /documentations/locations/{id}", r#""x""#),
    ("PUT /documentations/{id}/sticker", "[]"),
    ("PUT /documentations/{id}/files/{file}", r#""x""#),
    ("POST /documentations/{id}/files/{file}/comments", r#""x""#),
    (
        "POST /documentations/shares",
        r#"{"documentations": ["x"], "members": [], "share": true}"#,
    ),
    (
        "POST /orders",
        r#"{"name": "x", "source": {"from": "data", "data": {}}}"#,
    ),
    (
        "POST /orders/series",
        r#"{"base": "x", "count": 1, "source": {"from": "data", "data": {}}}"#,
    ),
    (
        "POST /orders/{id}/update",
        r#"{"source": {"from": "data", "data": {}}}"#,
    ),
    ("POST /orders/bulk", r#"{"ids": [], "action": "delete"}"#),
    (
        "POST /orders/{id}/work",
        r#"{"action": "set", "items": [], "state": "done"}"#,
    ),
    (
        "POST /viewer/projects/{id}/notifiers",
        r#"{"Account": "x"}"#,
    ),
    (
        "POST /viewer/projects/{id}/notifiers/remove",
        r#"{"Account": "x"}"#,
    ),
    (
        "POST /generator/libraries/{id}/generate",
        r#"{"answers": "{}", "project": {"item": "x"}}"#,
    ),
    ("POST /identity/email", r#"{"email": "new@example.com"}"#),
    ("POST /identity/invitations/accept", r#"{"Secret": "x"}"#),
];

/// A body `method` of `path` takes, found by what it says of the ones it doesn't: extracting
/// a body comes before the handler, which is what is asked here.
fn fitting(b: &Browser, method: &str, path: &str) -> Value {
    if method == "GET" {
        return Value::Null;
    }
    let mut body = json!({});
    let wrong = Regex::new(
        r"target type: (?:([\w.\[\]]+): )?(?:missing field `(\w+)`|(?:invalid type|unknown variant)(.*))",
    )
    .unwrap();
    for _ in 0..60 {
        let (status, said) = b.call(method, path, body.clone());
        let said = said.as_str().unwrap_or_default().to_string();
        assert!(!said.contains("as JSON"), "{method} {path}: {said}");
        if status != 422 {
            return body;
        }
        let c = wrong
            .captures(&said)
            .unwrap_or_else(|| panic!("{method} {path}: {said}"));
        let mut at = &mut body;
        for step in c
            .get(1)
            .map_or("", |m| m.as_str())
            .split(['.', '[', ']'])
            .filter(|s| !s.is_empty())
        {
            at = match step.parse::<usize>() {
                Ok(n) => &mut at[n],
                Err(_) => &mut at[step],
            };
        }
        if let Some(field) = c.get(2) {
            at[field.as_str()] = json!("x");
            continue;
        }
        let expected = c[3]
            .split("expected ")
            .nth(1)
            .unwrap_or_default()
            .to_string();
        *at = match expected.as_str() {
            e if e.starts_with("a string") || e.starts_with("string") => json!("x"),
            e if e.starts_with("a boolean") => json!(false),
            e if e.starts_with("a sequence") => json!([]),
            e if e.starts_with("internally tagged enum") => json!({}),
            e if e.starts_with("unit") => Value::Null,
            e if e.starts_with("a map") || e.starts_with("struct") => json!({}),
            e if e.contains('`') => json!(e.split('`').nth(1).unwrap()),
            e if e.starts_with(['i', 'u', 'f']) => json!(1),
            _ => panic!("{method} {path} with {body}: {said}"),
        };
    }
    panic!("{method} {path} takes no {body}: name a body in BODIES")
}
