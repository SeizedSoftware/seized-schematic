//! Accounts with a password, organizations and their members (T14.30, ADR-0301): each
//! acceptance line of CLD-001 to CLD-025 that needs no other provider, over the pages' own
//! requests.

mod people;

use people::{Browser, PASSWORD, Server, id, now};
use seized_server::{CompanyCommand, company_command};
use serde_json::{Value, json};

fn free(name: &str) -> Value {
    json!({"Free": {"name": name}})
}

fn org_of(b: &Browser, name: &str) -> String {
    b.organizations()
        .iter()
        .find(|o| o["name"] == name)
        .unwrap_or_else(|| panic!("not in {name}"))["organization"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn free_and_company_organizations_differ() {
    // CLD-001 AC: two free organizations and an invitation to a company organization.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let b = s.person("ada@example.com", free("Garage"));
    b.ok("POST", "/organizations", json!({"name": "Workshop"}));
    boss.ok(
        "POST",
        "/members/invite",
        json!({"addresses": "ada@example.com"}),
    );
    let me = b.identity()["identity"].clone();
    let waiting = me["invitations"].as_array().unwrap();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0]["organization_name"], "Plant");
    b.ok(
        "POST",
        "/identity/invitations/accept",
        json!({"Id": id(&waiting[0])}),
    );
    let kinds: Vec<(Value, Value)> = b
        .organizations()
        .iter()
        .map(|o| (o["name"].clone(), o["kind"].clone()))
        .collect();
    assert_eq!(
        json!(kinds),
        json!([
            ["Garage", "Free"],
            ["Plant", "Company"],
            ["Workshop", "Free"]
        ])
    );
    // Its owner renames and deletes a free one; a company one is the operator's.
    let garage = org_of(&b, "Garage");
    b.ok(
        "POST",
        &format!("/organizations/{garage}/rename"),
        json!({"name": "Barn"}),
    );
    let plant = org_of(&boss, "Plant");
    boss.prove();
    for (method, path) in [
        ("POST", format!("/organizations/{plant}/rename")),
        ("DELETE", format!("/organizations/{plant}")),
    ] {
        let why = boss.refused(403, method, &path, json!({"name": "Mine"}));
        assert!(why.contains("Only the operator"), "{why}");
    }
    // Nobody changes an organization they are not in.
    boss.refused(
        404,
        "POST",
        &format!("/organizations/{garage}/rename"),
        json!({"name": "X"}),
    );
    // Only company organizations have teams.
    b.ok(
        "POST",
        "/identity/organization",
        json!({"organization": garage}),
    );
    b.refused(
        403,
        "POST",
        "/organization/teams",
        json!({"name": "Design"}),
    );
    // The operator renames the company organization, and deletes it into a free one.
    company_command(s.dir(), "Plant", &CompanyCommand::Rename("Works".into())).unwrap();
    company_command(s.dir(), "Works", &CompanyCommand::Delete).unwrap();
    let left = boss.sign_in("boss@example.com");
    assert_eq!(left["step"], "Choose", "nothing is left to work in");
    let m = &boss.organizations()[0];
    assert_eq!(
        (&m["kind"], m["deleted"].is_null()),
        (&json!("Free"), false)
    );
}

#[test]
fn registering_needs_the_code_and_the_numbers() {
    // CLD-002 AC.
    let s = Server::with(seized_server::Options::default());
    let serial = s.company("Plant", "4711");
    let b = s.browser();
    let email = "ada@example.com";
    b.ok("POST", "/identity/register", json!({"email": email}));
    let code = s.code(email);
    let wrong = if code == "000000" { "000001" } else { "000000" };
    b.refused(
        403,
        "POST",
        "/identity/confirm",
        json!({"email": email, "code": wrong}),
    );
    let ticket = b.ok(
        "POST",
        "/identity/confirm",
        json!({"email": email, "code": code}),
    )["ticket"]
        .clone();
    b.refused(
        403,
        "POST",
        "/identity/confirm",
        json!({"email": email, "code": code}),
    );
    let create = |serial: &str, password: &str| {
        json!({"ticket": ticket, "password": password,
               "start": {"Company": {"serial": serial, "customer": "4711"}}})
    };
    b.refused(403, "POST", "/identity/create", create("1234", PASSWORD));
    b.refused(400, "POST", "/identity/create", create(&serial, "short"));
    // The refused tries kept the ticket and left nobody behind.
    let session = b.ok("POST", "/identity/create", create(&serial, PASSWORD))["session"].clone();
    assert_eq!(session["step"], "Ready");
    let m = &session["identity"]["organizations"][0];
    assert_eq!(
        (&m["name"], &m["main_administrator"]),
        (&json!("Plant"), &json!(true))
    );
    assert!(!b.get("/organization/tiles").as_array().unwrap().is_empty());
    // The first one there is the administrator; others need an invitation.
    let c = s.browser();
    let ticket = c.confirm(&s, "eve@example.com");
    let start = json!({"ticket": ticket, "password": PASSWORD,
                       "start": {"Company": {"serial": serial, "customer": "4711"}}});
    let why = c.refused(403, "POST", "/identity/create", start);
    assert!(why.contains("by invitation"), "{why}");
    // On a server for invited people nobody registers just so.
    let ticket = c.confirm(&s, "eve@example.com");
    c.refused(
        403,
        "POST",
        "/identity/create",
        json!({"ticket": ticket, "password": PASSWORD, "start": "None"}),
    );
}

