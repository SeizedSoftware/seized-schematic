//! Keyboard shortcuts: parsing, canonical text and the customizable keymap (T0.8, UI-030).

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use seized_core::action::{ActionDef, KeyScope};

/// Parses `Ctrl+Z`, `Ctrl+Shift+N`, `Delete`, `F` or `Alt+F4`. `Ctrl` maps to the platform
/// command key (Cmd on macOS). Returns `None` for unknown keys.
pub fn parse(text: &str) -> Option<KeyboardShortcut> {
    let mut mods = Modifiers::NONE;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "cmd" | "command" => mods |= Modifiers::COMMAND,
            "shift" => mods |= Modifiers::SHIFT,
            "alt" | "option" => mods |= Modifiers::ALT,
            _ => key = Some(Key::from_name(part).or_else(|| Key::from_name(&part.to_uppercase()))?),
        }
    }
    Some(KeyboardShortcut::new(mods, key?))
}

/// Whether `key` only modifies others: the window reports Shift, Ctrl, Alt and the system
/// key as key presses of their own, before the key they are held for.
pub fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::ShiftLeft
            | Key::ShiftRight
            | Key::ControlLeft
            | Key::ControlRight
            | Key::AltLeft
            | Key::AltRight
            | Key::SuperLeft
            | Key::SuperRight
    )
}

/// Canonical text of a shortcut: modifiers in the order Ctrl, Shift, Alt, then the key name.
pub fn canonical(sc: &KeyboardShortcut) -> String {
    let mut parts = Vec::new();
    if sc.modifiers.command || sc.modifiers.ctrl {
        parts.push("Ctrl");
    }
    if sc.modifiers.shift {
        parts.push("Shift");
    }
    if sc.modifiers.alt {
        parts.push("Alt");
    }
    parts.push(sc.logical_key.name());
    parts.join("+")
}

/// The most keys pressed one after the other in a shortcut.
const MAX_STEPS: usize = 2;

/// The keys of a shortcut in the order they are pressed: one, or two for a sequence written
/// with a space, `Alt+E Alt+M` (ECU-088). `None` when one is unknown or there are more.
fn steps(text: &str) -> Option<Vec<KeyboardShortcut>> {
    // `Ctrl + N` is one key: spaces around a plus separate nothing.
    let joined = text.split('+').map(str::trim).collect::<Vec<_>>().join("+");
    let steps: Option<Vec<_>> = joined.split_whitespace().map(parse).collect();
    steps.filter(|s| (1..=MAX_STEPS).contains(&s.len()))
}

/// The shortcut that button `n` of a 3D mouse is (HLIB-047), counted as its driver does.
pub fn button_name(n: u32) -> String {
    format!("{BUTTON}{n}")
}

const BUTTON: &str = "Button";

/// The button of a 3D mouse that `text` names.
pub fn button(text: &str) -> Option<u32> {
    let (name, n) = text.trim().split_at_checked(BUTTON.len())?;
    let digits = n.bytes().all(|b| b.is_ascii_digit());
    (digits && name.eq_ignore_ascii_case(BUTTON))
        .then(|| n.parse().ok())
        .flatten()
}

/// Normalizes user-typed shortcut text (`ctrl+shift+n` → `Ctrl+Shift+N`), of one key, of a
/// sequence or of a 3D mouse's button.
pub fn normalize(text: &str) -> Option<String> {
    if let Some(n) = button(text) {
        return Some(button_name(n));
    }
    let steps = steps(text)?;
    Some(steps.iter().map(canonical).collect::<Vec<_>>().join(" "))
}

/// Whether two canonical shortcuts cannot both work: they are the same, or one is the first
/// key of the other.
fn clash(a: &str, b: &str) -> bool {
    let begins = |a: &str, b: &str| b.strip_prefix(a).is_some_and(|rest| rest.starts_with(' '));
    a == b || begins(a, b) || begins(b, a)
}

/// The shortcut that `key` completes after `first` was pressed.
pub fn sequence(first: &str, key: &str) -> String {
    format!("{first} {key}")
}

/// Why a key combination cannot be assigned (GED-006), or `None` when it can: digits, plus
/// and minus belong to the input box; F1, F4 and F6 with Ctrl, Shift or Alt are kept for the
/// system and the application, as are Ctrl+F6 and Shift with an arrow. In a sequence this
/// holds for each key.
pub fn reserved(key: &str) -> Option<&'static str> {
    steps(key)?.iter().find_map(reserved_key)
}

