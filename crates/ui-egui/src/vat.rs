//! The VAT (or GST) page, shown in place of Lists > Sales Tax once a company
//! charges VAT, and the setup that switches a company to VAT.

use eframe::egui::{self, RichText, Ui};
use ledgercraft_core::{Date, Money};
use ledgercraft_engine::Command;
use ledgercraft_ledger::{
    AccountId, AccountLine, AccountType, Check, Company, Deposit, NewVatCode, Party, TaxRate,
    TxnBody, VatCodeId, VatKind, VatReturnForm, VatSettings, VatSetup, VendorId,
};

use crate::currency::{self, Currency};
use crate::widgets::{self, field};
use crate::{theme, Action, Reset};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn month_name(m: u32) -> &'static str {
    MONTHS
        .get(usize::try_from(m.saturating_sub(1)).unwrap_or(0))
        .copied()
        .unwrap_or("January")
}

fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(theme::muted())
}

/// Countries set up in one click, with their codes, period and return.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Preset {
    #[default]
    SouthAfrica,
    UnitedKingdom,
    Australia,
    NewZealand,
    Other,
}

impl Preset {
    const ALL: [Self; 5] = [
        Self::SouthAfrica,
        Self::UnitedKingdom,
        Self::Australia,
        Self::NewZealand,
        Self::Other,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::SouthAfrica => "South Africa: VAT 15% (VAT201 return)",
            Self::UnitedKingdom => "United Kingdom: VAT 20% and 5% (VAT100 return)",
            Self::Australia => "Australia: GST 10% (BAS return)",
            Self::NewZealand => "New Zealand: GST 15% (GST101 return)",
            Self::Other => "Another country: VAT at a rate you enter",
        }
    }

    fn tax(self) -> &'static str {
        match self {
            Self::Australia | Self::NewZealand => "GST",
            _ => "VAT",
        }
    }

    fn currency(self) -> Option<Currency> {
        match self {
            Self::SouthAfrica => Some(Currency::Zar),
            Self::UnitedKingdom => Some(Currency::Gbp),
            Self::Australia => Some(Currency::Aud),
            Self::NewZealand => Some(Currency::Nzd),
            Self::Other => None,
        }
    }

    /// Months in a period, and a month one ends in.
    fn period(self) -> (u32, u32) {
        match self {
            // Category B (two-monthly, ending in even months), the usual
            // one for a small business; Category A ends in odd months.
            Self::SouthAfrica | Self::NewZealand => (2, 2),
            Self::UnitedKingdom | Self::Australia | Self::Other => (3, 3),
        }
    }

    fn codes(self, other_rate: TaxRate) -> Vec<NewVatCode> {
        let code = |name: &str, kind, rate: &str| NewVatCode {
            name: name.into(),
            kind,
            rate: TaxRate::parse(rate).unwrap_or(TaxRate::ZERO),
        };
        match self {
            Self::SouthAfrica => vec![
                code("Standard 15%", VatKind::Standard, "15"),
                code("Zero-rated", VatKind::ZeroRated, "0"),
                code("Zero-rated export", VatKind::ZeroRatedExport, "0"),
                code("Exempt", VatKind::Exempt, "0"),
            ],
            Self::UnitedKingdom => vec![
                code("Standard 20%", VatKind::Standard, "20"),
                code("Reduced 5%", VatKind::Standard, "5"),
                code("Zero-rated", VatKind::ZeroRated, "0"),
                code("Exempt", VatKind::Exempt, "0"),
            ],
            Self::Australia => vec![
                code("GST 10%", VatKind::Standard, "10"),
                code("GST-free", VatKind::ZeroRated, "0"),
                code("Export (GST-free)", VatKind::ZeroRatedExport, "0"),
                code("Input taxed", VatKind::Exempt, "0"),
            ],
            Self::NewZealand => vec![
                code("GST 15%", VatKind::Standard, "15"),
                code("Zero-rated", VatKind::ZeroRated, "0"),
                code("Exempt", VatKind::Exempt, "0"),
            ],
            Self::Other => vec![
                NewVatCode {
                    name: format!("Standard {other_rate}"),
                    kind: VatKind::Standard,
                    rate: other_rate,
                },
                code("Zero-rated", VatKind::ZeroRated, "0"),
                code("Exempt", VatKind::Exempt, "0"),
            ],
        }
    }

    fn return_form(self) -> VatReturnForm {
        match self {
            Self::SouthAfrica => VatReturnForm::Vat201,
            Self::UnitedKingdom => VatReturnForm::UkVat100,
            Self::Australia => VatReturnForm::AuBas,
            Self::NewZealand => VatReturnForm::NzGst101,
            Self::Other => VatReturnForm::Summary,
        }
    }
}

/// Switching to VAT, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetupInput {
    preset: Preset,
    number: String,
    from: String,
    other_rate: String,
    inclusive: bool,
    use_currency: bool,
}

