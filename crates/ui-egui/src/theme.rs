//! LedgerCraft's own palette. Colours are defined here and nowhere else.

use std::sync::Arc;

use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};

// ----- themes -------------------------------------------------------------------

/// A colour theme, chosen in Help > Preferences > Appearance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThemeId {
    /// Harbor blue on light grey: LedgerCraft's look since 0.1.
    #[default]
    Harbor,
    Sandstone,
    Meadow,
    HighContrast,
    Night,
    Midnight,
}

impl ThemeId {
    pub(crate) const ALL: [Self; 6] = [
        Self::Harbor,
        Self::Sandstone,
        Self::Meadow,
        Self::HighContrast,
        Self::Night,
        Self::Midnight,
    ];

    pub(crate) fn palette(self) -> &'static Palette {
        match self {
            Self::Harbor => &HARBOR,
            Self::Sandstone => &SANDSTONE,
            Self::Meadow => &MEADOW,
            Self::HighContrast => &HIGH_CONTRAST,
            Self::Night => &NIGHT,
            Self::Midnight => &MIDNIGHT,
        }
    }

    pub(crate) fn is_dark(self) -> bool {
        self.palette().dark
    }
}

/// Every colour the app uses, for one theme.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Palette {
    pub(crate) name: &'static str,
    /// One line on what it is like, for the theme gallery.
    pub(crate) blurb: &'static str,
    /// Light text on dark backgrounds.
    pub(crate) dark: bool,
    /// Headings, links, selections and focus.
    pub(crate) accent: Color32,
    /// Behind selected and highlighted things.
    pub(crate) accent_soft: Color32,
    /// Negative amounts and errors.
    pub(crate) negative: Color32,
    pub(crate) positive: Color32,
    /// Cautions that are not errors, such as a weak password.
    pub(crate) warning: Color32,
    /// The empty part of a meter.
    pub(crate) track: Color32,
    /// The outline of entry boxes, buttons and drop-downs at rest.
    pub(crate) field_border: Color32,
    /// Hints and secondary text.
    pub(crate) muted: Color32,
    /// The side bar.
    pub(crate) nav_bg: Color32,
    pub(crate) nav_text: Color32,
    pub(crate) nav_hover: Color32,
    /// Behind the pages.
    pub(crate) page: Color32,
    /// Behind windows (Preferences, Make Recurring…).
    pub(crate) window: Color32,
    /// Home's cards and other raised panels.
    pub(crate) card: Color32,
    /// Inside entry boxes.
    pub(crate) field: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

const HARBOR: Palette = Palette {
    name: "Harbor",
    blurb: "Calm blue on light grey. The classic LedgerCraft look.",
    dark: false,
    accent: rgb(0x1f6f8b),
    accent_soft: rgb(0xd6eaf1),
    negative: rgb(0xb03030),
    positive: rgb(0x2e7d4f),
    warning: rgb(0xb96a00),
    track: rgb(0xdde1e6),
    field_border: rgb(0xb4bac2),
    muted: rgb(0x6b7280),
    nav_bg: rgb(0x1d2b36),
    nav_text: rgb(0xe8eef2),
    nav_hover: rgb(0x2c404f),
    page: rgb(0xf8f8f8),
    window: rgb(0xf8f8f8),
    card: rgb(0xffffff),
    field: rgb(0xffffff),
};

const SANDSTONE: Palette = Palette {
    name: "Sandstone",
    blurb: "Warm terracotta on cream, like paper ledgers.",
    dark: false,
    accent: rgb(0xa8502b),
    accent_soft: rgb(0xf3e1d6),
    negative: rgb(0xa12d2d),
    positive: rgb(0x3f7a3a),
    warning: rgb(0x9a5c00),
    track: rgb(0xe6ded5),
    field_border: rgb(0xc4b8aa),
    muted: rgb(0x6e6257),
    nav_bg: rgb(0x3b2f2a),
    nav_text: rgb(0xf4ece4),
    nav_hover: rgb(0x55453d),
    page: rgb(0xf7f2ec),
    window: rgb(0xf7f2ec),
    card: rgb(0xfffdf9),
    field: rgb(0xfffdf9),
};

