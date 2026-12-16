//! VAT and GST: the tax most of the world charges instead of US-style sales
//! tax. A business registered for VAT charges it on its sales (output VAT)
//! and claims back the VAT on its purchases (input VAT); the difference is
//! paid to, or refunded by, the tax authority each period.
//!
//! A company uses either sales tax or VAT, never both. With VAT on:
//! * VAT codes (Standard 15%, Zero-rated, Exempt…) carry dated rates, like
//!   sales taxes, and each document line chooses one.
//! * Invoices, sales receipts, credit memos, bills and checks store the VAT
//!   worked out when they were recorded ([`VatDetail`], one [`VatLine`] per
//!   document line), so a later rate change never alters them.
//! * Amounts may be typed with VAT included (`inclusive`): the line amount
//!   is then what was charged in full, and the VAT is the part of it the
//!   rate implies, so totals are exactly what was typed.
//! * Output and input VAT post to one VAT control account, whose balance is
//!   what is owed (or due back).

use ledgercraft_core::{Date, Money};
use serde::{Deserialize, Serialize};

use crate::{
    AccountId, AccountType, Class, Company, CustomerId, DatedRate, ItemId, LedgerError,
    LedgerResult, Party, TaxRate, TxnBody, VatAdjustmentId, VatCodeId, VendorId,
};

/// What a VAT code is, which decides where it goes on a VAT return.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VatKind {
    /// VAT charged at a rate above zero (standard or reduced).
    Standard,
    /// Taxable at 0%: VAT applies, at no rate (basic foods, for example).
    ZeroRated,
    /// Zero-rated because the goods leave the country.
    ZeroRatedExport,
    /// Exempt from VAT (financial services, residential rent…).
    Exempt,
    /// Outside VAT altogether: wages, bank transfers, loan repayments.
    NoVat,
}

impl VatKind {
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::ZeroRated,
        Self::ZeroRatedExport,
        Self::Exempt,
        Self::NoVat,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard or reduced rate",
            Self::ZeroRated => "Zero-rated",
            Self::ZeroRatedExport => "Zero-rated export",
            Self::Exempt => "Exempt",
            Self::NoVat => "No VAT (outside VAT)",
        }
    }

    /// Only standard (and reduced) codes charge anything.
    pub fn has_rate(self) -> bool {
        self == Self::Standard
    }
}

/// A VAT code chosen on document lines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatCode {
    pub id: VatCodeId,
    /// e.g. "Standard 15%", "Zero-rated".
    pub name: String,
    pub kind: VatKind,
    /// Oldest first. Codes without a rate (zero-rated, exempt) have none.
    #[serde(default)]
    pub rates: Vec<DatedRate>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

impl VatCode {
    /// The rate in force on `date`; zero for codes without a rate, or
    /// before the first rate starts.
    pub fn rate_on(&self, date: Date) -> TaxRate {
        if !self.kind.has_rate() {
            return TaxRate::ZERO;
        }
        self.rates
            .iter()
            .filter(|r| r.from <= date)
            .max_by_key(|r| r.from)
            .map_or(TaxRate::ZERO, |r| r.rate)
    }
}

/// The default VAT code on a customer, vendor or item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VatDefault {
    /// Follow the company's default VAT code.
    #[default]
    Company,
    /// Use this specific VAT code.
    Code(VatCodeId),
    /// Outside VAT ("No VAT"): e.g. an unregistered supplier or disbursement.
    NoVat,
}

impl VatDefault {
    pub fn is_company(&self) -> bool {
        matches!(self, Self::Company)
    }
}

/// Which VAT return layout the company files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VatReturnForm {
    /// South Africa's VAT201 (SARS).
    Vat201,
    /// United Kingdom's VAT100 (HMRC).
    UkVat100,
    /// Australia's Business Activity Statement GST section (ATO).
    AuBas,
    /// New Zealand's GST101A (IRD).
    NzGst101,
    /// Sales, purchases, output and input tax and the net, for anywhere.
    #[default]
    Summary,
}

impl VatReturnForm {
    pub const ALL: [Self; 5] = [
        Self::Vat201,
        Self::UkVat100,
        Self::AuBas,
        Self::NzGst101,
        Self::Summary,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Vat201 => "South Africa (VAT201)",
            Self::UkVat100 => "United Kingdom (VAT100)",
            Self::AuBas => "Australia (BAS)",
            Self::NzGst101 => "New Zealand (GST101)",
            Self::Summary => "Summary (any country)",
        }
    }

    /// The return boxes that accept manual adjustments: `(box_id, description)`.
    pub fn adjustment_boxes(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Vat201 => &[
                ("5", "Box 5 — Accommodation > 28 days (excl. VAT)"),
                ("7", "Box 7 — Accommodation ≤ 28 days (excl. VAT)"),
                ("9", "Box 9 — Output tax on accommodation (override)"),
                (
                    "10",
                    "Box 10 — Change in use / second-hand export (incl. VAT)",
                ),
                ("11", "Box 11 — Output tax on box 10 (override)"),
                ("12", "Box 12 — Other and imported services (output tax)"),
                ("16", "Box 16 — Change in use (input tax)"),
                ("17", "Box 17 — Bad debts (input tax)"),
                ("18", "Box 18 — Other (input tax)"),
            ],
            Self::UkVat100 => &[
                ("2", "Box 2 — VAT due on NI acquisitions from EU"),
                ("8", "Box 8 — Dispatches from NI to EU (excl. VAT)"),
                ("9", "Box 9 — Acquisitions into NI from EU (excl. VAT)"),
            ],
            Self::AuBas => &[
                ("1A", "1A — GST on sales adjustment"),
                ("1B", "1B — GST on purchases adjustment"),
            ],
            Self::NzGst101 => &[
                ("9", "Box 9 — Debit adjustments (output GST)"),
                ("13", "Box 13 — Credit adjustments (input GST)"),
            ],
            Self::Summary => &[
                ("C", "Box C — Output tax adjustment"),
                ("E", "Box E — Input tax adjustment"),
            ],
        }
    }
}

