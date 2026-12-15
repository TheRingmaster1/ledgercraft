//! Help > Preferences: look-and-feel settings that belong to the person, not
//! the company file. Kept as a small JSON file in the user's config folder
//! (`LEDGERCRAFT_CONFIG_DIR` overrides it). A missing or damaged file just
//! means the defaults.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, RichText};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::currency::Currency;
use crate::theme::{self, Font, TextSize, ThemeId};

const FILE_NAME: &str = "preferences.json";
/// Far more than any preferences file needs; anything bigger is not ours.
const MAX_BYTES: u64 = 64 * 1024;

/// Lightest and darkest shading offered, as grey levels (0 black, 255 white).
/// Darker than this and the black row text gets hard to read.
pub(crate) const STRIPE_GREY_RANGE: std::ops::RangeInclusive<u8> = 160..=250;
/// The default shading: the middle of the picker's range.
pub(crate) const DEFAULT_STRIPE_GREY: u8 =
    ((*STRIPE_GREY_RANGE.start() as u16 + *STRIPE_GREY_RANGE.end() as u16) / 2) as u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Prefs {
    /// Grey level behind every other row of every list in the app.
    pub(crate) stripe_grey: u8,
    /// Open the Tutorial window when the app starts. Cleared by its
    /// "Never show again" box; Help > Tutorial sets it again.
    pub(crate) show_tutorial: bool,
    /// Open the top menus (File, Edit, …) when the pointer rests on them,
    /// instead of on a click.
    pub(crate) hover_menus: bool,
    /// How amounts are shown ($, €, £, …). Display only; nothing is converted.
    pub(crate) currency: Currency,
    /// Open the company that was open last when the app starts.
    pub(crate) reopen_last: bool,
    /// The text font and size.
    pub(crate) font: Font,
    pub(crate) text_size: TextSize,
    /// How dark ordinary text is: a grey level, 0 = black.
    pub(crate) text_grey: u8,
    /// Snap letters to the pixel grid (sharper); off is smoother.
    pub(crate) hinting: bool,
    /// How many daily backups of each company file to keep (0: none).
    pub(crate) backups: u8,
    /// Lock a password-protected company after this many minutes without
    /// use (0: never).
    pub(crate) lock_minutes: u16,
    /// The colour theme; while following the system, the one for light mode.
    pub(crate) theme: ThemeId,
    /// Switch between `theme` and `dark_theme` as the system's light or dark
    /// mode changes.
    pub(crate) follow_system: bool,
    pub(crate) dark_theme: ThemeId,
}

/// The lock after inactivity when nothing is chosen, and the choices offered.
pub(crate) const DEFAULT_LOCK_MINUTES: u16 = 15;
const LOCK_CHOICES: [u16; 6] = [5, 10, 15, 30, 60, 0];

fn lock_label(minutes: u16) -> String {
    match minutes {
        0 => "Never".into(),
        60 => "1 hour".into(),
        m => format!("{m} minutes"),
    }
}

/// The daily backups kept when nothing is chosen, and the most offered.
pub(crate) const DEFAULT_BACKUPS: u8 = 10;
pub(crate) const MAX_BACKUPS: u8 = 60;

impl Default for Prefs {
    fn default() -> Self {
        Self {
            stripe_grey: DEFAULT_STRIPE_GREY,
            show_tutorial: true,
            hover_menus: false,
            currency: Currency::Usd,
            reopen_last: true,
            font: Font::default(),
            text_size: TextSize::Standard,
            text_grey: 0,
            hinting: true,
            backups: DEFAULT_BACKUPS,
            lock_minutes: DEFAULT_LOCK_MINUTES,
            theme: ThemeId::default(),
            follow_system: false,
            dark_theme: ThemeId::Night,
        }
    }
}

impl Prefs {
    /// The shaded rows' colour in the theme in use.
    pub(crate) fn stripe(&self) -> Color32 {
        theme::stripe_colour(theme::palette(), self.stripe_grey_clamped())
    }

    pub(crate) fn stripe_grey_clamped(&self) -> u8 {
        self.stripe_grey
            .clamp(*STRIPE_GREY_RANGE.start(), *STRIPE_GREY_RANGE.end())
    }

    /// The theme to show: the chosen one, or while following the system,
    /// the light or dark one for the mode the system is in (light when the
    /// system does not say).
    pub(crate) fn active_theme(&self, system: Option<egui::Theme>) -> ThemeId {
        if !self.follow_system {
            return self.theme;
        }
        match system {
            Some(egui::Theme::Dark) if self.dark_theme.is_dark() => self.dark_theme,
            Some(egui::Theme::Dark) => ThemeId::Night,
            _ if !self.theme.is_dark() => self.theme,
            _ => ThemeId::default(),
        }
    }

    /// General's Reset To Default: Open Menus On Hover and Open The Last
    /// Company go back to their defaults; the tutorial setting is left as
    /// it is.
    pub(crate) fn reset_global(&mut self) {
        let defaults = Self::default();
        self.hover_menus = defaults.hover_menus;
        self.reopen_last = defaults.reopen_last;
    }

    /// Appearance's Reset To Default: the theme and the row shading.
    pub(crate) fn reset_appearance(&mut self) {
        let defaults = Self::default();
        self.theme = defaults.theme;
        self.follow_system = defaults.follow_system;
        self.dark_theme = defaults.dark_theme;
        self.stripe_grey = defaults.stripe_grey;
    }

