//! Authorization in the configurator (T11.19; spec ECM-034): users with roles and the rules
//! permitting or forbidding them object sets by name pattern, kept in the model under its
//! root. They lie outside every assembly, so model exchange, publishing and fetching never
//! carry them (ECM-034: ignored by synchronization).
//!
//! Authorization is active once a user besides the predefined administrator exists; until
//! then everyone works as the administrator and no login is asked.

use crate::command::Change;
use crate::config_model as cm;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

pub const USER_CLASS: &str = "config_user";
pub const RULE_CLASS: &str = "config_rule";
/// A user's roles (one per line) and password hash (empty: none).
pub const ROLES_KEY: &str = "config_user.roles";
pub const PASSWORD_KEY: &str = "config_user.password";
/// A rule's user or role, whether it permits, what kind of assembly it is about and the name
/// pattern (`*` any characters, `?` one).
pub const SUBJECT_KEY: &str = "config_rule.subject";
pub const PERMIT_KEY: &str = "config_rule.permit";
pub const SCOPE_KEY: &str = "config_rule.scope";
pub const PATTERN_KEY: &str = "config_rule.pattern";

/// The predefined administrator (ECM-034): always there, always with every right.
pub const ADMINISTRATOR: &str = "Administrator";

/// A predefined role (ECM-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Every right, user management included.
    Administrator,
    /// Creates and manages libraries and projects.
    Developer,
    /// Projects only.
    Configurator,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Administrator, Role::Developer, Role::Configurator];

    pub fn key(self) -> &'static str {
        match self {
            Role::Administrator => "administrator",
            Role::Developer => "developer",
            Role::Configurator => "configurator",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Administrator => "Administrator",
            Role::Developer => "Developer",
            Role::Configurator => "Configurator",
        }
    }

    pub fn of(key: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.key() == key)
    }
}

/// What a rule is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Projects,
    Libraries,
    Any,
}

impl Scope {
    pub fn key(self) -> &'static str {
        match self {
            Scope::Projects => "projects",
            Scope::Libraries => "libraries",
            Scope::Any => "any",
        }
    }

    pub fn of(key: &str) -> Scope {
        match key {
            "projects" => Scope::Projects,
            "libraries" => Scope::Libraries,
            _ => Scope::Any,
        }
    }

    fn covers(self, kind: cm::AssemblyKind) -> bool {
        matches!(
            (self, kind),
            (Scope::Any, _)
                | (Scope::Projects, cm::AssemblyKind::Project)
                | (Scope::Libraries, cm::AssemblyKind::Library)
        )
    }
}

/// The users of the model by name, the predefined administrator first when stored.
pub fn users(doc: &Document) -> Vec<&Object> {
    let Some(r) = cm::root(doc) else {
        return Vec::new();
    };
    let mut v: Vec<&Object> = doc
        .children(r.id)
        .filter(|o| o.class == USER_CLASS)
        .collect();
    v.sort_by_key(|u| (cm::name(u) != ADMINISTRATOR, cm::name(u).to_string()));
    v
}

pub fn user<'d>(doc: &'d Document, name: &str) -> Option<&'d Object> {
    users(doc).into_iter().find(|u| cm::name(u) == name)
}

/// Whether authorization is active (ECM-034): a user besides the administrator exists.
pub fn active(doc: &Document) -> bool {
    users(doc).iter().any(|u| cm::name(u) != ADMINISTRATOR)
}

/// User `name`'s roles; the administrator always has the Administrator role.
pub fn roles(doc: &Document, name: &str) -> Vec<Role> {
    if name == ADMINISTRATOR {
        return vec![Role::Administrator];
    }
    user(doc, name)
        .map(|u| u.text(ROLES_KEY).lines().filter_map(Role::of).collect())
        .unwrap_or_default()
}

