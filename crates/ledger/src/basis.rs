//! Accounting basis selection (`Accrual` vs `Cash`) and cash-basis ledger
//! derivation.
//!
//! Cash-basis reports keep `Company` accrual-stored: rather than modifying any
//! saved transactions, [`Company::ledger_entries_for`] derives a balanced
//! cash-basis stream where invoices, bills, and credit memos are deferred until
//! payments or refunds settle them, allocating revenue, expense, and tax lines
//! using cumulative exact integer largest-remainder rounding.

use std::collections::BTreeMap;

use ledgercraft_core::Money;
use serde::{Deserialize, Serialize};

use crate::{Company, LedgerEntry, Party, Posting, Transaction, TxnBody, TxnId};

/// How transactions are recognized in financial statements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountingBasis {
    #[default]
    Accrual,
    Cash,
}

impl AccountingBasis {
    pub fn label(self) -> &'static str {
        match self {
            Self::Accrual => "Accrual",
            Self::Cash => "Cash",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Accrual => "Accrual Basis",
            Self::Cash => "Cash Basis",
        }
    }

    pub fn cli_id(self) -> &'static str {
        match self {
            Self::Accrual => "accrual",
            Self::Cash => "cash",
        }
    }

    pub fn from_cli_id(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "accrual" => Some(Self::Accrual),
            "cash" => Some(Self::Cash),
            _ => None,
        }
    }
}

impl Company {
    /// Ledger postings for `basis`, in date order.
    pub fn ledger_entries_for(&self, basis: AccountingBasis) -> Vec<LedgerEntry> {
        match basis {
            AccountingBasis::Accrual => self.ledger_entries(),
            AccountingBasis::Cash => self.cash_ledger_entries(),
        }
    }

