//! Shared typography for native widgets and painter-drawn chart text.
//! The original IBM font files and their OFL are in assets/fonts.
use std::sync::LazyLock;

use egui::{FontData, FontDefinitions, FontFamily, FontId, FontTweak, RichText};

const REGULAR: &str = "IBM Plex Sans JP Regular";
const MEDIUM: &str = "IBM Plex Sans JP Medium";
const MONO: &str = "IBM Plex Mono Regular";
static MEDIUM_FAMILY: LazyLock<FontFamily> = LazyLock::new(|| FontFamily::Name(MEDIUM.into()));

pub(crate) const BODY: FontId = FontId::proportional(13.0);
pub(crate) const LEGEND: FontId = FontId::proportional(12.0);
pub(crate) const SMALL: FontId = FontId::proportional(11.0);
pub(crate) const NUMBER: FontId = FontId::monospace(12.0);
pub(crate) const SMALL_NUMBER: FontId = FontId::monospace(11.0);

pub(crate) fn heading() -> FontId {
    FontId::new(14.0, MEDIUM_FAMILY.clone())
}

pub(crate) fn emphasis() -> FontId {
    FontId::new(BODY.size, MEDIUM_FAMILY.clone())
}

pub(crate) fn button(text: impl Into<String>, selected: bool) -> RichText {
    RichText::new(text).font(if selected { emphasis() } else { BODY })
}

/// Register once on the creation context, before laying out the first frame.
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Both JP faces have a 1060/-440 hhea box on a 1000-unit em. Its centre
    // is 310 units above the baseline, versus 366 for capitals and ~380 for
    // kana/kanji. Shift both scripts together, preserving advances and leading.
    let sans = |bytes: &'static [u8]| {
        FontData::from_static(bytes).tweak(FontTweak {
            y_offset_factor: 0.06,
            ..Default::default()
        })
    };
    for (name, data) in [
        (
            REGULAR,
            sans(include_bytes!(
                "../../assets/fonts/IBMPlexSansJP-Regular.ttf"
            )),
        ),
        (
            MEDIUM,
            sans(include_bytes!(
                "../../assets/fonts/IBMPlexSansJP-Medium.ttf"
            )),
        ),
        (
            MONO,
            FontData::from_static(include_bytes!("../../assets/fonts/IBMPlexMono-Regular.ttf")),
        ),
    ] {
        fonts.font_data.insert(name.into(), data.into());
    }

    // Keep egui's bundled icons and monochrome emoji, sharing the same faces
    // across families. Mono falls back to JP for non-ASCII units and symbols.
    let mut symbols = fonts.families[&FontFamily::Proportional].clone();
    symbols.retain(|name| name != "Ubuntu-Light");
    fonts.font_data.remove("Ubuntu-Light");
    fonts.font_data.remove("Hack");
    for (family, mut faces) in [
        (FontFamily::Proportional, vec![REGULAR.to_owned()]),
        (MEDIUM_FAMILY.clone(), vec![MEDIUM.to_owned()]),
        (
            FontFamily::Monospace,
            vec![MONO.to_owned(), REGULAR.to_owned()],
        ),
    ] {
        faces.extend_from_slice(&symbols);
        fonts.families.insert(family, faces);
    }
    ctx.set_fonts(fonts);
}
