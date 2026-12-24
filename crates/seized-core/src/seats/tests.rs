use super::*;
use crate::features::{FLUID, HARNESS, PANEL3D};

fn person(user: &str) -> Person {
    Person {
        user: user.into(),
        computer: format!("PC-{user}"),
        ..Default::default()
    }
}

fn start(s: &mut Seats, user: &str, bundle: u32, now: i64) -> Result<(), Refusal> {
    s.start(user, &person(user), "1.0", bundle, &BTreeSet::new(), now)
}

/// Two of the 3D panel, `n` programs.
fn limited(n: u32) -> Configuration {
    let mut c = Configuration::default();
    c.modules.insert(BASE.into(), Some(n));
    c.modules.insert(PANEL3D.into(), Some(2));
    c
}

#[test]
fn a_static_bundle_uses_modules_up_and_a_variable_one_does_not() {
    // SYS-019 AC.
    let mut c = limited(10);
    c.modules.insert(PANEL3D.into(), Some(1));
    let first = c.add("Panels", Kind::Static).unwrap();
    c.set_count(first, PANEL3D, 1).unwrap();
    assert_eq!(c.pool(PANEL3D), Some(0));
    let second = c.add("More panels", Kind::Static).unwrap();
    assert!(c.set_count(second, PANEL3D, 1).is_err());
    let free = c.add("Sometimes panels", Kind::Variable).unwrap();
    c.set_count(free, PANEL3D, 1).unwrap();
    // The variable bundle cannot become static with it.
    assert!(c.set_kind(free, Kind::Static).is_err());
    assert_eq!(c.bundle(free).unwrap().kind, Kind::Variable);
    // Zero takes a module out.
    c.set_count(first, PANEL3D, 0).unwrap();
    assert_eq!(c.pool(PANEL3D), Some(1));
    // The default bundle is fixed.
    assert!(c.set_count(DEFAULT_BUNDLE, PANEL3D, 1).is_err());
    assert_eq!(c.check(), Ok(()));
}

#[test]
fn exported_bundles_come_back_as_they_were() {
    // SYS-020 AC.
    let mut c = limited(5);
    let a = c.add("Electrical", Kind::Static).unwrap();
    c.set_count(a, BASE, 3).unwrap();
    let b = c.copy(a, "Panels", Kind::Variable).unwrap();
    c.set_count(b, PANEL3D, 1).unwrap();
    let before = c.bundles.clone();
    let file = c.export_bundles();
    c.bundles.truncate(1);
    assert_eq!(c.import_bundles(&file), Ok(2));
    assert_eq!(c.bundles, before);
    // An unknown module stays, and the bundle's status says so.
    let odd = file.replace(PANEL3D, "from_the_future");
    c.import_bundles(&odd).unwrap();
    assert_eq!(c.bundles.len(), 3, "the same names are replaced");
    let status = |c: &Configuration, id| c.status(c.bundle(id).unwrap());
    assert_eq!(status(&c, b), Status::Error, "all or nothing");
    c.remove_missing(b);
    assert_eq!(status(&c, b), Status::Ok);
    c.modules.insert("from_the_future".into(), Some(0));
    c.bundles[1].modules.insert("from_the_future".into(), 1);
    assert_eq!(status(&c, a), Status::Warning, "starts without it");
    c.set_count(a, BASE, 0).unwrap();
    assert_eq!(status(&c, a), Status::Error);
    assert!(c.import_bundles("{}").is_err());
}

#[test]
fn a_new_releases_modules_are_added_to_a_bundle() {
    let mut c = limited(5);
    let b = c.add("All", Kind::Static).unwrap();
    c.add_new_modules(b);
    let held = &c.bundle(b).unwrap().modules;
    assert_eq!(held.len(), features::modules().count());
    // The last panel goes, so a second bundle gets none.
    c.set_count(b, PANEL3D, 2).unwrap();
    let second = c.add("Rest", Kind::Static).unwrap();
    c.add_new_modules(second);
    assert!(!c.bundle(second).unwrap().modules.contains_key(PANEL3D));
}

