//! What a review of the accounts found (T14.30): each test does what an attacker would.

mod people;

use people::{Browser, PASSWORD, Server, id};
use seized_core::cloud::API;
use seized_server::Options;
use serde_json::{Value, json};

/// Asks with token or sign-in `secret`, as a program does: the status and the answer.
fn bearer(s: &Server, secret: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
    let bearer = format!("Bearer {secret}");
    let headers = [
        ("authorization", bearer.as_str()),
        ("content-type", "application/json"),
    ];
    let bytes = if body.is_null() {
        Vec::new()
    } else {
        body.to_string().into_bytes()
    };
    let a = s
        .server
        .browse(method, &format!("{API}{path}"), &headers, bytes)
        .unwrap();
    let text = String::from_utf8(a.body).unwrap();
    (
        a.status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

/// `b` posts `body` through a reverse proxy that says it comes from `address`.
fn post_from(b: &Browser, address: &str, path: &str, body: &Value) -> (u16, Value) {
    let headers = [
        ("content-type", "application/json"),
        ("seized-page", "1"),
        ("x-forwarded-for", address),
    ];
    let a = b.send(
        "POST",
        &format!("{API}{path}"),
        &headers,
        body.to_string().into_bytes(),
    );
    let answer = serde_json::from_slice(&a.body).unwrap_or(Value::Null);
    (a.status, answer)
}

fn unproved(s: &Server) {
    s.db()
        .execute("UPDATE sessions SET proved = 0", [])
        .unwrap();
}

/// A member without a sign-in, added by `boss`: the id.
fn machine(boss: &Browser, email: &str) -> String {
    id(&boss.ok(
        "POST",
        "/accounts",
        json!({"email": email, "name": "M", "role": "Admin"}),
    ))
}

fn free(name: &str) -> Value {
    json!({"Free": {"name": name}})
}

#[test]
fn a_sign_in_makes_no_token_without_a_proof_and_a_name() {
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    unproved(&s);
    let me = boss.organizations()[0]["account"].clone();
    let me = me.as_str().unwrap();
    let endless = json!({"expires": null});
    for path in ["/tokens".to_string(), format!("/accounts/{me}/tokens")] {
        let (status, _) = boss.call("POST", &path, endless.clone());
        assert!((400..500).contains(&status), "{path}: {status}");
    }
    // For a machine it takes a proof, and shows among its tokens, where it can be deleted.
    let robot = machine(&boss, "robot@example.com");
    let path = format!("/accounts/{robot}/tokens");
    boss.refused(403, "POST", &path, endless.clone());
    boss.prove();
    let token = boss.ok("POST", &path, endless.clone())["secret"].clone();
    let token = token.as_str().unwrap();
    // One it makes itself is seen as well.
    let (status, child) = bearer(&s, token, "POST", &path, endless);
    assert_eq!(status, 201);
    let child = child["secret"].as_str().unwrap();
    let list = boss.get(&path);
    assert_eq!(list.as_array().unwrap().len(), 2);
    for t in list.as_array().unwrap() {
        boss.ok("DELETE", &format!("{path}/{}", id(t)), Value::Null);
    }
    for t in [token, child] {
        assert_eq!(bearer(&s, t, "GET", "/me", Value::Null).0, 401);
    }
}

#[test]
fn a_program_lets_in_no_other_and_a_person_proves_themselves_first() {
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let start = || {
        let d = s
            .browser()
            .ok("POST", "/identity/devices", json!({"name": "Desktop"}));
        (
            format!("/identity/devices/{}", d["code"].as_str().unwrap()),
            json!({"secret": d["secret"]}),
        )
    };
    let (path, poll) = start();
    unproved(&s);
    let why = ada.refused(403, "POST", &path, Value::Null);
    assert!(why.contains("Confirm your sign-in"), "{why}");
    ada.prove();
    ada.ok("POST", &path, Value::Null);
    let program = s.browser().ok("POST", "/identity/devices/poll", poll);
    let program = program["secret"].as_str().unwrap();
    // Else it stays signed in for as long as it likes.
    let (path, _) = start();
    let proof = json!({"password": PASSWORD, "code": ""});
    assert_eq!(bearer(&s, program, "POST", "/identity/prove", proof).0, 204);
    let (status, why) = bearer(&s, program, "POST", &path, Value::Null);
    assert_eq!(status, 403, "{why}");
}

#[test]
fn tokens_made_for_a_member_end_when_the_person_comes() {
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    boss.prove();
    let ada = machine(&boss, "ada@example.com");
    let token = boss.ok(
        "POST",
        &format!("/accounts/{ada}/tokens"),
        json!({"expires": null}),
    )["secret"]
        .clone();
    let token = token.as_str().unwrap();
    assert_eq!(bearer(&s, token, "GET", "/me", Value::Null).0, 200);
    s.person("ada@example.com", json!("None"));
    assert_eq!(bearer(&s, token, "GET", "/me", Value::Null).0, 401);
    // The boss of an organization anybody can make puts nobody into it unasked.
    let eve = s.person("eve@example.com", free("Plant GmbH"));
    let new = json!({"email": "ben@example.com", "name": "Ben", "role": "Admin"});
    let why = eve.refused(403, "POST", "/accounts", new);
    assert!(why.contains("company organizations"), "{why}");
}

#[test]
fn a_free_organization_runs_no_workers_and_mails_no_strangers() {
    let s = Server::open();
    let eve = s.person("eve@example.com", free("Garage"));
    let me = eve.organizations()[0]["account"].clone();
    // Not even with the role, which its administrator can give.
    eve.ok(
        "POST",
        "/members/roles",
        json!({"members": [me], "roles": {"Worker": "User"}}),
    );
    let worker = json!({"alias": "w", "slots": 1, "definitions": []});
    let why = eve.refused(403, "POST", "/jobs/workers", worker);
    assert!(why.contains("company organizations"), "{why}");
    let mail = json!({"indexes": [0], "to": "ceo@example.org"});
    let why = eve.refused(403, "POST", "/orders/x/comments/mail", mail);
    assert!(why.contains("company organizations"), "{why}");
}

#[test]
fn a_free_organization_has_so_much_storage() {
    let s = Server::with(Options {
        open: true,
        free_storage: 100,
        ..Options::default()
    });
    let eve = s.person("eve@example.com", free("Garage"));
    let folder = id(&eve.ok("POST", "/folders", json!({"name": "F", "parent": null})));
    let put = |name: &str, size: usize| {
        let path = format!("{API}/folders/{folder}/files/{name}");
        let body = name.as_bytes().repeat(size);
        eve.send("PUT", &path, &[("seized-page", "1")], body).status
    };
    assert_eq!(put("a", 60), 201);
    assert_eq!(put("b", 60), 413);
    assert_eq!(put("c", 40), 201);
    assert_eq!(put("d", 1), 413);
}

#[test]
fn orders_count_as_storage_too() {
    let s = Server::with(Options {
        open: true,
        free_storage: 100_000,
        ..Options::default()
    });
    let eve = s.person("eve@example.com", free("Garage"));
    let source = |size: usize| {
        let column = "x".repeat(size);
        json!({"from": "data", "data": {"columns": [column]}})
    };
    let order = |size: usize| json!({"name": "A", "source": source(size)});
    eve.refused(413, "POST", "/orders", order(100_000));
    let series = json!({"base": "A", "count": 20, "source": source(10_000)});
    eve.refused(413, "POST", "/orders/series", series);
    assert_eq!(eve.get("/orders"), json!([]));
    let first = id(&eve.ok("POST", "/orders", order(60_000)));
    eve.refused(413, "POST", "/orders", order(60_000));
    let update = json!({"source": source(60_000)});
    eve.refused(413, "POST", &format!("/orders/{first}/update"), update);
}

#[cfg(unix)]
#[test]
fn mails_come_from_the_operator_and_a_refused_one_waits() {
    use std::os::unix::fs::PermissionsExt;
    let s = Server::open();
    let out = s.dir().join("out");
    let relay = s.dir().join("relay.sh");
    let script = format!(
        "#!/bin/sh\nt=$(cat)\ncase \"$t\" in *bad@example.com*) exit 1;; esac\necho \"$t\" >> {}\n",
        out.display()
    );
    std::fs::write(&relay, script).unwrap();
    std::fs::set_permissions(&relay, std::fs::Permissions::from_mode(0o755)).unwrap();
    let relay = [relay.display().to_string()];
    let run = || seized_server::relay_mails(s.dir(), &relay, "cloud@example.net").unwrap();
    s.db()
        .execute(
            "INSERT INTO mail_outbox (organization, recipient, subject, created, sender)
             VALUES ('x', 'ada@example.com', 'Hello', ?1, 'ceo@example.org')",
            [people::now()],
        )
        .unwrap();
    let b = s.browser();
    b.ok(
        "POST",
        "/identity/register",
        json!({"email": "bad@example.com"}),
    );
    let (sent, errors) = run();
    assert_eq!((sent, errors.len()), (1, 1));
    let mail = std::fs::read_to_string(&out).unwrap();
    assert!(mail.contains("From: cloud@example.net"), "{mail}");
    assert!(mail.contains("Reply-To: ceo@example.org"), "{mail}");
    // Not again a few seconds later, and never once its code has run out.
    assert_eq!(run(), (0, Vec::new()));
    let age = "UPDATE mail_outbox SET later = 0, created = created - 1000";
    s.db().execute(age, []).unwrap();
    assert_eq!(run(), (0, Vec::new()));
}

#[test]
fn only_the_main_administrator_decides_whose_directory_counts() {
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let eve = s.member(&boss, "eve@example.com");
    let who = id(&boss.member("eve@example.com"));
    boss.ok(
        "POST",
        "/members/roles",
        json!({"members": [who], "roles": {"UserManagement": "Manage"}}),
    );
    let policy = json!({"directory": true, "two_factor": false, "auto_join": false});
    let why = eve.refused(403, "PUT", "/organization/policy", policy);
    assert!(why.contains("main administrator"), "{why}");
    // Locked out all the same, or without a main administrator, the operator helps.
    let shut = "UPDATE organizations SET directory = 'x', tenant = 't',
                policy = '{\"directory\":true,\"two_factor\":false,\"auto_join\":false}'";
    s.db().execute(shut, []).unwrap();
    boss.refused(403, "GET", "/members", Value::Null);
    let run = |c| seized_server::company_command(s.dir(), "Plant", &c);
    run(seized_server::CompanyCommand::Disconnect).unwrap();
    boss.get("/members");
    let hand_over = seized_server::CompanyCommand::HandOver;
    run(hand_over("nobody@example.com".into())).unwrap_err();
    run(hand_over("eve@example.com".into())).unwrap();
    assert_eq!(boss.member("eve@example.com")["main_administrator"], true);
}

#[test]
fn a_code_for_somebodys_account_is_not_guessed() {
    let s = Server::open();
    let email = "ada@example.com";
    s.person(email, free("Garage"));
    let ada = s.browser();
    let mine = ada.ok("POST", "/identity/register", json!({"email": email}))["request"].clone();
    let code = s.code(email);
    assert!(code.len() >= 12, "it opens an account: {code}");
    // Somebody else's tries use up their own request, not hers.
    let eve = s.browser();
    let guess =
        |request: &Value| json!({"request": request, "email": email, "code": "BCDFGHJKLMNP"});
    let theirs = eve.ok("POST", "/identity/register", json!({"email": email}))["request"].clone();
    for _ in 0..6 {
        eve.refused(403, "POST", "/identity/confirm", guess(&theirs));
        eve.refused(403, "POST", "/identity/confirm", guess(&json!("")));
    }
    ada.ok(
        "POST",
        "/identity/confirm",
        json!({"request": mine, "email": email, "code": code}),
    );
}

#[test]
fn somebody_elses_wrong_passwords_lock_nobody_out() {
    let s = Server::open();
    let email = "ada@example.com";
    s.person(email, free("Garage"));
    let (ada, eve) = (s.browser(), s.browser());
    let wrong = json!({"email": email, "password": "not the password"});
    let right = json!({"email": email, "password": PASSWORD});
    for _ in 0..5 {
        assert_eq!(
            post_from(&eve, "203.0.113.7", "/identity/sign-in", &wrong).0,
            401
        );
    }
    // What the client claims itself comes before what the proxy adds.
    let claimed = "198.51.100.1, 203.0.113.7";
    assert_eq!(post_from(&eve, claimed, "/identity/sign-in", &right).0, 429);
    assert_eq!(
        post_from(&ada, "198.51.100.1", "/identity/sign-in", &right).0,
        200
    );
    // Nor with mails to her.
    let ask = json!({"email": email});
    let mut last = 0;
    for _ in 0..6 {
        last = post_from(&eve, "203.0.113.7", "/identity/register", &ask).0;
    }
    assert_eq!(last, 429);
    let hers = post_from(&ada, "198.51.100.1", "/identity/register", &ask);
    assert_eq!(hers.0, 202);
}

#[test]
fn one_client_tries_few_addresses() {
    let s = Server::open();
    let eve = s.browser();
    let ask = |n: usize| {
        let body = json!({"email": format!("p{n}@example.com")});
        // One IPv6 subscriber has a whole network of addresses.
        let from = format!("2001:db8:1:2::{n:x}");
        post_from(&eve, &from, "/identity/register", &body).0
    };
    let answers: Vec<u16> = (0..61).map(ask).collect();
    assert_eq!(answers[..60], [202; 60]);
    assert_eq!(answers[60], 429);
}

#[test]
fn an_invitation_is_not_repeated_without_end() {
    let s = Server::open();
    let eve = s.person("eve@example.com", free("Garage"));
    let ask = json!({"addresses": "ada@example.com"});
    let answers: Vec<u16> = (0..11)
        .map(|_| eve.call("POST", "/members/invite", ask.clone()).0)
        .collect();
    assert_eq!(answers[..10], [200; 10]);
    assert_eq!(answers[10], 429);
    let many: Vec<String> = (0..51).map(|n| format!("p{n}@example.com")).collect();
    let many = json!({"addresses": many.join(";")});
    eve.refused(429, "POST", "/members/invite", many);
}

#[test]
fn nobody_fills_the_disk_without_a_sign_in() {
    let s = Server::open();
    let b = s.browser();
    let long = "a".repeat(20_000) + "@example.com";
    let sign_in = json!({"email": long, "password": "x"});
    b.refused(401, "POST", "/identity/sign-in", sign_in);
    let kept: i64 = s
        .db()
        .query_row("SELECT COUNT(*) FROM attempts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(kept, 0);
    let huge = json!({"email": "a".repeat(100_000), "password": "x"});
    b.refused(413, "POST", "/identity/sign-in", huge);
    // Nor does it work for a ticket that is none: the password is not even looked at.
    let junk = json!({"ticket": "x", "password": "short"});
    let why = b.refused(403, "POST", "/identity/reset", junk);
    assert!(why.contains("Confirm your address"), "{why}");
}

#[test]
fn who_left_gets_no_mail_and_does_not_come_back_alone() {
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
    let member = id(&boss.member("ada@example.com"));
    boss.ok("DELETE", &format!("/members/{member}"), Value::Null);
    ada.sign_in("ada@example.com");
    let numbers = json!({"serial": serial, "customer": "4711"});
    let why = ada.refused(403, "POST", "/organizations/join", numbers);
    assert!(why.contains("by invitation"), "{why}");
    boss.ok(
        "POST",
        "/members/invite",
        json!({"addresses": "ada@example.com"}),
    );
    let secret = s.invitation("ada@example.com");
    let accept = json!({"Secret": secret});
    ada.ok("POST", "/identity/invitations/accept", accept);
}

#[test]
fn the_members_are_for_those_who_work_with_them() {
    let s = Server::open();
    let boss = s.company_of("Plant", "boss@example.com");
    let ada = s.member(&boss, "ada@example.com");
    let who = id(&boss.member("ada@example.com"));
    for path in ["/accounts", "/teams"] {
        ada.refused(403, "GET", path, Value::Null);
        boss.get(path);
    }
    let give = |roles: Value| {
        let body = json!({"members": [who], "roles": roles});
        boss.ok("POST", "/members/roles", body);
    };
    // Managing the members does not open the mails of orders.
    give(json!({"UserManagement": "Manage"}));
    ada.refused(403, "GET", "/mails", Value::Null);
    ada.get("/accounts");
    give(json!({"DataManagement": "Admin"}));
    ada.get("/mails");
}

#[test]
fn another_site_signs_nobody_out() {
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    let path = format!("{API}/identity/sign-out");
    assert_eq!(ada.send("POST", &path, &[], Vec::new()).status, 401);
    ada.identity();
}

#[test]
fn over_https_no_neighbour_plants_a_cookie() {
    let s = Server::with(Options {
        open: true,
        url: "https://cloud.example.com".into(),
        ..Options::default()
    });
    let ada = s.person("ada@example.com", free("Garage"));
    let mut jar = ada.cookies.lock().unwrap();
    let (name, secret) = jar.pop_first().unwrap();
    assert_eq!(name, "__Host-seized-session");
    jar.insert("seized-session".into(), secret);
    drop(jar);
    ada.refused(401, "GET", "/identity", Value::Null);
}

#[test]
fn two_factors_go_only_with_a_code() {
    let s = Server::open();
    let ada = s.person("ada@example.com", free("Garage"));
    ada.enroll();
    // As if signed in through a linked account, which asks for no code.
    s.db()
        .execute("UPDATE sessions SET provider = 'corp'", [])
        .unwrap();
    let why = ada.refused(403, "DELETE", "/identity/native", Value::Null);
    assert!(why.contains("two factors first"), "{why}");
}

#[cfg(unix)]
#[test]
fn an_older_database_is_closed_to_others() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("server.db");
    drop(rusqlite::Connection::open(&db).unwrap());
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
    let _ = seized_server::router(tmp.path()).unwrap();
    let mode = std::fs::metadata(&db).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}