/// A manual adjustment included on the VAT return for the period containing `date`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatAdjustment {
    pub id: VatAdjustmentId,
    pub date: Date,
    /// Return box identifier (e.g. "5", "7", "10", "12", "16", "17", "18").
    pub box_id: String,
    pub amount: Money,
    #[serde(default)]
    pub memo: String,
}

/// A company's VAT registration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatSettings {
    /// What the tax is called on screen and on documents: "VAT" or "GST".
    pub label: String,
    /// The company's VAT (or GST) registration number.
    #[serde(default)]
    pub number: String,
    /// The control account output and input VAT post to.
    pub account: AccountId,
    /// New documents start with amounts typed including VAT.
    #[serde(default)]
    pub inclusive: bool,
    /// How many months a tax period lasts (1, 2, 3, 4, 6 or 12).
    pub period_months: u32,
    /// A month in which a tax period ends (1–12): with two-month periods,
    /// 2 means periods end in February, April, June…
    pub period_end_month: u32,
    #[serde(default)]
    pub return_form: VatReturnForm,
}

/// A VAT code to create when VAT is switched on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewVatCode {
    pub name: String,
    pub kind: VatKind,
    #[serde(default)]
    pub rate: TaxRate,
}

/// Switching a company to VAT.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatSetup {
    pub label: String,
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub inclusive: bool,
    pub period_months: u32,
    pub period_end_month: u32,
    #[serde(default)]
    pub return_form: VatReturnForm,
    /// The day the codes' rates start: usually the registration date.
    pub from: Date,
    /// The company's currency code (e.g. "ZAR"), shown on its amounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub currency: Option<String>,
    pub codes: Vec<NewVatCode>,
}

/// One document line's VAT, stored on the document when recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatLine {
    /// The code chosen; none for a line outside VAT.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<VatCodeId>,
    /// The code's name then, for documents and reports.
    #[serde(default)]
    pub name: String,
    pub kind: VatKind,
    #[serde(default)]
    pub rate: TaxRate,
    /// The VAT on the line, with the line's sign.
    pub vat: Money,
}

/// The VAT on a document: one line per document line, in the same order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VatDetail {
    /// The VAT control account.
    pub account: AccountId,
    /// The line amounts include the VAT.
    #[serde(default)]
    pub inclusive: bool,
    pub lines: Vec<VatLine>,
}

impl VatDetail {
    pub fn total(&self) -> Option<Money> {
        Money::checked_sum(self.lines.iter().map(|l| l.vat))
    }

    /// What adds to the document's total: nothing when the amounts already
    /// include it.
    pub fn added(&self) -> Option<Money> {
        if self.inclusive {
            Some(Money::ZERO)
        } else {
            self.total()
        }
    }

    /// Line `i`'s amount without VAT, given its amount as typed.
    pub fn net(&self, i: usize, amount: Money) -> Option<Money> {
        match self.lines.get(i) {
            Some(l) if self.inclusive => amount.checked_sub(l.vat),
            _ => Some(amount),
        }
    }
}

/// The VAT on `amount` at `rate`: added on top, or (inclusive) the part of
/// `amount` that is VAT. Rounded half away from zero to the cent.
pub fn vat_on(amount: Money, rate: TaxRate, inclusive: bool) -> Option<Money> {
    if !inclusive {
        return rate.tax_on(amount);
    }
    let m = i128::from(rate.millionths());
    let product = i128::from(amount.cents()).checked_mul(m)?;
    let divisor = 1_000_000 + m;
    let half = divisor / 2;
    let rounded = if product >= 0 {
        (product + half) / divisor
    } else {
        (product - half) / divisor
    };
    i64::try_from(rounded).ok().map(Money::from_cents)
}

/// Which side of the return a document's VAT falls on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VatSide {
    /// Output VAT, on sales.
    Sales,
    /// Input VAT, on purchases.
    Purchases,
}

/// VAT activity added up for a return: the value of supplies (including
/// VAT) and the VAT, by side, kind and whether the line was a capital item
/// (a fixed asset account).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VatActivity {
    pub side: VatSide,
    pub kind: VatKind,
    pub capital: bool,
    /// Including VAT.
    pub gross: Money,
    pub vat: Money,
}

/// Whether an address's country is the United States: written as such, or
/// left empty (LedgerCraft is made for US businesses first).
pub fn is_us_country(country: &str) -> bool {
    let c: String = country
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    c.is_empty()
        || matches!(
            c.as_str(),
            "us" | "usa" | "unitedstates" | "unitedstatesofamerica" | "america"
        )
}

/// Where VAT or GST is worth offering a company.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VatRelevance {
    /// A US company dealing only with the US: sales tax only.
    None,
    /// A US company with customers or vendors abroad.
    Contacts,
    /// The company itself is outside the US (or already uses VAT).
    Company,
}

impl Company {
    /// Whether to offer VAT or GST: only to companies outside the United
    /// States, or with customers or vendors abroad.
    pub fn vat_relevance(&self) -> VatRelevance {
        if self.uses_vat() || !is_us_country(&self.info.address.country) {
            return VatRelevance::Company;
        }
        let abroad = self
            .customers
            .iter()
            .map(|x| &x.contact)
            .chain(self.vendors.iter().map(|v| &v.contact))
            .any(|c| !is_us_country(&c.address.country));
        if abroad {
            VatRelevance::Contacts
        } else {
            VatRelevance::None
        }
    }