#[test]
fn the_last_of_more_programs_than_seats_is_refused_and_a_lost_one_frees_its_seat() {
    // SYS-022 AC.
    let mut s = Seats::new(limited(2), Vec::new());
    start(&mut s, "ann", 0, 100).unwrap();
    start(&mut s, "ben", 0, 100).unwrap();
    assert_eq!(start(&mut s, "cem", 0, 100), Err(Refusal::NotAvailable));
    // Another program at the same seat takes none.
    s.start("ann2", &person("ann"), "1.0", 0, &BTreeSet::new(), 101)
        .unwrap();
    let changing: Vec<bool> = s.take_events().iter().map(|e| e.changing).collect();
    assert_eq!(changing, [true, true, false, false]);
    // Ann goes on, Ben's computer crashes.
    s.beat("ann", 250).unwrap();
    s.beat("ann2", 250).unwrap();
    s.tidy(281);
    assert_eq!(s.beat("ben", 282), Err(Refusal::NoSeat));
    let e = s.take_events().pop().unwrap();
    assert_eq!((e.action, e.time, e.logged), (Action::Released, 100, 281));
    start(&mut s, "cem", 0, 282).unwrap();
}

#[test]
fn a_static_seat_takes_a_module_when_it_is_needed() {
    let mut s = Seats::new(limited(10), Vec::new());
    for u in ["ann", "ben", "cem"] {
        start(&mut s, u, 0, 0).unwrap();
    }
    s.occupy("ann", PANEL3D, 1).unwrap();
    s.occupy("ann", PANEL3D, 1).unwrap();
    s.occupy("ben", PANEL3D, 1).unwrap();
    assert_eq!(s.occupy("cem", PANEL3D, 1), Err(Refusal::NotAvailable));
    let b = s.configuration.bundles[0].clone();
    let c = s.counts(&b, PANEL3D);
    assert_eq!((c.issued, c.used, c.free), (Some(2), 2, Some(0)));
    s.release("ann", 2);
    s.occupy("cem", PANEL3D, 3).unwrap();
}

#[test]
fn a_variable_bundle_takes_all_its_modules_or_none() {
    let mut c = limited(10);
    let v = c.add("Panels", Kind::Variable).unwrap();
    c.set_count(v, BASE, 1).unwrap();
    c.set_count(v, PANEL3D, 1).unwrap();
    let mut s = Seats::new(c, Vec::new());
    start(&mut s, "ann", v, 0).unwrap();
    // The default bundle draws on the same modules.
    start(&mut s, "ben", 0, 0).unwrap();
    s.occupy("ben", PANEL3D, 0).unwrap();
    assert_eq!(start(&mut s, "cem", v, 0), Err(Refusal::NotAvailable));
    assert!(s.session("cem").is_none());
    let b = s.configuration.bundle(0).unwrap().clone();
    assert_eq!(s.counts(&b, BASE).free, Some(8), "nothing of cem's is held");
}

#[test]
fn a_member_starts_the_custom_bundle_and_nobody_the_default_one() {
    // SYS-021 AC.
    let mut c = limited(10);
    c.rights = true;
    c.bundles[0].access[0].may_use = false;
    c.bundles[0].access[0].may_borrow = false;
    let b = c.add("Panel team", Kind::Static).unwrap();
    c.set_count(b, BASE, 5).unwrap();
    c.bundles[1].access = vec![Access::new(Principal::Group("Panels".into()))];
    let mut s = Seats::new(c, Vec::new());
    let mut ann = person("PLANT\\ann");
    ann.groups = vec!["PLANT\\panels".into()];
    let none = BTreeSet::new();
    assert_eq!(
        s.start("a", &ann, "1", 0, &none, 0),
        Err(Refusal::NotPermitted)
    );
    s.start("a", &ann, "1", b, &none, 0).unwrap();
    assert_eq!(start(&mut s, "ben", b, 0), Err(Refusal::NotPermitted));
    assert_eq!(s.choices(&ann, 0).len(), 1);
    assert_eq!(s.choices(&person("ben"), 0).len(), 0);
    // "Not permitted" wins over "Allowed".
    let list = &mut s.configuration.bundles[1].access;
    list.push(Access {
        principal: Principal::User("ann".into()),
        may_use: false,
        may_borrow: true,
    });
    assert_eq!(
        s.start("b", &ann, "1", b, &none, 0),
        Err(Refusal::NotPermitted)
    );
    // Without rights management nobody asks.
    s.configuration.rights = false;
    start(&mut s, "ben", 0, 0).unwrap();
}

