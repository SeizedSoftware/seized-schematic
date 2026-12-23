//! Base64 (RFC 4648, standard alphabet, padded): embedded glTF buffers (ADR-0143) and mesh
//! bodies embedded in library windows (ADR-0161).

const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let b = [c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0)];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= c.len() {
                out.push(T[((v >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of `text`; whitespace is skipped, anything else outside the alphabet refused.
pub fn decode(text: &str) -> Result<Vec<u8>, String> {
    let value = |c: u8| -> Result<u32, String> {
        T.iter()
            .position(|t| *t == c)
            .map(|p| p as u32)
            .ok_or_else(|| format!("Not base64: {:?}", c as char))
    };
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks(4) {
        let pad = chunk.iter().rev().take_while(|c| **c == b'=').count();
        if chunk.len() < 2 || pad > 2 {
            return Err("Truncated base64".into());
        }
        let mut v = 0u32;
        for (k, c) in chunk.iter().enumerate() {
            v |= if *c == b'=' { 0 } else { value(*c)? } << (18 - 6 * k);
        }
        let n = chunk.len() - 1 - pad;
        out.extend_from_slice(&v.to_be_bytes()[1..1 + n]);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_padding() {
        assert_eq!(encode(b"Man"), "TWFu");
        assert_eq!(encode(b"Ma"), "TWE=");
        assert_eq!(encode(b"M"), "TQ==");
        for s in [&b""[..], b"M", b"Ma", b"Man", b"Many bytes\x00\xff"] {
            assert_eq!(decode(&encode(s)).unwrap(), s);
        }
        assert!(decode("TW!u").is_err());
    }
}