    /// Balanced cash-basis postings derived from live transactions.
    fn cash_ledger_entries(&self) -> Vec<LedgerEntry> {
        let mut by_id: BTreeMap<TxnId, &Transaction> = BTreeMap::new();
        let mut txns: Vec<&Transaction> = Vec::new();
        for t in &self.transactions {
            if !t.voided {
                by_id.insert(t.id, t);
                txns.push(t);
            }
        }
        txns.sort_by_key(|t| (t.date, t.id));

        let mut cum_settled: BTreeMap<TxnId, Money> = BTreeMap::new();
        let mut out = Vec::new();

        for t in txns {
            match &t.body {
                TxnBody::Invoice(_)
                | TxnBody::Bill(_)
                | TxnBody::CreditMemo(_)
                | TxnBody::VendorCredit(_) => {}
                TxnBody::Journal(_)
                | TxnBody::Check(_)
                | TxnBody::Deposit(_)
                | TxnBody::SalesReceipt(_) => {
                    if let Ok(postings) = t.body.postings() {
                        for posting in postings {
                            out.push(LedgerEntry {
                                txn: t.id,
                                date: t.date,
                                class: t.class,
                                posting,
                            });
                        }
                    }
                }
                TxnBody::ReceivePayment(p) => {
                    let party = Some(Party::Customer(p.customer));
                    out.push(LedgerEntry {
                        txn: t.id,
                        date: t.date,
                        class: t.class,
                        posting: Posting {
                            account: p.deposit_to,
                            amount: p.amount,
                            party,
                            memo: p.method.clone(),
                        },
                    });
                    let mut applied_sum = Money::ZERO;
                    for app in &p.applied {
                        if app.amount.is_zero() {
                            continue;
                        }
                        applied_sum = applied_sum.saturating_add(app.amount);
                        let matched = by_id
                            .get(&app.txn)
                            .copied()
                            .filter(|doc| matches!(doc.body, TxnBody::Invoice(_)));
                        if let Some(doc) = matched {
                            if let Ok(offsets) = doc.body.cash_basis_offsets() {
                                if !offsets.is_empty() && postings_sum(&offsets) != 0 {
                                    let before =
                                        cum_settled.get(&app.txn).copied().unwrap_or(Money::ZERO);
                                    let after = before.saturating_add(app.amount);
                                    cum_settled.insert(app.txn, after);
                                    let alloc_after =
                                        allocate_postings(&offsets, after.saturating_neg());
                                    let alloc_before =
                                        allocate_postings(&offsets, before.saturating_neg());
                                    let class = doc.class.or(t.class);
                                    emit_deltas(
                                        &mut out,
                                        t,
                                        class,
                                        &offsets,
                                        &alloc_before,
                                        &alloc_after,
                                    );
                                    continue;
                                }
                            }
                        }
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: p.ar_account,
                                amount: app.amount.saturating_neg(),
                                party,
                                memo: p.method.clone(),
                            },
                        });
                    }
                    let unapplied = p.amount.saturating_sub(applied_sum);
                    if !unapplied.is_zero() {
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: p.ar_account,
                                amount: unapplied.saturating_neg(),
                                party,
                                memo: p.method.clone(),
                            },
                        });
                    }
                }
                TxnBody::PayBill(p) => {
                    let party = Some(Party::Vendor(p.vendor));
                    out.push(LedgerEntry {
                        txn: t.id,
                        date: t.date,
                        class: t.class,
                        posting: Posting {
                            account: p.pay_from,
                            amount: p.amount.saturating_neg(),
                            party,
                            memo: String::new(),
                        },
                    });
                    let mut applied_sum = Money::ZERO;
                    for app in &p.applied {
                        if app.amount.is_zero() {
                            continue;
                        }
                        applied_sum = applied_sum.saturating_add(app.amount);
                        let matched = by_id
                            .get(&app.txn)
                            .copied()
                            .filter(|doc| matches!(doc.body, TxnBody::Bill(_)));
                        if let Some(doc) = matched {
                            if let Ok(offsets) = doc.body.cash_basis_offsets() {
                                if !offsets.is_empty() && postings_sum(&offsets) != 0 {
                                    let before =
                                        cum_settled.get(&app.txn).copied().unwrap_or(Money::ZERO);
                                    let after = before.saturating_add(app.amount);
                                    cum_settled.insert(app.txn, after);
                                    let alloc_after = allocate_postings(&offsets, after);
                                    let alloc_before = allocate_postings(&offsets, before);
                                    let class = doc.class.or(t.class);
                                    emit_deltas(
                                        &mut out,
                                        t,
                                        class,
                                        &offsets,
                                        &alloc_before,
                                        &alloc_after,
                                    );
                                    continue;
                                }
                            }
                        }
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: p.ap_account,
                                amount: app.amount,
                                party,
                                memo: String::new(),
                            },
                        });
                    }
                    let unapplied = p.amount.saturating_sub(applied_sum);
                    if !unapplied.is_zero() {
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: p.ap_account,
                                amount: unapplied,
                                party,
                                memo: String::new(),
                            },
                        });
                    }
                }
                TxnBody::Refund(r) => {
                    let party = Some(Party::Customer(r.customer));
                    out.push(LedgerEntry {
                        txn: t.id,
                        date: t.date,
                        class: t.class,
                        posting: Posting {
                            account: r.pay_from,
                            amount: r.amount.saturating_neg(),
                            party,
                            memo: r.method.clone(),
                        },
                    });
                    let mut applied_sum = Money::ZERO;
                    for app in &r.applied {
                        if app.amount.is_zero() {
                            continue;
                        }
                        applied_sum = applied_sum.saturating_add(app.amount);
                        let matched = by_id
                            .get(&app.txn)
                            .copied()
                            .filter(|doc| matches!(doc.body, TxnBody::CreditMemo(_)));
                        if let Some(doc) = matched {
                            if let Ok(offsets) = doc.body.cash_basis_offsets() {
                                if !offsets.is_empty() && postings_sum(&offsets) != 0 {
                                    let before =
                                        cum_settled.get(&app.txn).copied().unwrap_or(Money::ZERO);
                                    let after = before.saturating_add(app.amount);
                                    cum_settled.insert(app.txn, after);
                                    let alloc_after = allocate_postings(&offsets, after);
                                    let alloc_before = allocate_postings(&offsets, before);
                                    let class = doc.class.or(t.class);
                                    emit_deltas(
                                        &mut out,
                                        t,
                                        class,
                                        &offsets,
                                        &alloc_before,
                                        &alloc_after,
                                    );
                                    continue;
                                }
                            }
                        }
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: r.ar_account,
                                amount: app.amount,
                                party,
                                memo: r.method.clone(),
                            },
                        });
                    }
                    let unapplied = r.amount.saturating_sub(applied_sum);
                    if !unapplied.is_zero() {
                        out.push(LedgerEntry {
                            txn: t.id,
                            date: t.date,
                            class: t.class,
                            posting: Posting {
                                account: r.ar_account,
                                amount: unapplied,
                                party,
                                memo: r.method.clone(),
                            },
                        });
                    }
                }
            }
        }
        out
    }
}