const MEADOW: Palette = Palette {
    name: "Meadow",
    blurb: "Fresh green on soft white.",
    dark: false,
    accent: rgb(0x2d7a47),
    accent_soft: rgb(0xdcefe1),
    negative: rgb(0xb03a2e),
    positive: rgb(0x1e6b3a),
    warning: rgb(0x9a6200),
    track: rgb(0xdbe5dc),
    field_border: rgb(0xafc0b2),
    muted: rgb(0x5c6a60),
    nav_bg: rgb(0x1f3326),
    nav_text: rgb(0xe7f2ea),
    nav_hover: rgb(0x2f4a37),
    page: rgb(0xf5f8f5),
    window: rgb(0xf5f8f5),
    card: rgb(0xffffff),
    field: rgb(0xffffff),
};

const HIGH_CONTRAST: Palette = Palette {
    name: "High Contrast",
    blurb: "Black on white with strong colours, for the easiest reading.",
    dark: false,
    accent: rgb(0x00409e),
    accent_soft: rgb(0xcfe0ff),
    negative: rgb(0xa00000),
    positive: rgb(0x006400),
    warning: rgb(0x8a4b00),
    track: rgb(0xc8c8c8),
    field_border: rgb(0x404040),
    muted: rgb(0x3a3a3a),
    nav_bg: rgb(0x000000),
    nav_text: rgb(0xffffff),
    nav_hover: rgb(0x303030),
    page: rgb(0xffffff),
    window: rgb(0xffffff),
    card: rgb(0xffffff),
    field: rgb(0xffffff),
};

const NIGHT: Palette = Palette {
    name: "Night",
    blurb: "Dark grey and soft blue, easy on the eyes after hours.",
    dark: true,
    accent: rgb(0x5aaed2),
    accent_soft: rgb(0x1f3a46),
    negative: rgb(0xf07171),
    positive: rgb(0x5cc08a),
    warning: rgb(0xe0a040),
    track: rgb(0x3a3f45),
    field_border: rgb(0x4d545c),
    muted: rgb(0x9aa3ad),
    nav_bg: rgb(0x14181c),
    nav_text: rgb(0xdfe6ec),
    nav_hover: rgb(0x2a3138),
    page: rgb(0x1e2227),
    window: rgb(0x23272c),
    card: rgb(0x272c32),
    field: rgb(0x181b1f),
};

const MIDNIGHT: Palette = Palette {
    name: "Midnight",
    blurb: "Deep blue with bright accents.",
    dark: true,
    accent: rgb(0x7aa2f7),
    accent_soft: rgb(0x26324f),
    negative: rgb(0xf7768e),
    positive: rgb(0x9ece6a),
    warning: rgb(0xe0af68),
    track: rgb(0x33395a),
    field_border: rgb(0x474e72),
    muted: rgb(0x8b93b8),
    nav_bg: rgb(0x111326),
    nav_text: rgb(0xc8d3f5),
    nav_hover: rgb(0x262b4a),
    page: rgb(0x1a1b2e),
    window: rgb(0x1f2137),
    card: rgb(0x23253c),
    field: rgb(0x15162a),
};

thread_local! {
    /// The theme in use. The interface runs on one thread; tests each run
    /// on their own, so one test's theme never leaks into another's.
    static CURRENT: std::cell::Cell<ThemeId> = const { std::cell::Cell::new(ThemeId::Harbor) };
}

/// The palette of the theme in use.
pub(crate) fn palette() -> &'static Palette {
    CURRENT.with(std::cell::Cell::get).palette()
}

pub(crate) fn accent() -> Color32 {
    palette().accent
}
pub(crate) fn accent_soft() -> Color32 {
    palette().accent_soft
}
pub(crate) fn negative() -> Color32 {
    palette().negative
}
pub(crate) fn positive() -> Color32 {
    palette().positive
}
pub(crate) fn warning() -> Color32 {
    palette().warning
}
pub(crate) fn track() -> Color32 {
    palette().track
}
pub(crate) fn muted() -> Color32 {
    palette().muted
}
pub(crate) fn nav_bg() -> Color32 {
    palette().nav_bg
}
pub(crate) fn nav_text() -> Color32 {
    palette().nav_text
}