    /// The saved preferences, or the defaults if there are none or they
    /// cannot be read.
    pub(crate) fn load() -> Self {
        path().map(|p| load_from(&p)).unwrap_or_default()
    }

    pub(crate) fn save(&self) -> Result<(), String> {
        let path = path().ok_or("no home folder to keep preferences in")?;
        save_to(&path, self).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// `$LEDGERCRAFT_CONFIG_DIR/preferences.json`, else the platform's usual
/// per-user config folder.
fn path() -> Option<PathBuf> {
    Some(config_dir()?.join(FILE_NAME))
}

/// `$LEDGERCRAFT_CONFIG_DIR`, else the platform's usual per-user config
/// folder: where LedgerCraft keeps its small per-user files.
pub(crate) fn config_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let dir = if let Some(dir) = var("LEDGERCRAFT_CONFIG_DIR") {
        dir
    } else if cfg!(windows) {
        var("APPDATA")?.join("LedgerCraft")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/LedgerCraft")
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))?
            .join("ledgercraft")
    };
    Some(dir)
}

fn load_from(path: &Path) -> Prefs {
    read_json(path)
}

fn save_to(path: &Path, prefs: &Prefs) -> std::io::Result<()> {
    write_json(path, prefs)
}

/// Reads a small JSON settings file; the defaults if it is missing, too big
/// or cannot be read.
pub(crate) fn read_json<T: DeserializeOwned + Default>(path: &Path) -> T {
    let too_big = fs::metadata(path)
        .map(|m| m.len() > MAX_BYTES)
        .unwrap_or(true);
    if too_big {
        return T::default();
    }
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Writes a temporary file next to the target and renames it over, so a crash
/// mid-write leaves the old file rather than half a file.
pub(crate) fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    let written = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(json.as_bytes())?;
        f.sync_all()
    });
    if let Err(e) = written.and_then(|()| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Width of the shaded preview rows in the Preferences window.
const PREVIEW_WIDTH: f32 = 280.0;

/// The Preferences window. Changes apply straight away; the app saves them.
/// A page of Help > Preferences, listed down the left of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PrefsPage {
    #[default]
    General,
    Appearance,
    Currency,
    Text,
    Files,
    Security,
}

impl PrefsPage {
    const ALL: [Self; 6] = [
        Self::General,
        Self::Appearance,
        Self::Currency,
        Self::Text,
        Self::Files,
        Self::Security,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::Currency => "Currency",
            Self::Text => "Text",
            Self::Files => "Files",
            Self::Security => "Security",
        }
    }

    /// The line under the page title.
    fn summary(self) -> &'static str {
        match self {
            Self::General => "Menus, and what happens at startup.",
            Self::Appearance => "The colour theme, light or dark, and row shading.",
            Self::Currency => "How amounts are shown.",
            Self::Text => "The font and size of all text.",
            Self::Files => "Daily backups, and opening company files by double-clicking them.",
            Self::Security => "Locking password-protected companies while you are away.",
        }
    }
}

/// Size of the Preferences window's content. Fixed, so new settings go on
/// a new page instead of making the window ever taller.
const WINDOW_SIZE: egui::Vec2 = egui::vec2(680.0, 420.0);
/// Width of the page list on the left, and the space between it and the page.
const LIST_WIDTH: f32 = 160.0;
const PAGE_GAP: f32 = 16.0;
/// Where the open page is remembered for the session.
const PAGE_ID: &str = "prefs_page";

/// The Preferences window: pages listed on the left, the open page's
/// settings on the right (scrolling if they ever need to). Changes apply
/// straight away; the app saves them.
pub(crate) fn window(ctx: &egui::Context, open: &mut bool, prefs: &mut Prefs) {
    let id = egui::Id::NULL.with(PAGE_ID);
    let mut page = ctx
        .data(|d| d.get_temp::<PrefsPage>(id))
        .unwrap_or_default();
    egui::Window::new("Preferences")
        .open(open)
        .collapsible(false)
        .resizable(false)
        .fixed_size(WINDOW_SIZE)
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                page_list(ui, &mut page);
                ui.add_space(PAGE_GAP);
                ui.vertical(|ui| {
                    // The settings side takes exactly what is left of the
                    // window (after the list, the gap and egui's spacing), so
                    // the window never grows past its title bar.
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(page.label()).heading().color(theme::accent()));
                    ui.label(RichText::new(page.summary()).small().color(theme::muted()));
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt("prefs_scroll")
                        .auto_shrink(false)
                        .show(ui, |ui| match page {
                            PrefsPage::General => general_section(ui, prefs),
                            PrefsPage::Appearance => appearance_section(ui, prefs),
                            PrefsPage::Currency => currency_section(ui, prefs),
                            PrefsPage::Text => text_section(ui, prefs),
                            PrefsPage::Files => files_section(ui, prefs),
                            PrefsPage::Security => security_section(ui, prefs),
                        });
                });
            });
        });
    ctx.data_mut(|d| d.insert_temp(id, page));
}

/// The page list, styled like the app's side bar: pages stacked top to
/// bottom in a column of fixed width.
fn page_list(ui: &mut egui::Ui, page: &mut PrefsPage) {
    let margin = 8.0;
    let inner = egui::vec2(LIST_WIDTH - 2.0 * margin, WINDOW_SIZE.y - 2.0 * margin);
    egui::Frame::NONE
        .fill(theme::nav_bg())
        .corner_radius(4.0)
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                inner,
                egui::Layout::top_down_justified(egui::Align::Center),
                |ui| {
                    ui.set_min_size(inner);
                    theme::nav_visuals(ui);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for p in PrefsPage::ALL {
                        let text = RichText::new(p.label()).size(15.0).color(theme::nav_text());
                        let item = ui
                            .add_sized([inner.x, 34.0], egui::Button::selectable(*page == p, text));
                        if item.clicked() {
                            *page = p;
                        }
                    }
                },
            );
        });
}