#[test]
fn five_wrong_codes_end_a_confirmation() {
    let s = Server::open();
    let (b, email) = (s.browser(), "ada@example.com");
    b.ok("POST", "/identity/register", json!({"email": email}));
    let code = s.code(email);
    let wrong = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..5 {
        b.refused(
            403,
            "POST",
            "/identity/confirm",
            json!({"email": email, "code": wrong}),
        );
    }
    b.refused(
        403,
        "POST",
        "/identity/confirm",
        json!({"email": email, "code": code}),
    );
}

#[test]
fn signing_in_asks_for_an_organization_when_there_are_several() {
    // CLD-003 AC.
    let s = Server::open();
    s.person("one@example.com", free("One"));
    let two = s.person("two@example.com", free("Two"));
    two.ok("POST", "/organizations", json!({"name": "Three"}));
    let b = s.browser();
    let i = b.sign_in("one@example.com");
    assert_eq!(i["step"], "Ready");
    let b = s.browser();
    assert_eq!(b.sign_in("TWO@example.com")["step"], "Choose");
    let why = b.refused(403, "GET", "/organization/tiles", Value::Null);
    assert!(why.contains("Choose an organization"), "{why}");
    let three = org_of(&b, "Three");
    let i = b.ok(
        "POST",
        "/identity/organization",
        json!({"organization": three}),
    );
    assert_eq!(
        (&i["step"], &i["organization"]),
        (&json!("Ready"), &json!(three))
    );
    b.get("/organization/tiles");
    // Signing out ends it on the server, not only in the browser.
    let cookies = b.cookies.lock().unwrap().clone();
    b.ok("POST", "/identity/sign-out", Value::Null);
    *b.cookies.lock().unwrap() = cookies;
    b.refused(401, "GET", "/identity", Value::Null);
}

#[test]
fn a_cookie_alone_acts_for_nobody() {
    let s = Server::open();
    let b = s.person("ada@example.com", free("Garage"));
    let path = format!("{}/identity", seized_core::cloud::API);
    assert_eq!(b.send("GET", &path, &[], Vec::new()).status, 401);
    let with = [("seized-page", "1")];
    let a = b.send("GET", &path, &with, Vec::new());
    assert_eq!(a.status, 200);
    let a = b.send(
        "POST",
        &format!("{path}/sign-in"),
        &[("content-type", "application/json"), ("seized-page", "1")],
        json!({"email": "ada@example.com", "password": PASSWORD})
            .to_string()
            .into_bytes(),
    );
    let cookie = &a.headers.iter().find(|(k, _)| k == "set-cookie").unwrap().1;
    assert!(cookie.contains("HttpOnly; SameSite=Strict"), "{cookie}");
}

#[test]
fn guessing_a_password_is_slowed_down() {
    let s = Server::open();
    s.person("ada@example.com", free("Garage"));
    let b = s.browser();
    let guess = json!({"email": "ada@example.com", "password": "not the password"});
    let mut answers = Vec::new();
    for _ in 0..6 {
        answers.push(b.call("POST", "/identity/sign-in", guess.clone()).0);
    }
    assert_eq!(answers, [401, 401, 401, 401, 401, 429]);
    let right = json!({"email": "ada@example.com", "password": PASSWORD});
    b.refused(429, "POST", "/identity/sign-in", right.clone());
    // An address nobody has answers alike.
    let nobody = json!({"email": "nobody@example.com", "password": "not the password"});
    let why = b.refused(401, "POST", "/identity/sign-in", nobody);
    assert!(why.contains("address or the password"), "{why}");
    s.db().execute("UPDATE attempts SET until = 0", []).unwrap();
    b.ok("POST", "/identity/sign-in", right);
}