impl Default for SetupInput {
    fn default() -> Self {
        let today = Date::today();
        Self {
            preset: Preset::default(),
            number: String::new(),
            from: Date::from_ymd(today.year(), 1, 1)
                .unwrap_or(today)
                .to_string(),
            other_rate: String::new(),
            inclusive: false,
            use_currency: true,
        }
    }
}

impl SetupInput {
    fn command(&self) -> Result<Command, String> {
        let from = Date::parse(&self.from).map_err(|e| format!("Registered from: {e}"))?;
        let other_rate = if self.preset == Preset::Other {
            let rate = TaxRate::parse(&self.other_rate).map_err(|e| format!("Rate: {e}"))?;
            if rate.is_zero() {
                return Err("Enter the standard rate, such as 16 for 16%.".into());
            }
            rate
        } else {
            TaxRate::ZERO
        };
        let (period_months, period_end_month) = self.preset.period();
        let currency = self
            .preset
            .currency()
            .filter(|_| self.use_currency)
            .map(|c| c.code().to_string());
        Ok(Command::VatEnable {
            setup: VatSetup {
                label: self.preset.tax().into(),
                number: self.number.trim().to_string(),
                inclusive: self.inclusive,
                period_months,
                period_end_month,
                return_form: self.preset.return_form(),
                from,
                currency,
                codes: self.preset.codes(other_rate),
            },
        })
    }
}

/// A new VAT code, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CodeInput {
    name: String,
    kind: VatKind,
    rate: String,
    from: String,
}

impl Default for CodeInput {
    fn default() -> Self {
        Self {
            name: String::new(),
            kind: VatKind::Standard,
            rate: String::new(),
            from: Date::today().to_string(),
        }
    }
}

/// A manual VAT return adjustment, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct AdjustmentInput {
    date: String,
    box_id: String,
    amount: String,
    memo: String,
}

impl Default for AdjustmentInput {
    fn default() -> Self {
        Self {
            date: Date::today().to_string(),
            box_id: String::new(),
            amount: String::new(),
            memo: String::new(),
        }
    }
}

/// Whether settling VAT means paying the tax authority or recording a refund.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Settlement {
    #[default]
    Payment,
    Refund,
}

/// Pay VAT or record a VAT refund: a check to, or deposit from, the VAT control account.
#[derive(Default)]
struct PayVat {
    kind: Settlement,
    kind_picked: bool,
    payee: Option<VendorId>,
    account: Option<AccountId>,
    date: String,
    number: String,
    amount: String,
    memo: String,
}

#[derive(Default)]
pub(crate) struct VatState {
    pub(crate) setup: SetupInput,
    /// The settings being edited, or none for what the company has.
    settings: Option<SettingsInput>,
    new_code: CodeInput,
    /// A code getting a new rate: (code, from, rate).
    new_rate: Option<(VatCodeId, String, String)>,
    renaming: Option<(VatCodeId, String)>,
    show_inactive: bool,
    adjustment: AdjustmentInput,
    pay: PayVat,
}

impl VatState {
    pub(crate) fn reset(&mut self, what: Reset) {
        match what {
            Reset::NewVatCode => self.new_code = CodeInput::default(),
            Reset::VatCode => {
                self.new_rate = None;
                self.renaming = None;
            }
            Reset::VatSettings => self.settings = None,
            Reset::VatAdjustment => {
                self.adjustment.amount.clear();
                self.adjustment.memo.clear();
            }
            Reset::PayVat => {
                self.pay.amount.clear();
                self.pay.number.clear();
                self.pay.memo.clear();
                self.pay.kind_picked = false;
            }
            _ => {}
        }
    }
}

/// The registration settings, as typed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SettingsInput {
    number: String,
    period_months: u32,
    period_end_month: u32,
    inclusive: bool,
    return_form: VatReturnForm,
}

impl SettingsInput {
    fn from(s: &VatSettings) -> Self {
        Self {
            number: s.number.clone(),
            period_months: s.period_months,
            period_end_month: s.period_end_month,
            inclusive: s.inclusive,
            return_form: s.return_form,
        }
    }

    fn command(&self, s: &VatSettings) -> Command {
        Command::VatUpdate {
            settings: VatSettings {
                label: s.label.clone(),
                number: self.number.trim().to_string(),
                account: s.account,
                inclusive: self.inclusive,
                period_months: self.period_months,
                period_end_month: self.period_end_month,
                return_form: self.return_form,
            },
        }
    }
}

