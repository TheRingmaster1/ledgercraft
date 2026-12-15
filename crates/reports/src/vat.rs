//! The VAT return: what the period's sales and purchases add up to in the
//! boxes of the company's return form.
//!
//! Each form's layout is data ([`Layout`]): boxes with a number, a label and
//! where their amount comes from, so another country's return is a new table,
//! not new code. Supported forms: South Africa's VAT201, United Kingdom's
//! VAT100, Australia's BAS (GST section), New Zealand's GST101A, and a plain
//! Summary for anywhere else.
//!
//! Manual adjustments stored on the company (`Company::vat_adjustments`) feed
//! into adjustment boxes (such as VAT201 boxes 5–12 and 16–18, NZ GST101A
//! boxes 9 and 13, UK VAT100 boxes 2, 8 and 9, and BAS 1A/1B). Always check
//! the figures against the tax authority's current form before filing.

use ledgercraft_core::{Date, Money};
use ledgercraft_ledger::{Company, VatActivity, VatKind, VatReturnForm, VatSide};

use crate::{Cell, Report, RowKind};

/// Which part of a line's value a box sums: gross (incl. tax), net (excl. tax), or tax.
#[derive(Clone, Copy, Debug)]
enum Amount {
    Gross,
    Net,
    Vat,
}

/// What a box adds up.
#[derive(Clone, Copy, Debug)]
enum Source {
    /// Sales of these kinds (`capital`: only capital items, only others, or
    /// both): gross, net, or VAT.
    Sales {
        kinds: &'static [VatKind],
        capital: Option<bool>,
        amount: Amount,
    },
    /// Purchases of these kinds: gross, net, or VAT.
    Purchases {
        kinds: &'static [VatKind],
        capital: Option<bool>,
        amount: Amount,
    },
    /// Other boxes added up.
    Sum(&'static [&'static str]),
    /// One box less another.
    Less(&'static str, &'static str),
    /// A whole percentage of another box (rounded half away from zero), e.g. VAT201 box 6 (60% of box 5).
    PercentOf(&'static str, u32),
    /// VAT on another box at the standard rate in force on `to` (`inclusive` = true uses the tax fraction r/(100+r)), plus any direct adjustment on this box.
    TaxOn(&'static str, bool),
    /// A box filled from manual adjustments (0 when none entered).
    Manual,
    /// A heading over the boxes below it.
    Heading,
}

#[derive(Clone, Copy, Debug)]
struct ReturnBox {
    id: &'static str,
    label: &'static str,
    source: Source,
    kind: RowKind,
}

type Layout = &'static [ReturnBox];

const fn rb(id: &'static str, label: &'static str, source: Source) -> ReturnBox {
    let kind = match source {
        Source::Heading => RowKind::Section,
        Source::Sum(_) => RowKind::Subtotal,
        Source::Less(..) => RowKind::Total,
        _ => RowKind::Detail,
    };
    ReturnBox {
        id,
        label,
        source,
        kind,
    }
}

const fn rb_subtotal(id: &'static str, label: &'static str, source: Source) -> ReturnBox {
    ReturnBox {
        id,
        label,
        source,
        kind: RowKind::Subtotal,
    }
}

const STANDARD: &[VatKind] = &[VatKind::Standard];
const ALL_KINDS: &[VatKind] = &VatKind::ALL;
const IN_SCOPE: &[VatKind] = &[
    VatKind::Standard,
    VatKind::ZeroRated,
    VatKind::ZeroRatedExport,
    VatKind::Exempt,
];
const TAXABLE: &[VatKind] = &[
    VatKind::Standard,
    VatKind::ZeroRated,
    VatKind::ZeroRatedExport,
];

/// South Africa's VAT201 (boxes 1 to 20).
const VAT201: Layout = &[
    rb("", "Calculation of output tax", Source::Heading),
    rb(
        "1",
        "Standard rate (excluding capital goods and/or services)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(false),
            amount: Amount::Gross,
        },
    ),
    rb(
        "1A",
        "Standard rate (only capital goods and/or services)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(true),
            amount: Amount::Gross,
        },
    ),
    rb(
        "2",
        "Zero rate (excluding goods exported)",
        Source::Sales {
            kinds: &[VatKind::ZeroRated],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "2A",
        "Zero rate (only exported goods)",
        Source::Sales {
            kinds: &[VatKind::ZeroRatedExport],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "3",
        "Exempt and non-supplies",
        Source::Sales {
            kinds: &[VatKind::Exempt, VatKind::NoVat],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "4",
        "Output tax on standard rate supplies (box 1)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(false),
            amount: Amount::Vat,
        },
    ),
    rb(
        "4A",
        "Output tax on capital goods and/or services (box 1A)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(true),
            amount: Amount::Vat,
        },
    ),
    rb(
        "5",
        "Supply of accommodation exceeding 28 days (excl. VAT)",
        Source::Manual,
    ),
    rb("6", "60% of box 5", Source::PercentOf("5", 60)),
    rb(
        "7",
        "Supply of accommodation not exceeding 28 days (excl. VAT)",
        Source::Manual,
    ),
    rb(
        "8",
        "Total accommodation (box 6 plus box 7)",
        Source::Sum(&["6", "7"]),
    ),
    rb(
        "9",
        "Output tax on accommodation (box 8)",
        Source::TaxOn("8", false),
    ),
    rb(
        "10",
        "Change in use and export of second-hand goods (incl. VAT)",
        Source::Manual,
    ),
    rb(
        "11",
        "Output tax on change in use and second-hand exports (box 10)",
        Source::TaxOn("10", true),
    ),
    rb(
        "12",
        "Other and imported services (output tax)",
        Source::Manual,
    ),
    rb(
        "13",
        "Total output tax",
        Source::Sum(&["4", "4A", "9", "11", "12"]),
    ),
    rb(
        "",
        "Calculation of input tax (input tax to be deducted)",
        Source::Heading,
    ),
    rb(
        "14",
        "Capital goods and/or services supplied to you",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: Some(true),
            amount: Amount::Vat,
        },
    ),
    rb(
        "15",
        "Other goods and/or services supplied to you (not capital goods)",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: Some(false),
            amount: Amount::Vat,
        },
    ),
    rb("16", "Change in use (input tax)", Source::Manual),
    rb("17", "Bad debts (input tax)", Source::Manual),
    rb("18", "Other (input tax)", Source::Manual),
    rb(
        "19",
        "Total input tax",
        Source::Sum(&["14", "15", "16", "17", "18"]),
    ),
    rb("20", "VAT payable / (refundable)", Source::Less("13", "19")),
];