#[test]
fn the_dashboard_shows_what_the_roles_open() {
    // CLD-007 AC, CLD-019 (revoking).
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let v = s.member(&boss, "v@example.com");
    assert_eq!(v.get("/organization/tiles"), json!([]));
    let member = id(&boss.member("v@example.com"));
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [member], "roles": {"Viewer": "User"}}),
    );
    let tiles = v.get("/organization/tiles");
    assert_eq!(
        tiles,
        json!([{"product": "Viewer", "role": "User", "page": "/viewer/"}])
    );
    v.refused(403, "GET", "/members", Value::Null);
    v.get("/viewer/projects");
    let why = v.refused(403, "GET", "/items", Value::Null);
    assert!(why.contains("no role in Data management"), "{why}");
    // They are told, and the list knows what was read.
    let notes = v.get("/notices");
    assert_eq!(notes[0]["kind"], "RolesChanged");
    assert_eq!(notes[0]["read"], false);
    v.ok("POST", "/notices/read", Value::Null);
    assert_eq!(v.get("/notices")[0]["read"], true);
    // Unassigned again: nothing shows.
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [member], "roles": {"Viewer": null}}),
    );
    assert_eq!(v.get("/organization/tiles"), json!([]));
    v.refused(403, "GET", "/viewer/projects", Value::Null);
}

#[test]
fn settings_and_the_profile_stay_and_are_ones_own() {
    // CLD-009, CLD-013 AC.
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    let ben = s.person("ben@example.com", free("Barn"));
    let before = ben.identity()["identity"]["settings"].clone();
    let mut settings = before.clone();
    settings["language"] = json!("de");
    settings["improvement"] = json!(false);
    settings["viewer_uniform_lines"] = json!(true);
    ada.ok("PUT", "/identity/settings", settings.clone());
    ada.refused(400, "PUT", "/identity/settings", json!({"language": "xx"}));
    ada.ok(
        "PUT",
        "/identity/profile",
        json!({"first_name": "Ada", "last_name": "Byron", "city": "London"}),
    );
    let png = b"\x89PNG\r\n\x1a\nrest".to_vec();
    let picture = format!("{}/identity/picture", seized_core::cloud::API);
    let page = [("seized-page", "1")];
    assert_eq!(ada.send("PUT", &picture, &page, png.clone()).status, 204);
    assert_eq!(
        ada.send("PUT", &picture, &page, b"<svg/>".to_vec()).status,
        400
    );
    let again = s.browser();
    let i = again.sign_in("ada@example.com")["identity"].clone();
    assert_eq!(i["settings"], settings);
    assert_eq!(
        (&i["name"], &i["profile"]["city"]),
        (&json!("Ada Byron"), &json!("London"))
    );
    assert_eq!(again.send("GET", &picture, &page, Vec::new()).body, png);
    assert_eq!(ben.identity()["identity"]["settings"], before);
    assert_eq!(ben.send("GET", &picture, &page, Vec::new()).status, 404);
}

#[test]
fn the_main_administrator_hands_over_before_leaving_or_deleting() {
    // CLD-010 AC, CLD-017 AC, CLD-025 AC.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let next = s.member(&boss, "next@example.com");
    let plant = org_of(&boss, "Plant");
    boss.prove();
    let why = boss.refused(409, "DELETE", "/identity", Value::Null);
    assert!(why.contains("Hand over"), "{why}");
    boss.refused(
        403,
        "POST",
        &format!("/organizations/{plant}/leave"),
        Value::Null,
    );
    let member = id(&boss.member("next@example.com"));
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [member], "roles": {"UserManagement": "Manage"}}),
    );
    // A Manage-role user manages, but does not hand over (the page hides what the
    // membership does not have) and cannot delete the main administrator.
    let m = &next.organizations()[0];
    assert_eq!(
        (&m["manages"], &m["main_administrator"]),
        (&json!(true), &json!(false))
    );
    next.prove();
    next.refused(
        403,
        "POST",
        &format!("/members/{member}/hand-over"),
        Value::Null,
    );
    let main = id(&next.member("boss@example.com"));
    next.refused(403, "DELETE", &format!("/members/{main}"), Value::Null);
    boss.ok("POST", &format!("/members/{member}/hand-over"), Value::Null);
    assert!(
        s.mail("next@example.com")
            .0
            .contains("main administrator of Plant")
    );
    assert_eq!(next.organizations()[0]["main_administrator"], true);
    assert_eq!(boss.organizations()[0]["main_administrator"], false);
    boss.ok(
        "POST",
        &format!("/organizations/{plant}/leave"),
        Value::Null,
    );
    assert_eq!(
        boss.call("GET", "/identity", Value::Null).0,
        401,
        "leaving signs out there"
    );
    boss.sign_in("boss@example.com");
    boss.refused(403, "DELETE", "/identity", Value::Null);
    boss.prove();
    boss.ok("DELETE", "/identity", Value::Null);
    let b = s.browser();
    b.refused(
        401,
        "POST",
        "/identity/sign-in",
        json!({"email": "boss@example.com", "password": PASSWORD}),
    );
    let left: i64 = s
        .db()
        .query_row(
            "SELECT COUNT(*) FROM accounts WHERE email LIKE '%boss%' OR name LIKE '%boss%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(left, 0, "nothing names them");
}