/// At the foot of Lists > Sales Tax: switch the company to VAT or GST.
/// Offered only outside the US: `open` (the company is abroad) shows it
/// open at the top of the page; otherwise it waits, closed, at the foot.
pub(crate) fn setup_section(
    ui: &mut Ui,
    c: &Company,
    s: &mut SetupInput,
    out: &mut Vec<Action>,
    open: bool,
) {
    let sales_tax_used = c
        .transactions
        .iter()
        .any(|t| t.body.sale().is_some_and(|sale| sale.tax.is_some()));
    let why = if open {
        "This company's address is outside the United States. Most countries charge VAT \
         or GST instead of sales tax: on sales (output tax) and on purchases (input tax, \
         claimed back). Switch this company over and its forms get a VAT column, invoices \
         print as tax invoices, and Reports gets a VAT return."
    } else {
        "Some of this company's customers or vendors are outside the United States. If \
         the company itself is registered for VAT or GST in another country, switch it \
         over here; a US business selling abroad usually keeps US sales tax."
    };
    egui::CollapsingHeader::new("Charge VAT or GST instead")
        .default_open(open && c.tax_components.is_empty())
        .show(ui, |ui| {
            ui.label(muted(why));
            if sales_tax_used {
                ui.label(
                    RichText::new(
                        "This company's transactions already charge sales tax, so it cannot \
                         switch. Start a new company file for VAT books.",
                    )
                    .color(theme::warning()),
                );
                return;
            }
            ui.add_space(4.0);
            egui::Grid::new("vat_setup")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    widgets::hint_label(ui, "Country");
                    egui::ComboBox::from_id_salt("vat_preset")
                        .selected_text(s.preset.label())
                        .width(300.0)
                        .show_ui(ui, |ui| {
                            for p in Preset::ALL {
                                ui.selectable_value(&mut s.preset, p, p.label());
                            }
                        });
                    ui.end_row();
                    if s.preset == Preset::Other {
                        widgets::hint_label(ui, "Standard rate");
                        field(ui, &mut s.other_rate, 80.0, "e.g. 16");
                        ui.end_row();
                    }
                    widgets::hint_label(ui, &format!("{} number", s.preset.tax()));
                    field(ui, &mut s.number, 160.0, "registration number");
                    ui.end_row();
                    widgets::hint_label(ui, "Registered from");
                    field(ui, &mut s.from, 110.0, "YYYY-MM-DD")
                        .on_hover_text("The rates apply to documents dated from this day");
                    ui.end_row();
                });
            ui.checkbox(
                &mut s.inclusive,
                "Amounts on new forms include VAT (each form can change it)",
            );
            if let Some(currency) = s.preset.currency() {
                ui.checkbox(
                    &mut s.use_currency,
                    format!("Show this company's amounts in {}", currency.label()),
                );
            }
            let (months, end) = s.preset.period();
            ui.label(muted(format!(
                "Tax periods of {months} months, one ending in {}; change it after switching.",
                month_name(end)
            )));
            ui.add_space(4.0);
            if ui
                .button(RichText::new(format!("Switch to {}", s.preset.tax())).strong())
                .on_hover_text("Edit > Undo switches back")
                .clicked()
            {
                match s.command() {
                    Ok(cmd) => out.push(Action::Run {
                        cmd,
                        reset: Reset::Nothing,
                    }),
                    Err(e) => out.push(Action::Error(e)),
                }
            }
        });
}