#[test]
fn an_account_of_the_server_is_not_the_directorys_user_of_that_name() {
    let mut c = limited(10);
    c.rights = true;
    c.cross_domain = false;
    c.bundles[0].access = vec![Access::new(Principal::Account("guest".into()))];
    let mut s = Seats::new(c, Vec::new());
    let mut g = person("guest");
    g.foreign = true;
    let none = BTreeSet::new();
    assert_eq!(
        s.start("g", &g, "1", 0, &none, 0),
        Err(Refusal::OtherDomain)
    );
    g.foreign = false;
    assert_eq!(
        s.start("g", &g, "1", 0, &none, 0),
        Err(Refusal::NotPermitted)
    );
    (g.account, g.foreign) = (true, true);
    s.start("g", &g, "1", 0, &none, 0).unwrap();
}

fn ask(id: &str, days: u32) -> Borrowing {
    Borrowing {
        id: id.into(),
        days,
        ..Default::default()
    }
}

#[test]
fn a_loan_is_cut_to_the_longest_period_and_ends_by_itself() {
    // SYS-024 AC.
    let mut c = limited(2);
    c.bundles[0].limits.days = Some(5);
    c.max_borrowing_computers = Some(1);
    let mut s = Seats::new(c, Vec::new());
    let l = s.borrow(&person("ann"), &ask("l", 10), 1000).unwrap();
    assert_eq!(l.until, 1000 + 5 * DAY);
    assert_eq!(
        s.borrow(&person("ben"), &ask("m", 1), 1000),
        Err(Refusal::UserQuota)
    );
    // The seat is taken while it is away.
    start(&mut s, "ben", 0, 1000).unwrap();
    assert_eq!(start(&mut s, "cem", 0, 1000), Err(Refusal::NotAvailable));
    let e = s.extend(&person("ann"), "l", 2, false, 1000 + DAY).unwrap();
    assert_eq!(e.until, 1000 + 3 * DAY, "counted from now");
    s.take_events();
    s.tidy(e.until - 1);
    assert_eq!(s.loans.len(), 1);
    s.tidy(e.until);
    assert_eq!(s.loans.len(), 0);
    let events = s.take_events();
    assert!(events.iter().any(|e| e.action == Action::Returned
        && e.text == "The borrow period expired"
        && e.module == BASE));
}

#[test]
fn borrowing_keeps_to_the_limits_of_modules_and_computers() {
    let mut c = limited(9);
    c.borrow_per_computer = Some(2);
    c.borrow.insert(
        HARNESS.into(),
        Limits {
            number: Some(1),
            days: Some(3),
            per_computer: None,
        },
    );
    let mut s = Seats::new(c, Vec::new());
    let some = |id: &str, m: &[&str]| Borrowing {
        modules: m.iter().map(|m| m.to_string()).collect(),
        ..ask(id, 9)
    };
    // Every loan has the base system, so one more system fits.
    assert_eq!(
        s.borrow(&person("ann"), &some("a", &[FLUID, HARNESS]), 0),
        Err(Refusal::BorrowQuota)
    );
    let l = s.borrow(&person("ann"), &some("a", &[HARNESS]), 0).unwrap();
    assert_eq!(l.until, 3 * DAY);
    assert!(l.modules.contains(BASE));
    assert_eq!(
        s.borrow(&person("ben"), &some("b", &[HARNESS]), 0),
        Err(Refusal::BorrowQuota)
    );
    s.give_back("a", 5).unwrap();
    assert_eq!(s.give_back("a", 5), Err(Refusal::NoSeat));
    s.borrow(&person("ben"), &some("b", &[HARNESS]), 6).unwrap();
    // Rights leave somebody out; the administrator lends all the same.
    s.configuration.rights = true;
    s.configuration.bundles[0].access[0].may_borrow = false;
    let mut a = some("c", &[FLUID]);
    assert_eq!(s.borrow(&person("cem"), &a, 7), Err(Refusal::NotPermitted));
    a.ignore_rights = true;
    s.borrow(&person("cem"), &a, 7).unwrap();
}