    /// Whether the company charges VAT (or GST) rather than sales tax.
    pub fn uses_vat(&self) -> bool {
        self.vat.is_some()
    }

    /// "VAT" or "GST"; "VAT" when VAT is off.
    pub fn vat_label(&self) -> &str {
        self.vat.as_ref().map_or("VAT", |v| v.label.as_str())
    }

    pub fn vat_code(&self, id: VatCodeId) -> Option<&VatCode> {
        self.vat_codes.iter().find(|c| c.id == id)
    }

    /// The code new lines start with: the first active standard one.
    pub fn default_vat_code(&self) -> Option<VatCodeId> {
        self.vat_codes
            .iter()
            .find(|c| c.active && c.kind == VatKind::Standard)
            .or_else(|| self.vat_codes.iter().find(|c| c.active))
            .map(|c| c.id)
    }

    fn resolve_vat_default(&self, default: VatDefault) -> Option<Option<VatCodeId>> {
        match default {
            VatDefault::Company => None,
            VatDefault::NoVat => Some(None),
            VatDefault::Code(id) => self.vat_code(id).map(|_| Some(id)),
        }
    }

    /// The default VAT code for a new sales line: the customer's default (when
    /// set), else the item's default (when set), else the company's default.
    /// `None` means "No VAT" (or VAT is off).
    pub fn sale_vat_code(
        &self,
        customer: Option<CustomerId>,
        item: Option<ItemId>,
    ) -> Option<VatCodeId> {
        if !self.uses_vat() {
            return None;
        }
        if let Some(d) = customer
            .and_then(|id| self.customer(id))
            .and_then(|c| self.resolve_vat_default(c.contact.vat_default))
        {
            return d;
        }
        if let Some(d) = item
            .and_then(|id| self.item(id))
            .and_then(|i| self.resolve_vat_default(i.spec.vat_default))
        {
            return d;
        }
        self.default_vat_code()
    }

    /// The default VAT code for a new purchase line (bill or check): the
    /// payee's default (when set), else the company's default.
    pub fn purchase_vat_code(&self, payee: Option<Party>) -> Option<VatCodeId> {
        if !self.uses_vat() {
            return None;
        }
        let default = match payee {
            Some(Party::Vendor(id)) => self.vendor(id).map(|v| v.contact.vat_default),
            Some(Party::Customer(id)) => self.customer(id).map(|c| c.contact.vat_default),
            None => None,
        };
        if let Some(d) = default.and_then(|d| self.resolve_vat_default(d)) {
            return d;
        }
        self.default_vat_code()
    }

    pub(crate) fn check_vat_default(&self, default: VatDefault) -> LedgerResult<()> {
        match default {
            VatDefault::Company => Ok(()),
            VatDefault::NoVat => {
                if !self.uses_vat() {
                    return Err(LedgerError::Invalid(
                        "This company does not charge VAT".into(),
                    ));
                }
                Ok(())
            }
            VatDefault::Code(id) => {
                if !self.uses_vat() {
                    return Err(LedgerError::Invalid(
                        "This company does not charge VAT".into(),
                    ));
                }
                self.vat_code(id)
                    .ok_or_else(|| LedgerError::NotFound(format!("VAT code {id}")))?;
                Ok(())
            }
        }
    }

    /// Sets the default VAT code for new sales lines to this customer.
    pub fn set_customer_vat_default(
        &mut self,
        id: CustomerId,
        vat_default: VatDefault,
    ) -> LedgerResult<()> {
        self.check_vat_default(vat_default)?;
        let c = self
            .customers
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Customer {id}")))?;
        c.contact.vat_default = vat_default;
        Ok(())
    }

    /// Sets the default VAT code for new purchase lines from this vendor.
    pub fn set_vendor_vat_default(
        &mut self,
        id: VendorId,
        vat_default: VatDefault,
    ) -> LedgerResult<()> {
        self.check_vat_default(vat_default)?;
        let v = self
            .vendors
            .iter_mut()
            .find(|v| v.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Vendor {id}")))?;
        v.contact.vat_default = vat_default;
        Ok(())
    }

    /// Sets the default VAT code for new sales lines using this item.
    pub fn set_item_vat_default(
        &mut self,
        id: ItemId,
        vat_default: VatDefault,
    ) -> LedgerResult<()> {
        self.check_vat_default(vat_default)?;
        let i = self
            .items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Item {id}")))?;
        i.spec.vat_default = vat_default;
        Ok(())
    }

    /// Switches the company to VAT: creates the control account and codes.
    /// Refused once any transaction has charged sales tax.
    pub fn enable_vat(&mut self, setup: &VatSetup) -> LedgerResult<()> {
        if self.vat.is_some() {
            return Err(LedgerError::Invalid(format!(
                "{} is already on",
                setup.label
            )));
        }
        if self
            .transactions
            .iter()
            .any(|t| t.body.sale().is_some_and(|s| s.tax.is_some()))
        {
            return Err(LedgerError::InUse(
                "Transactions already charge sales tax, so this company cannot switch to \
                 VAT. Start a new company file for the VAT books."
                    .into(),
            ));
        }
        check_period(setup.period_months, setup.period_end_month)?;
        let label = setup.label.trim();
        if label.is_empty() {
            return Err(LedgerError::Required("What the tax is called (VAT or GST)"));
        }
        if setup.codes.is_empty() {
            return Err(LedgerError::Required("At least one VAT code"));
        }
        let before = self.clone();
        let result = self.enable_vat_inner(setup, label);
        if result.is_err() {
            *self = before;
        }
        result
    }

    fn enable_vat_inner(&mut self, setup: &VatSetup, label: &str) -> LedgerResult<()> {
        let name = format!("{label} Control");
        let account = match self
            .accounts
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case(&name))
        {
            Some(a) => a.id,
            None => self.add_account(
                "",
                &name,
                AccountType::OtherCurrentLiability,
                &format!("Output {label} less input {label}: what is owed for the period"),
            )?,
        };
        for code in &setup.codes {
            self.add_vat_code(&code.name, code.kind, code.rate, setup.from)?;
        }
        if let Some(currency) = &setup.currency {
            self.set_currency(Some(currency))?;
        }
        self.vat = Some(VatSettings {
            label: label.to_string(),
            number: setup.number.trim().to_string(),
            account,
            inclusive: setup.inclusive,
            period_months: setup.period_months,
            period_end_month: setup.period_end_month,
            return_form: setup.return_form,
        });
        Ok(())
    }