/// Daily backups, then double-click opening.
fn files_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    ui.label(RichText::new("Backups").strong());
    let mut on = prefs.backups > 0;
    if ui
        .checkbox(&mut on, "Back up company files every day")
        .changed()
    {
        prefs.backups = if on { DEFAULT_BACKUPS } else { 0 };
    }
    ui.add_enabled_ui(on, |ui| {
        ui.horizontal(|ui| {
            ui.label("Keep the last");
            let mut keep = prefs.backups.max(1);
            if ui
                .add(egui::DragValue::new(&mut keep).range(1..=MAX_BACKUPS))
                .changed()
                && on
            {
                prefs.backups = keep;
            }
            ui.label("days' backups");
        });
    });
    ui.label(
        RichText::new(
            "Before the first save of each day, the company file as it was is copied into a \
             \"LedgerCraft Backups\" folder beside it (still encrypted if it has a password). \
             To go back to one, use File > Open a Backup…",
        )
        .small()
        .color(theme::muted()),
    );
    ui.add_space(10.0);
    ui.label(RichText::new("Opening company files").strong());
    crate::assoc::section(ui);
}

/// Locking a password-protected company after a while without use.
fn security_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    ui.label(RichText::new("Lock when idle").strong());
    ui.horizontal(|ui| {
        ui.label("Lock a password-protected company after");
        egui::ComboBox::from_id_salt("prefs_lock")
            .selected_text(lock_label(prefs.lock_minutes))
            .width(110.0)
            .show_ui(ui, |ui| {
                for m in LOCK_CHOICES {
                    ui.selectable_value(&mut prefs.lock_minutes, m, lock_label(m));
                }
            });
        ui.label("without use");
    });
    ui.label(
        RichText::new(
            "A locked company is hidden until its password is typed again, so no one can \
             read or change your books at a computer left unattended. Unsaved changes are \
             kept. The books stay in the app's memory while locked; to clear them from \
             memory too, close the company (File > Close Company). Companies without a \
             password are never locked: there is no password to unlock them with.",
        )
        .small()
        .color(theme::muted()),
    );
    ui.add_space(10.0);
    ui.label(RichText::new("File names").strong());
    ui.label(
        RichText::new(
            "A password encrypts everything inside a company file, but not its name, which \
             anyone who can see the folder can read. If the company's name is itself \
             private, save it under a neutral name such as \"Books.lcbooks\".",
        )
        .small()
        .color(theme::muted()),
    );
}

/// The text font and size, applied to the whole app straight away.
fn text_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    egui::Grid::new("prefs_text")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Font");
            let shown = if prefs.font.is_available() {
                prefs.font.label().to_string()
            } else {
                // Chosen on another computer: Classic is used here instead.
                format!("{} (not on this computer)", prefs.font.label())
            };
            // Each font's name is shown in that font. Only fonts on offer here
            // have a family registered; egui stops on an unregistered one.
            let in_font = |font: Font, text: String| {
                if font.is_available() {
                    RichText::new(text).family(font.family())
                } else {
                    RichText::new(text)
                }
            };
            egui::ComboBox::from_id_salt("prefs_font")
                .selected_text(in_font(prefs.font, shown))
                .width(220.0)
                .height(360.0)
                .show_ui(ui, |ui| {
                    ui.label(
                        RichText::new("Included with LedgerCraft")
                            .small()
                            .color(theme::muted()),
                    );
                    for font in Font::BUNDLED {
                        let name = in_font(font, font.label().to_string());
                        ui.selectable_value(&mut prefs.font, font, name);
                    }
                    let installed = theme::installed();
                    if !installed.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new("On this computer")
                                .small()
                                .color(theme::muted()),
                        );
                        for font in installed {
                            let name = in_font(*font, font.label().to_string());
                            ui.selectable_value(&mut prefs.font, *font, name);
                        }
                    }
                });
            ui.end_row();
            ui.label("Size");
            ui.horizontal(|ui| {
                for size in TextSize::ALL {
                    ui.radio_value(&mut prefs.text_size, size, size.label());
                }
            });
            ui.end_row();
            ui.label("Contrast").on_hover_text(
                "Softer text makes heavy fonts such as Verdana, Tahoma and Arial look lighter \
                 (on dark themes, less bright).",
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("Strongest").small().color(theme::muted()));
                ui.add(
                    egui::Slider::new(&mut prefs.text_grey, theme::TEXT_GREY_RANGE)
                        .show_value(false),
                );
                ui.label(RichText::new("Softer").small().color(theme::muted()));
                if ui
                    .add_enabled(prefs.text_grey != 0, egui::Button::new("Default"))
                    .clicked()
                {
                    prefs.text_grey = 0;
                }
            });
            ui.end_row();
            ui.label("Hinting").on_hover_text(
                "Hinting fits each letter to the screen's pixels: sharper, especially at \
                 small sizes. Turn it off for smoother, more print-like letters.",
            );
            ui.checkbox(&mut prefs.hinting, "Sharpen letters (font hinting)");
            ui.end_row();
        });
    ui.add_space(4.0);
    egui::Frame::NONE
        .stroke(egui::Stroke::new(1.0_f32, theme::muted()))
        .inner_margin(6.0)
        .show(ui, |ui| {
            ui.set_width(PREVIEW_WIDTH);
            ui.label("Invoice 1001 for Pine Ridge Woodworks: $1,234.56");
            ui.label(
                RichText::new("Due in 30 days.")
                    .small()
                    .color(theme::muted()),
            );
        });
    ui.label(
        RichText::new(
            "Changes apply straight away. Fonts under \"On this computer\" are read from \
             your system, not included with LedgerCraft. Classic at Standard size is how \
             LedgerCraft 0.2 looked.",
        )
        .small()
        .color(theme::muted()),
    );
}