/// The VAT page: registration settings, the current period, and the codes.
pub(crate) fn page(ui: &mut Ui, c: &Company, s: &mut VatState, out: &mut Vec<Action>) {
    let Some(settings) = &c.vat else {
        return;
    };
    let label = settings.label.as_str();
    ui.label(RichText::new(label).heading().color(theme::accent()));
    ui.label(muted(format!(
        "{label} is charged on sales and claimed back on purchases, line by line, by the \
         code each line chooses. Documents keep the {label} they were recorded with, so a \
         rate change never alters one. Output and input {label} go to the {} account; its \
         balance is what is owed for the period.",
        c.account_name(settings.account)
    )));
    ui.add_space(8.0);

    // The period, and its return.
    let today = Date::today();
    let mut last_period = None;
    if let Some((from, to)) = c.vat_period(today) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("This period").strong());
            ui.label(format!("{from} to {to}"));
            if ui.button(format!("{label} Return…")).clicked() {
                out.push(Action::VatReturn(from, to));
            }
            if let Some((last_from, last_to)) = c.vat_period(from.add_days(-1)) {
                last_period = Some((last_from, last_to));
                if ui
                    .button("Last Period's Return…")
                    .on_hover_text(format!("{last_from} to {last_to}"))
                    .clicked()
                {
                    out.push(Action::VatReturn(last_from, last_to));
                }
            }
        });
    }
    ui.add_space(6.0);
    pay_vat(ui, c, settings, &mut s.pay, last_period, today, out);

    ui.add_space(10.0);
    ui.label(RichText::new("Registration").strong());
    let input = s
        .settings
        .get_or_insert_with(|| SettingsInput::from(settings));
    egui::Grid::new("vat_settings")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            widgets::hint_label(ui, &format!("{label} number"));
            field(ui, &mut input.number, 160.0, "registration number");
            ui.end_row();
            widgets::hint_label(ui, "Tax period");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("vat_months")
                    .selected_text(format!("{} months", input.period_months))
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        for m in [1, 2, 3, 4, 6, 12] {
                            ui.selectable_value(&mut input.period_months, m, format!("{m} months"));
                        }
                    });
                ui.label("ending in");
                egui::ComboBox::from_id_salt("vat_end")
                    .selected_text(month_name(input.period_end_month))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for (i, name) in MONTHS.iter().enumerate() {
                            let m = u32::try_from(i + 1).unwrap_or(1);
                            ui.selectable_value(&mut input.period_end_month, m, *name);
                        }
                    });
            });
            ui.end_row();
            widgets::hint_label(ui, "Return");
            egui::ComboBox::from_id_salt("vat_form")
                .selected_text(input.return_form.label())
                .width(220.0)
                .show_ui(ui, |ui| {
                    for form in VatReturnForm::ALL {
                        ui.selectable_value(&mut input.return_form, form, form.label());
                    }
                });
            ui.end_row();
            widgets::hint_label(ui, "Currency");
            let own = if c.info.own_currency {
                Currency::from_code(&c.info.currency)
            } else {
                None
            };
            let shown = own.map_or("Same as Preferences", Currency::label);
            egui::ComboBox::from_id_salt("vat_currency")
                .selected_text(shown)
                .width(240.0)
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(own.is_none(), "Same as Preferences")
                        .clicked()
                    {
                        out.push(Action::Run {
                            cmd: Command::CompanySetCurrency {
                                currency: String::new(),
                            },
                            reset: Reset::Nothing,
                        });
                    }
                    for cur in Currency::ALL {
                        if ui.selectable_label(own == Some(cur), cur.label()).clicked() {
                            out.push(Action::Run {
                                cmd: Command::CompanySetCurrency {
                                    currency: cur.code().into(),
                                },
                                reset: Reset::Nothing,
                            });
                        }
                    }
                });
            ui.end_row();
        });
    ui.checkbox(
        &mut input.inclusive,
        format!("Amounts on new forms include {label}"),
    );
    let changed = *input != SettingsInput::from(settings);
    let mut cancel = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(changed, egui::Button::new("Save Settings"))
            .clicked()
        {
            out.push(Action::Run {
                cmd: input.command(settings),
                reset: Reset::VatSettings,
            });
        }
        if changed && ui.button("Cancel").clicked() {
            cancel = true;
        }
    });
    if cancel {
        s.settings = None;
    }

    ui.add_space(10.0);
    codes(ui, c, s, out);

    ui.add_space(10.0);
    adjustments(ui, c, settings, &mut s.adjustment, out);

    // Switching back, only while nothing has VAT on it.
    let used =
        c.transactions.iter().any(|t| t.body.vat().is_some()) || !c.vat_adjustments.is_empty();
    if !used {
        ui.add_space(10.0);
        if ui
            .button(format!("Switch Off {label}"))
            .on_hover_text(
                "Go back to US-style sales tax. Possible until a document has VAT on it.",
            )
            .clicked()
        {
            out.push(Action::Run {
                cmd: Command::VatDisable {},
                reset: Reset::Nothing,
            });
        }
    }
}

