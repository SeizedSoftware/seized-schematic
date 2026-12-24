//! The production client's administration (T12.13, ADR-0213; spec BLD-050, BLD-051): the
//! organization's production settings (access code, working directory, storage clean-up,
//! mail server, help URL) with their rules, and which orders a clean-up removes.

use serde::{Deserialize, Serialize};

use crate::prod_order::OrderSummary;

/// The access code a new organization starts with (BLD-050); it should be changed.
pub const INITIAL_ACCESS_CODE: &str = "0000";

/// The shortest access code (BLD-050).
pub const MIN_ACCESS_CODE: usize = 4;

/// Storage clean-up (BLD-050): keep at most this many orders, remove orders idle this many
/// days; none is unlimited, and at least one is finite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cleanup {
    pub max_orders: Option<u32>,
    pub idle_days: Option<u32>,
}

/// How mails go out (BLD-050).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailServer {
    pub address: String,
    pub port: u16,
    /// none, starttls or tls.
    pub encryption: String,
    pub sender: String,
    pub from: String,
    /// Kept by the server, never sent back; empty in answers.
    #[serde(default)]
    pub password: String,
}

/// The organization's production settings (BLD-050), as the administration edits them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductionSettings {
    /// Where archives and spreadsheets are read from: a local or UNC path.
    #[serde(default)]
    pub working_directory: String,
    #[serde(default)]
    pub cleanup: Cleanup,
    #[serde(default)]
    pub mail: MailServer,
    #[serde(default)]
    pub help_url: String,
    /// The page of a part in a parts portal (BLD-035), with `{part}` for its number.
    #[serde(default)]
    pub parts_url: String,
    /// The tags feature (BLD-034): on or off, and the tags, at most five.
    #[serde(default)]
    pub tags_enabled: bool,
    #[serde(default)]
    pub tags: Vec<crate::prod_notes::Tag>,
    /// The workplaces and their devices (BLD-048).
    #[serde(default)]
    pub workplaces: crate::prod_devices::Workplaces,
    /// The workflow switches (BLD-046).
    #[serde(default)]
    pub workflow: crate::prod_schemes::Workflow,
    /// The column, property and button schemes (BLD-047).
    #[serde(default)]
    pub schemes: crate::prod_schemes::Schemes,
}

/// A change of the settings: the settings, and a new access code if one is set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsChange {
    pub settings: ProductionSettings,
    #[serde(default)]
    pub new_access_code: Option<String>,
}

/// An administrative request (BLD-050): the access code, and what it asks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Admin<T> {
    pub code: String,
    pub request: T,
}

/// What every user sees of the settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Help {
    pub help_url: String,
}

/// Checks access code `code` (BLD-050: at least four characters, no spaces at its ends).
pub fn check_access_code(code: &str) -> Result<(), String> {
    if code.chars().count() < MIN_ACCESS_CODE {
        return Err(format!(
            "An access code has at least {MIN_ACCESS_CODE} characters"
        ));
    }
    if code.trim() != code {
        return Err("An access code neither starts nor ends with a space".into());
    }
    Ok(())
}

impl ProductionSettings {
    /// Refuses settings the administration may not store (BLD-050): a clean-up with both
    /// thresholds unlimited, a mail server without a port, a help URL that is no web address.
    pub fn check(&self) -> Result<(), String> {
        if self.cleanup.max_orders.is_none() && self.cleanup.idle_days.is_none() {
            return Err("A clean-up limits the order count, the idle days or both".into());
        }
        if self.cleanup.max_orders == Some(0) {
            return Err("A clean-up keeps at least one order".into());
        }
        if !self.mail.address.trim().is_empty() && self.mail.port == 0 {
            return Err("The mail server needs a port".into());
        }
        if !matches!(
            self.mail.encryption.as_str(),
            "" | "none" | "starttls" | "tls"
        ) {
            return Err(format!(
                "{} is no encryption: none, starttls or tls",
                self.mail.encryption
            ));
        }
        if self.tags.len() > crate::prod_notes::MAX_TAGS {
            return Err(format!(
                "There are at most {} tags",
                crate::prod_notes::MAX_TAGS
            ));
        }
        self.workplaces.check()?;
        self.schemes.check(&self.workflow, &self.workplaces)?;
        let web = |url: &str| {
            let url = url.trim();
            url.is_empty() || url.starts_with("https://") || url.starts_with("http://")
        };
        if !web(&self.help_url) {
            return Err("The help URL is a web address".into());
        }
        let parts = self.parts_url.trim();
        if !web(parts) || (!parts.is_empty() && !parts.contains("{part}")) {
            return Err("The parts portal is a web address with {part} in it".into());
        }
        Ok(())
    }
}