/// The currency amounts are shown in, with a preview.
fn currency_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    ui.horizontal(|ui| {
        ui.label("Show amounts in");
        egui::ComboBox::from_id_salt("prefs_currency")
            .selected_text(prefs.currency.label())
            .width(230.0)
            .show_ui(ui, |ui| {
                for c in Currency::ALL {
                    ui.selectable_value(&mut prefs.currency, c, c.label());
                }
            });
    });
    let symbol = prefs.currency.symbol();
    let sample = |cents: i64| ledgercraft_core::Money::from_cents(cents).format_with(symbol);
    ui.label(format!(
        "Example: {}   and a negative amount: {}",
        sample(123_456),
        sample(-8_910)
    ));
    ui.label(
        RichText::new(
            "This changes how amounts are shown, in the app and in Excel exports. It does \
             not convert amounts between currencies: choose the currency your books are \
             kept in.",
        )
        .small()
        .color(theme::muted()),
    );
}

/// Appearance: the theme (with a preview card for each) and the row shading.
fn appearance_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    let page = ui.available_width().min(PAGE_WIDTH);
    ui.label(RichText::new("Theme").strong());
    let follow = ui
        .checkbox(
            &mut prefs.follow_system,
            "Match the system's light or dark mode",
        )
        .on_hover_text(
            "Use one theme while Windows or Linux is set to light mode and another while it \
             is set to dark mode, switching as the system does",
        );
    if follow.changed() && prefs.follow_system && prefs.theme.is_dark() {
        // The dark theme in use becomes the one for dark mode.
        prefs.dark_theme = prefs.theme;
        prefs.theme = ThemeId::default();
    }
    ui.add_space(6.0);
    if prefs.follow_system {
        let light: Vec<ThemeId> = ThemeId::ALL.into_iter().filter(|t| !t.is_dark()).collect();
        let dark: Vec<ThemeId> = ThemeId::ALL.into_iter().filter(|t| t.is_dark()).collect();
        ui.label(
            RichText::new("When the system is light")
                .small()
                .color(theme::muted()),
        );
        ui.add_space(2.0);
        theme_gallery(ui, "light", &light, page, &mut prefs.theme);
        ui.add_space(6.0);
        ui.label(
            RichText::new("When the system is dark")
                .small()
                .color(theme::muted()),
        );
        ui.add_space(2.0);
        theme_gallery(ui, "dark", &dark, page, &mut prefs.dark_theme);
    } else {
        theme_gallery(ui, "all", &ThemeId::ALL, page, &mut prefs.theme);
    }
    ui.add_space(2.0);
    ui.label(
        RichText::new(
            "Themes change the screen only: printed invoices, statements and reports keep \
             their own look (File > Company Information…).",
        )
        .small()
        .color(theme::muted()),
    );

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new("Row Shading").strong());
    ui.horizontal(|ui| {
        ui.label("Lighter");
        grey_picker(ui, &mut prefs.stripe_grey);
        ui.label("Stronger");
    });
    ui.add_space(4.0);
    // A preview of how the shaded rows will look, framed to match the theme cards.
    let cur = theme::palette();
    let preview_inner = (page - 18.0).max(PREVIEW_WIDTH.min(page));
    egui::Frame::NONE
        .fill(cur.card)
        .stroke(egui::Stroke::new(1.0_f32, cur.field_border))
        .corner_radius(6.0)
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.set_width(preview_inner);
            for (i, label) in ["Checking", "Savings", "Customers owe you"]
                .into_iter()
                .enumerate()
            {
                let background = ui.painter().add(egui::Shape::Noop);
                let row = ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.label(label);
                });
                if i % 2 == 1 {
                    let rect = row.response.rect;
                    let rect = egui::Rect::from_min_size(
                        rect.min,
                        egui::vec2(preview_inner, rect.height()),
                    );
                    let shape = egui::Shape::rect_filled(
                        rect.expand2(egui::vec2(0.0, 2.0)),
                        3.0,
                        prefs.stripe(),
                    );
                    ui.painter().set(background, shape);
                }
            }
        });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Reset To Default").clicked() {
            prefs.reset_appearance();
        }
        ui.label(
            RichText::new("Saved automatically.")
                .small()
                .color(theme::muted()),
        );
    });
}

/// Minimum width of a theme preview card when deciding how many fit a row.
const MIN_CARD_WIDTH: f32 = 136.0;
/// Space between theme cards, both across and down.
const CARD_GAP: f32 = 10.0;
/// The widest the page beside the list can be: the window, less the list,
/// the gap and room for the scroll bar.
const PAGE_WIDTH: f32 = WINDOW_SIZE.x - LIST_WIDTH - PAGE_GAP - 24.0;
/// Height of a card's miniature app preview and its labelled footer strip.
const CARD_PREVIEW_H: f32 = 80.0;
const CARD_FOOTER_H: f32 = 28.0;
const CARD_RADIUS: f32 = 8.0;