/// Manual return adjustments (e.g. VAT201 boxes 5–12 and 16–18, NZ boxes 9 & 13).
fn adjustments(
    ui: &mut Ui,
    c: &Company,
    settings: &VatSettings,
    input: &mut AdjustmentInput,
    out: &mut Vec<Action>,
) {
    let boxes = settings.return_form.adjustment_boxes();
    if boxes.is_empty() {
        return;
    }
    if input.box_id.is_empty() || !boxes.iter().any(|(id, _)| *id == input.box_id) {
        input.box_id = boxes
            .first()
            .map(|(id, _)| (*id).to_string())
            .unwrap_or_default();
    }
    if input.date.is_empty() {
        input.date = Date::today().to_string();
    }
    egui::CollapsingHeader::new("Return adjustments")
        .default_open(!c.vat_adjustments.is_empty())
        .show(ui, |ui| {
            ui.label(muted(format!(
                "Amounts entered here appear on the {} Return for the period their date falls \
                 in (such as bad debts, change in use, or accommodation). If an adjustment also \
                 changes your {} balance, record the matching Journal Entry too.",
                settings.label,
                c.account_name(settings.account)
            )));
            if !c.vat_adjustments.is_empty() {
                ui.add_space(4.0);
                egui::Grid::new("vat_adjustments")
                    .striped(true)
                    .spacing([18.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["Date", "Box", "Amount", "Memo", ""] {
                            widgets::column_header(ui, h);
                        }
                        ui.end_row();
                        let mut sorted: Vec<_> = c.vat_adjustments.iter().collect();
                        sorted.sort_by_key(|a| (a.date, a.id));
                        for a in sorted {
                            ui.label(a.date.to_string());
                            let box_label = boxes
                                .iter()
                                .find(|(id, _)| id.eq_ignore_ascii_case(&a.box_id))
                                .map_or(a.box_id.as_str(), |(_, l)| *l);
                            ui.label(box_label);
                            widgets::money_label(ui, a.amount, false);
                            ui.label(a.memo.as_str());
                            if ui
                                .small_button("Remove")
                                .on_hover_text("Remove this adjustment (Edit > Undo puts it back)")
                                .clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::VatRemoveAdjustment { id: a.id },
                                    reset: Reset::Nothing,
                                });
                            }
                            ui.end_row();
                        }
                    });
            }
            ui.add_space(6.0);
            let selected_label = boxes
                .iter()
                .find(|(id, _)| *id == input.box_id)
                .map_or_else(|| input.box_id.clone(), |(_, l)| (*l).to_string());
            egui::Grid::new("vat_add_adjustment")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    widgets::hint_label(ui, "Box");
                    egui::ComboBox::from_id_salt("vat_adj_box")
                        .selected_text(selected_label)
                        .width(340.0)
                        .show_ui(ui, |ui| {
                            for (id, desc) in boxes {
                                ui.selectable_value(&mut input.box_id, (*id).to_string(), *desc);
                            }
                        });
                    ui.end_row();
                    widgets::hint_label(ui, "Date");
                    field(ui, &mut input.date, 110.0, "YYYY-MM-DD");
                    ui.end_row();
                    widgets::hint_label(ui, "Amount");
                    field(ui, &mut input.amount, 110.0, "0.00");
                    ui.end_row();
                    widgets::hint_label(ui, "Memo");
                    field(ui, &mut input.memo, 280.0, "reason or reference");
                    ui.end_row();
                });
            if ui.button("Add Adjustment").clicked() {
                match (Date::parse(&input.date), Money::parse(&input.amount)) {
                    (Ok(date), Ok(amount)) => out.push(Action::Run {
                        cmd: Command::VatAddAdjustment {
                            date,
                            box_id: input.box_id.clone(),
                            amount,
                            memo: input.memo.clone(),
                        },
                        reset: Reset::VatAdjustment,
                    }),
                    (Err(e), _) => out.push(Action::Error(format!("Date: {e}"))),
                    (_, Err(e)) => out.push(Action::Error(format!("Amount: {e}"))),
                }
            }
        });
}