#[test]
fn recovery_codes_work_once_and_five_times() {
    // CLD-011 AC.
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    let (secret, codes) = ada.enroll();
    assert!(s.mail("ada@example.com").0.contains("is on"));
    let sign_in = |code: &str| {
        let b = s.browser();
        assert_eq!(b.sign_in("ada@example.com")["step"], "Code");
        b.refused(401, "GET", "/organization/tiles", Value::Null);
        let (status, answer) = b.call("POST", "/identity/sign-in/code", json!({"code": code}));
        s.db().execute("DELETE FROM attempts", []).unwrap();
        (status, answer["step"].clone())
    };
    let ready = (200, json!("Ready"));
    assert_eq!(sign_in(&codes[0]), ready);
    assert_eq!(sign_in(&codes[0]).0, 403, "each works once");
    for c in &codes[1..5] {
        assert_eq!(sign_in(c), ready);
    }
    assert_eq!(sign_in(&codes[5]).0, 403, "the sixth is refused");
    // A code of the app works, once.
    let code = seized_server::totp(&secret, now() + 30);
    assert_eq!(sign_in(&code), ready);
    assert_eq!(sign_in(&code).0, 403);
    // Off again only with the password and a code.
    ada.refused(
        403,
        "POST",
        "/identity/two-factor/disable",
        json!({"password": PASSWORD, "code": "000000"}),
    );
    s.db()
        .execute("UPDATE native_accounts SET totp_step = 0", [])
        .unwrap();
    ada.ok(
        "POST",
        "/identity/two-factor/disable",
        json!({"password": PASSWORD, "code": seized_server::totp(&secret, now())}),
    );
    assert!(s.mail("ada@example.com").0.contains("is off"));
    assert_eq!(s.browser().sign_in("ada@example.com")["step"], "Ready");
}