/// Chooses a balanced column count for `count` cards: 2×2 for four cards
/// instead of an orphan 3+1, 2×1 for two, and up to `max_cols` (e.g. 3×2
/// for six) otherwise.
fn gallery_columns(count: usize, max_cols: usize) -> usize {
    let cap = max_cols.max(1);
    match count {
        0 | 1 => 1,
        2 | 4 => 2.min(cap),
        _ => cap.min(count),
    }
}

/// Themes laid out in a balanced, edge-aligned grid of framed preview cards;
/// clicking anywhere on a card chooses it. Never wider than `page`.
fn theme_gallery(
    ui: &mut egui::Ui,
    salt: &str,
    themes: &[ThemeId],
    page: f32,
    chosen: &mut ThemeId,
) {
    let max_fit = (((page + CARD_GAP) / (MIN_CARD_WIDTH + CARD_GAP)).floor() as usize).clamp(1, 3);
    let cols = gallery_columns(themes.len(), max_fit);
    let total_gap = CARD_GAP * cols.saturating_sub(1) as f32;
    let card_w = ((page - total_gap) / cols as f32).floor().max(100.0);
    let rows = themes.chunks(cols);
    let row_count = rows.len();
    for (row_idx, row) in rows.enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = CARD_GAP;
            for id in row {
                ui.push_id((salt, *id), |ui| {
                    if theme_card(ui, *id, card_w, *chosen == *id).clicked() {
                        *chosen = *id;
                    }
                });
            }
        });
        if row_idx + 1 < row_count {
            ui.add_space(CARD_GAP - ui.spacing().item_spacing.y.min(CARD_GAP));
        }
    }
    ui.add_space(4.0);
}