/// The codes: name, kind, today's rate and its history, with Rename, New
/// Rate… and Make Inactive; then a row to add one.
fn codes(ui: &mut Ui, c: &Company, s: &mut VatState, out: &mut Vec<Action>) {
    ui.label(RichText::new("Codes").strong());
    ui.checkbox(&mut s.show_inactive, "Show inactive");
    let today = Date::today();
    egui::Grid::new("vat_codes")
        .striped(true)
        .spacing([18.0, 4.0])
        .show(ui, |ui| {
            for h in ["Name", "Kind", "Rate today", "Rates", ""] {
                widgets::column_header(ui, h);
            }
            ui.end_row();
            for k in c.vat_codes.iter().filter(|k| k.active || s.show_inactive) {
                match s.renaming.as_mut().filter(|(id, _)| *id == k.id) {
                    Some((_, name)) => {
                        field(ui, name, 160.0, "");
                    }
                    None if k.active => {
                        ui.label(k.name.as_str());
                    }
                    None => {
                        ui.label(muted(format!("{} (inactive)", k.name)));
                    }
                }
                ui.label(k.kind.label());
                ui.label(if k.kind.has_rate() {
                    k.rate_on(today).to_string()
                } else {
                    "0%".into()
                });
                let history: Vec<String> = k
                    .rates
                    .iter()
                    .map(|r| format!("{} from {}", r.rate, r.from))
                    .collect();
                ui.label(muted(history.join(", ")));
                ui.horizontal(|ui| {
                    let renaming = s.renaming.as_ref().is_some_and(|(id, _)| *id == k.id);
                    if renaming {
                        if ui.small_button("Save").clicked() {
                            if let Some((id, name)) = &s.renaming {
                                out.push(Action::Run {
                                    cmd: Command::VatRenameCode {
                                        id: *id,
                                        name: name.clone(),
                                    },
                                    reset: Reset::VatCode,
                                });
                            }
                        }
                        if ui.small_button("Cancel").clicked() {
                            s.renaming = None;
                        }
                    } else if ui.small_button("Rename").clicked() {
                        s.renaming = Some((k.id, k.name.clone()));
                    }
                    if k.kind.has_rate()
                        && ui
                            .small_button("New Rate…")
                            .on_hover_text(
                                "A rate change from a date, such as one announced in a budget",
                            )
                            .clicked()
                    {
                        s.new_rate = Some((k.id, today.to_string(), String::new()));
                    }
                    let (text, hover) = if k.active {
                        ("Make inactive", "Leave it off the forms; documents keep it")
                    } else {
                        ("Make active", "List it on forms again")
                    };
                    if ui.small_button(text).on_hover_text(hover).clicked() {
                        out.push(Action::Run {
                            cmd: Command::VatSetCodeActive {
                                id: k.id,
                                active: !k.active,
                            },
                            reset: Reset::Nothing,
                        });
                    }
                });
                ui.end_row();
            }
        });

    // A new rate for a code.
    let mut close = false;
    if let Some((id, from, rate)) = s.new_rate.as_mut() {
        let name = c.vat_code(*id).map(|k| k.name.clone()).unwrap_or_default();
        ui.add_space(6.0);
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(format!("New rate for {name}")).strong());
            ui.horizontal_wrapped(|ui| {
                widgets::hint_label(ui, "From");
                field(ui, from, 110.0, "YYYY-MM-DD");
                widgets::hint_label(ui, "Rate %");
                field(ui, rate, 70.0, "e.g. 15.5");
                if ui.button("Add Rate").clicked() {
                    match (Date::parse(from), TaxRate::parse(rate)) {
                        (Ok(from), Ok(rate)) => out.push(Action::Run {
                            cmd: Command::VatAddRate {
                                id: *id,
                                from,
                                rate,
                            },
                            reset: Reset::VatCode,
                        }),
                        (Err(e), _) => out.push(Action::Error(format!("From: {e}"))),
                        (_, Err(e)) => out.push(Action::Error(format!("Rate: {e}"))),
                    }
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
    }
    if close {
        s.new_rate = None;
    }

    // Adding a code.
    ui.add_space(6.0);
    let n = &mut s.new_code;
    ui.horizontal_wrapped(|ui| {
        widgets::hint_label(ui, "New code");
        field(ui, &mut n.name, 150.0, "e.g. Reduced 5%");
        egui::ComboBox::from_id_salt("vat_new_kind")
            .selected_text(n.kind.label())
            .width(170.0)
            .show_ui(ui, |ui| {
                for kind in VatKind::ALL {
                    ui.selectable_value(&mut n.kind, kind, kind.label());
                }
            });
        if n.kind.has_rate() {
            widgets::hint_label(ui, "Rate %");
            field(ui, &mut n.rate, 60.0, "15");
            widgets::hint_label(ui, "From");
            field(ui, &mut n.from, 110.0, "YYYY-MM-DD");
        }
        if ui.button("Add Code").clicked() {
            let rate = if n.kind.has_rate() {
                TaxRate::parse(&n.rate)
            } else {
                Ok(TaxRate::ZERO)
            };
            match (rate, Date::parse(&n.from)) {
                (Ok(rate), Ok(from)) => out.push(Action::Run {
                    cmd: Command::VatCreateCode {
                        name: n.name.clone(),
                        kind: n.kind,
                        rate,
                        from,
                    },
                    reset: Reset::NewVatCode,
                }),
                (Err(e), _) => out.push(Action::Error(format!("Rate: {e}"))),
                (_, Err(e)) => out.push(Action::Error(format!("From: {e}"))),
            }
        }
    });
}

/// Pay VAT owed or record a VAT refund received from the tax authority.
fn pay_vat(
    ui: &mut Ui,
    c: &Company,
    settings: &VatSettings,
    p: &mut PayVat,
    last_period: Option<(Date, Date)>,
    today: Date,
    out: &mut Vec<Action>,
) {
    let label = settings.label.as_str();
    let balance = c.vat_balance(None);
    let last_net =
        last_period.map(|(from, to)| (from, to, ledgercraft_reports::vat_return_net(c, from, to)));
    if !p.kind_picked {
        p.kind = if balance.is_negative() {
            Settlement::Refund
        } else {
            Settlement::Payment
        };
        p.kind_picked = true;
    }
    if p.date.is_empty() {
        p.date = today.to_string();
    }
    if p.account.is_none() {
        p.account = c.first_account_of(AccountType::Bank);
    }
    // Refunds can only deposit into a bank account (not a credit card).
    if p.kind == Settlement::Refund
        && p.account
            .and_then(|id| c.account(id))
            .is_some_and(|a| a.kind != AccountType::Bank)
    {
        p.account = c.first_account_of(AccountType::Bank);
    }

    let balance_note = if balance.is_positive() {
        format!("{} owed", currency::format(balance))
    } else if balance.is_negative() {
        format!("{} refund due", currency::format(balance.saturating_neg()))
    } else {
        currency::format(Money::ZERO)
    };
    egui::CollapsingHeader::new(format!("Pay {label} / Record refund ({balance_note})"))
        .id_salt("pay_vat_header")
        .show(ui, |ui| {
            ui.label(muted(format!(
                "{} balance: {balance_note}. Paying {label} records a check to {0} (with no \
                 {label} on the payment itself); a refund records a deposit from {0}.",
                c.account_name(settings.account)
            )));
            if let Some((from, to, net)) = last_net {
                let net_text = if net.is_positive() {
                    format!("{} payable", currency::format(net))
                } else if net.is_negative() {
                    format!("{} refundable", currency::format(net.saturating_neg()))
                } else {
                    currency::format(Money::ZERO)
                };
                ui.label(muted(format!("Last period ({from} to {to}): {net_text}")));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.radio_value(&mut p.kind, Settlement::Payment, format!("Pay {label}"));
                ui.radio_value(
                    &mut p.kind,
                    Settlement::Refund,
                    format!("Record {label} refund"),
                );
            });
            ui.add_space(4.0);
            egui::Grid::new("pay_vat_grid")
                .num_columns(2)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    if p.kind == Settlement::Payment {
                        widgets::hint_label(ui, "Pay to");
                        widgets::vendor_combo(ui, "pay_vat_vendor", c, &mut p.payee);
                        ui.end_row();
                        widgets::hint_label(ui, "Pay from");
                        widgets::account_combo(ui, "pay_vat_from", c, &mut p.account, |k| {
                            matches!(k, AccountType::Bank | AccountType::CreditCard)
                        });
                        ui.end_row();
                    } else {
                        widgets::hint_label(ui, "Deposit to");
                        widgets::account_combo(ui, "pay_vat_to", c, &mut p.account, |k| {
                            k == AccountType::Bank
                        });
                        ui.end_row();
                    }
                    widgets::hint_label(ui, "Date");
                    field(ui, &mut p.date, 110.0, "YYYY-MM-DD");
                    ui.end_row();
                    if p.kind == Settlement::Payment {
                        widgets::hint_label(ui, "Ref / Check #");
                        field(ui, &mut p.number, 110.0, "");
                        ui.end_row();
                    }
                    widgets::hint_label(ui, "Amount");
                    ui.horizontal_wrapped(|ui| {
                        field(ui, &mut p.amount, 110.0, "0.00");
                        if p.kind == Settlement::Payment {
                            if balance.is_positive() && ui.small_button("Balance owed").clicked() {
                                p.amount = balance.to_plain_string();
                            }
                            if let Some((_, _, net)) = last_net.filter(|(_, _, n)| n.is_positive())
                            {
                                if ui.small_button("Last period's net").clicked() {
                                    p.amount = net.to_plain_string();
                                }
                            }
                        } else {
                            if balance.is_negative() && ui.small_button("Refund due").clicked() {
                                p.amount = balance.saturating_neg().to_plain_string();
                            }
                            if let Some((_, _, net)) = last_net.filter(|(_, _, n)| n.is_negative())
                            {
                                if ui.small_button("Last period's refund").clicked() {
                                    p.amount = net.saturating_neg().to_plain_string();
                                }
                            }
                        }
                    });
                    ui.end_row();
                    widgets::hint_label(ui, "Memo");
                    let hint = if p.kind == Settlement::Payment {
                        format!("{label} payment")
                    } else {
                        format!("{label} refund")
                    };
                    field(ui, &mut p.memo, 240.0, &hint);
                    ui.end_row();
                });
            let button = if p.kind == Settlement::Payment {
                format!("Record {label} Payment")
            } else {
                format!("Record {label} Refund")
            };
            if ui.button(RichText::new(button).strong()).clicked() {
                match build_vat_payment(settings, p) {
                    Ok(cmd) => out.push(Action::Run {
                        cmd,
                        reset: Reset::PayVat,
                    }),
                    Err(e) => out.push(Action::Error(e)),
                }
            }
        });
}

