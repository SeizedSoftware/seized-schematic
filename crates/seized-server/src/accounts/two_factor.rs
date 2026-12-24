//! Two factors (CLD-011): the codes of an authenticator app (TOTP, RFC 6238: SHA-1, six
//! digits, 30 seconds, as every such app reads them) and the recovery codes.

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_accounts::Enrollment;

use crate::{ApiError, hash, internal, now};

const STEP: i64 = 30;
/// Recovery codes made when two factors are switched on.
const CODES: usize = 10;
/// How many of them may be used until they are switched off again (CLD-011).
const MOST_USED: i64 = 5;

const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

fn base32(bytes: &[u8]) -> String {
    let (mut out, mut buffer, mut bits) = (String::new(), 0u32, 0);
    for b in bytes {
        buffer = (buffer << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(BASE32[(buffer >> bits) as usize & 31]));
        }
    }
    if bits > 0 {
        out.push(char::from(BASE32[(buffer << (5 - bits)) as usize & 31]));
    }
    out
}

fn from_base32(text: &str) -> Vec<u8> {
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0);
    for c in text.bytes() {
        let Some(v) = BASE32.iter().position(|b| *b == c) else {
            continue;
        };
        buffer = (buffer << 5) | v as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

/// The code of time step `step` for the secret `secret` (base 32).
fn code_at(secret: &str, step: i64) -> String {
    let key = ring::hmac::Key::new(
        ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        &from_base32(secret),
    );
    let tag = ring::hmac::sign(&key, &step.to_be_bytes());
    let tag = tag.as_ref();
    let at = usize::from(tag[tag.len() - 1] & 15);
    let n = u32::from_be_bytes([tag[at] & 0x7f, tag[at + 1], tag[at + 2], tag[at + 3]]);
    format!("{:06}", n % 1_000_000)
}

/// The code an authenticator app shows for `secret` at `time` (seconds since 1970).
pub fn totp(secret: &str, time: i64) -> String {
    code_at(secret, time.div_euclid(STEP))
}

/// The time step whose code `code` is, one step early or late allowed for a clock that is
/// off, but none up to `used`: each code works once.
fn step_of(secret: &str, code: &str, time: i64, used: i64) -> Option<i64> {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    let step = time.div_euclid(STEP);
    (step - 1..=step + 1)
        .filter(|s| *s > used)
        .find(|s| same(&code_at(secret, *s), &code))
}

/// Whether `a` is `b`, in the same time wherever they differ.
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// Whether identity `id` has two factors.
pub(crate) fn enabled(c: &Connection, id: &str) -> Result<bool, ApiError> {
    Ok(c.query_row(
        "SELECT totp IS NOT NULL FROM native_accounts WHERE identity = ?1",
        params![id],
        |r| r.get(0),
    )
    .optional()
    .map_err(internal)?
    .unwrap_or(false))
}

fn random<const N: usize>() -> Result<[u8; N], ApiError> {
    use ring::rand::SecureRandom;
    let mut bytes = [0; N];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| internal("The system gives no random numbers"))?;
    Ok(bytes)
}

/// A random number of six digits, each equally likely.
pub(crate) fn six_digits() -> Result<String, ApiError> {
    // 2^64 is so much more than a million that the remainder favours none noticeably.
    let n = u64::from_be_bytes(random()?);
    Ok(format!("{:06}", n % 1_000_000))
}

/// Starts switching two factors on for `id` with address `email`: a secret that counts once a
/// code of it is entered.
pub(crate) fn start(c: &Connection, id: &str, email: &str) -> Result<Enrollment, ApiError> {
    let secret = base32(&random::<20>()?);
    c.execute(
        "UPDATE native_accounts SET pending_totp = ?2 WHERE identity = ?1",
        params![id, secret],
    )
    .map_err(internal)?;
    let issuer = "Seized%20Schematic";
    let label: String = email
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._@".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let uri = format!("otpauth://totp/{issuer}:{label}?secret={secret}&issuer={issuer}");
    let svg = qr(&uri)?;
    Ok(Enrollment { secret, uri, svg })
}

/// `text` as a QR code in SVG.
fn qr(text: &str) -> Result<String, ApiError> {
    use std::fmt::Write;
    let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).map_err(internal)?;
    let mut path = String::new();
    for y in 0..q.size() {
        for x in (0..q.size()).filter(|x| q.get_module(*x, y)) {
            let _ = write!(path, "M{},{}h1v1h-1z", x + 4, y + 4);
        }
    }
    let size = q.size() + 8;
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><path fill=\"#fff\" d=\"M0 0h{size}v{size}H0z\"/><path d=\"{path}\"/></svg>"
    ))
}

