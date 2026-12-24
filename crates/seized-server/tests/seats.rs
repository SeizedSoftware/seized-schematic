//! The seat server with its clients over loopback sockets (T14.32, ADR-0307).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{Duration, Instant};

use seized_cloud::seats::{Admin, Client, Seat, State, reported};
use seized_core::features::{BASE, HARNESS, PANEL3D};
use seized_core::seats::{
    Access, AccountChange, Administration, BorrowRequest, Caller, ConfirmRequest, Failover, Kind,
    PROTOCOL, PrimaryServer, Principal, Refusal, RequestFile, Role,
};
use seized_server::seats::{self, Directory, Options, Running};
use seized_store::os_directory::Entry;

const DAY: i64 = 86_400;

/// A directory in which Ann is in the panel team.
struct Plant;

impl Directory for Plant {
    fn groups_of(&self, user: &str) -> Result<Vec<String>, String> {
        Ok(match user {
            "PLANT\\ann" => vec!["PLANT\\Panels".into()],
            _ => Vec::new(),
        })
    }
    fn members_of(&self, group: &str) -> Result<Vec<String>, String> {
        Ok(match group {
            "Panels" => vec!["PLANT\\ann".into()],
            _ => Vec::new(),
        })
    }
    fn entries(&self, _: &str) -> Result<Vec<Entry>, String> {
        Ok(vec![Entry {
            group: true,
            name: "PLANT\\Panels".into(),
            description: "Panel builders".into(),
        }])
    }
    fn domain(&self) -> Option<String> {
        Some("PLANT".into())
    }
}

/// The time all servers of a test go by.
#[derive(Clone)]
struct Time(Arc<AtomicI64>);

impl Time {
    fn new() -> Time {
        Time(Arc::new(AtomicI64::new(1_800_000_000)))
    }
    fn now(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }
    fn pass(&self, seconds: i64) {
        self.0.fetch_add(seconds, Ordering::SeqCst);
    }
    fn options(&self, addr: &str) -> Options {
        let t = self.clone();
        Options {
            addr: addr.into(),
            pair_addr: "127.0.0.1:0".into(),
            clock: Arc::new(move || t.now()),
            directory: Arc::new(Plant),
            rhythm: Duration::from_millis(40),
            ..Default::default()
        }
    }
}

struct Server {
    tmp: tempfile::TempDir,
    password: String,
    time: Time,
    running: Option<Running>,
    addr: String,
}

impl Server {
    fn new(role: Role, time: &Time) -> Server {
        let tmp = tempfile::tempdir().unwrap();
        let password = seats::init(tmp.path(), role).unwrap();
        let mut s = Server {
            tmp,
            password,
            time: time.clone(),
            running: None,
            addr: "127.0.0.1:0".into(),
        };
        s.start();
        s
    }
    fn start(&mut self) {
        let r = seats::start(self.tmp.path(), self.time.options(&self.addr)).unwrap();
        self.addr = r.addr.to_string();
        self.running = Some(r);
    }
    fn stop(&mut self) {
        self.running = None;
    }
    fn dir(&self) -> &Path {
        self.tmp.path()
    }
    fn client(&self) -> Client {
        Client::new(&self.addr).unwrap()
    }
    fn admin(&self) -> Admin {
        self.client().sign_in(&self.password).unwrap()
    }
    /// Changes the configuration and publishes it.
    fn set(&self, f: impl FnOnce(&mut seized_core::seats::Configuration)) {
        let a = self.admin();
        let mut c = a.administration().unwrap().configuration;
        f(&mut c);
        a.apply(&c).unwrap();
        a.publish().unwrap();
    }
    fn seat(&self, user: &str) -> Result<Seat, seized_cloud::seats::Error> {
        Seat::start(&self.addr, "", caller(user), 0)
    }
}

fn caller(user: &str) -> Caller {
    Caller {
        protocol: PROTOCOL,
        version: "1.0".into(),
        user: user.into(),
        computer: format!("PC-{user}"),
        password: None,
    }
}

