//! The tokens clients come with (MCP-001, UI-052). The settings hold only a token's SHA-256
//! hash (ADR-0298): enough to know it again, useless to whoever reads the settings. A hash
//! without a salt is safe here because tokens are random, not chosen by people.

use seized_core::action::Effect;
use seized_core::value::Value;
use sha2::{Digest, Sha256};

use crate::mcp::TOKENS_SETTING;
use crate::state::AppState;

/// What a hashed token starts with in the settings.
const HASHED: &str = "sha256:";

pub(crate) fn random_token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

/// Whether two tokens are the same, in a time that does not tell how much of them is.
pub(crate) fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Token `token` as the settings keep it.
fn hashed(token: &str) -> String {
    use std::fmt::Write;
    let mut out = HASHED.to_string();
    for b in Sha256::digest(token.as_bytes()) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// A client of the token list.
#[derive(Debug, Clone, PartialEq)]
struct Client {
    name: String,
    /// The token's hash with [`HASHED`] before it.
    token: String,
    profile: Effect,
}

/// The clients of setting text `text`: `name token [profile]` per line, edit by default. A
/// token written in plain text counts as its hash.
fn clients(text: &str) -> Vec<Client> {
    text.lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            let name = w.next()?.to_string();
            let token = w.next()?;
            Some(Client {
                name,
                token: if token.starts_with(HASHED) {
                    token.to_string()
                } else {
                    hashed(token)
                },
                profile: w.next().and_then(Effect::of).unwrap_or(Effect::Edit),
            })
        })
        .collect()
}

fn setting_text(list: &[Client]) -> String {
    list.iter()
        .map(|c| format!("{} {} {}\n", c.name, c.token, c.profile.key()))
        .collect()
}

impl AppState {
    /// Adds a token for client `name` to the settings (MCP-001); the token, which only the
    /// caller ever sees.
    pub fn new_mcp_token(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return Err("A token's name is one word".into());
        }
        // The names of clients that come without a token of the list.
        if matches!(name, "stdio" | crate::remote::LOCAL_CLIENT) {
            return Err(format!("{name} is the program's own name for a client"));
        }
        let mut list = clients(&self.settings.text(TOKENS_SETTING));
        if list.iter().any(|c| c.name == name) {
            return Err(format!("There is a token named {name} already"));
        }
        let token = random_token();
        list.push(Client {
            name: name.to_string(),
            token: hashed(&token),
            profile: Effect::Edit,
        });
        self.set_setting(TOKENS_SETTING, Value::Text(setting_text(&list)))?;
        Ok(token)
    }

    /// Replaces tokens the settings hold in plain text, from an earlier version or typed in by
    /// hand, with their hashes. Run when a server that takes them starts.
    pub(crate) fn hash_plain_tokens(&mut self) -> Result<(), String> {
        let text = self.settings.text(TOKENS_SETTING);
        let plain = text.lines().any(|l| {
            l.split_whitespace()
                .nth(1)
                .is_some_and(|t| !t.starts_with(HASHED))
        });
        if !plain {
            return Ok(());
        }
        self.set_setting(TOKENS_SETTING, Value::Text(setting_text(&clients(&text))))
    }

    /// The client a token of the settings belongs to, with its profile: agents and programs
    /// under remote control alike (ADR-0223).
    pub(crate) fn token_client(&self, token: &str) -> Option<(String, Effect)> {
        let token = hashed(token);
        clients(&self.settings.text(TOKENS_SETTING))
            .into_iter()
            .find(|c| same_token(&c.token, &token))
            .map(|c| (c.name, c.profile))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn tokens_are_known_again_but_not_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let token = s.new_mcp_token("assistant").unwrap();
        assert!(!s.settings.text(TOKENS_SETTING).contains(&token));
        assert_eq!(
            s.token_client(&token),
            Some(("assistant".into(), Effect::Edit))
        );
        // The hash itself opens nothing.
        let kept = clients(&s.settings.text(TOKENS_SETTING))[0].token.clone();
        assert_eq!(s.token_client(&kept), None);
        // Plain tokens of an earlier version keep working and are hashed.
        s.settings
            .set(TOKENS_SETTING, Value::Text("old secret read\n".into()))
            .unwrap();
        s.hash_plain_tokens().unwrap();
        assert!(!s.settings.text(TOKENS_SETTING).contains("secret"));
        assert_eq!(s.token_client("secret"), Some(("old".into(), Effect::Read)));
    }
}