#[test]
fn a_token_opens_its_product_only() {
    // CLD-012 AC.
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let plant = org_of(&ada, "Plant");
    let new = json!({"name": "script", "organization": plant, "product": "Viewer", "days": 5});
    s.db()
        .execute("UPDATE sessions SET proved = 0", [])
        .unwrap();
    ada.refused(403, "POST", "/identity/tokens", new.clone());
    ada.prove();
    let token = ada.ok("POST", "/identity/tokens", new.clone())["secret"].clone();
    ada.refused(409, "POST", "/identity/tokens", new);
    let bearer = format!("Bearer {}", token.as_str().unwrap());
    let get = |path: &str| {
        let path = format!("{}{path}", seized_core::cloud::API);
        let a = s
            .server
            .browse("GET", &path, &[("authorization", &bearer)], Vec::new())
            .unwrap();
        (a.status, String::from_utf8(a.body).unwrap())
    };
    assert_eq!(get("/viewer/projects").0, 200);
    let (status, why) = get("/items");
    assert_eq!(status, 403);
    assert!(why.contains("not for Data management"), "{why}");
    assert_eq!(
        get("/members").0,
        403,
        "nor the members, though its owner manages them"
    );
    assert_eq!(get("/identity").0, 401, "nor the person");
    // It mints no token that opens more.
    let more = s
        .server
        .browse(
            "POST",
            &format!("{}/tokens", seized_core::cloud::API),
            &[
                ("authorization", &bearer),
                ("content-type", "application/json"),
            ],
            b"{\"expires\":null}".to_vec(),
        )
        .unwrap();
    if more.status == 201 {
        let t: Value = serde_json::from_slice(&more.body).unwrap();
        let scope: Option<String> = s
            .db()
            .query_row(
                "SELECT product FROM tokens ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(scope.as_deref(), Some("Viewer"));
        assert!(!t["expires"].is_null(), "nor one that lasts longer");
    }
    // The secret is never listed; deleting it ends it at once.
    let list = ada.get("/identity/tokens");
    assert_eq!(list[0]["name"], "script");
    assert!(!list.to_string().contains(token.as_str().unwrap()));
    ada.ok(
        "DELETE",
        &format!("/identity/tokens/{}", id(&list[0])),
        Value::Null,
    );
    assert_eq!(get("/viewer/projects").0, 401);
}

#[test]
fn a_deleted_organization_comes_back_for_thirty_days() {
    // CLD-016 AC.
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    let ben = s.member(&ada, "ben@example.com");
    let garage = org_of(&ada, "Garage");
    ada.prove();
    ada.ok("DELETE", &format!("/organizations/{garage}"), Value::Null);
    ben.refused(401, "GET", "/identity", Value::Null);
    ben.sign_in("ben@example.com");
    assert!(ben.organizations().is_empty());
    ben.refused(
        404,
        "POST",
        &format!("/organizations/{garage}/restore"),
        Value::Null,
    );
    let aged = |days: i64| {
        s.db()
            .execute(
                "UPDATE organizations SET deleted = ?1",
                [now() - days * 86_400],
            )
            .unwrap();
    };
    ada.sign_in("ada@example.com");
    aged(31);
    ada.refused(
        404,
        "POST",
        &format!("/organizations/{garage}/restore"),
        Value::Null,
    );
    aged(29);
    ada.ok(
        "POST",
        &format!("/organizations/{garage}/restore"),
        Value::Null,
    );
    assert!(ada.organizations()[0]["deleted"].is_null());
    ben.sign_in("ben@example.com");
    assert_eq!(ben.identity()["step"], "Ready");
}

#[test]
fn ten_users_get_one_role_in_one_step() {
    // CLD-018 AC, CLD-019 AC, CLD-020 AC.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let why = boss.refused(
        400,
        "POST",
        "/members/invite",
        json!({"addresses": "a@x.com; b@x.com,c"}),
    );
    assert!(why.contains("No e-mail address: c"), "{why}");
    assert_eq!(
        boss.get("/members").as_array().unwrap().len(),
        1,
        "nobody was invited"
    );
    let list: Vec<String> = (0..10).map(|n| format!("u{n}@example.com")).collect();
    let i = boss.ok(
        "POST",
        "/members/invite",
        json!({"addresses": list.join("\n")}),
    );
    assert_eq!(i["invited"].as_array().unwrap().len(), 10);
    let ids: Vec<String> = list.iter().map(|e| id(&boss.member(e))).collect();
    let guest = json!({"members": ids, "roles": {"Library": "Guest"}});
    let why = boss.refused(400, "POST", "/members/roles", guest);
    assert!(why.contains("Parts library has no role Guest"), "{why}");
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": ids, "roles": {"DataManagement": "Designer"}}),
    );
    let alike: i64 = s
        .db()
        .query_row(
            "SELECT COUNT(*) FROM account_roles r JOIN accounts a ON a.id = r.account
             WHERE product = 'DataManagement' AND role = 'Designer' AND a.email LIKE 'u%'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(alike, 10);
}

#[test]
fn invitations_show_how_far_they_are() {
    // CLD-020: not sent, open, expired, joined; again; deleting.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let email = "new@example.com";
    let state = || boss.member(email)["state"].clone();
    boss.ok("POST", "/members/invite", json!({"addresses": email}));
    assert_eq!(state(), "NotSent");
    let first = s.invitation(email);
    s.db()
        .execute("UPDATE mail_outbox SET sent = 1", [])
        .unwrap();
    assert_eq!(state(), "Open");
    s.db()
        .execute("UPDATE invitations SET expires = 1", [])
        .unwrap();
    assert_eq!(state(), "Expired");
    let n = s.person(email, json!("None"));
    n.refused(
        404,
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": first}),
    );
    let member = id(&boss.member(email));
    boss.ok("POST", &format!("/members/{member}/invite"), Value::Null);
    n.refused(
        404,
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": first}),
    );
    let secret = s.invitation(email);
    n.ok(
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": secret}),
    );
    assert_eq!(state(), "Joined");
    n.refused(
        404,
        "POST",
        "/identity/invitations/accept",
        json!({"Secret": secret}),
    );
    boss.ok("DELETE", &format!("/members/{member}"), Value::Null);
    assert!(n.organizations().is_empty());
    n.refused(403, "GET", "/organization/tiles", Value::Null);
}