/// The side bar is dark, so its selected and hovered items need dark-friendly
/// backgrounds (the light theme's pale selection makes white text unreadable).
pub(crate) fn nav_visuals(ui: &mut egui::Ui) {
    let p = palette();
    let v = ui.visuals_mut();
    v.selection.bg_fill = p.accent;
    v.widgets.hovered.weak_bg_fill = p.nav_hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::NONE;
    v.widgets.active.weak_bg_fill = p.accent;
    // No outlines on the dark side bar (entry boxes elsewhere have them).
    v.widgets.inactive.bg_stroke = egui::Stroke::NONE;
}

/// The background of shaded rows for a Row Shading setting: a grey on
/// light themes; on dark ones the page lifted by as much as the grey is
/// below white, so stronger shading still means more contrast.
pub(crate) fn stripe_colour(p: &Palette, grey: u8) -> Color32 {
    if !p.dark {
        return Color32::from_gray(grey);
    }
    let lift = (255 - grey) / 3;
    let [r, g, b, _] = p.page.to_array();
    Color32::from_rgb(
        r.saturating_add(lift),
        g.saturating_add(lift),
        b.saturating_add(lift),
    )
}

/// Applies a theme to the whole app (both the main window and the
/// tutorial's), with the text darkness and row shading chosen.
pub(crate) fn set_theme(ctx: &egui::Context, id: ThemeId, text_grey: u8, stripe_grey: u8) {
    CURRENT.with(|c| c.set(id));
    let p = id.palette();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.page;
    v.window_fill = p.window;
    v.extreme_bg_color = p.card;
    v.faint_bg_color = stripe_colour(p, stripe_grey);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke.color = p.accent;
    v.hyperlink_color = p.accent;
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.negative;
    // One text colour everywhere; text with its own colour (side bar,
    // links, muted hints, negative amounts) keeps it.
    v.override_text_color = Some(text_colour_for(p, text_grey));
    // Entry boxes: filled with a thin outline, so they stand out on the
    // page and on shaded rows alike (focus still shows the accent outline).
    v.text_edit_bg_color = Some(p.field);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, p.field_border);
    ctx.global_style_mut(|style| style.visuals = v);
}

/// Inter by Rasmus Andersson, Regular and Light. SIL Open Font License 1.1;
/// see assets/fonts/OFL.txt and ATTRIBUTION.md.
const INTER: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_LIGHT: &[u8] = include_bytes!("../../../assets/fonts/Inter-Light.ttf");
/// The font's licence, which must travel with it (shown in Help > Licenses).
pub(crate) const INTER_LICENSE: &str = include_str!("../../../assets/fonts/OFL.txt");

/// The text font, chosen in Help > Preferences > Text: one LedgerCraft
/// bundles, or one already installed on this computer. Installed fonts are
/// read from their usual place at run time, never copied or bundled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Font {
    /// egui's built-in Ubuntu Light, as in LedgerCraft 0.2.
    Classic,
    Inter,
    #[default]
    InterLight,
    // Windows
    SegoeUi,
    SegoeUiSemilight,
    SegoeUiLight,
    Calibri,
    CalibriLight,
    Verdana,
    Tahoma,
    Arial,
    // Linux
    DejaVuSans,
    NotoSans,
    LiberationSans,
    Ubuntu,
    Cantarell,
}

/// Biggest font file LedgerCraft will read.
const MAX_FONT_BYTES: u64 = 50 * 1024 * 1024;