/// A self-contained clickable card showing a miniature of the app in `id`
/// above a footer with the theme's name and palette swatches. The chosen card
/// carries an accent frame, tinted footer and checkmark badge.
fn theme_card(ui: &mut egui::Ui, id: ThemeId, width: f32, selected: bool) -> egui::Response {
    let p = id.palette();
    let cur = theme::palette();
    let total_h = CARD_PREVIEW_H + CARD_FOOTER_H;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, total_h), egui::Sense::click());
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(p.blurb);
    let painter = ui.painter_at(rect);

    let preview = egui::Rect::from_min_size(rect.min, egui::vec2(width, CARD_PREVIEW_H));
    let footer = egui::Rect::from_min_size(
        egui::pos2(rect.left(), preview.bottom()),
        egui::vec2(width, CARD_FOOTER_H),
    );
    let top_corners = egui::CornerRadius {
        nw: CARD_RADIUS as u8,
        ne: CARD_RADIUS as u8,
        sw: 0,
        se: 0,
    };
    let bottom_corners = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: CARD_RADIUS as u8,
        se: CARD_RADIUS as u8,
    };

    // 1. Preview background (the theme's page).
    painter.rect_filled(preview, top_corners, p.page);

    // 2. Miniature side bar on the left.
    let nav_w = (width * 0.24).clamp(34.0, 46.0);
    let nav = egui::Rect::from_min_size(preview.min, egui::vec2(nav_w, preview.height()));
    painter.rect_filled(
        nav,
        egui::CornerRadius {
            nw: CARD_RADIUS as u8,
            ne: 0,
            sw: 0,
            se: 0,
        },
        p.nav_bg,
    );
    let bar = |r: egui::Rect, radius: f32, c: Color32| painter.rect_filled(r, radius, c);
    // Tiny brand bar at top of sidebar.
    bar(
        egui::Rect::from_min_size(
            egui::pos2(nav.left() + 7.0, preview.top() + 9.0),
            egui::vec2((nav_w - 16.0).max(12.0), 3.0),
        ),
        1.5,
        p.nav_text.gamma_multiply(0.8),
    );
    // Three nav items with the second highlighted in the theme's accent.
    for i in 0..3 {
        let y = preview.top() + 21.0 + 13.0 * i as f32;
        let item = egui::Rect::from_min_size(
            egui::pos2(nav.left() + 5.0, y - 3.0),
            egui::vec2(nav_w - 10.0, 9.0),
        );
        if i == 1 {
            painter.rect_filled(item, 2.5, p.accent);
        }
        let pill_w = (nav_w - 18.0 - 3.0 * (i % 2) as f32).max(10.0);
        let pill_col = if i == 1 {
            p.nav_text
        } else {
            p.nav_text.gamma_multiply(0.5)
        };
        bar(
            egui::Rect::from_min_size(egui::pos2(nav.left() + 8.0, y), egui::vec2(pill_w, 2.5)),
            1.25,
            pill_col,
        );
    }

    // 3. Miniature workspace: accent heading, raised card with ledger rows, micro-toolbar.
    let ws_left = nav.right() + 8.0;
    let ws_right = preview.right() - 8.0;
    let ws_w = (ws_right - ws_left).max(40.0);
    bar(
        egui::Rect::from_min_size(
            egui::pos2(ws_left, preview.top() + 9.0),
            egui::vec2((ws_w * 0.42).min(46.0), 4.0),
        ),
        2.0,
        p.accent,
    );

    // Raised ledger card showing card-on-page elevation and alternating row stripes.
    let mini_card = egui::Rect::from_x_y_ranges(
        ws_left..=ws_right,
        (preview.top() + 18.0)..=(preview.bottom() - 18.0),
    );
    painter.rect_filled(mini_card, 3.5, p.card);
    painter.rect_stroke(
        mini_card,
        3.5,
        egui::Stroke::new(0.75_f32, p.field_border.gamma_multiply(0.65)),
        egui::StrokeKind::Inside,
    );

    let text_soft = theme::text_colour_for(p, 0).gamma_multiply(0.68);
    let inner_l = mini_card.left() + 5.0;
    let inner_r = mini_card.right() - 5.0;
    let inner_w = (inner_r - inner_l).max(20.0);
    let row_h = (mini_card.height() - 6.0) / 3.0;
    for i in 0..3 {
        let top = mini_card.top() + 3.0 + row_h * i as f32;
        if i % 2 == 1 {
            let stripe_rect = egui::Rect::from_x_y_ranges(
                (mini_card.left() + 2.0)..=(mini_card.right() - 2.0),
                top..=(top + row_h),
            );
            painter.rect_filled(stripe_rect, 1.5, theme::stripe_colour(p, 205));
        }
        let cy = top + row_h * 0.5 - 1.25;
        let label_frac = [0.46_f32, 0.36, 0.42].get(i).copied().unwrap_or(0.42);
        bar(
            egui::Rect::from_min_size(
                egui::pos2(inner_l, cy),
                egui::vec2(inner_w * label_frac, 2.5),
            ),
            1.25,
            text_soft,
        );
        let amt_w = (inner_w * 0.24).clamp(14.0, 26.0);
        let amt_col = match i {
            0 => p.positive,
            2 => p.negative,
            _ => text_soft,
        };
        bar(
            egui::Rect::from_min_size(egui::pos2(inner_r - amt_w, cy), egui::vec2(amt_w, 2.5)),
            1.25,
            amt_col,
        );
    }

    // Bottom micro-toolbar: field on the left, accented button on the right.
    let tool_y = preview.bottom() - 13.0;
    let field_rect = egui::Rect::from_min_size(
        egui::pos2(ws_left, tool_y + 1.0),
        egui::vec2((ws_w * 0.44).min(52.0), 7.0),
    );
    painter.rect_filled(field_rect, 2.0, p.field);
    painter.rect_stroke(
        field_rect,
        2.0,
        egui::Stroke::new(0.75_f32, p.field_border),
        egui::StrokeKind::Inside,
    );

    let btn_w = (ws_w * 0.34).clamp(26.0, 38.0);
    let btn_rect =
        egui::Rect::from_min_size(egui::pos2(ws_right - btn_w, tool_y), egui::vec2(btn_w, 9.0));
    painter.rect_filled(btn_rect, 2.5, p.accent_soft);
    painter.rect_stroke(
        btn_rect,
        2.5,
        egui::Stroke::new(0.9_f32, p.accent),
        egui::StrokeKind::Inside,
    );
    bar(
        egui::Rect::from_center_size(btn_rect.center(), egui::vec2(btn_w * 0.52, 2.0)),
        1.0,
        p.accent,
    );

    // 4. Checkmark badge in the top-right corner when selected.
    if selected {
        let c = egui::pos2(preview.right() - 11.0, preview.top() + 11.0);
        painter.circle_filled(c, 8.0, p.page);
        painter.circle_filled(c, 6.5, cur.accent);
        let tick = egui::Stroke::new(1.6_f32, Color32::WHITE);
        let p0 = egui::pos2(c.x - 2.8, c.y + 0.1);
        let p1 = egui::pos2(c.x - 0.6, c.y + 2.3);
        let p2 = egui::pos2(c.x + 3.1, c.y - 2.2);
        painter.line_segment([p0, p1], tick);
        painter.line_segment([p1, p2], tick);
    }

    // 5. Integrated footer strip: theme name on the left, 3 palette swatches on the right.
    let footer_fill = if selected { cur.accent_soft } else { cur.card };
    painter.rect_filled(footer, bottom_corners, footer_fill);
    let divider_col = if selected {
        cur.accent.gamma_multiply(0.35)
    } else {
        cur.field_border.gamma_multiply(0.55)
    };
    painter.line_segment(
        [
            egui::pos2(rect.left() + 1.0, preview.bottom()),
            egui::pos2(rect.right() - 1.0, preview.bottom()),
        ],
        egui::Stroke::new(1.0_f32, divider_col),
    );

    let name_col = if selected {
        cur.accent
    } else {
        ui.visuals().text_color()
    };
    let name_font = egui::FontId::proportional(12.5);
    let galley = painter.layout_no_wrap(p.name.to_string(), name_font, name_col);
    let text_pos = egui::pos2(
        footer.left() + 9.0,
        footer.center().y - galley.size().y * 0.5,
    );
    painter.galley(text_pos, galley, name_col);

    // Three subtle swatch dots (nav, accent, page) aligned to the right edge of the footer.
    let swatches = [p.nav_bg, p.accent, p.page];
    let dot_r = 3.5_f32;
    let dot_step = 9.0_f32;
    let first_x = footer.right() - 9.0 - dot_r - dot_step * (swatches.len() - 1) as f32;
    let dot_stroke = egui::Stroke::new(0.75_f32, cur.field_border.gamma_multiply(0.75));
    for (i, swatch) in swatches.into_iter().enumerate() {
        let center = egui::pos2(first_x + dot_step * i as f32, footer.center().y);
        painter.circle_filled(center, dot_r, swatch);
        painter.circle_stroke(center, dot_r, dot_stroke);
    }

    // 6. Outer border drawn inside `rect` so cards align flush with headings and edges.
    let (stroke_w, stroke_col) = if selected {
        (2.0_f32, cur.accent)
    } else if response.hovered() {
        (1.5_f32, cur.muted)
    } else {
        (1.0_f32, cur.field_border)
    };
    painter.rect_stroke(
        rect,
        CARD_RADIUS,
        egui::Stroke::new(stroke_w, stroke_col),
        egui::StrokeKind::Inside,
    );

    response
}