#[test]
fn borrowing_the_last_seat_from_that_seat_works() {
    let mut s = Seats::new(limited(1), Vec::new());
    start(&mut s, "ann", 0, 0).unwrap();
    s.borrow(&person("ann"), &ask("l", 1), 0).unwrap();
    s.release("ann", 1);
    assert_eq!(start(&mut s, "ben", 0, 1), Err(Refusal::NotAvailable));
    // The borrower may also come online.
    start(&mut s, "ann", 0, 1).unwrap();
}

#[test]
fn quotas_and_the_end_of_the_period_refuse() {
    let mut c = limited(10);
    c.max_computers = Some(1);
    c.until = Some("1970-01-02".into());
    let mut s = Seats::new(c, Vec::new());
    start(&mut s, "ann", 0, 0).unwrap();
    assert_eq!(start(&mut s, "ben", 0, 0), Err(Refusal::UserQuota));
    s.release("ann", 1);
    start(&mut s, "ben", 0, 2 * DAY - 1).unwrap();
    assert_eq!(start(&mut s, "ben", 0, 2 * DAY), Err(Refusal::Expired));
}

#[test]
fn a_configuration_that_cannot_work_is_refused() {
    let ok = Configuration::default();
    assert_eq!(ok.check(), Ok(()));
    let with = |f: &dyn Fn(&mut Configuration)| {
        let mut c = ok.clone();
        f(&mut c);
        c.check()
    };
    assert!(with(&|c| c.format = FORMAT + 1).is_err());
    assert!(with(&|c| c.bundles.clear()).is_err());
    assert!(with(&|c| c.silence = 5).is_err());
    assert!(with(&|c| c.until = Some("soon".into())).is_err());
    assert!(with(&|c| c.failover = Failover::On).is_err());
    assert!(with(&|c| c.bundles.push(Bundle::new(1, "default", Kind::Static))).is_err());
}

#[test]
fn names_are_the_same_in_every_script() {
    // SYS-009.
    assert!(same("ИВАН", "иван "));
    assert!(names_the_same("张伟", "PLANT\\张伟"));
    assert!(!names_the_same("OTHER\\ann", "PLANT\\ann"));
}

#[test]
fn a_policy_names_modules_the_program_knows() {
    let p = Policy::parse("disabled = [\"panel3d\"]").unwrap();
    assert!(!p.modules().contains(PANEL3D) && p.modules().contains(HARNESS));
    let p = Policy::parse("enabled = [\"harness\"]").unwrap();
    assert_eq!(
        p.modules().into_iter().collect::<Vec<_>>(),
        [HARNESS, BASE],
        "the base system is always there"
    );
    assert_eq!(
        Policy::parse("").unwrap().modules().len(),
        features::modules().count()
    );
    assert!(Policy::parse("disabled = [\"pannel\"]").is_err());
    assert!(Policy::parse("disabled = [\"schematics\"]").is_err());
}

#[test]
fn an_address_needs_its_port_and_passwords_need_encryption() {
    // SYS-023.
    assert_eq!(address(" host:1234 ").unwrap(), "http://host:1234");
    assert_eq!(
        address("https://a.example:1/").unwrap(),
        "https://a.example:1"
    );
    assert_eq!(address("[::1]:8660").unwrap(), "http://[::1]:8660");
    for bad in [
        "host",
        "host:",
        "host:0",
        "ftp://h:1",
        "u@h:1",
        "h/x:1",
        ":8",
        "::1:8660",
    ] {
        assert!(address(bad).is_err(), "{bad}");
    }
    for safe in [
        "https://h:1",
        "http://127.0.0.1:1",
        "http://localhost:1",
        "http://[::1]:1",
    ] {
        assert!(takes_secrets(safe), "{safe}");
    }
    for open in [
        "http://h:1",
        "http://127.0.0.1.example:1",
        "http://10.0.0.1:1",
    ] {
        assert!(!takes_secrets(open), "{open}");
    }
}