impl Font {
    /// Fonts that come with LedgerCraft, always available.
    pub(crate) const BUNDLED: [Self; 3] = [Self::Classic, Self::Inter, Self::InterLight];
    /// Fonts used when this computer has them installed.
    const SYSTEM: [Self; 13] = [
        Self::SegoeUi,
        Self::SegoeUiSemilight,
        Self::SegoeUiLight,
        Self::Calibri,
        Self::CalibriLight,
        Self::Verdana,
        Self::Tahoma,
        Self::Arial,
        Self::DejaVuSans,
        Self::NotoSans,
        Self::LiberationSans,
        Self::Ubuntu,
        Self::Cantarell,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic (Ubuntu Light)",
            Self::Inter => "Inter",
            Self::InterLight => "Inter Light",
            Self::SegoeUi => "Segoe UI",
            Self::SegoeUiSemilight => "Segoe UI Semilight",
            Self::SegoeUiLight => "Segoe UI Light",
            Self::Calibri => "Calibri",
            Self::CalibriLight => "Calibri Light",
            Self::Verdana => "Verdana",
            Self::Tahoma => "Tahoma",
            Self::Arial => "Arial",
            Self::DejaVuSans => "DejaVu Sans",
            Self::NotoSans => "Noto Sans",
            Self::LiberationSans => "Liberation Sans",
            Self::Ubuntu => "Ubuntu",
            Self::Cantarell => "Cantarell",
        }
    }

    /// Where an installed font may be, on the systems that have it.
    fn system_files(self) -> Vec<std::path::PathBuf> {
        use std::path::PathBuf;
        let windows = |file: &str| -> Vec<PathBuf> {
            windows_fonts_dir()
                .map(|dir| dir.join(file))
                .into_iter()
                .collect()
        };
        let linux = |paths: &[&str]| -> Vec<PathBuf> {
            if cfg!(target_os = "linux") {
                paths.iter().map(PathBuf::from).collect()
            } else {
                Vec::new()
            }
        };
        match self {
            Self::Classic | Self::Inter | Self::InterLight => Vec::new(),
            Self::SegoeUi => windows("segoeui.ttf"),
            Self::SegoeUiSemilight => windows("segoeuisl.ttf"),
            Self::SegoeUiLight => windows("segoeuil.ttf"),
            Self::Calibri => windows("calibri.ttf"),
            Self::CalibriLight => windows("calibril.ttf"),
            Self::Verdana => windows("verdana.ttf"),
            Self::Tahoma => windows("tahoma.ttf"),
            Self::Arial => windows("arial.ttf"),
            Self::DejaVuSans => linux(&[
                "/usr/share/fonts/TTF/DejaVuSans.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            ]),
            Self::NotoSans => linux(&[
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/google-noto-sans-fonts/NotoSans-Regular.ttf",
            ]),
            Self::LiberationSans => linux(&[
                "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
                "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
            ]),
            Self::Ubuntu => linux(&[
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
                "/usr/share/fonts/ubuntu/Ubuntu-R.ttf",
                "/usr/share/fonts/TTF/Ubuntu-R.ttf",
            ]),
            Self::Cantarell => linux(&[
                "/usr/share/fonts/cantarell/Cantarell-VF.otf",
                "/usr/share/fonts/opentype/cantarell/Cantarell-VF.otf",
                "/usr/share/fonts/abattis-cantarell-vf-fonts/Cantarell-VF.otf",
            ]),
        }
    }

    /// The font file to read, if this font is installed here.
    fn installed_file(self) -> Option<std::path::PathBuf> {
        self.system_files().into_iter().find(|p| p.is_file())
    }

    /// The name its data is registered under in egui.
    fn key(self) -> String {
        format!("ledgercraft-{self:?}")
    }

    /// The egui family that draws text in just this font (with egui's fonts
    /// behind it), registered by [`set_text`].
    pub(crate) fn family(self) -> egui::FontFamily {
        egui::FontFamily::Name(self.key().into())
    }

    /// Whether this font can be used on this computer.
    pub(crate) fn is_available(self) -> bool {
        Self::BUNDLED.contains(&self) || installed().contains(&self)
    }

    /// The font to hand egui; `None` for Classic (egui's own) or a font that
    /// cannot be found or read here.
    fn data(self) -> Option<Arc<egui::FontData>> {
        match self {
            Self::Classic => None,
            Self::Inter => Some(Arc::new(egui::FontData::from_static(INTER))),
            Self::InterLight => Some(Arc::new(egui::FontData::from_static(INTER_LIGHT))),
            _ => {
                let bytes = read_font(&self.installed_file()?)?;
                Some(Arc::new(egui::FontData::from_owned(without_image_glyphs(
                    bytes,
                ))))
            }
        }
    }
}

/// The installed fonts found on this computer, looked up once.
pub(crate) fn installed() -> &'static [Font] {
    static FOUND: std::sync::OnceLock<Vec<Font>> = std::sync::OnceLock::new();
    FOUND.get_or_init(|| {
        // Read each one once: a font is offered only if egui can draw it.
        Font::SYSTEM
            .into_iter()
            .filter(|f| f.installed_file().as_deref().and_then(read_font).is_some())
            .collect()
    })
}