    /// Switches VAT off again: only while no transaction has VAT on it.
    pub fn disable_vat(&mut self) -> LedgerResult<()> {
        if self.vat.is_none() {
            return Err(LedgerError::Invalid(
                "VAT is not on for this company".into(),
            ));
        }
        if self.transactions.iter().any(|t| t.body.vat().is_some())
            || self
                .recurring
                .iter()
                .any(|r| r.template.body.vat().is_some())
        {
            return Err(LedgerError::InUse(
                "Transactions already have VAT on them".into(),
            ));
        }
        if !self.vat_adjustments.is_empty() {
            return Err(LedgerError::InUse(
                "VAT return adjustments are recorded; remove them first".into(),
            ));
        }
        self.vat = None;
        self.vat_codes.clear();
        for c in &mut self.customers {
            c.contact.vat_default = VatDefault::Company;
        }
        for v in &mut self.vendors {
            v.contact.vat_default = VatDefault::Company;
        }
        for i in &mut self.items {
            i.spec.vat_default = VatDefault::Company;
        }
        Ok(())
    }

    /// The active standard VAT code's rate in force on `date` (used for
    /// derived return boxes such as VAT201 boxes 9 and 11).
    pub fn standard_vat_rate_on(&self, date: Date) -> TaxRate {
        self.vat_codes
            .iter()
            .find(|c| c.active && c.kind == VatKind::Standard)
            .or_else(|| self.vat_codes.iter().find(|c| c.kind == VatKind::Standard))
            .map_or(TaxRate::ZERO, |c| c.rate_on(date))
    }

    /// The VAT control account's balance (`as_of`, or all dates if `None`):
    /// positive is owed to the tax authority, negative is a refund due.
    pub fn vat_balance(&self, as_of: Option<Date>) -> Money {
        self.vat
            .as_ref()
            .map_or(Money::ZERO, |s| self.account_balance(s.account, as_of))
    }

    pub fn vat_adjustment(&self, id: VatAdjustmentId) -> Option<&VatAdjustment> {
        self.vat_adjustments.iter().find(|a| a.id == id)
    }

    /// Adds a manual adjustment included on the VAT return for the period
    /// containing `date`.
    pub fn add_vat_adjustment(
        &mut self,
        date: Date,
        box_id: &str,
        amount: Money,
        memo: &str,
    ) -> LedgerResult<VatAdjustmentId> {
        if self.vat.is_none() {
            return Err(LedgerError::Invalid(
                "VAT is not on for this company".into(),
            ));
        }
        let box_id = box_id.trim();
        if box_id.is_empty() {
            return Err(LedgerError::Required("A return box"));
        }
        if amount.is_zero() {
            return Err(LedgerError::Invalid(
                "Enter a non-zero adjustment amount".into(),
            ));
        }
        let id = VatAdjustmentId(self.alloc());
        self.vat_adjustments.push(VatAdjustment {
            id,
            date,
            box_id: box_id.to_string(),
            amount,
            memo: memo.trim().to_string(),
        });
        Ok(id)
    }

    /// Removes a manual VAT return adjustment.
    pub fn remove_vat_adjustment(&mut self, id: VatAdjustmentId) -> LedgerResult<()> {
        let Some(pos) = self.vat_adjustments.iter().position(|a| a.id == id) else {
            return Err(LedgerError::NotFound(format!("VAT adjustment {id}")));
        };
        self.vat_adjustments.remove(pos);
        Ok(())
    }

    /// The sum of manual adjustments for `box_id` dated `from` through `to`.
    pub fn vat_adjustment_total(&self, from: Date, to: Date, box_id: &str) -> Money {
        self.vat_adjustments
            .iter()
            .filter(|a| a.date >= from && a.date <= to && a.box_id.eq_ignore_ascii_case(box_id))
            .map(|a| a.amount)
            .fold(Money::ZERO, Money::saturating_add)
    }

    /// Changes the registration number, period and defaults.
    pub fn update_vat_settings(&mut self, settings: VatSettings) -> LedgerResult<()> {
        if self.vat.is_none() {
            return Err(LedgerError::Invalid(
                "VAT is not on for this company".into(),
            ));
        }
        check_period(settings.period_months, settings.period_end_month)?;
        self.require_kind(
            settings.account,
            |k| k.class() == Class::Liability,
            "a liability account for VAT",
        )?;
        if settings.label.trim().is_empty() {
            return Err(LedgerError::Required("What the tax is called (VAT or GST)"));
        }
        self.vat = Some(VatSettings {
            label: settings.label.trim().to_string(),
            number: settings.number.trim().to_string(),
            ..settings
        });
        Ok(())
    }