fn until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !f() {
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn users(s: &Server) -> Vec<String> {
    let mut all: Vec<String> = s
        .admin()
        .overview()
        .unwrap()
        .sessions
        .unwrap()
        .into_iter()
        .map(|s| s.user)
        .collect();
    all.sort();
    all
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_the_last_of_more_programs_than_seats_is_refused_until_one_is_lost_or_ends() {
    // SYS-022 AC, SYS-023 AC, SYS-027 AC; names in every script (SYS-009).
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    s.set(|c| {
        c.modules.insert(BASE.into(), Some(2));
    });
    let ivan = s.seat("Иван").unwrap();
    let zhang = s.seat("张伟").unwrap();
    assert_eq!(users(&s), ["Иван", "张伟"]);
    let e = s.seat("cem").err().unwrap();
    assert_eq!(e.why, Some(Refusal::NotAvailable));
    // One ends in order: the seat is free at once.
    drop(ivan);
    assert_eq!(users(&s), ["张伟"]);
    let cem = s.seat("cem").unwrap();
    // One is lost: free after the monitoring interval.
    std::mem::forget(zhang);
    time.pass(181);
    until("the lost seat is given back", || users(&s).is_empty());
    s.seat("dana").unwrap();
    drop(cem);
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_a_program_goes_on_after_a_restart_of_the_server_and_occupies_what_it_had() {
    let time = Time::new();
    let mut s = Server::new(Role::Primary, &time);
    s.set(|c| {
        c.modules.insert(PANEL3D.into(), Some(1));
    });
    let ann = s.seat("ann").unwrap();
    let ben = s.seat("ben").unwrap();
    ann.occupy(PANEL3D).unwrap();
    assert_eq!(
        ben.occupy(PANEL3D).unwrap_err().why,
        Some(Refusal::NotAvailable)
    );
    s.stop();
    assert!(ann.occupy(HARNESS).unwrap_err().unreachable);
    assert_eq!(ann.state(), State::Held, "a short break is none");
    s.start();
    // The next thing it needs brings the session back, with the panel module.
    ann.occupy(HARNESS).unwrap();
    let seen = s.admin().overview().unwrap();
    let row = |m: &str| seen.rows.iter().find(|r| r.module == m).unwrap();
    assert_eq!(row(PANEL3D).holders, ["ann (PC-ann)"]);
    assert_eq!(row(HARNESS).counts.used, 1);
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_a_member_of_the_group_starts_and_others_do_not() {
    // SYS-021 AC, with the groups the server looks up itself.
    let time = Time::new();
    let mut s = Server::new(Role::Primary, &time);
    let rights = |c: &mut seized_core::seats::Configuration| {
        c.rights = true;
        c.bundles[0].access[0].may_use = false;
        let b = c.add("Panel team", Kind::Static).unwrap();
        c.set_count(b, BASE, 5).unwrap();
        c.bundles[1].access = vec![Access::new(Principal::Group("Panels".into()))];
    };
    s.set(rights);
    let offered = |s: &Server, user: &str| -> Vec<String> {
        let c = s.client().choices(&caller(user)).unwrap();
        c.into_iter().map(|c| c.name).collect()
    };
    assert_eq!(offered(&s, "PLANT\\ann"), ["Panel team"]);
    assert_eq!(offered(&s, "PLANT\\ben"), Vec::<String>::new());
    let e = Seat::start(&s.addr, "", caller("PLANT\\ben"), 1)
        .err()
        .unwrap();
    assert_eq!(e.why, Some(Refusal::NotPermitted));
    Seat::start(&s.addr, "", caller("PLANT\\ann"), 1).unwrap();
    // The same with the members as they were when the service started.
    s.set(|c| c.follow_groups = false);
    s.stop();
    s.start();
    assert_eq!(offered(&s, "PLANT\\ann"), ["Panel team"]);
    assert_eq!(offered(&s, "PLANT\\ben"), Vec::<String>::new());
    let found = s.admin().directory("pan").unwrap();
    assert_eq!(found[0].principal, Principal::Group("PLANT\\Panels".into()));
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_somebody_the_directory_does_not_know_needs_the_servers_password() {
    // SYS-021: "users from outside the domain need credentials accepted by the server".
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    s.set(|c| c.cross_domain = false);
    let a = s.admin();
    let account = |password: Option<&str>| AccountChange {
        name: "OTHER\\guest".into(),
        password: password.map(String::from),
    };
    let e = s.client().choices(&caller("OTHER\\guest")).unwrap();
    assert_eq!(e[0].refused, Some(Refusal::OtherDomain));
    assert!(a.change_account(&account(Some("short"))).is_err());
    a.change_account(&account(Some("a long password"))).unwrap();
    let mut c = caller("other\\GUEST");
    let why = |c: &Caller| s.client().choices(c).unwrap_err().why;
    assert_eq!(
        why(&c),
        Some(Refusal::Password),
        "the name alone is not enough"
    );
    c.password = Some("a wrong password".into());
    assert_eq!(why(&c), Some(Refusal::Password));
    c.password = Some("a long password".into());
    assert_eq!(s.client().choices(&c).unwrap()[0].refused, None);
    // A password for a name without an account says nothing about who has one.
    c.user = "nobody".into();
    assert_eq!(why(&c), Some(Refusal::Password));
    a.change_account(&account(None)).unwrap();
    assert_eq!(a.administration().unwrap().accounts, Vec::<String>::new());
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_a_loan_by_files_works_without_a_connection_and_comes_back_online() {
    // SYS-025 AC (the program's part is tested in the program), SYS-024 AC.
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    s.set(|c| {
        c.modules.insert(BASE.into(), Some(1));
        c.bundles[0].limits.days = Some(5);
    });
    let request = RequestFile {
        seat_request: seized_core::seats::FORMAT,
        number: "0123456789abcdef0123456789abcdef".into(),
        user: "ann".into(),
        computer: "PC-ann".into(),
        days: 2,
        extend: String::new(),
    };
    let ask = ConfirmRequest {
        request: request.clone(),
        bundle: 0,
        modules: [HARNESS.to_string()].into(),
        days: 2,
        ignore_rights: false,
    };
    let a = s.admin();
    let done = a.confirm(&ask).unwrap();
    assert_eq!(done.number, request.number);
    assert_eq!(done.loan.loan.until, time.now() + 2 * DAY);
    assert_eq!(
        a.confirm(&ask).unwrap_err().why,
        Some(Refusal::BorrowNotPossible),
        "a file lends once"
    );
    assert_eq!(
        s.seat("ben").err().unwrap().why,
        Some(Refusal::NotAvailable)
    );
    s.client().give_back(&done.loan.loan.id).unwrap();
    s.seat("ben").unwrap();
    // Online, with more days than allowed, then extended.
    let mut r = BorrowRequest {
        caller: caller("ann"),
        days: 10,
        ..Default::default()
    };
    let l = s.client().borrow(&r).unwrap();
    assert_eq!(l.loan.until, time.now() + 5 * DAY);
    time.pass(DAY);
    r.extend = l.loan.id.clone();
    let l = s.client().borrow(&r).unwrap();
    assert_eq!(l.loan.until, time.now() + 5 * DAY);
    // Loans outlive a restart, and end by themselves.
    let mut s = s;
    s.stop();
    s.start();
    assert_eq!(
        s.seat("ben").err().unwrap().why,
        Some(Refusal::NotAvailable)
    );
    time.pass(5 * DAY);
    s.seat("ben").unwrap();
}

/// A standby server paired with `primary`, both switched on.
fn paired(primary: &Server, time: &Time) -> Server {
    let standby = Server::new(Role::Standby, time);
    let code = primary.admin().administration().unwrap().pairing_code;
    let to = PrimaryServer {
        address: primary.addr.clone(),
        code,
    };
    standby.admin().set_primary(&to).unwrap();
    let at = standby
        .running
        .as_ref()
        .unwrap()
        .pair_addr
        .unwrap()
        .to_string();
    assert!(primary.admin().test(&at).is_ok());
    assert!(standby.admin().test(&primary.addr).is_ok());
    primary.set(|c| {
        c.failover = Failover::On;
        c.standby = at;
    });
    let connected = |s: &Server| s.admin().administration().unwrap().pairing.connected;
    until("the servers find each other", || {
        connected(primary) && connected(&standby)
    });
    standby
}

fn pairing(s: &Server) -> seized_core::seats::Pairing {
    s.admin().administration().unwrap().pairing
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_programs_move_to_the_standby_server_which_stops_after_seven_days() {
    // SYS-028 AC.
    let time = Time::new();
    let mut primary = Server::new(Role::Primary, &time);
    primary.set(|c| {
        c.modules.insert(BASE.into(), Some(2));
        // The programs ask every seven seconds; here they are asked to go on by what they need.
        c.silence = 30;
    });
    let standby = paired(&primary, &time);
    let ann = primary.seat("ann").unwrap();
    until("the seat knows the standby server", || {
        // Told at the start, once the servers have spoken.
        !ann.servers().1.is_empty()
    });
    let lent = primary
        .client()
        .borrow(&BorrowRequest {
            caller: caller("ben"),
            days: 20,
            ..Default::default()
        })
        .unwrap();
    // While the primary server is there, the standby server gives out nothing.
    assert_eq!(
        standby.seat("cem").err().unwrap().why,
        Some(Refusal::Standby)
    );
    // It has heard of both seats before the primary server stops.
    std::thread::sleep(Duration::from_millis(200));
    primary.stop();
    until("the standby server takes over", || {
        ann.occupy(HARNESS).is_ok()
    });
    assert_eq!(ann.servers().0, format!("http://{}", standby.addr));
    assert!(standby.admin().overview().unwrap().serving);
    // It counts what the primary server had lent.
    assert_eq!(
        standby.seat("cem").err().unwrap().why,
        Some(Refusal::NotAvailable)
    );
    // A new program finds it by the kept address.
    assert!(Seat::start(&primary.addr, &standby.addr, caller("ann"), 0).is_ok());
    // A loan comes back here.
    standby.client().give_back(&lent.loan.id).unwrap();
    let dana = standby
        .client()
        .borrow(&BorrowRequest {
            caller: caller("dana"),
            days: 3,
            ..Default::default()
        })
        .unwrap();
    // After seven days it stops.
    time.pass(7 * DAY - 1);
    assert!(standby.client().choices(&caller("ann")).is_ok());
    time.pass(1);
    assert_eq!(
        standby.client().choices(&caller("ann")).unwrap_err().why,
        Some(Refusal::Standby)
    );
    // The primary server returns: it learns of the loans, and the standby server is locked for
    // having served more than a day.
    primary.start();
    until("the primary server is back", || {
        pairing(&standby).serving_since.is_none()
    });
    assert!(pairing(&standby).locked_until.is_some());
    until("the loans of the time between are known", || {
        let l = primary.admin().overview().unwrap().loans.unwrap();
        // Dana's has ended meanwhile, and Ben's came back.
        !l.iter()
            .any(|l| l.id == lent.loan.id || l.id == dana.loan.id)
    });
    let ann2 = primary.seat("ann").unwrap();
    primary.stop();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(
        standby.seat("cem").err().unwrap().why,
        Some(Refusal::Standby),
        "locked"
    );
    // Unlocked and told anew, it may stand in again.
    primary.start();
    time.pass(DAY);
    until("the lock ends", || {
        let p = pairing(&standby);
        p.locked_until.is_none() && p.valid_until.is_some_and(|v| v > time.now() + 29 * DAY)
    });
    primary.stop();
    until("it stands in again", || standby.seat("cem").is_ok());
    drop(ann2);
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_a_loan_made_at_the_standby_server_is_the_primary_servers_too() {
    let time = Time::new();
    let mut primary = Server::new(Role::Primary, &time);
    let standby = paired(&primary, &time);
    // The standby server has limits of its own for borrowing.
    let a = standby.admin();
    let mut c = a.administration().unwrap().configuration;
    c.max_borrow_days = 2;
    a.apply(&c).unwrap();
    a.publish().unwrap();
    primary.stop();
    until("the standby server takes over", || {
        standby.client().choices(&caller("ann")).is_ok()
    });
    let l = standby
        .client()
        .borrow(&BorrowRequest {
            caller: caller("ann"),
            days: 9,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(l.loan.until, time.now() + 2 * DAY);
    primary.start();
    until("the loan is known", || {
        let l = primary.admin().overview().unwrap().loans.unwrap();
        l.iter().any(|l| l.user == "ann")
    });
    primary.client().give_back(&l.loan.id).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(primary.admin().overview().unwrap().loans, Some(Vec::new()));
    assert!(
        pairing(&standby).locked_until.is_none(),
        "it served minutes"
    );
    // Switched off, the standby server stays idle.
    primary.set(|c| c.failover = Failover::Off);
    std::thread::sleep(Duration::from_millis(300));
    primary.stop();
    std::thread::sleep(Duration::from_millis(400));
    assert!(standby.client().choices(&caller("ann")).is_err());
    primary.start();
    // Signed out, the old pairing code opens nothing.
    let a = primary.admin();
    let before = a.administration().unwrap();
    a.sign_out_standby().unwrap();
    let after = a.administration().unwrap();
    assert_ne!(before.pairing_code, after.pairing_code);
    assert_eq!(after.configuration.standby, "");
    assert!(a.test(&before.configuration.standby).is_err());
}

fn raw(method: &str, url: &str, secret: &str, body: &str) -> (u16, String) {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let r = ureq::http::Request::builder()
        .method(method)
        .uri(url)
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {secret}"))
        .body(body.to_string())
        .unwrap();
    let mut a = agent.run(r).unwrap();
    (a.status().as_u16(), a.body_mut().read_to_string().unwrap())
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_every_route_of_the_administrator_and_of_the_pair_asks_who_it_is() {
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    let standby = Server::new(Role::Standby, &time);
    let seat = s.seat("ann").unwrap();
    // The routes as the source names them, so that a new one is tried too.
    let source = include_str!("../src/seats.rs");
    let from = source.find("let administration = Router::new()").unwrap();
    let to = from + source[from..].find(".route_layer(").unwrap();
    let routes: Vec<(&str, &str)> = source[from..to]
        .split(".route(\"")
        .skip(1)
        .map(|r| {
            let (path, rest) = r.split_once("\", ").unwrap();
            (path, rest.split_once('(').unwrap().0)
        })
        .collect();
    assert!(routes.len() >= 13, "{routes:?}");
    for (path, method) in routes {
        let url = format!("http://{}/seats/v1/admin{path}", s.addr);
        for secret in ["", "wrong"] {
            let (status, _) = raw(&method.to_uppercase(), &url, secret, "null");
            assert_eq!(status, 401, "{method} {path}");
        }
    }
    let pair = standby.running.as_ref().unwrap().pair_addr.unwrap();
    let tell = r#"{"protocol":1,"version":"","replica":null,"taken":[]}"#;
    for (path, body) in [("tell", tell), ("leave", "null"), ("test", "null")] {
        // Without a pairing code nobody belongs to it, whatever they show.
        for secret in ["", "wrong"] {
            let (status, _) = raw(
                "POST",
                &format!("http://{pair}/pair/v1/{path}"),
                secret,
                body,
            );
            assert_eq!(status, 401, "{path}");
        }
    }
    // The monitor shows no names and never a session's secret.
    let open = s.client().overview("").unwrap();
    assert_eq!((open.sessions, open.loans), (None, None));
    assert_eq!(open.computers, 1);
    assert!(open.rows.iter().all(|r| r.holders.is_empty()));
    let all = s.admin().overview().unwrap();
    assert!(all.sessions.unwrap().iter().all(|s| s.id.is_empty()));
    // A session's secret opens nothing of the administrator's.
    drop(seat);
    let a: Administration = s.admin().administration().unwrap();
    assert_eq!(a.role, Role::Primary);
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_guessing_passwords_is_slowed_down_and_a_new_password_signs_others_out() {
    // SYS-026 AC: with the new password set, the old one opens nothing.
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    let (a, b) = (s.admin(), s.admin());
    assert!(a.change_password("wrong", "another password").is_err());
    assert!(a.change_password(&s.password, "short").is_err());
    a.change_password(&s.password, "another password").unwrap();
    assert!(a.administration().is_ok());
    assert!(b.administration().is_err(), "signed out");
    assert!(s.client().sign_in(&s.password).is_err());
    a.sign_out();
    assert!(a.administration().is_err());
    // One wrong one came above.
    for _ in 0..4 {
        assert_eq!(
            s.client().sign_in("guess").err().unwrap().why,
            Some(Refusal::Password)
        );
    }
    let e = s.client().sign_in("another password").err().unwrap();
    assert!(e.text.contains("later"), "{e}");
    time.pass(60);
    let c = s.client().sign_in("another password").unwrap();
    // A sign-in ends after eight hours.
    time.pass(8 * 3600);
    assert!(c.administration().is_err());
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_changes_wait_for_the_update_of_the_service_and_wrong_ones_are_refused() {
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    let a = s.admin();
    let mut c = a.administration().unwrap().configuration;
    c.add("Electrical", Kind::Variable).unwrap();
    a.apply(&c).unwrap();
    let offered = || s.client().choices(&caller("ann")).unwrap().len();
    assert!(a.administration().unwrap().unpublished);
    assert_eq!(offered(), 1);
    a.publish().unwrap();
    assert!(!a.administration().unwrap().unpublished);
    assert_eq!(offered(), 2);
    c.bundles.remove(0);
    assert!(a.apply(&c).is_err());
    let mut c = a.administration().unwrap().configuration;
    c.standby = "standby.example:8661".into();
    let e = a.apply(&c).unwrap_err();
    assert!(e.text.contains("https"), "{e}");
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_people_ask_for_modules_and_the_administrator_sees_it() {
    // CLD-015 as amended by D3.
    let time = Time::new();
    let s = Server::new(Role::Primary, &time);
    let some: BTreeSet<String> = [PANEL3D.to_string(), HARNESS.to_string()].into();
    s.client().ask_for(&caller("ann"), &some).unwrap();
    s.client().ask_for(&caller("ann"), &some).unwrap();
    let odd: BTreeSet<String> = ["<script>".to_string()].into();
    assert!(s.client().ask_for(&caller("ann"), &odd).is_err());
    let a = s.admin();
    let r = a.administration().unwrap().requests;
    assert_eq!((r.len(), &r[0].modules), (1, &some));
    a.request_done(&r[0].id).unwrap();
    assert_eq!(a.administration().unwrap().requests, []);
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_the_reporting_service_answers_apart_from_the_seat_server() {
    // SYS-022, SYS-029 and SYS-031: the log over the third port.
    let time = Time::new();
    let mut s = Server::new(Role::Primary, &time);
    drop(s.seat("ann").unwrap());
    let reports = seats::start_reports(s.dir(), time.options("127.0.0.1:0")).unwrap();
    let at = reports.addr.to_string();
    let read = |password: &str| -> Result<Vec<seized_core::seats::Record>, String> {
        Ok(reported(&at, password, time.now() - 60, time.now())?.records)
    };
    s.stop();
    let all = read(&s.password).unwrap();
    let users = all.iter().filter(|r| r.event.user == "ann").count();
    assert_eq!(users, 2, "in and out");
    assert!(read("wrong").is_err());
    let (status, _) = raw(
        "POST",
        &format!("http://{at}/reports/v1/log"),
        "x",
        r#"{"from":0,"to":1}"#,
    );
    assert_eq!(status, 401);
    s.start();
    s.set(|c| c.reporting = false);
    assert!(read(&s.password).unwrap_err().contains("switched off"));
    // It ends without the seat server noticing.
    drop(reports);
    s.seat("ann").unwrap();
}

#[test]
#[ignore = "needs loopback sockets"]
fn over_loopback_one_server_at_a_time_has_a_data_directory_and_no_older_one_reads_a_newer_state() {
    // SYS-030.
    let time = Time::new();
    let mut s = Server::new(Role::Primary, &time);
    assert!(seats::start(s.dir(), time.options("127.0.0.1:0")).is_err());
    assert!(seats::reset_password(s.dir()).is_err());
    assert!(seats::init(s.dir(), Role::Primary).is_err());
    s.stop();
    let password = seats::reset_password(s.dir()).unwrap();
    assert_ne!(password, s.password);
    seats::upgrade(s.dir()).unwrap();
    s.password = password;
    s.start();
    s.admin();
    // A program of another version is told so.
    let mut c = caller("ann");
    c.protocol = PROTOCOL + 1;
    assert_eq!(
        s.client().choices(&c).unwrap_err().why,
        Some(Refusal::Version)
    );
    s.stop();
    let file = s.dir().join("seats.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replacen("\"format\": 1", "\"format\": 2", 1)).unwrap();
    let e = seats::upgrade(s.dir()).unwrap_err();
    assert!(e.contains("newer"), "{e}");
}