/// The stored form of `password`: Argon2id in the PHC string format, with a random salt.
pub fn hash_password(password: &str) -> Result<String, String> {
    use argon2::password_hash::PasswordHasher;
    argon2::Argon2::default()
        .hash_password(password.as_bytes())
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

/// Whether `password` matches stored form `stored`; no stored password accepts only the
/// empty one.
pub fn password_matches(stored: &str, password: &str) -> bool {
    use argon2::password_hash::PasswordVerifier;
    if stored.is_empty() {
        return password.is_empty();
    }
    argon2::Argon2::default()
        .verify_password(password.as_bytes(), stored)
        .is_ok()
}

/// Login (ECM-034): the user's name when the password matches; with authorization inactive
/// anyone works as the administrator.
pub fn login(doc: &Document, name: &str, password: &str) -> Result<String, String> {
    if !active(doc) {
        return Ok(ADMINISTRATOR.to_string());
    }
    let stored = match user(doc, name) {
        Some(u) => u.text(PASSWORD_KEY).to_string(),
        // The administrator exists before anyone stored it, without a password.
        None if name == ADMINISTRATOR => String::new(),
        None => return Err("Unknown user or wrong password".into()),
    };
    if password_matches(&stored, password) {
        Ok(name.to_string())
    } else {
        Err("Unknown user or wrong password".into())
    }
}

/// The changes adding or updating user `name` with `roles` and, when given, `password`
/// (ECM-034). The administrator keeps its role.
pub fn set_user(
    doc: &Document,
    name: &str,
    roles: &[Role],
    password: Option<&str>,
) -> Result<Vec<Change>, String> {
    let name = name.trim();
    cm::check_name(name)?;
    let root = cm::root(doc).ok_or("No model is open")?.id;
    let roles = if name == ADMINISTRATOR {
        vec![Role::Administrator]
    } else {
        roles.to_vec()
    };
    let text = roles.iter().map(|r| r.key()).collect::<Vec<_>>().join("\n");
    let hash = password
        .map(|p| {
            if p.is_empty() {
                Ok(String::new())
            } else {
                hash_password(p)
            }
        })
        .transpose()?;
    Ok(match user(doc, name) {
        Some(u) => {
            let mut out = vec![Change::set(u.id, ROLES_KEY, Value::Text(text))];
            if let Some(h) = hash {
                out.push(Change::set(u.id, PASSWORD_KEY, Value::Text(h)));
            }
            out
        }
        None => {
            let mut u = Object::new(USER_CLASS);
            u.parent = Some(root);
            u.props
                .insert_raw(cm::NAME_KEY, 0, Value::Text(name.into()));
            u.props.insert_raw(ROLES_KEY, 0, Value::Text(text));
            u.props
                .insert_raw(PASSWORD_KEY, 0, Value::Text(hash.unwrap_or_default()));
            vec![Change::Insert(u)]
        }
    })
}

/// The changes removing user `name` with the rules naming it; the administrator stays.
pub fn remove_user(doc: &Document, name: &str) -> Result<Vec<Change>, String> {
    if name == ADMINISTRATOR {
        return Err("The administrator cannot be removed".into());
    }
    let u = user(doc, name).ok_or_else(|| format!("There is no user {name}"))?;
    let mut out: Vec<Change> = rules(doc)
        .into_iter()
        .filter(|r| r.text(SUBJECT_KEY) == name)
        .map(|r| Change::Remove(r.id))
        .collect();
    out.push(Change::Remove(u.id));
    Ok(out)
}

/// The rules, in the order they were made.
pub fn rules(doc: &Document) -> Vec<&Object> {
    let Some(r) = cm::root(doc) else {
        return Vec::new();
    };
    doc.children(r.id)
        .filter(|o| o.class == RULE_CLASS)
        .collect()
}

/// A new rule (ECM-034): `subject` (a user's name or a role's key) may (`permit`) or may not
/// edit the assemblies of `scope` whose names match `pattern`.
pub fn add_rule(
    doc: &Document,
    subject: &str,
    permit: bool,
    scope: Scope,
    pattern: &str,
) -> Result<(ObjectId, Change), String> {
    let root = cm::root(doc).ok_or("No model is open")?.id;
    if pattern.trim().is_empty() {
        return Err("A rule needs a name pattern".into());
    }
    if Role::of(subject).is_none() && user(doc, subject).is_none() {
        return Err(format!("There is no user or role {subject}"));
    }
    let mut r = Object::new(RULE_CLASS);
    r.parent = Some(root);
    for (k, v) in [
        (SUBJECT_KEY, Value::Text(subject.into())),
        (PERMIT_KEY, Value::Bool(permit)),
        (SCOPE_KEY, Value::Text(scope.key().into())),
        (PATTERN_KEY, Value::Text(pattern.trim().into())),
    ] {
        r.props.insert_raw(k, 0, v);
    }
    Ok((r.id, Change::Insert(r)))
}

/// Whether `name` matches glob `pattern` (`*` any characters, `?` one).
pub fn matches(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|k| go(rest, &n[k..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => n.first() == Some(c) && go(rest, &n[1..]),
        }
    }
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    go(&p, &n)
}

/// Whether user `name` may edit assembly `assembly` (ECM-034). Without authorization
/// everyone may. The Administrator role may edit everything. Otherwise a role gives its
/// kinds (Developer: libraries and projects; Configurator: projects), a prohibition
/// matching the assembly forbids it, and where permissions exist for the user (or their
/// roles) and the assembly's kind, one of them must match.
pub fn may_edit(doc: &Document, name: &str, assembly: ObjectId) -> bool {
    if !active(doc) {
        return true;
    }
    let roles = roles(doc, name);
    if roles.contains(&Role::Administrator) {
        return true;
    }
    let Some(a) = doc.get(assembly) else {
        return false;
    };
    let Some(kind) = cm::kind(a) else {
        return false;
    };
    let by_role = roles.iter().any(|r| match r {
        Role::Developer => true,
        Role::Configurator => kind == cm::AssemblyKind::Project,
        Role::Administrator => true,
    });
    if !by_role {
        return false;
    }
    let subject = |r: &Object| {
        let s = r.text(SUBJECT_KEY);
        s == name || Role::of(s).is_some_and(|x| roles.contains(&x))
    };
    let mine: Vec<&Object> = rules(doc)
        .into_iter()
        .filter(|r| subject(r) && Scope::of(r.text(SCOPE_KEY)).covers(kind))
        .collect();
    let permit = |r: &Object| r.get(PERMIT_KEY).and_then(Value::as_bool) == Some(true);
    let hits = |r: &Object| matches(r.text(PATTERN_KEY), cm::name(a));
    if mine.iter().any(|r| !permit(r) && hits(r)) {
        return false;
    }
    let permits: Vec<&&Object> = mine.iter().filter(|r| permit(r)).collect();
    permits.is_empty() || permits.iter().any(|r| hits(r))
}

/// Whether user `name` may change users and rules: administrators only.
pub fn may_manage(doc: &Document, name: &str) -> bool {
    !active(doc) || roles(doc, name).contains(&Role::Administrator)
}

/// The assembly each of changes `cs` touches, in order (none for a change outside every
/// assembly): an insert's is its parent's, also when that parent is inserted earlier in `cs`.
pub fn assemblies_touched(doc: &Document, cs: &[Change]) -> Vec<Option<ObjectId>> {
    let mut inserted: std::collections::HashMap<ObjectId, Option<ObjectId>> =
        std::collections::HashMap::new();
    let in_doc = |id: ObjectId| cm::assembly_of(doc, id).map(|a| a.id);
    cs.iter()
        .map(|c| {
            let a = match c {
                Change::Insert(o) if o.class == cm::ASSEMBLY_CLASS => Some(o.id),
                Change::Insert(o) => o
                    .parent
                    .and_then(|p| inserted.get(&p).copied().unwrap_or_else(|| in_doc(p))),
                Change::Remove(id) | Change::SetProp { id, .. } | Change::SetParent { id, .. } => {
                    inserted.get(id).copied().unwrap_or_else(|| in_doc(*id))
                }
            };
            if let Change::Insert(o) = c {
                inserted.insert(o.id, a);
            }
            a
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn model() -> Document {
        let mut doc = Document::new();
        doc.insert(cm::new_model());
        for (k, n) in [
            (cm::AssemblyKind::Project, "P230_Press"),
            (cm::AssemblyKind::Project, "P240_Saw"),
            (cm::AssemblyKind::Library, "L"),
        ] {
            let (_, cs) = cm::add_assembly(&doc, k, n, &[]).unwrap();
            apply_raw(&mut doc, cs);
        }
        doc
    }

    fn named(doc: &Document, n: &str) -> ObjectId {
        [cm::AssemblyKind::Project, cm::AssemblyKind::Library]
            .into_iter()
            .flat_map(|k| cm::assemblies(doc, k))
            .find(|a| cm::name(a) == n)
            .unwrap()
            .id
    }

    #[test]
    fn a_configurator_edits_projects_230_and_not_240() {
        // ECM-034 / T11.19 AC.
        let mut doc = model();
        // Without a second user, nobody logs in and everyone may edit.
        assert!(!active(&doc));
        assert_eq!(login(&doc, "anyone", "").unwrap(), ADMINISTRATOR);
        let cs = set_user(&doc, ADMINISTRATOR, &[], Some("admin-secret")).unwrap();
        apply_raw(&mut doc, cs);
        assert!(!active(&doc), "the administrator alone");
        let cs = set_user(&doc, "eve", &[Role::Configurator], Some("pw")).unwrap();
        apply_raw(&mut doc, cs);
        assert!(active(&doc), "a second user: the login panel shows");
        assert!(login(&doc, "eve", "wrong").is_err());
        assert!(login(&doc, "nobody", "pw").is_err());
        assert_eq!(login(&doc, "eve", "pw").unwrap(), "eve");
        assert_eq!(
            login(&doc, ADMINISTRATOR, "admin-secret").unwrap(),
            ADMINISTRATOR
        );
        for (permit, pattern) in [(true, "P230*"), (false, "P240*")] {
            let (_, c) = add_rule(&doc, "eve", permit, Scope::Projects, pattern).unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        assert!(may_edit(&doc, "eve", named(&doc, "P230_Press")));
        assert!(!may_edit(&doc, "eve", named(&doc, "P240_Saw")));
        assert!(
            !may_edit(&doc, "eve", named(&doc, "L")),
            "configurators: projects only"
        );
        assert!(may_edit(&doc, ADMINISTRATOR, named(&doc, "P240_Saw")));
        assert!(!may_manage(&doc, "eve"));
        // A developer edits libraries too; a prohibition by role applies to them.
        let cs = set_user(&doc, "dan", &[Role::Developer], None).unwrap();
        apply_raw(&mut doc, cs);
        assert!(may_edit(&doc, "dan", named(&doc, "L")));
        let (_, c) = add_rule(&doc, "developer", false, Scope::Any, "L").unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(!may_edit(&doc, "dan", named(&doc, "L")));
        assert!(add_rule(&doc, "ghost", true, Scope::Any, "*").is_err());
        // Removing a user removes its rules; the administrator stays.
        let cs = remove_user(&doc, "eve").unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(rules(&doc).len(), 1);
        assert!(remove_user(&doc, ADMINISTRATOR).is_err());
        // A unit and its root inserted together both lie in the project.
        let press = named(&doc, "P230_Press");
        let (_, cs) = cm::add_unit(&doc, press, "Hall", "").unwrap();
        assert_eq!(assemblies_touched(&doc, &cs), [Some(press), Some(press)]);
    }

    #[test]
    fn passwords_are_salted_argon2_and_patterns_match() {
        let a = hash_password("pw").unwrap();
        let b = hash_password("pw").unwrap();
        assert_ne!(a, b, "salted");
        assert!(a.starts_with("$argon2id$"));
        assert!(password_matches(&a, "pw") && !password_matches(&a, "pW"));
        assert!(password_matches("", "") && !password_matches("", "x"));
        assert!(matches("230*", "230_Press") && !matches("230*", "1230"));
        assert!(matches("P?ess", "Press") && matches("*", ""));
    }
}