#[test]
fn two_factors_can_be_asked_of_everyone() {
    // CLD-022 AC.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    s.member(&boss, "ada@example.com");
    boss.enroll();
    boss.ok(
        "PUT",
        "/organization/policy",
        json!({"two_factor": true, "directory": false, "auto_join": false}),
    );
    let ada = s.browser();
    assert_eq!(ada.sign_in("ada@example.com")["step"], "Enroll");
    let why = ada.refused(403, "GET", "/organization/tiles", Value::Null);
    assert!(why.contains("two factors"), "{why}");
    ada.enroll();
    assert_eq!(ada.identity()["step"], "Ready");
    ada.get("/organization/tiles");
    // Directory accounts only: not by someone signed in with a password.
    let why = boss.refused(
        403,
        "PUT",
        "/organization/policy",
        json!({"two_factor": true, "directory": true, "auto_join": false}),
    );
    assert!(why.contains("work or school account"), "{why}");
}

#[test]
fn the_numbers_let_people_join_when_the_policy_says_so() {
    // CLD-001, CLD-020, CLD-022 (c).
    let s = Server::open();
    let serial = s.company("Plant", "4711");
    let start = json!({"Company": {"serial": serial, "customer": "4711"}});
    let boss = s.person("boss@example.com", start.clone());
    boss.ok(
        "PUT",
        "/organization/policy",
        json!({"two_factor": false, "directory": false, "auto_join": true}),
    );
    let ada = s.person("ada@example.com", start);
    assert_eq!(ada.identity()["step"], "Ready");
    let (subject, body) = s.mail("boss@example.com");
    assert_eq!(subject, "New member in Plant");
    assert!(body.contains("ada@example.com"));
    assert_eq!(boss.get("/notices")[0]["kind"], "Joined");
}

#[test]
fn teams_give_and_take_roles() {
    // CLD-023 AC, CLD-024 AC.
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let template = |name: &str, default: bool, roles: Value| {
        id(&boss.ok(
            "POST",
            "/organization/role-templates",
            json!({"name": name, "default": default, "roles": roles}),
        ))
    };
    let basic = template("Basic", true, json!({"Viewer": "Guest"}));
    s.member(&boss, "ada@example.com");
    let ada = id(&boss.member("ada@example.com"));
    let roles = || boss.member("ada@example.com")["roles"].clone();
    assert_eq!(roles(), json!({"Viewer": "Guest"}));
    let design = template(
        "Design",
        false,
        json!({"Viewer": "Designer", "Library": "Designer"}),
    );
    let review = template("Review", false, json!({"Viewer": "User"}));
    let team = |name: &str, template: &str| {
        boss.ok(
            "POST",
            "/organization/teams",
            json!({"name": name, "template": template}),
        )
    };
    let (a, b) = (team("Electrical design", &design), team("Review", &review));
    assert_eq!(a["short"], "ED");
    let put = |t: &Value, ids: Value| {
        boss.ok(
            "PUT",
            &format!("/organization/teams/{}/members", id(t)),
            json!({"ids": ids}),
        );
    };
    put(&a, json!([ada]));
    assert_eq!(
        roles(),
        json!({"Viewer": "Designer", "Library": "Designer"})
    );
    // The widest of several teams holds; from the member's side, too.
    boss.ok(
        "PUT",
        &format!("/members/{ada}/teams"),
        json!({"ids": [id(&a), id(&b)]}),
    );
    assert_eq!(
        roles(),
        json!({"Viewer": "Designer", "Library": "Designer"})
    );
    put(&a, json!([]));
    assert_eq!(roles(), json!({"Viewer": "User"}));
    // Out of the last one: back to the default template.
    put(&b, json!([]));
    assert_eq!(roles(), json!({"Viewer": "Guest"}));
    // Another default, or another content of it, leaves the members as they are.
    boss.ok(
        "PUT",
        &format!("/organization/role-templates/{basic}"),
        json!({"name": "Basic", "default": true, "roles": {"Viewer": "Admin"}}),
    );
    assert_eq!(roles(), json!({"Viewer": "Guest"}));
    template("New default", true, json!({"Portal": "User"}));
    assert_eq!(roles(), json!({"Viewer": "Guest"}));
    let list = boss.get("/organization/role-templates");
    let defaults = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["default"] == true);
    assert_eq!(defaults.count(), 1);
    s.member(&boss, "ben@example.com");
    assert_eq!(
        boss.member("ben@example.com")["roles"],
        json!({"Portal": "User"})
    );
    // A changed template of a team reaches its members, over what was given by hand.
    put(&b, json!([ada]));
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [ada], "roles": {"Viewer": "Guest"}}),
    );
    boss.ok(
        "PUT",
        &format!("/organization/role-templates/{review}"),
        json!({"name": "Review", "default": false, "roles": {"Viewer": "Admin"}}),
    );
    assert_eq!(roles(), json!({"Viewer": "Admin"}));
    boss.ok(
        "DELETE",
        &format!("/organization/teams/{}", id(&b)),
        Value::Null,
    );
    assert_eq!(roles(), json!({}), "the new default has no role there");
}