fn reserved_key(sc: &KeyboardShortcut) -> Option<&'static str> {
    let m = sc.modifiers;
    let any = m.command || m.ctrl || m.shift || m.alt;
    use Key::*;
    match sc.logical_key {
        Num0 | Num1 | Num2 | Num3 | Num4 | Num5 | Num6 | Num7 | Num8 | Num9 | Plus | Minus
            if !any =>
        {
            Some("Digits, plus and minus are kept for the input box.")
        }
        F1 | F4 | F6 if any => Some("This combination is kept for the system."),
        ArrowUp | ArrowDown | ArrowLeft | ArrowRight if m.shift && !(m.command || m.alt) => {
            Some("This combination is kept for the system.")
        }
        _ => None,
    }
}

/// Why [`Keymap::assign`] refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AssignError {
    /// Not a key combination.
    Invalid(String),
    /// Kept for the system or the input box (see [`reserved`]).
    Reserved(&'static str),
    /// Another action holds it; its id.
    Taken(String),
}

/// Action id → its shortcuts. Starts from the action defaults; user changes are stored as
/// overrides so new defaults in later versions still reach the user. Each action has its
/// scope (ADR-0169): a key is held once per scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    defaults: BTreeMap<String, Vec<String>>,
    bindings: BTreeMap<String, Vec<String>>,
    scopes: BTreeMap<String, KeyScope>,
}