/// `C:\Windows\Fonts` (from WINDIR) on Windows; `None` elsewhere.
fn windows_fonts_dir() -> Option<std::path::PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let root = std::env::var_os("WINDIR")
        .or_else(|| std::env::var_os("SystemRoot"))
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    Some(root.join("Fonts"))
}

/// Reads an installed font file, if it is a sensible size and a font egui
/// can use. egui stops the app on a font it cannot read, so check first.
fn read_font(path: &std::path::Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_FONT_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    usable(&bytes).then_some(bytes)
}

/// Whether egui's font reader (skrifa) accepts these bytes.
fn usable(bytes: &[u8]) -> bool {
    skrifa::FontRef::new(bytes).is_ok()
}

/// Tables holding embedded bitmap or colour glyphs. egui 0.37 draws such
/// glyphs as images in their own colour rather than the text colour, so
/// fonts that have them (Windows' Calibri, for one) showed white or missing
/// letters. Every glyph in these fonts also has an outline, which egui draws
/// properly, so the tables are removed before the font is handed to egui.
const IMAGE_GLYPH_TABLES: [[u8; 4]; 9] = [
    *b"EBDT", *b"EBLC", *b"EBSC", *b"CBDT", *b"CBLC", *b"sbix", *b"COLR", *b"bdat", *b"bloc",
];

/// The font with its image-glyph tables removed, or unchanged if it has none
/// (or is not a plain TrueType/OpenType file, such as a collection).
fn without_image_glyphs(font: Vec<u8>) -> Vec<u8> {
    match strip_tables(&font, &IMAGE_GLYPH_TABLES) {
        Some(stripped) if usable(&stripped) => stripped,
        _ => font,
    }
}

