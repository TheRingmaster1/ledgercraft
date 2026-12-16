use ledgercraft_core::{Date, Money, Qty};
use serde::{Deserialize, Serialize};

use crate::{
    AccountId, CustomerId, InvoiceTax, ItemId, LedgerError, LedgerResult, Party, TxnId, VendorId,
};

/// One side of a double-entry: a positive amount is a debit, a negative one a credit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posting {
    pub account: AccountId,
    pub amount: Money,
    pub party: Option<Party>,
    pub memo: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transaction {
    pub id: TxnId,
    pub date: Date,
    /// Reference number: invoice no., check no., bill ref.
    #[serde(default)]
    pub number: String,
    #[serde(default)]
    pub memo: String,
    pub body: TxnBody,
    /// Voided transactions stay in the file for the audit trail but post nothing.
    #[serde(default)]
    pub voided: bool,
    /// The class (department, location…) it belongs to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<crate::TxnClassId>,
}

/// The forms a transaction can be entered on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TxnBody {
    Journal(JournalEntry),
    Invoice(Invoice),
    ReceivePayment(ReceivePayment),
    Bill(Bill),
    PayBill(PayBill),
    Check(Check),
    Deposit(Deposit),
    SalesReceipt(SalesReceipt),
    CreditMemo(CreditMemo),
    Refund(Refund),
    VendorCredit(VendorCredit),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalLine {
    pub account: AccountId,
    #[serde(default)]
    pub debit: Money,
    #[serde(default)]
    pub credit: Money,
    #[serde(default)]
    pub memo: String,
    #[serde(default)]
    pub party: Option<Party>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub lines: Vec<JournalLine>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalesLine {
    #[serde(default)]
    pub item: Option<ItemId>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub qty: Qty,
    pub rate: Money,
    /// The income account this line credits.
    pub account: AccountId,
    /// Whether sales tax is charged on the line.
    #[serde(default = "taxable_by_default")]
    pub taxable: bool,
}

/// Lines and items are taxable unless marked otherwise.
pub(crate) const fn taxable_by_default() -> bool {
    true
}

impl SalesLine {
    pub fn amount(&self) -> Option<Money> {
        self.rate.times(self.qty)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invoice {
    pub customer: CustomerId,
    pub due_date: Date,
    pub ar_account: AccountId,
    pub lines: Vec<SalesLine>,
    /// The sales tax charged, as worked out when the invoice was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<InvoiceTax>,
    /// Where the goods go, when not to the customer's own address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_to: Option<crate::Address>,
    /// The VAT charged, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl Invoice {
    fn sale(&self) -> Sale<'_> {
        Sale {
            customer: Some(self.customer),
            lines: &self.lines,
            tax: self.tax.as_ref(),
            vat: self.vat.as_ref(),
        }
    }

    /// The lines added up, before tax.
    pub fn subtotal(&self) -> Option<Money> {
        self.sale().subtotal()
    }

    /// The lines sales tax is charged on, added up.
    pub fn taxable_amount(&self) -> Option<Money> {
        self.sale().taxable_amount()
    }

    /// The sales tax charged; zero without tax.
    pub fn tax_total(&self) -> Option<Money> {
        self.sale().tax_total()
    }

    /// What the customer owes: the lines plus tax.
    pub fn total(&self) -> Option<Money> {
        self.sale().total()
    }
}

/// A sale paid for on the spot (cash, card, check): nothing is owed, and
/// the money goes straight to a bank account or Undeposited Funds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalesReceipt {
    /// Who bought; walk-in sales need not say.
    #[serde(default)]
    pub customer: Option<CustomerId>,
    /// A bank account, or Undeposited Funds to group with other takings.
    pub deposit_to: AccountId,
    /// How they paid: cash, a check number, a card.
    #[serde(default)]
    pub method: String,
    pub lines: Vec<SalesLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<InvoiceTax>,
    /// The VAT charged, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl SalesReceipt {
    fn sale(&self) -> Sale<'_> {
        Sale {
            customer: self.customer,
            lines: &self.lines,
            tax: self.tax.as_ref(),
            vat: self.vat.as_ref(),
        }
    }

    pub fn total(&self) -> Option<Money> {
        self.sale().total()
    }
}