fn emit_deltas(
    out: &mut Vec<LedgerEntry>,
    t: &Transaction,
    class: Option<crate::TxnClassId>,
    offsets: &[Posting],
    before: &[Money],
    after: &[Money],
) {
    for (orig, (&b, &a)) in offsets.iter().zip(before.iter().zip(after.iter())) {
        let delta = a.saturating_sub(b);
        if !delta.is_zero() {
            out.push(LedgerEntry {
                txn: t.id,
                date: t.date,
                class,
                posting: Posting {
                    account: orig.account,
                    amount: delta,
                    party: orig.party,
                    memo: orig.memo.clone(),
                },
            });
        }
    }
}

fn postings_sum(postings: &[Posting]) -> i128 {
    postings.iter().map(|p| i128::from(p.amount.cents())).sum()
}

/// Allocates `target_total` proportionally across `postings` using exact
/// integer `i128` Hamilton (largest-remainder) rounding. The returned cents are
/// guaranteed to sum to `target_total`, even when individual offset lines have
/// opposite signs (e.g. a discount line on an invoice).
fn allocate_postings(postings: &[Posting], target_total: Money) -> Vec<Money> {
    if target_total.is_zero() || postings.is_empty() {
        return vec![Money::ZERO; postings.len()];
    }
    let s = postings_sum(postings);
    if s == 0 {
        return vec![Money::ZERO; postings.len()];
    }
    let t = i128::from(target_total.cents());
    if t == s {
        return postings.iter().map(|p| p.amount).collect();
    }
    let den = s.abs();
    let flip = s < 0;
    let mut floors: Vec<i128> = Vec::with_capacity(postings.len());
    let mut rems: Vec<(i128, usize)> = Vec::with_capacity(postings.len());
    let mut floor_sum: i128 = 0;
    for (i, p) in postings.iter().enumerate() {
        let raw_num = i128::from(p.amount.cents()) * t;
        let num = if flip { -raw_num } else { raw_num };
        let floor = num.div_euclid(den);
        let rem = num.rem_euclid(den);
        floor_sum += floor;
        floors.push(floor);
        rems.push((rem, i));
    }
    rems.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let extra = usize::try_from(t - floor_sum)
        .unwrap_or(0)
        .min(floors.len());
    for &(_, idx) in rems.iter().take(extra) {
        if let Some(slot) = floors.get_mut(idx) {
            *slot += 1;
        }
    }
    floors
        .into_iter()
        .map(|c| {
            Money::from_cents(i64::try_from(c).unwrap_or(if c < 0 { i64::MIN } else { i64::MAX }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ledgercraft_core::{Date, Qty};

    use super::*;
    use crate::{
        AccountId, AccountLine, Applied, Bill, Contact, CreditMemo, Invoice, NewVatCode, PayBill,
        ReceivePayment, Refund, SalesLine, TaxRate, VatDefault, VatKind, VatReturnForm, VatSetup,
    };

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn post_sum_by_txn(entries: &[LedgerEntry]) -> BTreeMap<TxnId, Money> {
        let mut map: BTreeMap<TxnId, Money> = BTreeMap::new();
        for e in entries {
            let slot = map.entry(e.txn).or_insert(Money::ZERO);
            *slot = slot.saturating_add(e.posting.amount);
        }
        map
    }

    #[test]
    fn unpaid_invoice_and_bill_have_zero_cash_postings() {
        let mut c = Company::with_default_accounts("Cash Co");
        let id = |c: &Company, name: &str| c.account_by_name(name).unwrap().id;
        let cust = c
            .add_customer(Contact {
                name: "Cust".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Vend".into(),
                ..Contact::default()
            })
            .unwrap();
        c.post(
            d("2026-01-10"),
            "1",
            "",
            TxnBody::Invoice(Invoice {
                customer: cust,
                due_date: d("2026-02-10"),
                ar_account: id(&c, "Accounts Receivable"),
                lines: vec![SalesLine {
                    item: None,
                    description: "Work".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(500),
                    account: id(&c, "Service Income"),
                    taxable: false,
                }],
                tax: None,
                ship_to: None,
                vat: None,
            }),
        )
        .unwrap();
        c.post(
            d("2026-01-12"),
            "B1",
            "",
            TxnBody::Bill(Bill {
                vendor: vend,
                due_date: d("2026-02-12"),
                ap_account: id(&c, "Accounts Payable"),
                lines: vec![AccountLine {
                    account: id(&c, "Rent"),
                    description: "Jan rent".into(),
                    amount: Money::from_dollars(300),
                }],
                vat: None,
            }),
        )
        .unwrap();

        assert!(c.ledger_entries_for(AccountingBasis::Cash).is_empty());
        assert!(!c.ledger_entries_for(AccountingBasis::Accrual).is_empty());
    }

    #[test]
    fn partial_payments_with_discount_and_tax_sum_exactly_to_invoice_offsets() {
        let mut c = Company::with_default_accounts("Partial Co");
        let id = |c: &Company, name: &str| c.account_by_name(name).unwrap().id;
        let checking = id(&c, "Checking");
        let ar = id(&c, "Accounts Receivable");
        let sales = id(&c, "Sales");
        let discounts = id(&c, "Discounts Given");
        let shop = c.add_class("Shop").unwrap();
        let tax_id = c
            .add_tax_component(
                "State",
                "State Tax",
                "ST",
                d("2025-01-01"),
                TaxRate::parse("10").unwrap(),
            )
            .unwrap();
        let group = c.add_tax_group("UT", vec![tax_id]).unwrap();
        let cust = c
            .add_customer(Contact {
                name: "Cust".into(),
                ..Contact::default()
            })
            .unwrap();

        // Sales $100.00 + Discount -$10.00 + Sales Tax $9.00 = $99.00 total.
        let taxable = Money::from_dollars(90);
        let tax = c.invoice_tax(group, d("2026-01-05"), taxable).unwrap();
        let inv_id = c
            .post(
                d("2026-01-05"),
                "1001",
                "",
                TxnBody::Invoice(Invoice {
                    customer: cust,
                    due_date: d("2026-02-05"),
                    ar_account: ar,
                    lines: vec![
                        SalesLine {
                            item: None,
                            description: "Shelf".into(),
                            qty: Qty::ONE,
                            rate: Money::from_dollars(100),
                            account: sales,
                            taxable: true,
                        },
                        SalesLine {
                            item: None,
                            description: "Promo discount".into(),
                            qty: Qty::ONE,
                            rate: Money::from_dollars(-10),
                            account: discounts,
                            taxable: true,
                        },
                    ],
                    tax: Some(tax),
                    ship_to: None,
                    vat: None,
                }),
            )
            .unwrap();
        c.set_txn_class(inv_id, Some(shop)).unwrap();

        // Three irregular partial payments summing to $99.00.
        for (date, amt) in [
            ("2026-01-10", Money::from_cents(1_733)),
            ("2026-02-14", Money::from_cents(4_111)),
            ("2026-03-01", Money::from_cents(4_056)),
        ] {
            c.post(
                d(date),
                "",
                "",
                TxnBody::ReceivePayment(ReceivePayment {
                    customer: cust,
                    deposit_to: checking,
                    ar_account: ar,
                    amount: amt,
                    method: "Check".into(),
                    applied: vec![Applied {
                        txn: inv_id,
                        amount: amt,
                    }],
                }),
            )
            .unwrap();
        }

        let cash_entries = c.ledger_entries_for(AccountingBasis::Cash);
        for (txn, total) in post_sum_by_txn(&cash_entries) {
            assert_eq!(total, Money::ZERO, "cash entries for {txn} unbalanced");
        }

        let by_acct = |entries: &[LedgerEntry], acct: AccountId| -> Money {
            entries
                .iter()
                .filter(|e| e.posting.account == acct)
                .fold(Money::ZERO, |acc, e| acc.saturating_add(e.posting.amount))
        };
        let accrual_entries = c.ledger_entries();
        assert_eq!(
            by_acct(&cash_entries, sales),
            by_acct(&accrual_entries, sales)
        );
        assert_eq!(
            by_acct(&cash_entries, discounts),
            by_acct(&accrual_entries, discounts)
        );
        let tax_acct = id(&c, "Sales Tax Payable");
        assert_eq!(
            by_acct(&cash_entries, tax_acct),
            by_acct(&accrual_entries, tax_acct)
        );
        assert_eq!(by_acct(&cash_entries, checking), Money::from_dollars(99));
        assert_eq!(by_acct(&cash_entries, ar), Money::ZERO);

        // Class on non-bank postings inherits from the invoice when the payment had none.
        assert!(cash_entries
            .iter()
            .filter(|e| e.posting.account == sales)
            .all(|e| e.class == Some(shop)));
    }

    #[test]
    fn partial_bill_payments_with_vat_match_accrual_totals_once_settled() {
        let mut c = Company::with_default_accounts("VAT Cash Co");
        let id = |c: &Company, name: &str| c.account_by_name(name).unwrap().id;
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: "GB123".into(),
            inclusive: true,
            period_months: 3,
            period_end_month: 12,
            return_form: VatReturnForm::UkVat100,
            from: d("2025-01-01"),
            currency: Some("GBP".into()),
            codes: vec![NewVatCode {
                name: "Standard".into(),
                kind: VatKind::Standard,
                rate: TaxRate::parse("20").unwrap(),
            }],
        })
        .unwrap();
        let std_code = c.vat_codes[0].id;
        let vat_acct = c.vat.as_ref().unwrap().account;
        let checking = id(&c, "Checking");
        let ap = id(&c, "Accounts Payable");
        let supplies = id(&c, "Office Supplies");
        let utilities = id(&c, "Utilities");
        let vend = c
            .add_vendor(Contact {
                name: "Supplier".into(),
                vat_default: VatDefault::Company,
                ..Contact::default()
            })
            .unwrap();

        // Inclusive 20% VAT on $120 supplies + $60 utilities => total $180.
        let vdetail = c
            .vat_detail(
                d("2026-04-01"),
                true,
                &[
                    (Money::from_dollars(120), Some(std_code)),
                    (Money::from_dollars(60), Some(std_code)),
                ],
            )
            .unwrap();
        let bill_lines = vec![
            AccountLine {
                account: supplies,
                description: "Paper".into(),
                amount: Money::from_dollars(120),
            },
            AccountLine {
                account: utilities,
                description: "Power".into(),
                amount: Money::from_dollars(60),
            },
        ];
        let bill_id = c
            .post(
                d("2026-04-01"),
                "B1",
                "",
                TxnBody::Bill(Bill {
                    vendor: vend,
                    due_date: d("2026-05-01"),
                    ap_account: ap,
                    lines: bill_lines,
                    vat: vdetail,
                }),
            )
            .unwrap();

        // Exclusive 20% VAT on $100 supplies => total $120.
        let vdetail_excl = c
            .vat_detail(
                d("2026-04-02"),
                false,
                &[(Money::from_dollars(100), Some(std_code))],
            )
            .unwrap();
        let bill_excl_id = c
            .post(
                d("2026-04-02"),
                "B2",
                "",
                TxnBody::Bill(Bill {
                    vendor: vend,
                    due_date: d("2026-05-02"),
                    ap_account: ap,
                    lines: vec![AccountLine {
                        account: supplies,
                        description: "Printer".into(),
                        amount: Money::from_dollars(100),
                    }],
                    vat: vdetail_excl,
                }),
            )
            .unwrap();

        // Unpaid before settlement -> zero cash entries.
        assert!(c.ledger_entries_for(AccountingBasis::Cash).is_empty());

        for (date, bill, amt) in [
            ("2026-04-10", bill_id, Money::from_dollars(50)),
            ("2026-04-20", bill_id, Money::from_dollars(130)),
            ("2026-04-21", bill_excl_id, Money::from_dollars(45)),
            ("2026-04-25", bill_excl_id, Money::from_dollars(75)),
        ] {
            c.post(
                d(date),
                "",
                "",
                TxnBody::PayBill(PayBill {
                    vendor: vend,
                    pay_from: checking,
                    ap_account: ap,
                    amount: amt,
                    applied: vec![Applied {
                        txn: bill,
                        amount: amt,
                    }],
                }),
            )
            .unwrap();
        }

        let cash = c.ledger_entries_for(AccountingBasis::Cash);
        let accrual = c.ledger_entries();
        for (txn, total) in post_sum_by_txn(&cash) {
            assert_eq!(total, Money::ZERO, "bill payment {txn} unbalanced");
        }
        let sum_acct = |entries: &[LedgerEntry], acct: AccountId| {
            entries
                .iter()
                .filter(|e| e.posting.account == acct)
                .fold(Money::ZERO, |acc, e| acc.saturating_add(e.posting.amount))
        };
        assert_eq!(sum_acct(&cash, supplies), sum_acct(&accrual, supplies));
        assert_eq!(sum_acct(&cash, utilities), sum_acct(&accrual, utilities));
        assert_eq!(sum_acct(&cash, vat_acct), sum_acct(&accrual, vat_acct));
        assert_eq!(sum_acct(&cash, checking), Money::from_dollars(-300));
    }

    #[test]
    fn credit_memo_applied_refunded_and_unapplied_payments_balance() {
        let mut c = Company::with_default_accounts("CM Co");
        let id = |c: &Company, name: &str| c.account_by_name(name).unwrap().id;
        let checking = id(&c, "Checking");
        let ar = id(&c, "Accounts Receivable");
        let ap = id(&c, "Accounts Payable");
        let sales = id(&c, "Sales");
        let cust = c
            .add_customer(Contact {
                name: "Cust".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Vend".into(),
                ..Contact::default()
            })
            .unwrap();

        // $100 invoice paid in full, then $40 credit memo refunded in two parts ($15 + $25).
        let inv_id = c
            .post(
                d("2026-05-01"),
                "1",
                "",
                TxnBody::Invoice(Invoice {
                    customer: cust,
                    due_date: d("2026-05-31"),
                    ar_account: ar,
                    lines: vec![SalesLine {
                        item: None,
                        description: "Table".into(),
                        qty: Qty::ONE,
                        rate: Money::from_dollars(100),
                        account: sales,
                        taxable: false,
                    }],
                    tax: None,
                    ship_to: None,
                    vat: None,
                }),
            )
            .unwrap();
        c.post(
            d("2026-05-05"),
            "",
            "",
            TxnBody::ReceivePayment(ReceivePayment {
                customer: cust,
                deposit_to: checking,
                ar_account: ar,
                amount: Money::from_dollars(100),
                method: "ACH".into(),
                applied: vec![Applied {
                    txn: inv_id,
                    amount: Money::from_dollars(100),
                }],
            }),
        )
        .unwrap();
        let cm_id = c
            .post(
                d("2026-05-10"),
                "CM1",
                "",
                TxnBody::CreditMemo(CreditMemo {
                    customer: cust,
                    ar_account: ar,
                    lines: vec![SalesLine {
                        item: None,
                        description: "Partial return".into(),
                        qty: Qty::ONE,
                        rate: Money::from_dollars(40),
                        account: sales,
                        taxable: false,
                    }],
                    tax: None,
                    applied: Vec::new(),
                    vat: None,
                }),
            )
            .unwrap();
        for (dt, amt) in [("2026-05-12", 15), ("2026-05-15", 25)] {
            c.post(
                d(dt),
                "",
                "",
                TxnBody::Refund(Refund {
                    customer: cust,
                    pay_from: checking,
                    ar_account: ar,
                    amount: Money::from_dollars(amt),
                    method: "Check".into(),
                    applied: vec![Applied {
                        txn: cm_id,
                        amount: Money::from_dollars(amt),
                    }],
                }),
            )
            .unwrap();
        }
        // Plus an unapplied customer payment of $20 and unapplied vendor payment of $10.
        c.post(
            d("2026-05-20"),
            "",
            "",
            TxnBody::ReceivePayment(ReceivePayment {
                customer: cust,
                deposit_to: checking,
                ar_account: ar,
                amount: Money::from_dollars(20),
                method: "ACH".into(),
                applied: Vec::new(),
            }),
        )
        .unwrap();
        c.post(
            d("2026-05-21"),
            "",
            "",
            TxnBody::PayBill(PayBill {
                vendor: vend,
                pay_from: checking,
                ap_account: ap,
                amount: Money::from_dollars(10),
                applied: Vec::new(),
            }),
        )
        .unwrap();

        let cash = c.ledger_entries_for(AccountingBasis::Cash);
        for (txn, total) in post_sum_by_txn(&cash) {
            assert_eq!(total, Money::ZERO, "txn {txn} unbalanced");
        }
        let bal = |acct: AccountId| {
            cash.iter()
                .filter(|e| e.posting.account == acct)
                .fold(Money::ZERO, |acc, e| acc.saturating_add(e.posting.amount))
        };
        // Net sales recognized = -($100 - $40) = -$60 credit.
        assert_eq!(bal(sales), Money::from_dollars(-60));
        // Cash = $100 - $15 - $25 + $20 - $10 = $70 debit.
        assert_eq!(bal(checking), Money::from_dollars(70));
        // Unapplied payments sit cleanly on AR (-$20) and AP (+$10).
        assert_eq!(bal(ar), Money::from_dollars(-20));
        assert_eq!(bal(ap), Money::from_dollars(10));

        // Unused CM + CM applied to an open invoice (leaving only net cash paid).
        let inv2 = c
            .post(
                d("2026-05-22"),
                "2",
                "",
                TxnBody::Invoice(Invoice {
                    customer: cust,
                    due_date: d("2026-06-22"),
                    ar_account: ar,
                    lines: vec![SalesLine {
                        item: None,
                        description: "Chair".into(),
                        qty: Qty::ONE,
                        rate: Money::from_dollars(100),
                        account: sales,
                        taxable: false,
                    }],
                    tax: None,
                    ship_to: None,
                    vat: None,
                }),
            )
            .unwrap();
        // Unused $10 CM -> zero impact on cash books.
        c.post(
            d("2026-05-23"),
            "CM2",
            "",
            TxnBody::CreditMemo(CreditMemo {
                customer: cust,
                ar_account: ar,
                lines: vec![SalesLine {
                    item: None,
                    description: "Unused".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(10),
                    account: sales,
                    taxable: false,
                }],
                tax: None,
                applied: Vec::new(),
                vat: None,
            }),
        )
        .unwrap();
        // $20 CM applied directly to inv2; customer then pays the remaining $80.
        c.post(
            d("2026-05-24"),
            "CM3",
            "",
            TxnBody::CreditMemo(CreditMemo {
                customer: cust,
                ar_account: ar,
                lines: vec![SalesLine {
                    item: None,
                    description: "Credit".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(20),
                    account: sales,
                    taxable: false,
                }],
                tax: None,
                applied: vec![Applied {
                    txn: inv2,
                    amount: Money::from_dollars(20),
                }],
                vat: None,
            }),
        )
        .unwrap();
        c.post(
            d("2026-05-25"),
            "",
            "",
            TxnBody::ReceivePayment(ReceivePayment {
                customer: cust,
                deposit_to: checking,
                ar_account: ar,
                amount: Money::from_dollars(80),
                method: "Check".into(),
                applied: vec![Applied {
                    txn: inv2,
                    amount: Money::from_dollars(80),
                }],
            }),
        )
        .unwrap();

        let cash2 = c.ledger_entries_for(AccountingBasis::Cash);
        for (txn, total) in post_sum_by_txn(&cash2) {
            assert_eq!(total, Money::ZERO, "txn {txn} unbalanced");
        }
        let bal2 = |acct: AccountId| {
            cash2
                .iter()
                .filter(|e| e.posting.account == acct)
                .fold(Money::ZERO, |acc, e| acc.saturating_add(e.posting.amount))
        };
        // Cash income increases by exactly the $80 cash collected (previous $60 + $80 = $140).
        assert_eq!(bal2(sales), Money::from_dollars(-140));
        assert_eq!(bal2(checking), Money::from_dollars(150));
    }

    #[test]
    fn vendor_credit_applied_to_bill_recognizes_net_cash_paid() {
        use crate::VendorCredit;
        let mut c = Company::with_default_accounts("VC Cash Co");
        let id = |c: &Company, name: &str| c.account_by_name(name).unwrap().id;
        let checking = id(&c, "Checking");
        let ap = id(&c, "Accounts Payable");
        let supplies = id(&c, "Office Supplies");
        let vend = c
            .add_vendor(Contact {
                name: "Hardware Supply".into(),
                ..Contact::default()
            })
            .unwrap();

        let bill_id = c
            .post(
                d("2026-06-01"),
                "B-10",
                "",
                TxnBody::Bill(Bill {
                    vendor: vend,
                    due_date: d("2026-07-01"),
                    ap_account: ap,
                    lines: vec![AccountLine {
                        account: supplies,
                        description: "Hardware".into(),
                        amount: Money::from_dollars(100),
                    }],
                    vat: None,
                }),
            )
            .unwrap();
        // $30 vendor credit applied directly to B-10.
        c.post(
            d("2026-06-05"),
            "VC-1",
            "",
            TxnBody::VendorCredit(VendorCredit {
                vendor: vend,
                ap_account: ap,
                lines: vec![AccountLine {
                    account: supplies,
                    description: "Returned damaged hinge".into(),
                    amount: Money::from_dollars(30),
                }],
                applied: vec![Applied {
                    txn: bill_id,
                    amount: Money::from_dollars(30),
                }],
                vat: None,
            }),
        )
        .unwrap();

        // Unpaid before cash leaves -> no cash entries yet.
        assert!(c.ledger_entries_for(AccountingBasis::Cash).is_empty());
        assert_eq!(c.open_balance(bill_id, None), Money::from_dollars(70));

        // Pay the remaining $70.
        c.post(
            d("2026-06-10"),
            "1055",
            "",
            TxnBody::PayBill(PayBill {
                vendor: vend,
                pay_from: checking,
                ap_account: ap,
                amount: Money::from_dollars(70),
                applied: vec![Applied {
                    txn: bill_id,
                    amount: Money::from_dollars(70),
                }],
            }),
        )
        .unwrap();

        let cash = c.ledger_entries_for(AccountingBasis::Cash);
        for (txn, total) in post_sum_by_txn(&cash) {
            assert_eq!(total, Money::ZERO, "txn {txn} unbalanced");
        }
        let bal = |acct: AccountId| {
            cash.iter()
                .filter(|e| e.posting.account == acct)
                .fold(Money::ZERO, |acc, e| acc.saturating_add(e.posting.amount))
        };
        assert_eq!(bal(supplies), Money::from_dollars(70));
        assert_eq!(bal(checking), Money::from_dollars(-70));
        assert_eq!(bal(ap), Money::ZERO);
    }
}