impl Keymap {
    pub fn from_defs<'a>(defs: impl Iterator<Item = &'a ActionDef>) -> Self {
        let mut scopes = BTreeMap::new();
        let defaults: BTreeMap<String, Vec<String>> = defs
            .map(|d| {
                scopes.insert(d.id.to_string(), d.scope);
                let keys = d.shortcut.and_then(normalize).into_iter().collect();
                (d.id.to_string(), keys)
            })
            .collect();
        Self {
            bindings: defaults.clone(),
            defaults,
            scopes,
        }
    }

    pub fn keys(&self, id: &str) -> &[String] {
        self.bindings.get(id).map(Vec::as_slice).unwrap_or(&[])
    }

    fn scope_of(&self, id: &str) -> KeyScope {
        self.scopes.get(id).copied().unwrap_or_default()
    }

    /// The actions of `scope` holding a shortcut that cannot work beside canonical `key`: the
    /// same one, or one that begins with the other.
    pub fn holders(&self, key: &str, scope: KeyScope) -> Vec<&str> {
        self.bindings
            .iter()
            .filter(|(id, _)| self.scope_of(id) == scope)
            .filter(|(_, keys)| keys.iter().any(|k| clash(k, key)))
            .map(|(id, _)| id.as_str())
            .collect()
    }

    /// The keys several actions of one scope hold (ECA-023, ECU-088), with those actions, in
    /// key order. Such a key runs none of them until the conflict is resolved. A key that
    /// begins sequences of other actions is listed with those: it runs its own action, and the
    /// sequences wait.
    pub fn conflicts(&self) -> Vec<(String, Vec<String>)> {
        let mut held: BTreeMap<(KeyScope, &str), Vec<String>> = BTreeMap::new();
        for (id, keys) in &self.bindings {
            for k in keys {
                held.entry((self.scope_of(id), k.as_str()))
                    .or_default()
                    .push(id.clone());
            }
        }
        held.iter()
            .map(|((scope, k), ids)| {
                let mut ids = ids.clone();
                for id in self.holders(k, *scope) {
                    let begins = self
                        .keys(id)
                        .iter()
                        .any(|x| x.len() > k.len() && clash(k, x));
                    if begins && !ids.iter().any(|x| x == id) {
                        ids.push(id.to_string());
                    }
                }
                (k.to_string(), ids)
            })
            .filter(|(_, ids)| ids.len() > 1)
            .collect()
    }

    /// Binds `key` to `id` as well, leaving it with the actions that hold it (ECA-023): a
    /// conflict the Conflicts list shows. Invalid and reserved keys are refused.
    pub fn bind_also(&mut self, id: &str, key: &str) -> Result<(), AssignError> {
        let key = normalize(key)
            .ok_or_else(|| AssignError::Invalid(format!("'{key}' is not a valid shortcut")))?;
        if let Some(why) = reserved(&key) {
            return Err(AssignError::Reserved(why));
        }
        let keys = self.bindings.entry(id.to_string()).or_default();
        if !keys.contains(&key) {
            keys.push(key);
        }
        Ok(())
    }

    /// The bindings that count now (ADR-0169), as (action, key): those of the environments
    /// `open`, the narrowest first, and the global ones, each where no narrower one holds the
    /// key. A key in conflict within its scope counts for none (ECA-023), and neither does a
    /// sequence whose first key is a shortcut itself.
    ///
    /// `applies` says which actions have a use for their key where the user works: the others
    /// neither run nor shadow.
    ///
    /// Asked on every frame, so it goes over the bindings once instead of once for each key.
    pub fn active(
        &self,
        open: &[KeyScope],
        applies: impl Fn(&str) -> bool,
    ) -> Vec<(String, String)> {
        let bindings: Vec<(&str, &[String])> = self
            .bindings
            .iter()
            .filter(|(id, _)| applies(id))
            .map(|(id, keys)| (id.as_str(), keys.as_slice()))
            .collect();
        // Each key of a scope with whether several actions hold it, and the first keys of the
        // scope's sequences.
        let mut held: BTreeMap<(KeyScope, &str), (&str, bool)> = BTreeMap::new();
        let mut begun = BTreeSet::new();
        for &(id, keys) in &bindings {
            let scope = self.scope_of(id);
            for k in keys {
                let (first, shared) = held.entry((scope, k)).or_insert((id, false));
                *shared |= *first != id;
                if let Some((begin, _)) = k.split_once(' ') {
                    begun.insert((scope, begin));
                }
            }
        }
        let begins_with_held = |scope, k: &str| {
            k.split_once(' ')
                .is_some_and(|(b, _)| held.contains_key(&(scope, b)))
        };
        let mut out = Vec::new();
        for &(id, keys) in &bindings {
            let scope = self.scope_of(id);
            let narrower = match open.iter().position(|s| *s == scope) {
                Some(n) => &open[..n],
                None if scope == KeyScope::Global => open,
                None => continue,
            };
            for k in keys {
                if held[&(scope, k.as_str())].1 || begins_with_held(scope, k) {
                    continue;
                }
                let shadowed = narrower.iter().any(|s| {
                    held.contains_key(&(*s, k.as_str()))
                        || begins_with_held(*s, k)
                        || begun.contains(&(*s, k.as_str()))
                });
                if !shadowed {
                    out.push((id.to_string(), k.clone()));
                }
            }
        }
        out
    }

    /// The actions of other scopes holding a key `id` holds (ADR-0169: shown in red).
    pub fn shadowing(&self, id: &str) -> Vec<String> {
        let scope = self.scope_of(id);
        self.keys(id)
            .iter()
            .flat_map(|k| {
                self.bindings
                    .iter()
                    .filter(move |(other, keys)| {
                        self.scope_of(other) != scope && keys.iter().any(|x| clash(x, k))
                    })
                    .map(|(other, _)| other.clone())
            })
            .collect()
    }

    /// Assigns `key` to `id`. If another action of its scope holds the key, or one of the two
    /// begins with the other, nothing changes
    /// and that action's id is returned so the UI can name it (UI-030 acceptance); call with
    /// `force = true` to move the key. Reserved combinations are refused (GED-006). A key an
    /// action of the other scope holds is taken; [`Keymap::shadowing`] names it.
    pub fn assign(&mut self, id: &str, key: &str, force: bool) -> Result<(), AssignError> {
        let key = normalize(key)
            .ok_or_else(|| AssignError::Invalid(format!("'{key}' is not a valid shortcut")))?;
        if let Some(why) = reserved(&key) {
            return Err(AssignError::Reserved(why));
        }
        let holders: Vec<String> = self
            .holders(&key, self.scope_of(id))
            .into_iter()
            .map(String::from)
            .collect();
        if let Some(other) = holders.iter().find(|o| *o != id)
            && !force
        {
            return Err(AssignError::Taken(other.clone()));
        }
        // The action's own shortcut goes too where the new one could not work beside it.
        for h in holders {
            self.bindings
                .entry(h)
                .or_default()
                .retain(|k| !clash(k, &key));
        }
        self.bindings.entry(id.to_string()).or_default().push(key);
        Ok(())
    }

    pub fn remove(&mut self, id: &str, key: &str) {
        if let Some(keys) = self.bindings.get_mut(id) {
            keys.retain(|k| k != key);
        }
    }

    pub fn reset_all(&mut self) {
        self.bindings = self.defaults.clone();
    }

    /// Serialized user changes: `id=Key|Key;id2=` (empty = no keys). Only differences from
    /// the defaults are written.
    pub fn overrides(&self) -> String {
        self.bindings
            .iter()
            .filter(|(id, keys)| self.defaults.get(*id) != Some(*keys))
            .map(|(id, keys)| format!("{id}={}", keys.join("|")))
            .collect::<Vec<_>>()
            .join(";")
    }

    /// Applies serialized overrides on top of the defaults; unknown actions are ignored.
    pub fn apply_overrides(&mut self, text: &str) {
        self.reset_all();
        for entry in text.split(';').filter(|e| !e.trim().is_empty()) {
            let Some((id, keys)) = entry.split_once('=') else {
                continue;
            };
            if !self.defaults.contains_key(id) {
                continue;
            }
            let keys = keys.split('|').filter_map(normalize).collect();
            self.bindings.insert(id.to_string(), keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &'static str, sc: Option<&'static str>) -> ActionDef {
        ActionDef::new(id, id, "").shortcut(sc)
    }

    fn keymap() -> Keymap {
        let defs = [
            def("project.new", Some("Ctrl+N")),
            def("edit.undo", Some("ctrl+z")),
            def("page.new", None),
        ];
        Keymap::from_defs(defs.iter())
    }

    #[test]
    fn a_duplicate_shortcut_is_a_conflict_and_runs_nothing() {
        // ECA-023 AC: a duplicate shortcut appears in Conflicts. ECU-088 AC: a rebound
        // shortcut conflicting in its context is flagged.
        let mut k = keymap();
        assert!(k.conflicts().is_empty());
        k.bind_also("page.new", "Ctrl+N").unwrap();
        assert_eq!(
            k.conflicts(),
            [(
                "Ctrl+N".to_string(),
                vec!["page.new".to_string(), "project.new".to_string()]
            )]
        );
        assert!(
            !k.active(&[], |_| true)
                .iter()
                .any(|(_, key)| key == "Ctrl+N")
        );
        // Kept through the stored overrides; resolved by removing one.
        let mut again = keymap();
        again.apply_overrides(&k.overrides());
        assert_eq!(again.conflicts().len(), 1);
        k.remove("page.new", "Ctrl+N");
        assert!(k.conflicts().is_empty());
        assert!(
            k.active(&[], |_| true)
                .iter()
                .any(|(_, key)| key == "Ctrl+N")
        );
        assert!(matches!(
            k.bind_also("page.new", "nonsense+"),
            Err(AssignError::Invalid(_))
        ));
    }

    #[test]
    fn conflicts_are_reported_before_assignment() {
        let mut k = keymap();
        assert_eq!(k.keys("edit.undo"), ["Ctrl+Z"]);
        assert_eq!(
            k.assign("page.new", "Ctrl+N", false),
            Err(AssignError::Taken("project.new".into()))
        );
        assert!(k.keys("page.new").is_empty());
        k.assign("page.new", "ctrl+n", true).unwrap();
        assert_eq!(k.holders("Ctrl+N", KeyScope::Global), ["page.new"]);
        assert!(k.keys("project.new").is_empty());
    }

    #[test]
    fn a_3d_view_binding_shadows_the_global_one_there_only_and_both_show() {
        // ADR-0169; HLIB-004's Z for zoom and for the Z axis lock.
        let defs = [
            def("view.zoom", Some("Z")),
            ActionDef::new("place.lock_z", "", "")
                .shortcut(Some("Z"))
                .scope(KeyScope::View3d),
            ActionDef::new("place.bundle", "", "")
                .shortcut(Some("B"))
                .scope(KeyScope::View3d),
            def("page.new", None),
        ];
        let mut k = Keymap::from_defs(defs.iter());
        let has = |k: &Keymap, over: bool, id: &str| {
            let open: &[KeyScope] = if over { &[KeyScope::View3d] } else { &[] };
            k.active(open, |_| true)
                .iter()
                .any(|(a, key)| a == id && key == "Z")
        };
        assert!(has(&k, false, "view.zoom") && !has(&k, false, "place.lock_z"));
        assert!(has(&k, true, "place.lock_z") && !has(&k, true, "view.zoom"));
        assert_eq!(k.shadowing("view.zoom"), ["place.lock_z"]);
        assert_eq!(k.shadowing("place.lock_z"), ["view.zoom"]);
        assert!(k.shadowing("place.bundle").is_empty());
        // Within one scope a key is held once: assigning it says by whom (HLIB-070 AC).
        assert_eq!(
            k.assign("place.bundle", "Z", false),
            Err(AssignError::Taken("place.lock_z".into()))
        );
        // A global action takes a key the 3D view holds; the two shadow each other.
        k.assign("page.new", "B", false).unwrap();
        assert_eq!(k.shadowing("page.new"), ["place.bundle"]);
    }

    #[test]
    fn reserved_combinations_are_refused() {
        // GED-006 acceptance: Ctrl+F6 cannot be assigned.
        let mut k = keymap();
        for key in [
            "Ctrl+F6",
            "Shift+F1",
            "Alt+F4",
            "Shift+ArrowLeft",
            "5",
            "Plus",
        ] {
            assert!(
                matches!(
                    k.assign("page.new", key, true),
                    Err(AssignError::Reserved(_))
                ),
                "{key}"
            );
        }
        assert!(reserved("F6").is_none() && reserved("Ctrl+5").is_none());
        assert!(k.keys("page.new").is_empty());
    }

    #[test]
    fn overrides_round_trip_and_reset() {
        let mut k = keymap();
        k.assign("page.new", "Ctrl+Alt+P", false).unwrap();
        k.remove("edit.undo", "Ctrl+Z");
        let text = k.overrides();
        assert_eq!(text, "edit.undo=;page.new=Ctrl+Alt+P");
        let mut fresh = keymap();
        fresh.apply_overrides(&format!("{text};unknown.action=Ctrl+Q"));
        assert_eq!(fresh, k);
        fresh.reset_all();
        assert_eq!(fresh, keymap());
        assert!(k.assign("page.new", "Ctrl+Nope", false).is_err());
    }

    #[test]
    fn a_button_of_a_3d_mouse_is_a_shortcut() {
        // HLIB-047.
        assert_eq!(normalize("button12").as_deref(), Some("Button12"));
        assert!(normalize("Button").is_none() && normalize("Button+1").is_none());
        let mut k = keymap();
        k.assign("page.new", "Button3", false).unwrap();
        assert_eq!(k.holders("Button3", KeyScope::Global), ["page.new"]);
        let mut fresh = keymap();
        fresh.apply_overrides(&k.overrides());
        assert_eq!(fresh, k);
    }

    #[test]
    fn a_sequence_and_its_first_key_do_not_work_side_by_side() {
        // ECU-088: Alt+E then Alt+M.
        assert_eq!(normalize("alt+e  alt+m").as_deref(), Some("Alt+E Alt+M"));
        assert_eq!(normalize("ctrl + n").as_deref(), Some("Ctrl+N"));
        assert!(normalize("Alt+E Alt+M Alt+P").is_none() && normalize("").is_none());
        assert!(reserved("Alt+E Alt+F4").is_some() && reserved("Alt+E M").is_none());
        let defs = [
            def("new.component", Some("Alt+E Alt+M")),
            def("new.unit", Some("Alt+E Alt+U")),
            def("page.new", None),
        ];
        let mut k = Keymap::from_defs(defs.iter());
        assert!(k.conflicts().is_empty());
        assert_eq!(k.active(&[], |_| true).len(), 2);
        assert_eq!(
            k.assign("page.new", "Alt+E", false),
            Err(AssignError::Taken("new.component".into()))
        );
        // Kept by all: the single key works, the sequences behind it wait, and it is listed.
        k.bind_also("page.new", "Alt+E").unwrap();
        assert_eq!(
            k.conflicts(),
            [(
                "Alt+E".to_string(),
                ["page.new", "new.component", "new.unit"]
                    .map(String::from)
                    .to_vec()
            )]
        );
        assert_eq!(
            k.active(&[], |_| true),
            [("page.new".to_string(), "Alt+E".to_string())]
        );
        // The stored form keeps a sequence, and moving the key frees it from all.
        k.assign("page.new", "Alt+E", true).unwrap();
        assert_eq!(k.overrides(), "new.component=;new.unit=;page.new=Alt+E");
        k.assign("page.new", "Alt+E P", true).unwrap();
        assert_eq!(k.keys("page.new"), ["Alt+E P"]);
        let mut again = Keymap::from_defs(defs.iter());
        again.apply_overrides(&k.overrides());
        assert_eq!(again, k);
    }

    #[test]
    fn parses_common_shortcuts() {
        let z = parse("Ctrl+Z").unwrap();
        assert_eq!(z.logical_key, Key::Z);
        assert!(z.modifiers.command);
        let sz = parse("Ctrl+Shift+Z").unwrap();
        assert!(sz.modifiers.shift && sz.modifiers.command);
        assert_eq!(parse("Delete").unwrap().logical_key, Key::Delete);
        assert_eq!(parse("F").unwrap().logical_key, Key::F);
        assert_eq!(parse("Alt+F4").unwrap().logical_key, Key::F4);
        assert!(parse("Ctrl+Nope").is_none());
    }
}