/// Money a customer is credited (a return, an allowance, a mistake): it
/// lowers what they owe, can pay down their open invoices, and what is left
/// can be refunded. Sales tax charged on the credited lines is given back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditMemo {
    pub customer: CustomerId,
    pub ar_account: AccountId,
    pub lines: Vec<SalesLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<InvoiceTax>,
    /// Open invoices the credit pays down.
    #[serde(default)]
    pub applied: Vec<Applied>,
    /// The VAT charged, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl CreditMemo {
    fn sale(&self) -> Sale<'_> {
        Sale {
            customer: Some(self.customer),
            lines: &self.lines,
            tax: self.tax.as_ref(),
            vat: self.vat.as_ref(),
        }
    }

    pub fn total(&self) -> Option<Money> {
        self.sale().total()
    }
}

/// Money paid back to a customer out of their credit memos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Refund {
    pub customer: CustomerId,
    /// The bank or credit card account the money goes out of.
    pub pay_from: AccountId,
    pub ar_account: AccountId,
    pub amount: Money,
    #[serde(default)]
    pub method: String,
    /// The credit memos refunded.
    #[serde(default)]
    pub applied: Vec<Applied>,
}

/// The lines and tax of an invoice, sales receipt or credit memo, which are
/// added up and taxed the same way.
#[derive(Clone, Copy, Debug)]
pub struct Sale<'a> {
    pub customer: Option<CustomerId>,
    pub lines: &'a [SalesLine],
    pub tax: Option<&'a InvoiceTax>,
    pub vat: Option<&'a crate::VatDetail>,
}

impl Sale<'_> {
    /// The lines added up, before tax.
    pub fn subtotal(&self) -> Option<Money> {
        self.lines
            .iter()
            .try_fold(Money::ZERO, |acc, l| acc.checked_add(l.amount()?))
    }

    /// The lines sales tax is charged on, added up.
    pub fn taxable_amount(&self) -> Option<Money> {
        self.lines
            .iter()
            .filter(|l| l.taxable)
            .try_fold(Money::ZERO, |acc, l| acc.checked_add(l.amount()?))
    }

    /// The sales tax; zero without tax.
    pub fn tax_total(&self) -> Option<Money> {
        self.tax.map_or(Some(Money::ZERO), InvoiceTax::total)
    }

    /// The VAT; zero without VAT.
    pub fn vat_total(&self) -> Option<Money> {
        self.vat.map_or(Some(Money::ZERO), crate::VatDetail::total)
    }

    /// The lines without VAT, added up: the subtotal a VAT invoice shows.
    pub fn net_subtotal(&self) -> Option<Money> {
        match self.vat {
            Some(v) if v.inclusive => self.subtotal()?.checked_sub(v.total()?),
            _ => self.subtotal(),
        }
    }

    /// The lines plus tax (and VAT, unless the lines include it).
    pub fn total(&self) -> Option<Money> {
        self.subtotal()?
            .checked_add(self.tax_total()?)?
            .checked_add(vat_added(self.vat)?)
    }
}

/// A payment amount applied to an open invoice or bill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub txn: TxnId,
    pub amount: Money,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceivePayment {
    pub customer: CustomerId,
    /// A bank account, or Undeposited Funds to group payments into one deposit.
    pub deposit_to: AccountId,
    pub ar_account: AccountId,
    pub amount: Money,
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    pub applied: Vec<Applied>,
}

/// An amount charged to (or deposited from) one account.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountLine {
    pub account: AccountId,
    #[serde(default)]
    pub description: String,
    pub amount: Money,
}