    fn check_vat_code_name(&self, name: &str, me: Option<VatCodeId>) -> LedgerResult<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(LedgerError::Required("A name for the VAT code"));
        }
        if self
            .vat_codes
            .iter()
            .any(|c| Some(c.id) != me && c.name.eq_ignore_ascii_case(name))
        {
            return Err(LedgerError::Duplicate(format!("A VAT code named {name}")));
        }
        Ok(name.to_string())
    }

    pub fn add_vat_code(
        &mut self,
        name: &str,
        kind: VatKind,
        rate: TaxRate,
        from: Date,
    ) -> LedgerResult<VatCodeId> {
        let name = self.check_vat_code_name(name, None)?;
        if kind.has_rate() && rate.is_zero() {
            return Err(LedgerError::NotPositive("A standard or reduced rate"));
        }
        let id = VatCodeId(self.alloc());
        let rates = if kind.has_rate() {
            vec![DatedRate { from, rate }]
        } else {
            Vec::new()
        };
        self.vat_codes.push(VatCode {
            id,
            name,
            kind,
            rates,
            active: true,
        });
        Ok(id)
    }

    fn vat_code_mut(&mut self, id: VatCodeId) -> LedgerResult<&mut VatCode> {
        self.vat_codes
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("VAT code {id}")))
    }

    pub fn rename_vat_code(&mut self, id: VatCodeId, name: &str) -> LedgerResult<()> {
        let name = self.check_vat_code_name(name, Some(id))?;
        self.vat_code_mut(id)?.name = name;
        Ok(())
    }

    /// A new rate from a date (a rate change announced in the budget).
    /// Documents already recorded keep the rate they were recorded at.
    pub fn add_vat_rate(&mut self, id: VatCodeId, from: Date, rate: TaxRate) -> LedgerResult<()> {
        let code = self.vat_code_mut(id)?;
        if !code.kind.has_rate() {
            return Err(LedgerError::Invalid(format!("{} has no rate", code.name)));
        }
        if rate.is_zero() {
            return Err(LedgerError::NotPositive("The rate"));
        }
        code.rates.retain(|r| r.from != from);
        code.rates.push(DatedRate { from, rate });
        code.rates.sort_by_key(|r| r.from);
        Ok(())
    }

    pub fn set_vat_code_active(&mut self, id: VatCodeId, active: bool) -> LedgerResult<()> {
        self.vat_code_mut(id)?.active = active;
        Ok(())
    }

    /// Works out the VAT for document lines on `date`: each line's amount
    /// and code. `None` when VAT is off.
    pub fn vat_detail(
        &self,
        date: Date,
        inclusive: bool,
        lines: &[(Money, Option<VatCodeId>)],
    ) -> LedgerResult<Option<VatDetail>> {
        let Some(settings) = &self.vat else {
            return Ok(None);
        };
        let lines = lines
            .iter()
            .map(|(amount, code)| {
                let Some(id) = code else {
                    return Ok(VatLine {
                        code: None,
                        name: String::new(),
                        kind: VatKind::NoVat,
                        rate: TaxRate::ZERO,
                        vat: Money::ZERO,
                    });
                };
                let c = self
                    .vat_code(*id)
                    .ok_or_else(|| LedgerError::NotFound(format!("VAT code {id}")))?;
                let rate = c.rate_on(date);
                Ok(VatLine {
                    code: Some(*id),
                    name: c.name.clone(),
                    kind: c.kind,
                    rate,
                    vat: vat_on(*amount, rate, inclusive).ok_or(LedgerError::Overflow)?,
                })
            })
            .collect::<LedgerResult<Vec<_>>>()?;
        Ok(Some(VatDetail {
            account: settings.account,
            inclusive,
            lines,
        }))
    }

    /// The same document's VAT worked out again on `date` (for recurring
    /// transactions entered on a later date): same codes, today's rates.
    pub fn revat(
        &self,
        detail: &VatDetail,
        date: Date,
        amounts: &[Money],
    ) -> LedgerResult<Option<VatDetail>> {
        let lines: Vec<(Money, Option<VatCodeId>)> = amounts
            .iter()
            .zip(&detail.lines)
            .map(|(a, l)| (*a, l.code))
            .collect();
        self.vat_detail(date, detail.inclusive, &lines)
    }

    /// Checks a document's VAT: VAT is on, it has one line per document
    /// line, the codes exist, and each line's VAT is what its rate gives.
    pub(crate) fn validate_vat(&self, body: &TxnBody) -> LedgerResult<()> {
        let Some(detail) = body.vat() else {
            return Ok(());
        };
        let amounts = body.line_amounts().ok_or(LedgerError::Overflow)?;
        let has_sales_tax = body.sale().is_some_and(|s| s.tax.is_some());
        self.validate_vat_detail(detail, &amounts, has_sales_tax)
    }

    pub(crate) fn validate_vat_detail(
        &self,
        detail: &VatDetail,
        amounts: &[Money],
        has_sales_tax: bool,
    ) -> LedgerResult<()> {
        if self.vat.is_none() {
            return Err(LedgerError::Invalid(
                "This company does not charge VAT (Lists > Sales Tax switches it on)".into(),
            ));
        }
        if has_sales_tax {
            return Err(LedgerError::Invalid(
                "A document charges sales tax or VAT, not both".into(),
            ));
        }
        self.require_kind(
            detail.account,
            |k| k.class() == Class::Liability,
            "a liability account for VAT",
        )?;
        if amounts.len() != detail.lines.len() {
            return Err(LedgerError::Invalid(format!(
                "{} lines have VAT worked out for {}",
                amounts.len(),
                detail.lines.len()
            )));
        }
        for (amount, l) in amounts.iter().zip(&detail.lines) {
            if let Some(id) = l.code {
                self.vat_code(id)
                    .ok_or_else(|| LedgerError::NotFound(format!("VAT code {id}")))?;
            }
            let expected =
                vat_on(*amount, l.rate, detail.inclusive).ok_or(LedgerError::Overflow)?;
            if expected != l.vat {
                return Err(LedgerError::Invalid(format!(
                    "VAT at {} on {amount} is {expected}, not {}",
                    l.rate, l.vat
                )));
            }
        }
        Ok(())
    }

    /// The tax period containing `date`, as (first day, last day).
    pub fn vat_period(&self, date: Date) -> Option<(Date, Date)> {
        let s = self.vat.as_ref()?;
        let months = i64::from(s.period_months.max(1));
        let (y, m, _) = date.ymd();
        // Months since year 0 of the month `date` is in, and of a month a
        // period ends in; periods end every `months` months from there.
        let here = i64::from(y) * 12 + i64::from(m) - 1;
        let anchor = i64::from(y) * 12 + i64::from(s.period_end_month.clamp(1, 12)) - 1;
        let behind = (anchor - here).rem_euclid(months);
        let end_index = here + behind;
        let start_index = end_index - months + 1;
        let first = |index: i64| {
            let year = i32::try_from(index.div_euclid(12)).unwrap_or(1970);
            let month = u32::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
            Date::from_ymd(year, month, 1).ok()
        };
        let start = first(start_index)?;
        let end = first(end_index + 1)?.add_days(-1);
        Some((start, end))
    }

    /// VAT on documents dated `from` to `to`, added up for a return.
    pub fn vat_activity(&self, from: Date, to: Date) -> LedgerResult<Vec<VatActivity>> {
        let mut out: Vec<VatActivity> = Vec::new();
        for t in self
            .transactions
            .iter()
            .filter(|t| !t.voided && t.date >= from && t.date <= to)
        {
            let Some(detail) = t.body.vat() else { continue };
            let (side, sign) = match &t.body {
                TxnBody::Invoice(_) | TxnBody::SalesReceipt(_) => (VatSide::Sales, 1),
                TxnBody::CreditMemo(_) => (VatSide::Sales, -1),
                TxnBody::Bill(_) | TxnBody::Check(_) => (VatSide::Purchases, 1),
                TxnBody::VendorCredit(_) => (VatSide::Purchases, -1),
                _ => continue,
            };
            let amounts = t.body.line_amounts().ok_or(LedgerError::Overflow)?;
            let accounts = t.body.line_accounts();
            for (i, (amount, l)) in amounts.iter().zip(&detail.lines).enumerate() {
                let gross = if detail.inclusive {
                    *amount
                } else {
                    amount.checked_add(l.vat).ok_or(LedgerError::Overflow)?
                };
                let capital = accounts
                    .get(i)
                    .and_then(|a| self.account(*a))
                    .is_some_and(|a| a.kind == AccountType::FixedAsset);
                let (gross, vat) = if sign < 0 {
                    (
                        gross.checked_neg().ok_or(LedgerError::Overflow)?,
                        l.vat.checked_neg().ok_or(LedgerError::Overflow)?,
                    )
                } else {
                    (gross, l.vat)
                };
                match out
                    .iter_mut()
                    .find(|a| a.side == side && a.kind == l.kind && a.capital == capital)
                {
                    Some(a) => {
                        a.gross = a.gross.checked_add(gross).ok_or(LedgerError::Overflow)?;
                        a.vat = a.vat.checked_add(vat).ok_or(LedgerError::Overflow)?;
                    }
                    None => out.push(VatActivity {
                        side,
                        kind: l.kind,
                        capital,
                        gross,
                        vat,
                    }),
                }
            }
        }
        Ok(out)
    }
}