/// General preferences: Open Menus On Hover and Open The Last Company At
/// Startup.
fn general_section(ui: &mut egui::Ui, prefs: &mut Prefs) {
    ui.checkbox(&mut prefs.hover_menus, "Open Menus On Hover")
        .on_hover_text("Open File, Edit, View and the other top menus when the pointer rests on them, without clicking");
    ui.checkbox(&mut prefs.reopen_last, "Open The Last Company At Startup")
        .on_hover_text("When LedgerCraft starts, open the company that was open last (asking for its password if it has one)");
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("Reset To Default").clicked() {
            prefs.reset_global();
        }
        ui.label(
            RichText::new("Saved automatically.")
                .small()
                .color(theme::muted()),
        );
    });
}

/// A horizontal light-to-dark grey bar: click or drag to pick a grey level.
fn grey_picker(ui: &mut egui::Ui, grey: &mut u8) {
    let (lo, hi) = (*STRIPE_GREY_RANGE.start(), *STRIPE_GREY_RANGE.end());
    let size = egui::vec2(180.0, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
    // Left is lightest, right is darkest.
    let at = |t: f32| hi as f32 - t * (hi - lo) as f32;
    if let Some(pos) = response.interact_pointer_pos() {
        let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        *grey = at(t).round().clamp(lo as f32, hi as f32) as u8;
    }
    const STEPS: usize = 36;
    let step = rect.width() / STEPS as f32;
    for i in 0..STEPS {
        let x = rect.left() + i as f32 * step;
        let cell = egui::Rect::from_x_y_ranges(x..=x + step + 0.5, rect.y_range());
        let level = at((i as f32 + 0.5) / STEPS as f32).round() as u8;
        ui.painter()
            .rect_filled(cell, 0.0, theme::stripe_colour(theme::palette(), level));
    }
    ui.painter().rect_stroke(
        rect,
        2.0,
        egui::Stroke::new(1.0_f32, theme::muted()),
        egui::StrokeKind::Inside,
    );
    // Marker at the current level.
    let t = (hi as f32 - (*grey).clamp(lo, hi) as f32) / (hi - lo) as f32;
    let x = rect.left() + t * rect.width();
    let marker = egui::Rect::from_x_y_ranges(x - 2.0..=x + 2.0, rect.y_range().expand(3.0));
    ui.painter().rect_filled(marker, 1.0, theme::accent());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ledgercraft-prefs-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir.join(FILE_NAME)
    }

    #[test]
    fn round_trip_through_disk() {
        let path = temp_file("round-trip");
        let prefs = Prefs {
            stripe_grey: 190,
            show_tutorial: false,
            hover_menus: true,
            currency: Currency::Eur,
            reopen_last: false,
            font: Font::InterLight,
            text_size: TextSize::Larger,
            text_grey: 60,
            hinting: false,
            backups: 3,
            lock_minutes: 30,
            theme: ThemeId::Sandstone,
            follow_system: true,
            dark_theme: ThemeId::Midnight,
        };
        save_to(&path, &prefs).unwrap();
        assert_eq!(load_from(&path), prefs);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn missing_or_damaged_file_gives_defaults() {
        let path = temp_file("damaged");
        assert_eq!(load_from(&path), Prefs::default());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_from(&path), Prefs::default());
        fs::write(&path, "{\"stripe_grey\": 999}").unwrap();
        assert_eq!(load_from(&path), Prefs::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn currency_defaults_to_dollars_for_older_files() {
        let path = temp_file("currency");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"stripe_grey\": 190}").unwrap();
        assert_eq!(load_from(&path).currency, Currency::Usd);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let path = temp_file("fields");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"future_setting\": true}").unwrap();
        assert_eq!(load_from(&path), Prefs::default());
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn tutorial_shows_until_turned_off() {
        assert!(Prefs::default().show_tutorial);
        let path = temp_file("tutorial");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // A file saved before the setting existed still shows the tutorial.
        fs::write(&path, "{\"stripe_grey\": 190}").unwrap();
        assert!(load_from(&path).show_tutorial);
        let off = Prefs {
            show_tutorial: false,
            ..Prefs::default()
        };
        save_to(&path, &off).unwrap();
        assert!(!load_from(&path).show_tutorial);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn hover_menus_are_off_by_default() {
        assert!(!Prefs::default().hover_menus);
        let path = temp_file("hover");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // A file saved before the setting existed keeps click-to-open menus.
        fs::write(&path, "{\"stripe_grey\": 190, \"show_tutorial\": false}").unwrap();
        let loaded = load_from(&path);
        assert!(!loaded.hover_menus);
        assert!(!loaded.show_tutorial);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    // Regression: Reset To Default replaced every preference, so it also
    // turned the tutorial back on. It resets what General shows, and only that.
    #[test]
    fn reset_global_resets_menus_but_not_the_tutorial_or_appearance() {
        let mut prefs = Prefs {
            stripe_grey: 170,
            show_tutorial: false,
            hover_menus: true,
            currency: Currency::Gbp,
            reopen_last: false,
            font: Font::Inter,
            text_size: TextSize::Largest,
            text_grey: 90,
            hinting: false,
            backups: 0,
            lock_minutes: 0,
            theme: ThemeId::Midnight,
            follow_system: true,
            dark_theme: ThemeId::Midnight,
        };
        prefs.reset_global();
        // The currency and the look are not General settings, so Reset
        // leaves them.
        assert_eq!(prefs.currency, Currency::Gbp);
        assert_eq!(prefs.stripe_grey, 170);
        assert_eq!(prefs.theme, ThemeId::Midnight);
        prefs.reset_appearance();
        assert_eq!(prefs.stripe_grey, Prefs::default().stripe_grey);
        assert_eq!(prefs.theme, ThemeId::Harbor);
        assert!(!prefs.follow_system);
        assert!(!prefs.hover_menus);
        assert!(prefs.reopen_last);
        assert!(!prefs.show_tutorial);
    }

    #[test]
    fn older_files_get_the_default_text() {
        let path = temp_file("text");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"stripe_grey\": 190}").unwrap();
        let loaded = load_from(&path);
        assert_eq!(loaded.font, Font::InterLight);
        assert_eq!(loaded.text_size, TextSize::Standard);
        assert_eq!(loaded.text_grey, 0, "older files keep black text");
        assert!(loaded.hinting, "hinting is on unless turned off");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn older_files_reopen_the_last_company() {
        let path = temp_file("reopen");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"stripe_grey\": 190}").unwrap();
        assert!(load_from(&path).reopen_last);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn every_page_draws_in_the_fixed_window() {
        let labels: std::collections::BTreeSet<_> =
            PrefsPage::ALL.iter().map(|p| p.label()).collect();
        assert_eq!(labels.len(), PrefsPage::ALL.len());
        for page in PrefsPage::ALL {
            let ctx = egui::Context::default();
            // As the app does at start: fonts (and each font's family) first.
            theme::apply(&ctx);
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with(PAGE_ID), page));
            let mut open = true;
            let mut prefs = Prefs::default();
            theme::test_frame(&ctx, |ui| {
                window(ui.ctx(), &mut open, &mut prefs);
            });
            assert!(open);
            assert_eq!(
                prefs,
                Prefs::default(),
                "{page:?} changed a setting by drawing"
            );
        }
    }

    #[test]
    fn following_the_system_picks_the_light_or_dark_theme() {
        let prefs = Prefs {
            theme: ThemeId::Meadow,
            dark_theme: ThemeId::Midnight,
            ..Prefs::default()
        };
        assert_eq!(prefs.active_theme(Some(egui::Theme::Dark)), ThemeId::Meadow);
        let follow = Prefs {
            follow_system: true,
            ..prefs
        };
        assert_eq!(
            follow.active_theme(Some(egui::Theme::Dark)),
            ThemeId::Midnight
        );
        assert_eq!(
            follow.active_theme(Some(egui::Theme::Light)),
            ThemeId::Meadow
        );
        assert_eq!(follow.active_theme(None), ThemeId::Meadow);
        // Older or hand-edited files: never a dark theme for light mode.
        let mixed = Prefs {
            theme: ThemeId::Night,
            dark_theme: ThemeId::Sandstone,
            follow_system: true,
            ..Prefs::default()
        };
        assert_eq!(
            mixed.active_theme(Some(egui::Theme::Light)),
            ThemeId::Harbor
        );
        assert_eq!(mixed.active_theme(Some(egui::Theme::Dark)), ThemeId::Night);
        // Files from before themes open in Harbor.
        let path = temp_file("themes");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{\"stripe_grey\": 190}").unwrap();
        assert_eq!(load_from(&path).theme, ThemeId::Harbor);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn the_appearance_page_draws_every_theme() {
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        for follow_system in [false, true] {
            let mut prefs = Prefs {
                follow_system,
                ..Prefs::default()
            };
            let mut width = 0.0;
            theme::test_frame(&ctx, |ui| {
                ui.set_max_width(PAGE_WIDTH);
                appearance_section(ui, &mut prefs);
                width = ui.min_rect().width();
            });
            assert_eq!(prefs.theme, ThemeId::Harbor, "drawing chooses nothing");
            // Regression: four cards in a row made the window grow past its
            // title bar.
            assert!(width <= PAGE_WIDTH + 0.5, "{width} wide");
        }
    }

    #[test]
    fn gallery_columns_avoid_orphan_rows() {
        assert_eq!(gallery_columns(6, 3), 3); // 3x2
        assert_eq!(gallery_columns(4, 3), 2); // 2x2 (no 3+1 orphan)
        assert_eq!(gallery_columns(2, 3), 2); // 2x1
        assert_eq!(gallery_columns(3, 3), 3); // 3x1
        assert_eq!(gallery_columns(4, 1), 1);
    }

    #[test]
    fn default_is_the_middle_of_the_picker() {
        assert_eq!(Prefs::default().stripe_grey, 205);
    }

    #[test]
    fn stripe_stays_readable() {
        assert_eq!(
            Prefs {
                stripe_grey: 0,
                ..Prefs::default()
            }
            .stripe(),
            Color32::from_gray(*STRIPE_GREY_RANGE.start())
        );
        assert_eq!(
            Prefs {
                stripe_grey: 255,
                ..Prefs::default()
            }
            .stripe(),
            Color32::from_gray(*STRIPE_GREY_RANGE.end())
        );
    }
}