#[test]
fn passwords_and_addresses_change_after_a_proof() {
    // CLD-010.
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    let other = s.browser();
    other.sign_in("ada@example.com");
    let new = json!({"password": "another long password"});
    ada.refused(403, "PUT", "/identity/password", new.clone());
    ada.refused(
        403,
        "POST",
        "/identity/prove",
        json!({"password": "wrong", "code": ""}),
    );
    ada.prove();
    ada.ok("PUT", "/identity/password", new);
    assert!(s.mail("ada@example.com").0.contains("password was changed"));
    other.refused(401, "GET", "/identity", Value::Null);
    // Forgotten: a mailed code sets a new one.
    let b = s.browser();
    let ticket = b.confirm(&s, "ada@example.com");
    b.ok(
        "POST",
        "/identity/reset",
        json!({"ticket": ticket, "password": PASSWORD}),
    );
    ada.refused(401, "GET", "/identity", Value::Null);
    ada.sign_in("ada@example.com");
    // The new address is confirmed first, and the old one told.
    ada.prove();
    let to = "ada@example.org";
    ada.ok("POST", "/identity/email", json!({"email": to}));
    ada.refused(
        403,
        "POST",
        "/identity/email/confirm",
        json!({"email": to, "code": "x"}),
    );
    let code = s.code(to);
    ada.ok(
        "POST",
        "/identity/email/confirm",
        json!({"email": to, "code": code}),
    );
    assert!(s.mail("ada@example.com").1.contains(to));
    s.browser().sign_in(to);
    s.browser().refused(
        401,
        "POST",
        "/identity/sign-in",
        json!({"email": "ada@example.com", "password": PASSWORD}),
    );
}

