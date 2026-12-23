//! Reading the parameters of an action's call: what every action module shares, so a
//! wrong value is refused in the same words everywhere.

use seized_core::action::{ActionContext, ActionError};

pub(crate) fn invalid(m: impl Into<String>) -> ActionError {
    ActionError::InvalidArgument(m.into())
}

pub(crate) fn failed(m: String) -> ActionError {
    ActionError::Failed(m)
}

/// A parameter that was given a value.
pub(crate) fn given<'a>(c: &'a ActionContext, name: &str) -> Option<&'a str> {
    c.get(name).filter(|v| !v.is_empty())
}

/// A yes/no parameter: 1 or 0, `default` when absent.
pub(crate) fn flag(c: &ActionContext, name: &str, default: bool) -> Result<bool, ActionError> {
    match given(c, name) {
        None => Ok(default),
        Some("1") => Ok(true),
        Some("0") => Ok(false),
        Some(other) => Err(invalid(format!("{name} is 0 or 1, not '{other}'"))),
    }
}

/// A number parameter, when given.
pub(crate) fn number<T: std::str::FromStr>(
    c: &ActionContext,
    name: &str,
) -> Result<Option<T>, ActionError> {
    given(c, name)
        .map(|v| {
            v.trim()
                .parse()
                .map_err(|_| invalid(format!("{name} is a number, not '{v}'")))
        })
        .transpose()
}

/// A whole number at least 1, `1` when absent.
pub(crate) fn counter(c: &ActionContext, name: &str) -> Result<u64, ActionError> {
    match given(c, name) {
        None => Ok(1),
        Some(v) => v
            .trim()
            .parse()
            .ok()
            .filter(|n| *n >= 1)
            .ok_or_else(|| invalid(format!("{name} is a whole number from 1, not '{v}'"))),
    }
}

/// The choice whose code the parameter names, `default` when absent.
pub(crate) fn coded<T: Copy>(
    c: &ActionContext,
    name: &str,
    default: T,
    codes: &[(&str, T)],
) -> Result<T, ActionError> {
    let Some(v) = given(c, name) else {
        return Ok(default);
    };
    codes
        .iter()
        .find(|(code, _)| code.eq_ignore_ascii_case(v))
        .map(|(_, t)| *t)
        .ok_or_else(|| {
            let known: Vec<&str> = codes.iter().map(|(code, _)| *code).collect();
            invalid(format!("{name} is {}, not '{v}'", known.join(", ")))
        })
}

/// The values of `name`, `name1`, `name2`, …: a parameter given once or numbered.
pub(crate) fn numbered<'a>(c: &'a ActionContext, name: &str) -> Vec<&'a str> {
    given(c, name)
        .into_iter()
        .chain(
            (1..)
                .map_while(|n: u32| c.get(&format!("{name}{n}")))
                .filter(|v| !v.is_empty()),
        )
        .collect()
}

/// The property keys a parameter lists, separated by `;`.
pub(crate) fn keys(c: &ActionContext, name: &str) -> Vec<String> {
    given(c, name)
        .into_iter()
        .flat_map(|v| v.split(';'))
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .collect()
}
