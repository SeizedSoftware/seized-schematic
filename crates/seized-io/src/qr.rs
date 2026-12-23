//! QR code modules (GED-047, GED-048).

/// The modules of a QR code for `text`: its side and whether each module (row by row from
/// the top) is dark. `shift_jis` encodes the text as Shift JIS instead of UTF-8 (GED-048).
pub fn modules(text: &str, shift_jis: bool) -> Option<(usize, Vec<bool>)> {
    use qrcodegen::{QrCode, QrCodeEcc};
    let code = if shift_jis {
        let (bytes, _, _) = encoding_rs::SHIFT_JIS.encode(text);
        QrCode::encode_binary(&bytes, QrCodeEcc::Medium).ok()?
    } else {
        QrCode::encode_text(text, QrCodeEcc::Medium).ok()?
    };
    let n = code.size();
    let dark = (0..n)
        .flat_map(|y| (0..n).map(move |x| (x, y)))
        .map(|(x, y)| code.get_module(x, y))
        .collect();
    Some((n as usize, dark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_encode_utf8_and_shift_jis() {
        let (n, dark) = modules("https://plant.example", false).unwrap();
        assert_eq!(dark.len(), n * n);
        assert!(n >= 21, "version 1 or larger");
        // The finder pattern's corner module is dark.
        assert!(dark[0]);
        // "Motor" in Japanese, escaped: the bundled-font check scans literals for UI text.
        let (m, _) = modules("\u{96fb}\u{52d5}\u{6a5f}", true).unwrap();
        assert!(m >= 21);
        assert!(
            modules("", false).is_some(),
            "an empty content gives an empty code"
        );
    }
}