/// United Kingdom's HMRC VAT100 (nine boxes).
const UK_VAT100: Layout = &[
    rb("", "VAT due and reclaimed", Source::Heading),
    rb(
        "1",
        "VAT due in the period on sales and other outputs",
        Source::Sales {
            kinds: ALL_KINDS,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb(
        "2",
        "VAT due in the period on acquisitions of goods in Northern Ireland from EU Member States",
        Source::Manual,
    ),
    rb("3", "Total VAT due (boxes 1 and 2)", Source::Sum(&["1", "2"])),
    rb(
        "4",
        "VAT reclaimed in the period on purchases and other inputs",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb(
        "5",
        "Net VAT to pay to HMRC / (reclaim)",
        Source::Less("3", "4"),
    ),
    rb("", "Sales and purchases (excluding VAT)", Source::Heading),
    rb(
        "6",
        "Total value of sales and all other outputs excluding any VAT",
        Source::Sales {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Net,
        },
    ),
    rb(
        "7",
        "Total value of purchases and all other inputs excluding any VAT",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Net,
        },
    ),
    rb(
        "8",
        "Total value of dispatches of goods from Northern Ireland to EU Member States (excl. VAT)",
        Source::Manual,
    ),
    rb(
        "9",
        "Total value of acquisitions of goods into Northern Ireland from EU Member States (excl. VAT)",
        Source::Manual,
    ),
];

/// Australia's ATO Business Activity Statement (BAS) GST section.
const AU_BAS: Layout = &[
    rb("", "Sales (including GST)", Source::Heading),
    rb(
        "G1",
        "Total sales",
        Source::Sales {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "G2",
        "Export sales",
        Source::Sales {
            kinds: &[VatKind::ZeroRatedExport],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "G3",
        "Other GST-free sales",
        Source::Sales {
            kinds: &[VatKind::ZeroRated],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb("", "Purchases (including GST)", Source::Heading),
    rb(
        "G10",
        "Capital purchases",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: Some(true),
            amount: Amount::Gross,
        },
    ),
    rb(
        "G11",
        "Non-capital purchases",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: Some(false),
            amount: Amount::Gross,
        },
    ),
    rb("", "GST summary", Source::Heading),
    rb(
        "1A",
        "GST on sales",
        Source::Sales {
            kinds: ALL_KINDS,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb(
        "1B",
        "GST on purchases",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb(
        "Net",
        "GST payable / (refundable) (1A less 1B)",
        Source::Less("1A", "1B"),
    ),
];

/// New Zealand's IRD GST101A return (boxes 5 to 15).
const NZ_GST101: Layout = &[
    rb("", "Sales and income", Source::Heading),
    rb(
        "5",
        "Total sales and income for the period (including GST)",
        Source::Sales {
            kinds: TAXABLE,
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "6",
        "Zero-rated supplies",
        Source::Sales {
            kinds: &[VatKind::ZeroRated, VatKind::ZeroRatedExport],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb_subtotal(
        "7",
        "Net GST sales and income (box 5 less box 6)",
        Source::Less("5", "6"),
    ),
    rb(
        "8",
        "GST collected on sales and income",
        Source::Sales {
            kinds: ALL_KINDS,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb("9", "Debit adjustments", Source::Manual),
    rb(
        "10",
        "Total GST collected (box 8 plus box 9)",
        Source::Sum(&["8", "9"]),
    ),
    rb("", "Purchases and expenses", Source::Heading),
    rb(
        "11",
        "Total purchases and expenses (including GST)",
        Source::Purchases {
            kinds: TAXABLE,
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "12",
        "GST paid on purchases and expenses",
        Source::Purchases {
            kinds: TAXABLE,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb("13", "Credit adjustments", Source::Manual),
    rb(
        "14",
        "Total GST credit (box 12 plus box 13)",
        Source::Sum(&["12", "13"]),
    ),
    rb(
        "15",
        "GST to pay / (refund) (box 10 less box 14)",
        Source::Less("10", "14"),
    ),
];

/// A plain summary for any country.
const SUMMARY: Layout = &[
    rb("", "Sales", Source::Heading),
    rb(
        "A",
        "Taxable sales (including tax)",
        Source::Sales {
            kinds: TAXABLE,
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "B",
        "Exempt and other sales",
        Source::Sales {
            kinds: &[VatKind::Exempt, VatKind::NoVat],
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "C",
        "Output tax",
        Source::Sales {
            kinds: ALL_KINDS,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb("", "Purchases", Source::Heading),
    rb(
        "D",
        "Purchases (including tax)",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Gross,
        },
    ),
    rb(
        "E",
        "Input tax",
        Source::Purchases {
            kinds: IN_SCOPE,
            capital: None,
            amount: Amount::Vat,
        },
    ),
    rb("F", "Tax payable / (refundable)", Source::Less("C", "E")),
];

fn layout(form: VatReturnForm) -> Layout {
    match form {
        VatReturnForm::Vat201 => VAT201,
        VatReturnForm::UkVat100 => UK_VAT100,
        VatReturnForm::AuBas => AU_BAS,
        VatReturnForm::NzGst101 => NZ_GST101,
        VatReturnForm::Summary => SUMMARY,
    }
}

fn add_up(activity: &[VatActivity], source: Source) -> Money {
    let (pick_side, kinds, capital, amount) = match source {
        Source::Sales {
            kinds,
            capital,
            amount,
        } => (VatSide::Sales, kinds, capital, amount),
        Source::Purchases {
            kinds,
            capital,
            amount,
        } => (VatSide::Purchases, kinds, capital, amount),
        _ => return Money::ZERO,
    };
    activity
        .iter()
        .filter(|a| {
            a.side == pick_side && kinds.contains(&a.kind) && capital.is_none_or(|c| c == a.capital)
        })
        .map(|a| match amount {
            Amount::Gross => a.gross,
            Amount::Net => a.gross.saturating_sub(a.vat),
            Amount::Vat => a.vat,
        })
        .fold(Money::ZERO, Money::saturating_add)
}

/// `percent`% of `amount`, rounded half away from zero to the cent.
fn percent_of(amount: Money, percent: u32) -> Money {
    let product = i128::from(amount.cents()).saturating_mul(i128::from(percent));
    let rounded = if product >= 0 {
        (product + 50) / 100
    } else {
        (product - 50) / 100
    };
    Money::from_cents(i64::try_from(rounded).unwrap_or(if rounded >= 0 {
        i64::MAX
    } else {
        i64::MIN
    }))
}

/// The VAT return for documents dated `from` to `to`, in the company's
/// return form: a row per box (number, label, amount).
pub fn vat_return(company: &Company, from: Date, to: Date) -> Report {
    let label = company.vat_label().to_string();
    let mut r = Report::new(
        &format!("{label} Return"),
        &company.info.name,
        format!("{from} through {to}"),
        &["Box", "Amount"],
    );
    let Some(settings) = &company.vat else {
        r.line(
            RowKind::Detail,
            "This company does not charge VAT or GST (Lists > Sales Tax switches it on).",
            0,
            Vec::new(),
            None,
        );
        return r;
    };
    if !settings.number.is_empty() {
        r.period = format!("{} · {label} number {}", r.period, settings.number);
    }
    let activity = match company.vat_activity(from, to) {
        Ok(a) => a,
        Err(e) => {
            r.line(RowKind::Detail, &e.to_string(), 0, Vec::new(), None);
            return r;
        }
    };
    let std_rate = company.standard_vat_rate_on(to);
    let adj_boxes = settings.return_form.adjustment_boxes();
    let mut values: Vec<(&str, Money)> = Vec::new();
    for b in layout(settings.return_form) {
        let get = |id: &str, values: &[(&str, Money)]| {
            values
                .iter()
                .find(|(k, _)| *k == id)
                .map_or(Money::ZERO, |(_, m)| *m)
        };
        let adj = if adj_boxes.iter().any(|(id, _)| *id == b.id) {
            company.vat_adjustment_total(from, to, b.id)
        } else {
            Money::ZERO
        };
        let value = match b.source {
            Source::Heading => {
                r.section(b.label, 0);
                continue;
            }
            Source::Sum(ids) => ids
                .iter()
                .map(|id| get(id, &values))
                .fold(Money::ZERO, Money::saturating_add),
            Source::Less(a, c) => get(a, &values).saturating_sub(get(c, &values)),
            Source::PercentOf(id, pct) => percent_of(get(id, &values), pct),
            Source::TaxOn(id, inclusive) => {
                let computed = ledgercraft_ledger::vat_on(get(id, &values), std_rate, inclusive)
                    .unwrap_or(Money::ZERO);
                computed.saturating_add(adj)
            }
            Source::Manual => adj,
            source => add_up(&activity, source).saturating_add(adj),
        };
        values.push((b.id, value));
        r.line(
            b.kind,
            b.label,
            1,
            vec![Cell::Text(b.id.to_string()), Cell::Money(value)],
            None,
        );
    }
    r
}

/// Net VAT payable (or refundable, if negative) on the return for `from` through `to`.
pub fn vat_return_net(company: &Company, from: Date, to: Date) -> Money {
    let report = vat_return(company, from, to);
    report
        .rows
        .iter()
        .rev()
        .find(|row| row.kind == RowKind::Total)
        .and_then(|row| match row.cells.get(1) {
            Some(Cell::Money(m)) => Some(*m),
            _ => None,
        })
        .unwrap_or(Money::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledgercraft_core::Qty;
    use ledgercraft_ledger::{
        AccountLine, Bill, Contact, Invoice, NewVatCode, SalesLine, TaxRate, TxnBody, VatSetup,
    };

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn boxed(r: &Report, id: &str) -> Money {
        r.rows
            .iter()
            .find(|row| row.cells.first() == Some(&Cell::Text(id.into())))
            .and_then(|row| match row.cells.get(1) {
                Some(Cell::Money(m)) => Some(*m),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn vat201_adds_up_output_and_input_tax() {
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
                    rate: TaxRate::parse("15").unwrap(),
                },
                NewVatCode {
                    name: "Zero-rated".into(),
                    kind: VatKind::ZeroRated,
                    rate: TaxRate::ZERO,
                },
            ],
        })
        .unwrap();
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let standard = c.vat_codes[0].id;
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
        let line = |amount: i64| SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(amount),
            account: id(&c, "Service Income"),
            taxable: true,
        };
        let vat = c
            .vat_detail(
                d("2026-11-10"),
                false,
                &[
                    (Money::from_dollars(10_000), Some(standard)),
                    (Money::from_dollars(500), Some(zero)),
                ],
            )
            .unwrap();
        let invoice = TxnBody::Invoice(Invoice {
            customer,
            due_date: d("2026-12-10"),
            ar_account: id(&c, "Accounts Receivable"),
            lines: vec![line(10_000), line(500)],
            tax: None,
            ship_to: None,
            vat,
        });
        c.post(d("2026-11-10"), "1", "", invoice).unwrap();
        let bill_vat = c
            .vat_detail(
                d("2026-11-12"),
                true,
                &[
                    (Money::from_dollars(23_000), Some(standard)),
                    (Money::from_dollars(1_150), Some(standard)),
                ],
            )
            .unwrap();
        let bill = TxnBody::Bill(Bill {
            vendor,
            due_date: d("2026-12-12"),
            ap_account: id(&c, "Accounts Payable"),
            lines: vec![
                AccountLine {
                    account: id(&c, "Equipment"),
                    description: "Inverter".into(),
                    amount: Money::from_dollars(23_000),
                },
                AccountLine {
                    account: id(&c, "Office Supplies"),
                    description: String::new(),
                    amount: Money::from_dollars(1_150),
                },
            ],
            vat: bill_vat,
        });
        c.post(d("2026-11-12"), "", "", bill).unwrap();

        let r = vat_return(&c, d("2026-11-01"), d("2026-12-31"));
        assert_eq!(boxed(&r, "1"), Money::from_dollars(11_500));
        assert_eq!(boxed(&r, "2"), Money::from_dollars(500));
        assert_eq!(boxed(&r, "4"), Money::from_dollars(1_500));
        assert_eq!(boxed(&r, "13"), Money::from_dollars(1_500));
        assert_eq!(boxed(&r, "14"), Money::from_dollars(3_000));
        assert_eq!(boxed(&r, "15"), Money::from_dollars(150));
        assert_eq!(boxed(&r, "19"), Money::from_dollars(3_150));
        // More input than output this period: a refund.
        assert_eq!(boxed(&r, "20"), Money::from_dollars(-1_650));
        // The control account holds the same: output less input.
        let control = c.vat.as_ref().unwrap().account;
        assert_eq!(
            c.account_balance(control, None),
            Money::from_dollars(-1_650)
        );
        assert!(r.period.contains("4123456789"));
    }

    #[test]
    fn uk_vat100_reports_net_sales_purchases_and_vat() {
        let mut c = Company::with_default_accounts("Thames Widgets Ltd");
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: "GB123456789".into(),
            inclusive: false,
            period_months: 3,
            period_end_month: 3,
            return_form: VatReturnForm::UkVat100,
            from: d("2026-01-01"),
            currency: Some("GBP".into()),
            codes: vec![
                NewVatCode {
                    name: "Standard 20%".into(),
                    kind: VatKind::Standard,
                    rate: TaxRate::parse("20").unwrap(),
                },
                NewVatCode {
                    name: "Zero-rated".into(),
                    kind: VatKind::ZeroRated,
                    rate: TaxRate::ZERO,
                },
            ],
        })
        .unwrap();
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let (std_id, zero_id) = (c.vat_codes[0].id, c.vat_codes[1].id);
        let cust = c
            .add_customer(Contact {
                name: "London Co".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Parts UK".into(),
                ..Contact::default()
            })
            .unwrap();
        let inv_vat = c
            .vat_detail(
                d("2026-02-10"),
                false,
                &[
                    (Money::from_dollars(1_000), Some(std_id)),
                    (Money::from_dollars(250), Some(zero_id)),
                    (Money::from_dollars(50), None), // outside scope: excluded from box 6
                ],
            )
            .unwrap();
        let line = |amt: i64| SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(amt),
            account: id(&c, "Service Income"),
            taxable: true,
        };
        c.post(
            d("2026-02-10"),
            "1",
            "",
            TxnBody::Invoice(Invoice {
                customer: cust,
                due_date: d("2026-03-10"),
                ar_account: id(&c, "Accounts Receivable"),
                lines: vec![line(1_000), line(250), line(50)],
                tax: None,
                ship_to: None,
                vat: inv_vat,
            }),
        )
        .unwrap();
        // Bill inclusive of 20% VAT: 600 = 500 net + 100 VAT; plus 100 No VAT (excluded from box 7).
        let bill_vat = c
            .vat_detail(
                d("2026-02-15"),
                true,
                &[
                    (Money::from_dollars(600), Some(std_id)),
                    (Money::from_dollars(100), None),
                ],
            )
            .unwrap();
        c.post(
            d("2026-02-15"),
            "",
            "",
            TxnBody::Bill(Bill {
                vendor: vend,
                due_date: d("2026-03-15"),
                ap_account: id(&c, "Accounts Payable"),
                lines: vec![
                    AccountLine {
                        account: id(&c, "Office Supplies"),
                        description: String::new(),
                        amount: Money::from_dollars(600),
                    },
                    AccountLine {
                        account: id(&c, "Office Supplies"),
                        description: "Outside scope".into(),
                        amount: Money::from_dollars(100),
                    },
                ],
                vat: bill_vat,
            }),
        )
        .unwrap();

        let r = vat_return(&c, d("2026-01-01"), d("2026-03-31"));
        assert_eq!(boxed(&r, "1"), Money::from_dollars(200));
        assert_eq!(boxed(&r, "2"), Money::ZERO);
        assert_eq!(boxed(&r, "3"), Money::from_dollars(200));
        assert_eq!(boxed(&r, "4"), Money::from_dollars(100));
        assert_eq!(boxed(&r, "5"), Money::from_dollars(100));
        // Box 6 & 7 are net (excl. VAT) and exclude NoVat lines.
        assert_eq!(boxed(&r, "6"), Money::from_dollars(1_250));
        assert_eq!(boxed(&r, "7"), Money::from_dollars(500));
        assert_eq!(boxed(&r, "8"), Money::ZERO);
        assert_eq!(boxed(&r, "9"), Money::ZERO);
    }

    #[test]
    fn au_bas_splits_exports_gst_free_and_capital_purchases() {
        let mut c = Company::with_default_accounts("Sydney Solar Pty Ltd");
        c.enable_vat(&VatSetup {
            label: "GST".into(),
            number: "12345678901".into(),
            inclusive: true,
            period_months: 3,
            period_end_month: 3,
            return_form: VatReturnForm::AuBas,
            from: d("2026-01-01"),
            currency: Some("AUD".into()),
            codes: vec![
                NewVatCode {
                    name: "GST 10%".into(),
                    kind: VatKind::Standard,
                    rate: TaxRate::parse("10").unwrap(),
                },
                NewVatCode {
                    name: "GST-free".into(),
                    kind: VatKind::ZeroRated,
                    rate: TaxRate::ZERO,
                },
                NewVatCode {
                    name: "Export (GST-free)".into(),
                    kind: VatKind::ZeroRatedExport,
                    rate: TaxRate::ZERO,
                },
            ],
        })
        .unwrap();
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let (gst, free, export) = (c.vat_codes[0].id, c.vat_codes[1].id, c.vat_codes[2].id);
        let cust = c
            .add_customer(Contact {
                name: "Aus Client".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Aus Supplier".into(),
                ..Contact::default()
            })
            .unwrap();
        let inv_vat = c
            .vat_detail(
                d("2026-02-01"),
                true,
                &[
                    (Money::from_dollars(1_100), Some(gst)),
                    (Money::from_dollars(200), Some(free)),
                    (Money::from_dollars(300), Some(export)),
                ],
            )
            .unwrap();
        let line = |amt: i64| SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(amt),
            account: id(&c, "Service Income"),
            taxable: true,
        };
        c.post(
            d("2026-02-01"),
            "1",
            "",
            TxnBody::Invoice(Invoice {
                customer: cust,
                due_date: d("2026-03-01"),
                ar_account: id(&c, "Accounts Receivable"),
                lines: vec![line(1_100), line(200), line(300)],
                tax: None,
                ship_to: None,
                vat: inv_vat,
            }),
        )
        .unwrap();
        let bill_vat = c
            .vat_detail(
                d("2026-02-05"),
                true,
                &[
                    (Money::from_dollars(550), Some(gst)),
                    (Money::from_dollars(220), Some(gst)),
                ],
            )
            .unwrap();
        c.post(
            d("2026-02-05"),
            "",
            "",
            TxnBody::Bill(Bill {
                vendor: vend,
                due_date: d("2026-03-05"),
                ap_account: id(&c, "Accounts Payable"),
                lines: vec![
                    AccountLine {
                        account: id(&c, "Equipment"),
                        description: String::new(),
                        amount: Money::from_dollars(550),
                    },
                    AccountLine {
                        account: id(&c, "Office Supplies"),
                        description: String::new(),
                        amount: Money::from_dollars(220),
                    },
                ],
                vat: bill_vat,
            }),
        )
        .unwrap();

        let r = vat_return(&c, d("2026-01-01"), d("2026-03-31"));
        assert_eq!(boxed(&r, "G1"), Money::from_dollars(1_600));
        assert_eq!(boxed(&r, "G2"), Money::from_dollars(300));
        assert_eq!(boxed(&r, "G3"), Money::from_dollars(200));
        assert_eq!(boxed(&r, "G10"), Money::from_dollars(550));
        assert_eq!(boxed(&r, "G11"), Money::from_dollars(220));
        assert_eq!(boxed(&r, "1A"), Money::from_dollars(100));
        assert_eq!(boxed(&r, "1B"), Money::from_dollars(70));
        assert_eq!(boxed(&r, "Net"), Money::from_dollars(30));
    }

    #[test]
    fn nz_gst101_computes_boxes_5_through_15() {
        let mut c = Company::with_default_accounts("Kiwi Builders Ltd");
        c.enable_vat(&VatSetup {
            label: "GST".into(),
            number: "123-456-789".into(),
            inclusive: true,
            period_months: 2,
            period_end_month: 2,
            return_form: VatReturnForm::NzGst101,
            from: d("2026-01-01"),
            currency: Some("NZD".into()),
            codes: vec![
                NewVatCode {
                    name: "GST 15%".into(),
                    kind: VatKind::Standard,
                    rate: TaxRate::parse("15").unwrap(),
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
        let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
        let (gst, zero, exempt) = (c.vat_codes[0].id, c.vat_codes[1].id, c.vat_codes[2].id);
        let cust = c
            .add_customer(Contact {
                name: "Auckland Client".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Timber NZ".into(),
                ..Contact::default()
            })
            .unwrap();
        let inv_vat = c
            .vat_detail(
                d("2026-01-15"),
                true,
                &[
                    (Money::from_dollars(2_300), Some(gst)),
                    (Money::from_dollars(400), Some(zero)),
                    (Money::from_dollars(100), Some(exempt)), // excluded from GST101A box 5
                ],
            )
            .unwrap();
        let line = |amt: i64| SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(amt),
            account: id(&c, "Service Income"),
            taxable: true,
        };
        c.post(
            d("2026-01-15"),
            "1",
            "",
            TxnBody::Invoice(Invoice {
                customer: cust,
                due_date: d("2026-02-15"),
                ar_account: id(&c, "Accounts Receivable"),
                lines: vec![line(2_300), line(400), line(100)],
                tax: None,
                ship_to: None,
                vat: inv_vat,
            }),
        )
        .unwrap();
        let bill_vat = c
            .vat_detail(
                d("2026-01-20"),
                true,
                &[(Money::from_dollars(1_150), Some(gst))],
            )
            .unwrap();
        c.post(
            d("2026-01-20"),
            "",
            "",
            TxnBody::Bill(Bill {
                vendor: vend,
                due_date: d("2026-02-20"),
                ap_account: id(&c, "Accounts Payable"),
                lines: vec![AccountLine {
                    account: id(&c, "Office Supplies"),
                    description: String::new(),
                    amount: Money::from_dollars(1_150),
                }],
                vat: bill_vat,
            }),
        )
        .unwrap();

        let r = vat_return(&c, d("2026-01-01"), d("2026-02-28"));
        assert_eq!(boxed(&r, "5"), Money::from_dollars(2_700));
        assert_eq!(boxed(&r, "6"), Money::from_dollars(400));
        assert_eq!(boxed(&r, "7"), Money::from_dollars(2_300));
        assert_eq!(boxed(&r, "8"), Money::from_dollars(300));
        assert_eq!(boxed(&r, "9"), Money::ZERO);
        assert_eq!(boxed(&r, "10"), Money::from_dollars(300));
        assert_eq!(boxed(&r, "11"), Money::from_dollars(1_150));
        assert_eq!(boxed(&r, "12"), Money::from_dollars(150));
        assert_eq!(boxed(&r, "13"), Money::ZERO);
        assert_eq!(boxed(&r, "14"), Money::from_dollars(150));
        assert_eq!(boxed(&r, "15"), Money::from_dollars(150));
    }

    #[test]
    fn vat201_adjustments_flow_into_boxes_5_through_12_and_16_through_18() {
        let mut c = Company::with_default_accounts("KZN Guest House");
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: "4123456789".into(),
            inclusive: false,
            period_months: 2,
            period_end_month: 2,
            return_form: VatReturnForm::Vat201,
            from: d("2018-04-01"),
            currency: Some("ZAR".into()),
            codes: vec![NewVatCode {
                name: "Standard 15%".into(),
                kind: VatKind::Standard,
                rate: TaxRate::parse("15").unwrap(),
            }],
        })
        .unwrap();
        // Box 5: R10,000 accommodation > 28 days (excl. VAT) -> Box 6 = 60% = R6,000.
        c.add_vat_adjustment(
            d("2026-11-15"),
            "5",
            Money::from_dollars(10_000),
            "Long stay",
        )
        .unwrap();
        // Box 7: R4,000 accommodation <= 28 days (excl. VAT) -> Box 8 = R10,000 -> Box 9 = 15% = R1,500.
        c.add_vat_adjustment(
            d("2026-11-20"),
            "7",
            Money::from_dollars(4_000),
            "Short stay",
        )
        .unwrap();
        // Box 10: R2,300 change in use (incl. VAT) -> Box 11 = 15/115 = R300.
        c.add_vat_adjustment(
            d("2026-12-01"),
            "10",
            Money::from_dollars(2_300),
            "Private use",
        )
        .unwrap();
        // Box 12: R200 imported services output tax.
        c.add_vat_adjustment(
            d("2026-12-05"),
            "12",
            Money::from_dollars(200),
            "Imported service",
        )
        .unwrap();
        // Input adjustments: Box 16 = R100, Box 17 (bad debts) = R450, Box 18 = R50.
        c.add_vat_adjustment(
            d("2026-12-10"),
            "16",
            Money::from_dollars(100),
            "Change in use",
        )
        .unwrap();
        c.add_vat_adjustment(d("2026-12-11"), "17", Money::from_dollars(450), "Bad debt")
            .unwrap();
        c.add_vat_adjustment(d("2026-12-12"), "18", Money::from_dollars(50), "Other")
            .unwrap();
        // Outside the period: ignored.
        c.add_vat_adjustment(
            d("2026-10-31"),
            "12",
            Money::from_dollars(9_999),
            "Prior period",
        )
        .unwrap();

        let r = vat_return(&c, d("2026-11-01"), d("2026-12-31"));
        assert_eq!(boxed(&r, "5"), Money::from_dollars(10_000));
        assert_eq!(boxed(&r, "6"), Money::from_dollars(6_000));
        assert_eq!(boxed(&r, "7"), Money::from_dollars(4_000));
        assert_eq!(boxed(&r, "8"), Money::from_dollars(10_000));
        assert_eq!(boxed(&r, "9"), Money::from_dollars(1_500));
        assert_eq!(boxed(&r, "10"), Money::from_dollars(2_300));
        assert_eq!(boxed(&r, "11"), Money::from_dollars(300));
        assert_eq!(boxed(&r, "12"), Money::from_dollars(200));
        // Total output = 1,500 + 300 + 200 = 2,000
        assert_eq!(boxed(&r, "13"), Money::from_dollars(2_000));
        assert_eq!(boxed(&r, "16"), Money::from_dollars(100));
        assert_eq!(boxed(&r, "17"), Money::from_dollars(450));
        assert_eq!(boxed(&r, "18"), Money::from_dollars(50));
        // Total input = 100 + 450 + 50 = 600
        assert_eq!(boxed(&r, "19"), Money::from_dollars(600));
        // Payable = 2,000 - 600 = 1,400
        assert_eq!(boxed(&r, "20"), Money::from_dollars(1_400));
        assert_eq!(
            vat_return_net(&c, d("2026-11-01"), d("2026-12-31")),
            Money::from_dollars(1_400)
        );
    }

    #[test]
    fn adjustments_do_not_bleed_into_non_adjustment_boxes() {
        let mut c = Company::with_default_accounts("Switch Co");
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: String::new(),
            inclusive: true,
            period_months: 2,
            period_end_month: 12,
            return_form: VatReturnForm::Vat201,
            from: d("2026-01-01"),
            currency: None,
            codes: vec![NewVatCode {
                name: "Standard 15%".into(),
                kind: VatKind::Standard,
                rate: TaxRate::parse("15").unwrap(),
            }],
        })
        .unwrap();
        // Box "5" is an adjustment box on VAT201, but total sales on NZ GST101.
        c.add_vat_adjustment(
            d("2026-12-01"),
            "5",
            Money::from_dollars(10_000),
            "VAT201 accommodation",
        )
        .unwrap();
        c.vat.as_mut().unwrap().return_form = VatReturnForm::NzGst101;

        let r = vat_return(&c, d("2026-11-01"), d("2026-12-31"));
        assert_eq!(boxed(&r, "5"), Money::ZERO);
    }

    #[test]
    fn a_company_without_vat_says_so() {
        let c = Company::with_default_accounts("US Co");
        let r = vat_return(&c, d("2026-01-01"), d("2026-12-31"));
        assert_eq!(r.rows.len(), 1);
    }
}