/// Rewrites an sfnt font without the `drop` tables: a new table directory,
/// then the kept tables, each padded to 4 bytes. `None` if nothing is dropped
/// or the font is not laid out as expected. Checksums are copied as they are;
/// egui's font reader does not check them.
fn strip_tables(font: &[u8], drop: &[[u8; 4]]) -> Option<Vec<u8>> {
    let u16_at = |at: usize| -> Option<u16> {
        Some(u16::from_be_bytes(
            font.get(at..at.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let u32_at = |at: usize| -> Option<u32> {
        Some(u32::from_be_bytes(
            font.get(at..at.checked_add(4)?)?.try_into().ok()?,
        ))
    };
    let version = font.get(0..4)?;
    if version == b"ttcf" {
        return None;
    }
    let count = usize::from(u16_at(4)?);
    let mut kept: Vec<([u8; 4], u32, &[u8])> = Vec::with_capacity(count);
    let mut dropped = false;
    for i in 0..count {
        let record = 12usize.checked_add(i.checked_mul(16)?)?;
        let tag: [u8; 4] = font.get(record..record + 4)?.try_into().ok()?;
        let checksum = u32_at(record + 4)?;
        let offset = usize::try_from(u32_at(record + 8)?).ok()?;
        let length = usize::try_from(u32_at(record + 12)?).ok()?;
        let data = font.get(offset..offset.checked_add(length)?)?;
        if drop.contains(&tag) {
            dropped = true;
        } else {
            kept.push((tag, checksum, data));
        }
    }
    if !dropped || kept.is_empty() {
        return None;
    }
    let tables = u16::try_from(kept.len()).ok()?;
    let mut entry_selector = 0u16;
    while (2u32 << entry_selector) <= u32::from(tables) {
        entry_selector += 1;
    }
    let search_range = (1u16 << entry_selector).checked_mul(16)?;
    let range_shift = tables.checked_mul(16)?.checked_sub(search_range)?;

    let mut out = Vec::with_capacity(font.len());
    out.extend_from_slice(version);
    for field in [tables, search_range, entry_selector, range_shift] {
        out.extend_from_slice(&field.to_be_bytes());
    }
    let mut offset = 12usize.checked_add(kept.len().checked_mul(16)?)?;
    for (tag, checksum, data) in &kept {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&u32::try_from(offset).ok()?.to_be_bytes());
        out.extend_from_slice(&u32::try_from(data.len()).ok()?.to_be_bytes());
        offset = offset.checked_add(data.len().next_multiple_of(4))?;
    }
    for (_, _, data) in &kept {
        out.extend_from_slice(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    Some(out)
}

/// Text darkness, as a grey level for ordinary text: 0 is black (as in
/// LedgerCraft 0.2), higher is softer. egui has no font hinting to adjust,
/// so softening the colour is what thins heavy fonts such as Verdana.
pub(crate) const TEXT_GREY_RANGE: std::ops::RangeInclusive<u8> = 0..=110;

/// The colour of ordinary text for a darkness setting, kept in range so
/// text always stays readable: dark grey on light themes, light grey on
/// dark ones (0 is the strongest contrast either way).
pub(crate) fn text_colour_for(p: &Palette, grey: u8) -> Color32 {
    let grey = grey.clamp(*TEXT_GREY_RANGE.start(), *TEXT_GREY_RANGE.end());
    if p.dark {
        // 0 → 235, 110 → 170: always well above a dark page.
        let soften = u8::try_from(u16::from(grey) * 3 / 5).unwrap_or(66);
        Color32::from_gray(235 - soften)
    } else {
        Color32::from_gray(grey)
    }
}

/// How big text is, chosen in Help > Preferences > Text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TextSize {
    /// egui's own sizes, as in LedgerCraft 0.2.
    #[default]
    Standard,
    Larger,
    Largest,
}

impl TextSize {
    pub(crate) const ALL: [Self; 3] = [Self::Standard, Self::Larger, Self::Largest];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Larger => "Larger",
            Self::Largest => "Largest",
        }
    }

    /// Body text size in points.
    fn body(self) -> f32 {
        match self {
            Self::Standard => 12.5,
            Self::Larger => 13.5,
            Self::Largest => 14.5,
        }
    }
}

/// Sets the text font and size for the whole app. egui's own fonts stay
/// behind a chosen font for any character it lacks, and for monospace. A
/// font that cannot be found or read falls back to Classic. Rebuilds the
/// font atlas, so call it only when the choice changes.
///
/// Every font on offer also gets its own named family ([`Font::family`]), so
/// the font list in Preferences can show each name in its own font. egui
/// stops the app if text asks for a family that is not registered, so the
/// families are always registered (one that cannot be read is backed by
/// Classic), and [`apply`] registers them before the first frame.
pub(crate) fn set_text(ctx: &egui::Context, font: Font, size: TextSize) {
    let mut fonts = egui::FontDefinitions::default();
    let fallback: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut chosen = None;
    for offered in Font::BUNDLED.iter().chain(installed()).copied() {
        let mut family = fallback.clone();
        if let Some(data) = offered.data() {
            let key = offered.key();
            fonts.font_data.insert(key.clone(), data);
            family.insert(0, key.clone());
            if offered == font {
                chosen = Some(key);
            }
        }
        fonts.families.insert(offered.family(), family);
    }
    if let Some(key) = chosen {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .insert(0, key);
    }
    ctx.set_fonts(fonts);
    let body = size.body();
    ctx.global_style_mut(|style| text_styles(style, body));
}

/// Text sizes from the body size. At Standard these are egui's defaults
/// (small 9, body 12.5, heading 18, monospace 12).
fn text_styles(style: &mut egui::Style, body: f32) {
    use egui::{FontFamily, FontId, TextStyle};
    style.text_styles = [
        (
            TextStyle::Small,
            FontId::new(body - 3.5, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(body, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(body, FontFamily::Proportional),
        ),
        (
            TextStyle::Heading,
            FontId::new(body + 5.5, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(body - 0.5, FontFamily::Monospace),
        ),
    ]
    .into();
}

pub(crate) fn apply(ctx: &egui::Context) {
    // LedgerCraft's themes decide light or dark, not egui: keep egui on one
    // style so it never swaps the visuals set below.
    ctx.set_theme(egui::ThemePreference::Light);
    let mut style = (*ctx.global_style()).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    // Scroll bars get their own space beside the content instead of floating
    // over it, so they never cover a column or a button.
    style.spacing.scroll = egui::style::ScrollStyle::solid();
    ctx.set_global_style(style);
    // The default theme and text, and every font's own family, before the
    // first frame.
    set_theme(
        ctx,
        ThemeId::default(),
        0,
        crate::prefs::DEFAULT_STRIPE_GREY,
    );
    set_text(ctx, Font::default(), TextSize::default());
}

/// Runs one headless frame for a test. A real app hands the frame's font
/// texture updates to the GPU; a test has none, so it clears them (egui 0.36+
/// stops on updates that are dropped unhandled).
#[cfg(test)]
pub(crate) fn test_frame(ctx: &egui::Context, add_contents: impl FnMut(&mut egui::Ui)) {
    let mut output = ctx.run_ui(egui::RawInput::default(), add_contents);
    output.textures_delta.clear();
}

/// [`test_frame`] in a window of the given size, for checking narrow layouts.
#[cfg(test)]
pub(crate) fn test_frame_sized(
    ctx: &egui::Context,
    size: egui::Vec2,
    add_contents: impl FnMut(&mut egui::Ui),
) {
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(input, add_contents);
    output.textures_delta.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_bars_never_cover_the_content() {
        let ctx = egui::Context::default();
        apply(&ctx);
        assert!(!ctx.global_style().spacing.scroll.floating);
    }

    #[test]
    fn the_inter_fonts_are_truetype_with_their_licence() {
        // TrueType outlines start with version 1.0 (00 01 00 00).
        for bytes in [INTER, INTER_LIGHT] {
            assert_eq!(bytes.get(..4), Some(&[0, 1, 0, 0][..]));
        }
        assert!(INTER_LICENSE.contains("SIL OPEN FONT LICENSE"));
    }

    #[test]
    fn every_font_and_size_lays_out_text() {
        for font in Font::BUNDLED {
            for size in TextSize::ALL {
                let ctx = egui::Context::default();
                apply(&ctx);
                set_text(&ctx, font, size);
                test_frame(&ctx, |ui| {
                    ui.label("Accounts Receivable $1,234.56 • € £ …");
                });
                let style = ctx.global_style();
                let body = style.text_styles.get(&egui::TextStyle::Body);
                assert_eq!(body.map(|f| f.size), Some(size.body()), "{font:?} {size:?}");
            }
        }
    }

    #[test]
    fn every_offered_font_has_a_family_to_show_its_name_in() {
        let ctx = egui::Context::default();
        apply(&ctx);
        test_frame(&ctx, |ui| {
            for font in Font::BUNDLED.iter().chain(installed()) {
                ui.label(egui::RichText::new(font.label()).family(font.family()));
            }
        });
    }

    #[test]
    fn text_darkness_stays_readable() {
        let light = ThemeId::Harbor.palette();
        assert_eq!(text_colour_for(light, 0), Color32::BLACK);
        assert_eq!(
            text_colour_for(light, 200),
            Color32::from_gray(*TEXT_GREY_RANGE.end())
        );
        // On a dark theme text is light, and stays far from the page.
        let night = ThemeId::Night.palette();
        assert_eq!(text_colour_for(night, 0), Color32::from_gray(235));
        assert_eq!(text_colour_for(night, 200), Color32::from_gray(169));
    }

    /// WCAG's relative luminance, and the contrast ratio of two colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let ch = |v: u8| {
                let v = f32::from(v) / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Every theme keeps text readable: ordinary text, hints, links,
    /// amounts and the side bar all meet WCAG's 4.5:1 for normal text
    /// (3:1 for the larger headings in the accent colour).
    #[test]
    fn every_theme_is_readable() {
        for id in ThemeId::ALL {
            let p = id.palette();
            let text = text_colour_for(p, 0);
            for (what, fg, bg, need) in [
                ("text on the page", text, p.page, 4.5),
                ("text on cards", text, p.card, 4.5),
                ("text in entry boxes", text, p.field, 4.5),
                ("hints", p.muted, p.page, 4.5),
                ("negative amounts", p.negative, p.page, 4.5),
                ("positive amounts", p.positive, p.page, 4.5),
                ("warnings", p.warning, p.page, 3.0),
                ("links and headings", p.accent, p.page, 3.0),
                ("the side bar", p.nav_text, p.nav_bg, 4.5),
            ] {
                let ratio = contrast(fg, bg);
                assert!(ratio >= need, "{}: {what} is {ratio:.2}:1", p.name);
            }
            // Shaded rows stay visible against the page, and text on them readable.
            for grey in [160, 205, 250] {
                let stripe = stripe_colour(p, grey);
                assert!(contrast(text, stripe) >= 4.5, "{}: text on rows", p.name);
            }
        }
    }

    #[test]
    fn there_are_light_and_dark_themes() {
        assert!(ThemeId::ALL.len() >= 5);
        assert!(ThemeId::ALL.iter().any(|t| t.is_dark()));
        assert!(ThemeId::ALL.iter().any(|t| !t.is_dark()));
        assert!(!ThemeId::default().is_dark());
    }

    #[test]
    fn a_theme_changes_the_whole_app() {
        let ctx = egui::Context::default();
        apply(&ctx);
        set_theme(&ctx, ThemeId::Midnight, 0, 205);
        assert_eq!(accent(), ThemeId::Midnight.palette().accent);
        let v = ctx.global_style().visuals.clone();
        assert!(v.dark_mode);
        assert_eq!(v.panel_fill, ThemeId::Midnight.palette().page);
        set_theme(&ctx, ThemeId::Harbor, 0, 205);
        assert!(!ctx.global_style().visuals.dark_mode);
    }

    #[test]
    fn the_default_is_inter_light_at_standard_size() {
        assert_eq!(Font::default(), Font::InterLight);
        assert_eq!(TextSize::default().body(), 12.5);
    }

    #[test]
    fn image_glyph_tables_are_stripped_and_the_font_still_reads() {
        // Inter has no image glyphs: nothing to strip, the font is unchanged.
        assert!(strip_tables(INTER, &IMAGE_GLYPH_TABLES).is_none());
        assert_eq!(without_image_glyphs(INTER.to_vec()), INTER.to_vec());
        // Stripping a table Inter does have leaves a font that still reads,
        // without that table and with every other one intact.
        let gpos = *b"GPOS";
        let stripped = strip_tables(INTER, &[gpos]).unwrap();
        let before = skrifa::FontRef::new(INTER).unwrap();
        let after = skrifa::FontRef::new(&stripped).unwrap();
        let tag = |t: &[u8; 4]| skrifa::raw::types::Tag::new(t);
        assert!(before.table_data(tag(&gpos)).is_some());
        assert!(after.table_data(tag(&gpos)).is_none());
        for t in [b"glyf", b"loca", b"cmap", b"head", b"hmtx", b"name"] {
            assert_eq!(
                before.table_data(tag(t)).map(|d| d.as_bytes().to_vec()),
                after.table_data(tag(t)).map(|d| d.as_bytes().to_vec()),
                "{}",
                String::from_utf8_lossy(t)
            );
        }
        // Damaged input is left alone rather than crashing.
        assert!(strip_tables(b"not a font", &IMAGE_GLYPH_TABLES).is_none());
        assert!(strip_tables(&INTER[..40], &[gpos]).is_none());
    }

    #[test]
    fn only_real_fonts_are_used() {
        assert!(usable(INTER));
        assert!(usable(INTER_LIGHT));
        assert!(!usable(b"not a font at all"));
        assert!(!usable(&[]));
        let missing = std::env::temp_dir().join("ledgercraft-no-such-font.ttf");
        assert!(read_font(&missing).is_none());
    }

    #[test]
    fn installed_fonts_are_real_and_bundled_ones_always_available() {
        for font in Font::BUNDLED {
            assert!(font.is_available());
        }
        // Whatever this computer has must load (or the test machine has none).
        for font in installed() {
            assert!(
                font.data().is_some(),
                "{font:?} was listed but cannot be read"
            );
            let ctx = egui::Context::default();
            set_text(&ctx, *font, TextSize::Standard);
            test_frame(&ctx, |ui| {
                ui.label("Accounts Receivable $1,234.56");
            });
        }
    }
}