fn check_period(months: u32, end_month: u32) -> LedgerResult<()> {
    if ![1, 2, 3, 4, 6, 12].contains(&months) {
        return Err(LedgerError::Invalid(
            "A tax period is 1, 2, 3, 4, 6 or 12 months".into(),
        ));
    }
    if !(1..=12).contains(&end_month) {
        return Err(LedgerError::Invalid(
            "Choose a month a tax period ends in".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccountLine, Bill, Check, Contact, CreditMemo, Invoice, SalesLine};
    use ledgercraft_core::Qty;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn rate(s: &str) -> TaxRate {
        TaxRate::parse(s).unwrap()
    }

    /// A South African company: VAT at 15%, two-month periods ending in
    /// even months (category B).
    pub(crate) fn sa_company() -> Company {
        let mut c = Company::with_default_accounts("German Engineering");
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: "4123456789".into(),
            inclusive: false,
            period_months: 2,
            period_end_month: 2,
            return_form: VatReturnForm::Vat201,
            from: d("2018-04-01"),
            currency: Some("ZAR".into()),
            codes: vec![
                NewVatCode {
                    name: "Standard 15%".into(),
                    kind: VatKind::Standard,
                    rate: rate("15"),
                },
                NewVatCode {
                    name: "Zero-rated".into(),
                    kind: VatKind::ZeroRated,
                    rate: TaxRate::ZERO,
                },
                NewVatCode {
                    name: "Exempt".into(),
                    kind: VatKind::Exempt,
                    rate: TaxRate::ZERO,
                },
            ],
        })
        .unwrap();
        c
    }

    #[test]
    fn inclusive_and_exclusive_vat() {
        let r = rate("15");
        assert_eq!(
            vat_on(Money::from_dollars(100), r, false),
            Some(Money::from_dollars(15))
        );
        assert_eq!(
            vat_on(Money::from_dollars(115), r, true),
            Some(Money::from_dollars(15))
        );
        // R99.99 including VAT: 13.04 is VAT (99.99 × 15/115 = 13.0422).
        assert_eq!(
            vat_on(Money::from_cents(9_999), r, true),
            Some(Money::from_cents(1_304))
        );
        assert_eq!(
            vat_on(Money::from_cents(-11_500), r, true),
            Some(Money::from_cents(-1_500))
        );
    }

    #[test]
    fn periods_follow_the_category() {
        let c = sa_company();
        assert_eq!(c.info.currency, "ZAR");
        assert!(c.info.own_currency);
        // Category B: periods end in even months.
        assert_eq!(
            c.vat_period(d("2026-11-15")),
            Some((d("2026-11-01"), d("2026-12-31")))
        );
        assert_eq!(
            c.vat_period(d("2026-02-28")),
            Some((d("2026-01-01"), d("2026-02-28")))
        );
        assert_eq!(
            c.vat_period(d("2027-01-01")),
            Some((d("2027-01-01"), d("2027-02-28")))
        );
    }

    #[test]
    fn invoices_and_bills_post_output_and_input_vat() {
        let mut c = sa_company();
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let vat_account = c.vat.as_ref().unwrap().account;
        let standard = c.default_vat_code().unwrap();
        let zero = c.vat_codes[1].id;
        let customer = c
            .add_customer(Contact {
                name: "Durban Solar".into(),
                ..Contact::default()
            })
            .unwrap();
        let vendor = c
            .add_vendor(Contact {
                name: "Panel Supply".into(),
                ..Contact::default()
            })
            .unwrap();
        let line = |rate: i64| SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(rate),
            account: id(&c, "Service Income"),
            taxable: true,
        };
        let lines = vec![line(1_000), line(200)];
        let vat = c
            .vat_detail(
                d("2026-11-10"),
                false,
                &[
                    (Money::from_dollars(1_000), Some(standard)),
                    (Money::from_dollars(200), Some(zero)),
                ],
            )
            .unwrap();
        let invoice = TxnBody::Invoice(Invoice {
            customer,
            due_date: d("2026-12-10"),
            ar_account: id(&c, "Accounts Receivable"),
            lines,
            tax: None,
            ship_to: None,
            vat,
        });
        assert_eq!(invoice.total(), Some(Money::from_dollars(1_350)));
        c.post(d("2026-11-10"), "1", "", invoice).unwrap();

        // A bill typed including VAT: 1,150 is 1,000 of equipment and 150 VAT.
        let bill_vat = c
            .vat_detail(
                d("2026-11-12"),
                true,
                &[(Money::from_dollars(1_150), Some(standard))],
            )
            .unwrap();
        let bill = TxnBody::Bill(Bill {
            vendor,
            due_date: d("2026-12-12"),
            ap_account: id(&c, "Accounts Payable"),
            lines: vec![AccountLine {
                account: id(&c, "Equipment"),
                description: String::new(),
                amount: Money::from_dollars(1_150),
            }],
            vat: bill_vat,
        });
        assert_eq!(bill.total(), Some(Money::from_dollars(1_150)));
        c.post(d("2026-11-12"), "", "", bill).unwrap();

        let as_of = Some(d("2026-11-30"));
        assert_eq!(
            c.account_balance(id(&c, "Service Income"), as_of),
            Money::from_dollars(1_200)
        );
        assert_eq!(
            c.account_balance(id(&c, "Equipment"), as_of),
            Money::from_dollars(1_000)
        );
        // 150 output less 150 input.
        assert_eq!(c.account_balance(vat_account, as_of), Money::ZERO);

        let activity = c.vat_activity(d("2026-11-01"), d("2026-12-31")).unwrap();
        let find = |side, kind, capital| {
            activity
                .iter()
                .find(|a| a.side == side && a.kind == kind && a.capital == capital)
                .copied()
        };
        let sales = find(VatSide::Sales, VatKind::Standard, false).unwrap();
        assert_eq!(
            (sales.gross, sales.vat),
            (Money::from_dollars(1_150), Money::from_dollars(150))
        );
        let zero_sales = find(VatSide::Sales, VatKind::ZeroRated, false).unwrap();
        assert_eq!(zero_sales.gross, Money::from_dollars(200));
        let capital = find(VatSide::Purchases, VatKind::Standard, true).unwrap();
        assert_eq!(capital.vat, Money::from_dollars(150));
    }

    #[test]
    fn credit_memos_reverse_and_bad_vat_is_refused() {
        let mut c = sa_company();
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let standard = c.default_vat_code().unwrap();
        let customer = c
            .add_customer(Contact {
                name: "Returns".into(),
                ..Contact::default()
            })
            .unwrap();
        let mut vat = c
            .vat_detail(
                d("2026-11-10"),
                false,
                &[(Money::from_dollars(100), Some(standard))],
            )
            .unwrap();
        let (ar, income) = (id(&c, "Accounts Receivable"), id(&c, "Service Income"));
        let memo = move |vat| {
            TxnBody::CreditMemo(CreditMemo {
                customer,
                ar_account: ar,
                lines: vec![SalesLine {
                    item: None,
                    description: String::new(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(100),
                    account: income,
                    taxable: true,
                }],
                tax: None,
                applied: Vec::new(),
                vat,
            })
        };
        c.post(d("2026-11-10"), "", "", memo(vat.clone())).unwrap();
        let activity = c.vat_activity(d("2026-11-01"), d("2026-11-30")).unwrap();
        assert_eq!(activity[0].vat, Money::from_dollars(-15));
        // VAT that does not match its rate is refused.
        if let Some(v) = vat.as_mut() {
            v.lines[0].vat = Money::from_dollars(14);
        }
        assert!(c.post(d("2026-11-10"), "", "", memo(vat)).is_err());
        // A check with no VAT lines worked out for its lines is refused.
        let check = TxnBody::Check(Check {
            payee: None,
            pay_from: id(&c, "Checking"),
            lines: vec![AccountLine {
                account: id(&c, "Rent"),
                description: String::new(),
                amount: Money::from_dollars(10),
            }],
            vat: Some(VatDetail {
                account: c.vat.as_ref().unwrap().account,
                inclusive: false,
                lines: Vec::new(),
            }),
        });
        assert!(c.post(d("2026-11-10"), "", "", check).is_err());
    }

    #[test]
    fn vat_is_offered_only_outside_the_us() {
        let mut c = Company::with_default_accounts("Main Street Shop");
        assert_eq!(c.vat_relevance(), VatRelevance::None);
        for us in [
            "",
            "US",
            "U.S.A.",
            "United States",
            "united states of america",
        ] {
            assert!(is_us_country(us), "{us}");
        }
        c.add_customer(Contact {
            name: "Toronto Client".into(),
            address: crate::Address {
                country: "Canada".into(),
                ..crate::Address::default()
            },
            ..Contact::default()
        })
        .unwrap();
        assert_eq!(c.vat_relevance(), VatRelevance::Contacts);
        c.info.address.country = "South Africa".into();
        assert_eq!(c.vat_relevance(), VatRelevance::Company);
        // Once on, always offered (sa_company has no address at all).
        assert_eq!(sa_company().vat_relevance(), VatRelevance::Company);
    }

    #[test]
    fn rate_changes_apply_from_their_date() {
        let mut c = sa_company();
        let standard = c.default_vat_code().unwrap();
        c.add_vat_rate(standard, d("2027-04-01"), rate("15.5"))
            .unwrap();
        let code = c.vat_code(standard).unwrap();
        assert_eq!(code.rate_on(d("2027-03-31")), rate("15"));
        assert_eq!(code.rate_on(d("2027-04-01")), rate("15.5"));
        // Zero-rated codes take no rate.
        let zero = c.vat_codes[1].id;
        assert!(c.add_vat_rate(zero, d("2027-04-01"), rate("1")).is_err());
        // Switching off is refused once something has VAT; fine before.
        assert!(c.clone().disable_vat().is_ok());
    }

    #[test]
    fn default_vat_codes_per_item_customer_and_vendor() {
        let mut c = sa_company();
        let standard = c.vat_codes[0].id;
        let zero = c.vat_codes[1].id;
        let exempt = c.vat_codes[2].id;
        let income = c.account_by_name("Service Income").unwrap().id;

        let domestic = c
            .add_customer(Contact {
                name: "Local Co".into(),
                ..Contact::default()
            })
            .unwrap();
        let export = c
            .add_customer(Contact {
                name: "Abroad Co".into(),
                vat_default: VatDefault::Code(zero),
                ..Contact::default()
            })
            .unwrap();
        let unregistered_vendor = c
            .add_vendor(Contact {
                name: "Small Contractor".into(),
                vat_default: VatDefault::NoVat,
                ..Contact::default()
            })
            .unwrap();
        let normal_item = c
            .add_item(crate::ItemSpec {
                name: "Consulting".into(),
                description: String::new(),
                kind: crate::ItemKind::Service,
                rate: Money::from_dollars(100),
                income_account: income,
                taxable: true,
                vat_default: VatDefault::Company,
            })
            .unwrap();
        let exempt_item = c
            .add_item(crate::ItemSpec {
                name: "Residential Rent".into(),
                description: String::new(),
                kind: crate::ItemKind::Service,
                rate: Money::from_dollars(100),
                income_account: income,
                taxable: false,
                vat_default: VatDefault::Code(exempt),
            })
            .unwrap();

        // Domestic customer: falls back to item default, then company default.
        assert_eq!(
            c.sale_vat_code(Some(domestic), Some(normal_item)),
            Some(standard)
        );
        assert_eq!(
            c.sale_vat_code(Some(domestic), Some(exempt_item)),
            Some(exempt)
        );
        // Customer override wins over item default.
        assert_eq!(c.sale_vat_code(Some(export), Some(normal_item)), Some(zero));
        assert_eq!(c.sale_vat_code(Some(export), Some(exempt_item)), Some(zero));
        // Purchase default follows vendor (including explicit NoVat).
        assert_eq!(
            c.purchase_vat_code(Some(Party::Vendor(unregistered_vendor))),
            None
        );
        assert_eq!(c.purchase_vat_code(None), Some(standard));

        // Unknown VAT code is refused.
        assert!(c
            .set_item_vat_default(normal_item, VatDefault::Code(VatCodeId(9999)))
            .is_err());

        // Switching VAT off clears all defaults.
        c.set_customer_vat_default(domestic, VatDefault::NoVat)
            .unwrap();
        c.disable_vat().unwrap();
        assert_eq!(
            c.customer(domestic).unwrap().contact.vat_default,
            VatDefault::Company
        );
        assert_eq!(
            c.vendor(unregistered_vendor).unwrap().contact.vat_default,
            VatDefault::Company
        );
        assert_eq!(
            c.item(exempt_item).unwrap().spec.vat_default,
            VatDefault::Company
        );
    }
}