/// Switches two factors on when `code` fits the secret [`start`] gave: the recovery codes.
pub(crate) fn confirm(c: &Connection, id: &str, code: &str) -> Result<Vec<String>, ApiError> {
    let pending: Option<String> = c
        .query_row(
            "SELECT pending_totp FROM native_accounts WHERE identity = ?1",
            params![id],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?
        .flatten();
    let secret = pending.ok_or_else(|| crate::storage::bad("Scan the QR code first"))?;
    let step = step_of(&secret, code, now(), 0).ok_or_else(wrong)?;
    c.execute(
        "UPDATE native_accounts SET totp = ?2, totp_step = ?3, pending_totp = NULL,
             recovery_used = 0 WHERE identity = ?1",
        params![id, secret, step],
    )
    .map_err(internal)?;
    c.execute(
        "DELETE FROM recovery_codes WHERE identity = ?1",
        params![id],
    )
    .map_err(internal)?;
    let mut codes = Vec::new();
    for _ in 0..CODES {
        // 80 random bits: nobody guesses them, so their hash needs no salt.
        let text = base32(&random::<10>()?);
        let code = format!("{}-{}", &text[..8], &text[8..]);
        c.execute(
            "INSERT INTO recovery_codes (identity, hash) VALUES (?1, ?2)",
            params![id, hash(&plain(&code))],
        )
        .map_err(internal)?;
        codes.push(code);
    }
    Ok(codes)
}

fn wrong() -> ApiError {
    ApiError(
        axum::http::StatusCode::FORBIDDEN,
        "The code is wrong or was used before".into(),
    )
}

/// A recovery code as it is hashed: however somebody types it.
fn plain(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

/// Checks `code` of identity `id`, from the app or a recovery code, and uses it up. The
/// caller counts the attempt.
pub(crate) fn check(c: &Connection, id: &str, code: &str) -> Result<(), ApiError> {
    let (secret, used, recovered): (Option<String>, i64, i64) = c
        .query_row(
            "SELECT totp, totp_step, recovery_used FROM native_accounts WHERE identity = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(internal)?;
    let Some(secret) = secret else {
        return Ok(());
    };
    if let Some(step) = step_of(&secret, code, now(), used) {
        c.execute(
            "UPDATE native_accounts SET totp_step = ?2 WHERE identity = ?1",
            params![id, step],
        )
        .map_err(internal)?;
        return Ok(());
    }
    let known: bool = c
        .query_row(
            "SELECT COUNT(*) FROM recovery_codes WHERE identity = ?1 AND hash = ?2",
            params![id, hash(&plain(code))],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)
        .map_err(internal)?;
    if !known {
        return Err(wrong());
    }
    if recovered >= MOST_USED {
        return Err(ApiError(
            axum::http::StatusCode::FORBIDDEN,
            format!("{MOST_USED} recovery codes were used: no more are taken"),
        ));
    }
    c.execute(
        "DELETE FROM recovery_codes WHERE identity = ?1 AND hash = ?2",
        params![id, hash(&plain(code))],
    )
    .map_err(internal)?;
    c.execute(
        "UPDATE native_accounts SET recovery_used = recovery_used + 1 WHERE identity = ?1",
        params![id],
    )
    .map_err(internal)?;
    Ok(())
}

/// Switches two factors off.
pub(crate) fn disable(c: &Connection, id: &str) -> Result<(), ApiError> {
    c.execute(
        "UPDATE native_accounts SET totp = NULL, totp_step = 0, pending_totp = NULL,
             recovery_used = 0 WHERE identity = ?1",
        params![id],
    )
    .map_err(internal)?;
    c.execute(
        "DELETE FROM recovery_codes WHERE identity = ?1",
        params![id],
    )
    .map_err(internal)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_those_of_the_standard() {
        // RFC 6238, appendix B, for SHA-1: the last six of the eight digits.
        let secret = base32(b"12345678901234567890");
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(from_base32(&secret), b"12345678901234567890");
        for (time, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
        ] {
            assert_eq!(totp(&secret, time), code);
        }
    }

    #[test]
    fn a_code_holds_a_step_either_way_and_once() {
        let secret = base32(b"12345678901234567890");
        let code = totp(&secret, 3000);
        let step = step_of(&secret, &code, 3029, 0).unwrap();
        assert_eq!(step_of(&secret, &code, 3031, 0), Some(step));
        assert_eq!(step_of(&secret, &code, 2999, 0), Some(step));
        assert_eq!(step_of(&secret, &code, 3060, 0), None);
        assert_eq!(step_of(&secret, &code, 3029, step), None);
        assert_eq!(step_of(&secret, "", 3029, 0), None);
    }
}