#[test]
fn a_program_is_signed_in_from_the_browser() {
    // CLD-003: the desktop program, in company organizations only (CLD-001).
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let program = s.browser();
    let d = program.ok(
        "POST",
        "/identity/devices",
        json!({"name": "Desktop on ada-pc"}),
    );
    let poll = json!({"secret": d["secret"]});
    assert_eq!(
        program
            .call("POST", "/identity/devices/poll", poll.clone())
            .0,
        202
    );
    let code = d["code"].as_str().unwrap();
    assert!(
        d["url"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/account/#connect={code}"))
    );
    program.refused(
        401,
        "POST",
        &format!("/identity/devices/{code}"),
        Value::Null,
    );
    let shown = ada.get(&format!("/identity/devices/{}", code.to_lowercase()));
    assert_eq!(shown["name"], "Desktop on ada-pc");
    ada.ok("POST", &format!("/identity/devices/{code}"), Value::Null);
    let got = program.ok("POST", "/identity/devices/poll", poll.clone());
    program.refused(404, "POST", "/identity/devices/poll", poll);
    assert_eq!(got["session"]["step"], "Ready");
    let transport: std::sync::Arc<dyn seized_core::cloud::Transport> = s.server.clone();
    let client = seized_cloud::Client::with(transport, got["secret"].as_str().unwrap());
    assert_eq!(client.me().unwrap().organization_name, "Plant");
    // Someone in free organizations only cannot.
    let ben = s.person("ben@example.com", free("Garage"));
    let d = program.ok("POST", "/identity/devices", json!({"name": "Desktop"}));
    let path = format!("/identity/devices/{}", d["code"].as_str().unwrap());
    let why = ben.refused(403, "POST", &path, Value::Null);
    assert!(why.contains("company organizations"), "{why}");
}

#[test]
fn nobody_reaches_into_another_organization() {
    let s = Server::open();
    let a = s.company_of("Plant", "a@example.com");
    let b = s.company_of("Works", "b@example.com");
    let theirs = id(&a.member("a@example.com"));
    let team = id(&a.ok("POST", "/organization/teams", json!({"name": "Design"})));
    let template = id(&a.ok(
        "POST",
        "/organization/role-templates",
        json!({"name": "T", "default": false, "roles": {}}),
    ));
    for (method, path, body) in [
        ("DELETE", format!("/members/{theirs}"), Value::Null),
        ("POST", format!("/members/{theirs}/invite"), Value::Null),
        (
            "PUT",
            format!("/members/{theirs}/teams"),
            json!({"ids": []}),
        ),
        (
            "POST",
            "/members/roles".into(),
            json!({"members": [theirs], "roles": {"Viewer": null}}),
        ),
        ("DELETE", format!("/organization/teams/{team}"), Value::Null),
        (
            "PUT",
            format!("/organization/teams/{team}"),
            json!({"name": "Mine"}),
        ),
        (
            "PUT",
            format!("/organization/teams/{team}/members"),
            json!({"ids": []}),
        ),
        (
            "DELETE",
            format!("/organization/role-templates/{template}"),
            Value::Null,
        ),
        (
            "POST",
            "/organization/teams".into(),
            json!({"name": "Mine", "template": template}),
        ),
    ] {
        b.refused(404, method, &path, body);
    }
    b.prove();
    b.refused(
        404,
        "POST",
        &format!("/members/{theirs}/hand-over"),
        Value::Null,
    );
    let own = id(&b.ok("POST", "/organization/teams", json!({"name": "Own"})));
    b.refused(
        400,
        "PUT",
        &format!("/organization/teams/{own}/members"),
        json!({"ids": [theirs]}),
    );
}

#[test]
fn the_first_administrator_registers_with_their_address() {
    let tmp = tempfile::tempdir().unwrap();
    let boss = "boss@example.com";
    seized_server::init(tmp.path(), "Plant", boss, "Boss").unwrap();
    let server = seized_server::InProcess::new(tmp.path()).unwrap();
    let s = Server {
        tmp,
        server: std::sync::Arc::new(server),
    };
    let b = s.person(boss, json!("None"));
    assert_eq!(b.identity()["step"], "Ready");
    assert_eq!(b.organizations()[0]["main_administrator"], true);
}

#[test]
fn an_older_database_keeps_what_its_members_could_do() {
    let tmp = tempfile::tempdir().unwrap();
    let c = rusqlite::Connection::open(tmp.path().join("server.db")).unwrap();
    c.execute_batch(
        "CREATE TABLE organizations (id TEXT PRIMARY KEY, name TEXT NOT NULL);
         CREATE TABLE accounts (id TEXT PRIMARY KEY, organization TEXT NOT NULL,
             email TEXT NOT NULL, name TEXT NOT NULL, role TEXT NOT NULL,
             UNIQUE (organization, email));
         CREATE TABLE tokens (hash TEXT PRIMARY KEY, account TEXT NOT NULL, expires INTEGER);
         CREATE TABLE teams (id TEXT PRIMARY KEY, organization TEXT NOT NULL, name TEXT NOT NULL);
         CREATE TABLE portal_access (account TEXT PRIMARY KEY, portal INTEGER NOT NULL,
             requests INTEGER NOT NULL);
         INSERT INTO organizations VALUES ('o', 'Plant');
         INSERT INTO accounts VALUES ('d', 'o', 'd@example.com', 'Dana', 'Designer');
         INSERT INTO accounts VALUES ('a', 'o', 'a@example.com', 'Ada', 'Admin');
         INSERT INTO portal_access VALUES ('d', 1, 0);",
    )
    .unwrap();
    drop(c);
    let server = seized_server::InProcess::new(tmp.path()).unwrap();
    drop(server);
    // Opened twice, as after a restart.
    drop(seized_server::InProcess::new(tmp.path()).unwrap());
    let c = rusqlite::Connection::open(tmp.path().join("server.db")).unwrap();
    let roles = |a: &str| -> Vec<String> {
        c.prepare("SELECT product || ':' || role FROM account_roles WHERE account = ?1 ORDER BY 1")
            .unwrap()
            .query_map([a], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let d = roles("d");
    assert!(d.contains(&"DataManagement:Designer".to_string()), "{d:?}");
    assert!(d.contains(&"Portal:User".to_string()), "{d:?}");
    assert!(!d.iter().any(|r| r.starts_with("PartRequests")), "{d:?}");
    assert!(!d.iter().any(|r| r.starts_with("Worker")), "{d:?}");
    let a = roles("a");
    assert!(a.contains(&"UserManagement:Manage".to_string()), "{a:?}");
    assert!(a.contains(&"Worker:User".to_string()), "{a:?}");
    let (kind, main): (String, String) = c
        .query_row("SELECT kind, main_admin FROM organizations", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((kind.as_str(), main.as_str()), ("company", "a"));
}

#[cfg(unix)]
#[test]
fn only_the_servers_user_reads_the_database() {
    use std::os::unix::fs::PermissionsExt;
    let s = Server::open();
    let file = std::fs::metadata(s.dir().join("server.db")).unwrap();
    assert_eq!(file.permissions().mode() & 0o777, 0o600);
}