fn build_vat_payment(settings: &VatSettings, p: &PayVat) -> Result<Command, String> {
    let label = settings.label.as_str();
    let date = Date::parse(&p.date).map_err(|e| format!("Date: {e}"))?;
    let amount = Money::parse(&p.amount).map_err(|e| format!("Amount: {e}"))?;
    if !amount.is_positive() {
        return Err(if p.kind == Settlement::Payment {
            "Enter the amount paid".into()
        } else {
            "Enter the refund amount".into()
        });
    }
    let memo = p.memo.trim();
    match p.kind {
        Settlement::Payment => {
            let pay_from = p.account.ok_or("Choose the account to pay from")?;
            let text = if memo.is_empty() {
                format!("{label} payment")
            } else {
                memo.to_string()
            };
            Ok(Command::TxnPost {
                class: None,
                date,
                number: p.number.trim().to_string(),
                memo: text.clone(),
                body: TxnBody::Check(Check {
                    vat: None,
                    payee: p.payee.map(Party::Vendor),
                    pay_from,
                    lines: vec![AccountLine {
                        account: settings.account,
                        description: text,
                        amount,
                    }],
                }),
            })
        }
        Settlement::Refund => {
            let deposit_to = p.account.ok_or("Choose the bank account to deposit into")?;
            let text = if memo.is_empty() {
                format!("{label} refund")
            } else {
                memo.to_string()
            };
            Ok(Command::TxnPost {
                class: None,
                date,
                number: String::new(),
                memo: text.clone(),
                body: TxnBody::Deposit(Deposit {
                    deposit_to,
                    lines: vec![AccountLine {
                        account: settings.account,
                        description: text,
                        amount,
                    }],
                }),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_switches_a_company_to_vat() {
        for preset in Preset::ALL {
            let mut c = Company::with_default_accounts("Anywhere");
            let setup = SetupInput {
                preset,
                number: "123".into(),
                other_rate: "16".into(),
                ..SetupInput::default()
            };
            let cmd = setup.command().unwrap();
            let mut s = ledgercraft_engine::Session::new(c.clone());
            s.execute(cmd).unwrap();
            c = s.company().clone();
            assert!(c.uses_vat(), "{preset:?}");
            assert_eq!(c.vat_label(), preset.tax());
            assert!(c.default_vat_code().is_some());
        }
        let blank = SetupInput {
            preset: Preset::Other,
            ..SetupInput::default()
        };
        assert!(blank.command().is_err());
    }

    #[test]
    fn pay_vat_and_refund_settle_the_control_account() {
        let c = crate::forms::tests::vat_books();
        let settings = c.vat.clone().unwrap();
        let bank = c.first_account_of(AccountType::Bank).unwrap();
        let d = |s: &str| Date::parse(s).unwrap();
        // vat_books has 150 output VAT and 30 input VAT -> 120 owed.
        let owed = c.vat_balance(None);
        assert_eq!(owed, Money::from_dollars(120));
        let before_net = ledgercraft_reports::vat_return_net(&c, d("2026-11-01"), d("2026-12-31"));
        assert_eq!(before_net, owed);

        // Pay the balance owed: control account drops to zero, return net is unchanged.
        let mut session = ledgercraft_engine::Session::new(c);
        let pay = PayVat {
            kind: Settlement::Payment,
            kind_picked: true,
            payee: None,
            account: Some(bank),
            date: "2026-11-30".into(),
            number: "EFT-1".into(),
            amount: "120".into(),
            memo: "Nov VAT".into(),
        };
        let cmd = build_vat_payment(&settings, &pay).unwrap();
        session.execute(cmd).unwrap();
        assert_eq!(session.company().vat_balance(None), Money::ZERO);
        assert_eq!(
            ledgercraft_reports::vat_return_net(
                session.company(),
                d("2026-11-01"),
                d("2026-12-31")
            ),
            before_net
        );

        // Overpaying / recording a refund settles a negative control balance back to zero.
        let extra = PayVat {
            kind: Settlement::Payment,
            kind_picked: true,
            payee: None,
            account: Some(bank),
            date: "2026-12-01".into(),
            number: String::new(),
            amount: "50".into(),
            memo: String::new(),
        };
        session
            .execute(build_vat_payment(&settings, &extra).unwrap())
            .unwrap();
        assert_eq!(
            session.company().vat_balance(None),
            Money::from_dollars(-50)
        );
        let refund = PayVat {
            kind: Settlement::Refund,
            kind_picked: true,
            payee: None,
            account: Some(bank),
            date: "2026-12-15".into(),
            number: String::new(),
            amount: "50".into(),
            memo: "SARS refund".into(),
        };
        session
            .execute(build_vat_payment(&settings, &refund).unwrap())
            .unwrap();
        assert_eq!(session.company().vat_balance(None), Money::ZERO);

        // Zero amount is refused.
        let zero = PayVat {
            amount: "0".into(),
            ..refund
        };
        assert!(build_vat_payment(&settings, &zero).is_err());
    }

    #[test]
    fn the_page_draws_without_actions() {
        let c = crate::forms::tests::vat_books();
        let mut s = VatState::default();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut out = Vec::new();
        crate::theme::test_frame(&ctx, |ui| page(ui, &c, &mut s, &mut out));
        assert!(out.is_empty());
        let plain = Company::with_default_accounts("US Co");
        let mut setup = SetupInput::default();
        crate::theme::test_frame(&ctx, |ui| {
            setup_section(ui, &plain, &mut setup, &mut out, true);
            setup_section(ui, &plain, &mut setup, &mut out, false);
        });
        assert!(out.is_empty());
    }
}