impl Default for Cleanup {
    fn default() -> Self {
        // What a new organization starts with: orders idle for a year go.
        Cleanup {
            max_orders: None,
            idle_days: Some(365),
        }
    }
}

/// The orders clean-up `c` removes from `orders` at `now` (seconds since 1970): those idle
/// longer than the days allowed, then the least recently edited until the count fits.
/// Orders in use are never removed, and count.
pub fn cleanup(c: &Cleanup, orders: &[OrderSummary], now: i64) -> Vec<String> {
    let mut gone: Vec<String> = Vec::new();
    let mut kept: Vec<&OrderSummary> = Vec::new();
    for o in orders {
        let idle = c
            .idle_days
            .is_some_and(|d| now - o.edited > i64::from(d) * 24 * 3600);
        if idle && o.in_use_by.is_none() {
            gone.push(o.id.clone());
        } else {
            kept.push(o);
        }
    }
    if let Some(max) = c.max_orders {
        // The oldest go first until the count fits; an order in use stays and counts.
        let mut over = kept.len().saturating_sub(max as usize);
        kept.sort_by_key(|o| o.edited);
        for o in kept {
            if over == 0 {
                break;
            }
            if o.in_use_by.is_none() {
                gone.push(o.id.clone());
                over -= 1;
            }
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prod_order::OrderStatus;

    fn order(id: &str, edited: i64, in_use: bool) -> OrderSummary {
        OrderSummary {
            instructions: Default::default(),
            id: id.into(),
            name: id.into(),
            workplaces: Vec::new(),
            status: OrderStatus::Created,
            in_use_by: in_use.then(|| "ann".into()),
            in_use_name: String::new(),
            edited,
        }
    }

    #[test]
    fn access_codes_have_at_least_four_characters() {
        // BLD-050 AC.
        assert!(check_access_code("123").is_err());
        assert!(check_access_code(" 1234").is_err());
        check_access_code("1234").unwrap();
        check_access_code(INITIAL_ACCESS_CODE).unwrap();
    }

    #[test]
    fn a_cleanup_has_a_finite_threshold() {
        // BLD-050 AC: both unlimited is refused.
        let mut s = ProductionSettings::default();
        s.check().unwrap();
        s.cleanup = Cleanup {
            max_orders: None,
            idle_days: None,
        };
        assert!(s.check().unwrap_err().contains("clean-up"));
        s.cleanup.max_orders = Some(0);
        assert!(s.check().is_err());
        s.cleanup.max_orders = Some(100);
        s.check().unwrap();
        s.mail.address = "smtp.example.com".into();
        assert!(s.check().is_err(), "no port");
        s.mail.port = 587;
        s.mail.encryption = "rot13".into();
        assert!(s.check().is_err());
        s.mail.encryption = "starttls".into();
        s.help_url = "help".into();
        assert!(s.check().is_err());
        s.help_url = "https://help.example.com".into();
        s.check().unwrap();
    }

    #[test]
    fn a_cleanup_removes_idle_then_the_oldest_beyond_the_count() {
        let day = 24 * 3600;
        let now = 100 * day;
        let orders = [
            order("old", now - 40 * day, false),
            order("old-in-use", now - 40 * day, true),
            order("a", now - 3 * day, false),
            order("b", now - 2 * day, false),
            order("c", now - day, false),
        ];
        let c = Cleanup {
            max_orders: Some(2),
            idle_days: Some(30),
        };
        // The order in use stays and counts: of the other three, the two oldest go.
        assert_eq!(cleanup(&c, &orders, now), ["old", "a", "b"]);
        let count_only = Cleanup {
            max_orders: Some(4),
            idle_days: None,
        };
        assert!(cleanup(&count_only, &orders, now).contains(&"old".to_string()));
    }
}
