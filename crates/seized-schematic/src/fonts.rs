//! The fonts of the font slots (T2.15; spec GED-053; ADR-0009): installed families are found
//! and loaded through fontique (already in the build for egui's system font fallback) and
//! registered with egui under a family of their own on first use.

use std::collections::HashSet;

use eframe::egui::{self, FontData, FontFamily};

/// Where fonts come from: the computer's fonts, or a fixed set in tests (CI machines have
/// different fonts installed).
pub trait FontSource {
    /// The installed family names.
    fn families(&mut self) -> Vec<String>;
    /// The face of `family` nearest the style, and whether it is an italic face (else the
    /// renderer slants it).
    fn load(&mut self, family: &str, bold: bool, italic: bool) -> Option<(FontData, bool)>;
}

/// The computer's fonts. Enumerating them takes a moment, so it happens on first use.
#[derive(Default)]
pub struct SystemFonts {
    collection: Option<fontique::Collection>,
    cache: fontique::SourceCache,
}

impl SystemFonts {
    fn collection(&mut self) -> &mut fontique::Collection {
        self.collection.get_or_insert_with(|| {
            fontique::Collection::new(fontique::CollectionOptions {
                shared: false,
                system_fonts: true,
            })
        })
    }
}

impl FontSource for SystemFonts {
    fn families(&mut self) -> Vec<String> {
        self.collection()
            .family_names()
            .map(str::to_string)
            .collect()
    }

    fn load(&mut self, family: &str, bold: bool, italic: bool) -> Option<(FontData, bool)> {
        use fontique::{FontStyle, FontWeight, FontWidth};
        let info = self.collection().family_by_name(family)?;
        let weight = if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        };
        let style = if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let font = info
            .match_font(FontWidth::NORMAL, style, weight, false)?
            .clone();
        let face_italic = font.style() != FontStyle::Normal;
        let (blob, _) = font.load(Some(&mut self.cache))?.into_raw_parts();
        Some((FontData::from_blob(blob, font.index()), face_italic))
    }
}

/// The font a text is drawn in.
#[derive(Debug, Clone, PartialEq)]
pub struct TextFont {
    pub family: FontFamily,
    /// The face is italic: egui need not slant it.
    pub italic_face: bool,
    /// An "@" font (GED-009): East Asian characters stand turned a quarter to the left of
    /// the line, upright when the text runs downwards (angle -90).
    pub vertical: bool,
}

/// The fonts in use: what is installed, and which faces egui already has.
pub struct FontLibrary {
    source: Box<dyn FontSource>,
    families: Option<Vec<String>>,
    /// egui family names already handed to egui, with whether the face is italic.
    added: std::collections::HashMap<String, bool>,
    /// Families asked for that are not installed (or failed to load): asked once.
    missing: HashSet<String>,
}

impl FontLibrary {
    pub fn new(source: Box<dyn FontSource>) -> Self {
        FontLibrary {
            source,
            families: None,
            added: Default::default(),
            missing: Default::default(),
        }
    }

    /// The installed families, sorted.
    pub fn families(&mut self) -> &[String] {
        self.families.get_or_insert_with(|| {
            let mut v = self.source.families();
            v.sort_by_key(|f| f.to_lowercase());
            v.dedup();
            v
        })
    }

    /// Whether `family` is installed. "@Name" (a vertical font, GED-009) is installed when
    /// Name is.
    pub fn installed(&mut self, family: &str) -> bool {
        let family = family.strip_prefix('@').unwrap_or(family);
        self.families().iter().any(|f| f == family)
    }

    /// The font file of `family` ("@" names their family) in the style, and whether it is
    /// an italic face: what PDF export embeds (T2.23).
    pub fn load(&mut self, family: &str, bold: bool, italic: bool) -> Option<(FontData, bool)> {
        let family = family.strip_prefix('@').unwrap_or(family);
        if !self.installed(family) {
            return None;
        }
        self.source.load(family, bold, italic)
    }

    /// The egui family to draw `family` in the style, and whether it is an italic face.
    /// `None` until egui has it: the first call hands the face to egui, which takes it from
    /// the next frame on.
    pub fn family(
        &mut self,
        ctx: &egui::Context,
        family: &str,
        bold: bool,
        italic: bool,
    ) -> Option<(FontFamily, bool)> {
        // "@Name" draws in Name's faces; only the layout differs.
        let family = family.strip_prefix('@').unwrap_or(family);
        let key = format!("slot:{family}:{}{}", u8::from(bold), u8::from(italic));
        let egui_family = FontFamily::Name(key.as_str().into());
        if let Some(face_italic) = self.added.get(&key) {
            let ready = ctx.fonts(|f| f.families().contains(&egui_family));
            return ready.then_some((egui_family, *face_italic));
        }
        if self.missing.contains(&key) {
            return None;
        }
        let Some((data, face_italic)) = self
            .installed(family)
            .then(|| self.source.load(family, bold, italic))
            .flatten()
        else {
            self.missing.insert(key);
            return None;
        };
        ctx.add_font(egui::epaint::text::FontInsert {
            name: key.clone(),
            data,
            families: vec![egui::epaint::text::InsertFontFamily {
                family: egui_family,
                priority: egui::epaint::text::FontPriority::Highest,
            }],
        });
        // egui takes the font at the start of the next pass, but does not ask for one.
        ctx.request_repaint();
        self.added.insert(key, face_italic);
        None
    }
}

impl crate::state::AppState {
    /// The family of font slot `slot` (GED-053): `None` for the built-in font.
    pub fn slot_family(&mut self, slot: i64) -> Option<String> {
        let fonts = &mut self.fonts;
        seized_core::text::slot_family(&self.settings, slot, &mut |f| fonts.installed(f))
    }

    /// How to draw a text of `slot` in the style; `None`: the built-in font (also while a
    /// font is being loaded).
    pub fn text_font(
        &mut self,
        ctx: &egui::Context,
        slot: i64,
        bold: bool,
        italic: bool,
    ) -> Option<TextFont> {
        let name = self.slot_family(slot)?;
        let (family, italic_face) = self.fonts.family(ctx, &name, bold, italic)?;
        Some(TextFont {
            family,
            italic_face,
            vertical: name.starts_with('@'),
        })
    }
}

#[cfg(test)]
pub mod testing {
    use super::*;

    /// Two families made of egui's bundled fonts: "Test Sans" and "Test Mono".
    pub struct TestFonts;

    impl FontSource for TestFonts {
        fn families(&mut self) -> Vec<String> {
            vec!["Test Sans".into(), "Test Mono".into()]
        }

        fn load(&mut self, family: &str, _bold: bool, _italic: bool) -> Option<(FontData, bool)> {
            let bundled = egui::FontDefinitions::default();
            let name = match family {
                "Test Sans" => "Ubuntu-Light",
                "Test Mono" => "Hack",
                _ => return None,
            };
            Some(((*bundled.font_data[name]).clone(), false))
        }
    }
}