fn lines_total(lines: &[AccountLine]) -> Option<Money> {
    Money::checked_sum(lines.iter().map(|l| l.amount))
}

/// What VAT adds to a document's total: nothing without VAT, or when the
/// amounts include it.
fn vat_added(vat: Option<&crate::VatDetail>) -> Option<Money> {
    vat.map_or(Some(Money::ZERO), crate::VatDetail::added)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bill {
    pub vendor: VendorId,
    pub due_date: Date,
    pub ap_account: AccountId,
    pub lines: Vec<AccountLine>,
    /// The VAT charged, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl Bill {
    /// What is owed: the lines, plus VAT unless they include it.
    pub fn total(&self) -> Option<Money> {
        lines_total(&self.lines)?.checked_add(vat_added(self.vat.as_ref())?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayBill {
    pub vendor: VendorId,
    pub pay_from: AccountId,
    pub ap_account: AccountId,
    pub amount: Money,
    #[serde(default)]
    pub applied: Vec<Applied>,
}

/// Money a vendor credits back (a return, an allowance, a billing adjustment):
/// it lowers what you owe, and can pay down open bills. Input VAT credited on
/// the returned lines is given back.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VendorCredit {
    pub vendor: VendorId,
    pub ap_account: AccountId,
    pub lines: Vec<AccountLine>,
    /// Open bills the credit pays down.
    #[serde(default)]
    pub applied: Vec<Applied>,
    /// The VAT credited, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl VendorCredit {
    /// Total vendor credit: the lines, plus VAT unless they include it.
    pub fn total(&self) -> Option<Money> {
        lines_total(&self.lines)?.checked_add(vat_added(self.vat.as_ref())?)
    }
}

/// A check, debit-card purchase or other direct expense.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    #[serde(default)]
    pub payee: Option<Party>,
    pub pay_from: AccountId,
    pub lines: Vec<AccountLine>,
    /// The VAT charged, as worked out when recorded (VAT companies only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<crate::VatDetail>,
}

impl Check {
    /// What is paid: the lines, plus VAT unless they include it.
    pub fn total(&self) -> Option<Money> {
        lines_total(&self.lines)?.checked_add(vat_added(self.vat.as_ref())?)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deposit {
    pub deposit_to: AccountId,
    pub lines: Vec<AccountLine>,
}

impl Deposit {
    pub fn total(&self) -> Option<Money> {
        lines_total(&self.lines)
    }
}

fn neg(m: Money) -> LedgerResult<Money> {
    m.checked_neg().ok_or(LedgerError::Overflow)
}

/// The income and tax side of a sale: credits to income and sales tax, or,
/// for a credit memo (`reverse`), debits taking them back.
fn sale_postings(
    out: &mut Vec<Posting>,
    sale: &Sale<'_>,
    party: Option<Party>,
    reverse: bool,
) -> LedgerResult<()> {
    let signed = |m: Money| if reverse { Ok(m) } else { neg(m) };
    for (i, l) in sale.lines.iter().enumerate() {
        let amount = l.amount().ok_or(LedgerError::Overflow)?;
        let net = match sale.vat {
            Some(v) => v.net(i, amount).ok_or(LedgerError::Overflow)?,
            None => amount,
        };
        out.push(post(l.account, signed(net)?, party, &l.description));
    }
    if let Some(tax) = sale.tax {
        for l in &tax.lines {
            out.push(post(tax.account, signed(l.amount)?, party, &l.name));
        }
    }
    if let Some(vat) = sale.vat {
        vat_postings(out, vat, party, reverse)?;
    }
    Ok(())
}

/// VAT to the control account, one posting per code: a credit (output VAT)
/// on sales, a debit (input VAT) on purchases and credit memos.
fn vat_postings(
    out: &mut Vec<Posting>,
    vat: &crate::VatDetail,
    party: Option<Party>,
    debit: bool,
) -> LedgerResult<()> {
    let mut by_name: Vec<(&str, Money)> = Vec::new();
    for l in vat.lines.iter().filter(|l| !l.vat.is_zero()) {
        match by_name.iter_mut().find(|e| e.0 == l.name) {
            Some((_, m)) => *m = m.checked_add(l.vat).ok_or(LedgerError::Overflow)?,
            None => by_name.push((l.name.as_str(), l.vat)),
        }
    }
    for (name, amount) in by_name {
        let amount = if debit { amount } else { neg(amount)? };
        out.push(post(vat.account, amount, party, name));
    }
    Ok(())
}

/// Purchase lines (a bill, check, or vendor credit when `reverse` is true): each
/// line's cost without VAT (debits, or credits when reversed), then input VAT.
fn purchase_postings(
    out: &mut Vec<Posting>,
    lines: &[AccountLine],
    vat: Option<&crate::VatDetail>,
    party: Option<Party>,
    reverse: bool,
) -> LedgerResult<()> {
    let signed = |m: Money| if reverse { neg(m) } else { Ok(m) };
    for (i, l) in lines.iter().enumerate() {
        let net = match vat {
            Some(v) => v.net(i, l.amount).ok_or(LedgerError::Overflow)?,
            None => l.amount,
        };
        out.push(post(l.account, signed(net)?, party, &l.description));
    }
    if let Some(vat) = vat {
        vat_postings(out, vat, party, !reverse)?;
    }
    Ok(())
}

fn post(account: AccountId, amount: Money, party: Option<Party>, memo: &str) -> Posting {
    Posting {
        account,
        amount,
        party,
        memo: memo.to_string(),
    }
}

impl TxnBody {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Journal(_) => "Journal Entry",
            Self::Invoice(_) => "Invoice",
            Self::ReceivePayment(_) => "Payment",
            Self::Bill(_) => "Bill",
            Self::PayBill(_) => "Bill Payment",
            Self::Check(_) => "Check",
            Self::Deposit(_) => "Deposit",
            Self::SalesReceipt(_) => "Sales Receipt",
            Self::CreditMemo(_) => "Credit Memo",
            Self::Refund(_) => "Refund",
            Self::VendorCredit(_) => "Vendor Credit",
        }
    }

    /// The lines and tax of an invoice, sales receipt or credit memo.
    pub fn sale(&self) -> Option<Sale<'_>> {
        match self {
            Self::Invoice(i) => Some(i.sale()),
            Self::SalesReceipt(r) => Some(r.sale()),
            Self::CreditMemo(m) => Some(m.sale()),
            _ => None,
        }
    }

    /// Whether the transaction's sales count against sales (a credit memo
    /// gives sales, and their tax, back): 1, -1, or 0 for no sales.
    pub fn sales_sign(&self) -> i64 {
        match self {
            Self::Invoice(_) | Self::SalesReceipt(_) => 1,
            Self::CreditMemo(_) => -1,
            _ => 0,
        }
    }

    /// The customer or vendor the transaction is with, if any.
    pub fn party(&self) -> Option<Party> {
        match self {
            Self::Journal(j) => j.lines.iter().find_map(|l| l.party),
            Self::Invoice(i) => Some(Party::Customer(i.customer)),
            Self::ReceivePayment(p) => Some(Party::Customer(p.customer)),
            Self::Bill(b) => Some(Party::Vendor(b.vendor)),
            Self::PayBill(p) => Some(Party::Vendor(p.vendor)),
            Self::Check(c) => c.payee,
            Self::Deposit(_) => None,
            Self::SalesReceipt(r) => r.customer.map(Party::Customer),
            Self::CreditMemo(m) => Some(Party::Customer(m.customer)),
            Self::Refund(r) => Some(Party::Customer(r.customer)),
            Self::VendorCredit(vc) => Some(Party::Vendor(vc.vendor)),
        }
    }

    /// The headline amount shown in transaction lists.
    pub fn total(&self) -> Option<Money> {
        match self {
            Self::Journal(j) => Money::checked_sum(j.lines.iter().map(|l| l.debit)),
            Self::Invoice(i) => i.total(),
            Self::ReceivePayment(p) => Some(p.amount),
            Self::Bill(b) => b.total(),
            Self::PayBill(p) => Some(p.amount),
            Self::Check(c) => c.total(),
            Self::Deposit(d) => d.total(),
            Self::SalesReceipt(r) => r.total(),
            Self::CreditMemo(m) => m.total(),
            Self::Refund(r) => Some(r.amount),
            Self::VendorCredit(vc) => vc.total(),
        }
    }

    /// The double-entry postings this transaction makes. They always sum to zero.
    pub fn postings(&self) -> LedgerResult<Vec<Posting>> {
        let mut out = Vec::new();
        match self {
            Self::Journal(j) => {
                for l in &j.lines {
                    let amount = l.debit.checked_sub(l.credit).ok_or(LedgerError::Overflow)?;
                    out.push(post(l.account, amount, l.party, &l.memo));
                }
            }
            Self::Invoice(inv) => {
                let party = Some(Party::Customer(inv.customer));
                let total = inv.total().ok_or(LedgerError::Overflow)?;
                out.push(post(inv.ar_account, total, party, ""));
                sale_postings(&mut out, &inv.sale(), party, false)?;
            }
            Self::ReceivePayment(p) => {
                let party = Some(Party::Customer(p.customer));
                out.push(post(p.deposit_to, p.amount, party, &p.method));
                out.push(post(p.ar_account, neg(p.amount)?, party, &p.method));
            }
            Self::Bill(b) => {
                let party = Some(Party::Vendor(b.vendor));
                let total = b.total().ok_or(LedgerError::Overflow)?;
                out.push(post(b.ap_account, neg(total)?, party, ""));
                purchase_postings(&mut out, &b.lines, b.vat.as_ref(), party, false)?;
            }
            Self::VendorCredit(vc) => {
                let party = Some(Party::Vendor(vc.vendor));
                let total = vc.total().ok_or(LedgerError::Overflow)?;
                out.push(post(vc.ap_account, total, party, ""));
                purchase_postings(&mut out, &vc.lines, vc.vat.as_ref(), party, true)?;
            }
            Self::PayBill(p) => {
                let party = Some(Party::Vendor(p.vendor));
                out.push(post(p.ap_account, p.amount, party, ""));
                out.push(post(p.pay_from, neg(p.amount)?, party, ""));
            }
            Self::Check(c) => {
                let total = c.total().ok_or(LedgerError::Overflow)?;
                out.push(post(c.pay_from, neg(total)?, c.payee, ""));
                purchase_postings(&mut out, &c.lines, c.vat.as_ref(), c.payee, false)?;
            }
            Self::Deposit(d) => {
                let total = d.total().ok_or(LedgerError::Overflow)?;
                out.push(post(d.deposit_to, total, None, ""));
                for l in &d.lines {
                    out.push(post(l.account, neg(l.amount)?, None, &l.description));
                }
            }
            Self::SalesReceipt(r) => {
                let party = r.customer.map(Party::Customer);
                let total = r.total().ok_or(LedgerError::Overflow)?;
                out.push(post(r.deposit_to, total, party, &r.method));
                sale_postings(&mut out, &r.sale(), party, false)?;
            }
            Self::CreditMemo(m) => {
                let party = Some(Party::Customer(m.customer));
                let total = m.total().ok_or(LedgerError::Overflow)?;
                out.push(post(m.ar_account, neg(total)?, party, ""));
                sale_postings(&mut out, &m.sale(), party, true)?;
            }
            Self::Refund(r) => {
                let party = Some(Party::Customer(r.customer));
                out.push(post(r.ar_account, r.amount, party, &r.method));
                out.push(post(r.pay_from, neg(r.amount)?, party, &r.method));
            }
        }
        Ok(out)
    }

    /// The non-AR/AP postings of an invoice, bill, credit memo or vendor credit
    /// in the transaction's normal accrual direction. Used to recognize income,
    /// expenses, and tax proportionately as cash payments settle them.
    pub(crate) fn cash_basis_offsets(&self) -> LedgerResult<Vec<Posting>> {
        let mut out = Vec::new();
        match self {
            Self::Invoice(inv) => {
                let party = Some(Party::Customer(inv.customer));
                sale_postings(&mut out, &inv.sale(), party, false)?;
            }
            Self::Bill(b) => {
                let party = Some(Party::Vendor(b.vendor));
                purchase_postings(&mut out, &b.lines, b.vat.as_ref(), party, false)?;
            }
            Self::CreditMemo(m) => {
                let party = Some(Party::Customer(m.customer));
                sale_postings(&mut out, &m.sale(), party, true)?;
            }
            Self::VendorCredit(vc) => {
                let party = Some(Party::Vendor(vc.vendor));
                purchase_postings(&mut out, &vc.lines, vc.vat.as_ref(), party, true)?;
            }
            _ => {}
        }
        Ok(out)
    }

    /// The VAT on the document, if any.
    pub fn vat(&self) -> Option<&crate::VatDetail> {
        match self {
            Self::Invoice(i) => i.vat.as_ref(),
            Self::SalesReceipt(r) => r.vat.as_ref(),
            Self::CreditMemo(m) => m.vat.as_ref(),
            Self::Bill(b) => b.vat.as_ref(),
            Self::Check(c) => c.vat.as_ref(),
            Self::VendorCredit(vc) => vc.vat.as_ref(),
            _ => None,
        }
    }

    /// Mutable access to the document's VAT, for recurring transactions.
    pub(crate) fn vat_mut(&mut self) -> Option<&mut Option<crate::VatDetail>> {
        match self {
            Self::Invoice(i) => Some(&mut i.vat),
            Self::SalesReceipt(r) => Some(&mut r.vat),
            Self::CreditMemo(m) => Some(&mut m.vat),
            Self::Bill(b) => Some(&mut b.vat),
            Self::Check(c) => Some(&mut c.vat),
            Self::VendorCredit(vc) => Some(&mut vc.vat),
            _ => None,
        }
    }

    /// The amounts of the lines VAT is worked out on, as typed.
    pub fn line_amounts(&self) -> Option<Vec<Money>> {
        match self {
            Self::Invoice(_) | Self::SalesReceipt(_) | Self::CreditMemo(_) => {
                self.sale()?.lines.iter().map(SalesLine::amount).collect()
            }
            Self::Bill(b) => Some(b.lines.iter().map(|l| l.amount).collect()),
            Self::Check(c) => Some(c.lines.iter().map(|l| l.amount).collect()),
            Self::VendorCredit(vc) => Some(vc.lines.iter().map(|l| l.amount).collect()),
            _ => Some(Vec::new()),
        }
    }

    /// The account each of those lines goes to.
    pub fn line_accounts(&self) -> Vec<AccountId> {
        match self {
            Self::Invoice(_) | Self::SalesReceipt(_) | Self::CreditMemo(_) => self
                .sale()
                .map(|s| s.lines.iter().map(|l| l.account).collect())
                .unwrap_or_default(),
            Self::Bill(b) => b.lines.iter().map(|l| l.account).collect(),
            Self::Check(c) => c.lines.iter().map(|l| l.account).collect(),
            Self::VendorCredit(vc) => vc.lines.iter().map(|l| l.account).collect(),
            _ => Vec::new(),
        }
    }

    /// Documents this transaction pays down, with amounts.
    pub fn applications(&self) -> &[Applied] {
        match self {
            Self::ReceivePayment(p) => &p.applied,
            Self::PayBill(p) => &p.applied,
            Self::CreditMemo(m) => &m.applied,
            Self::Refund(r) => &r.applied,
            Self::VendorCredit(vc) => &vc.applied,
            _ => &[],
        }
    }
}
