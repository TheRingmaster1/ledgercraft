//! The VAT return: what the period's sales and purchases add up to in the
//! boxes of the company's return form.
//!
//! Each form's layout is data ([`Layout`]): boxes with a number, a label and
//! where their amount comes from, so another country's return is a new table,
//! not new code. South Africa's VAT201 comes first; Summary suits anywhere.
//!
//! The VAT201 boxes filled are the ones the books can work out: supplies at
//! the standard rate (1, 1A), zero-rated (2, 2A), exempt (3), their output
//! tax (4, 4A, 13), input tax on capital and other purchases (14, 15, 19)
//! and the VAT payable or refundable (20). Adjustments (boxes 5–12, 16–18)
//! are left for the person filing to add, and the return should be checked
//! against SARS's current form before it is filed.

use ledgercraft_core::{Date, Money};
use ledgercraft_ledger::{Company, VatActivity, VatKind, VatReturnForm, VatSide};

use crate::{Cell, Report, RowKind};

/// What a box adds up.
#[derive(Clone, Copy, Debug)]
enum Source {
    /// Sales of these kinds (`capital`: only capital items, only others, or
    /// both): their value including VAT, or their VAT.
    Sales {
        kinds: &'static [VatKind],
        capital: Option<bool>,
        vat: bool,
    },
    /// Purchases (any kind that carries VAT): value or VAT.
    Purchases { capital: Option<bool>, vat: bool },
    /// Other boxes added up.
    Sum(&'static [&'static str]),
    /// One box less another.
    Less(&'static str, &'static str),
    /// A heading over the boxes below it.
    Heading,
}

#[derive(Clone, Copy, Debug)]
struct ReturnBox {
    id: &'static str,
    label: &'static str,
    source: Source,
}

type Layout = &'static [ReturnBox];

const fn rb(id: &'static str, label: &'static str, source: Source) -> ReturnBox {
    ReturnBox { id, label, source }
}

const STANDARD: &[VatKind] = &[VatKind::Standard];

/// South Africa's VAT201, the boxes the books fill.
const VAT201: Layout = &[
    rb("", "Calculation of output tax", Source::Heading),
    rb(
        "1",
        "Standard rate (excluding capital goods and/or services)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(false),
            vat: false,
        },
    ),
    rb(
        "1A",
        "Standard rate (only capital goods and/or services)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(true),
            vat: false,
        },
    ),
    rb(
        "2",
        "Zero rate (excluding goods exported)",
        Source::Sales {
            kinds: &[VatKind::ZeroRated],
            capital: None,
            vat: false,
        },
    ),
    rb(
        "2A",
        "Zero rate (only exported goods)",
        Source::Sales {
            kinds: &[VatKind::ZeroRatedExport],
            capital: None,
            vat: false,
        },
    ),
    rb(
        "3",
        "Exempt and non-supplies",
        Source::Sales {
            kinds: &[VatKind::Exempt, VatKind::NoVat],
            capital: None,
            vat: false,
        },
    ),
    rb(
        "4",
        "Output tax on standard rate supplies (box 1)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(false),
            vat: true,
        },
    ),
    rb(
        "4A",
        "Output tax on capital goods and/or services (box 1A)",
        Source::Sales {
            kinds: STANDARD,
            capital: Some(true),
            vat: true,
        },
    ),
    rb("13", "Total output tax", Source::Sum(&["4", "4A"])),
    rb(
        "",
        "Calculation of input tax (input tax to be deducted)",
        Source::Heading,
    ),
    rb(
        "14",
        "Capital goods and/or services supplied to you",
        Source::Purchases {
            capital: Some(true),
            vat: true,
        },
    ),
    rb(
        "15",
        "Other goods and/or services supplied to you (not capital goods)",
        Source::Purchases {
            capital: Some(false),
            vat: true,
        },
    ),
    rb("19", "Total input tax", Source::Sum(&["14", "15"])),
    rb("20", "VAT payable / (refundable)", Source::Less("13", "19")),
];

const ALL_KINDS: &[VatKind] = &VatKind::ALL;
const TAXABLE: &[VatKind] = &[
    VatKind::Standard,
    VatKind::ZeroRated,
    VatKind::ZeroRatedExport,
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
            vat: false,
        },
    ),
    rb(
        "B",
        "Exempt and other sales",
        Source::Sales {
            kinds: &[VatKind::Exempt, VatKind::NoVat],
            capital: None,
            vat: false,
        },
    ),
    rb(
        "C",
        "Output tax",
        Source::Sales {
            kinds: ALL_KINDS,
            capital: None,
            vat: true,
        },
    ),
    rb("", "Purchases", Source::Heading),
    rb(
        "D",
        "Purchases (including tax)",
        Source::Purchases {
            capital: None,
            vat: false,
        },
    ),
    rb(
        "E",
        "Input tax",
        Source::Purchases {
            capital: None,
            vat: true,
        },
    ),
    rb("F", "Tax payable / (refundable)", Source::Less("C", "E")),
];

fn layout(form: VatReturnForm) -> Layout {
    match form {
        VatReturnForm::Vat201 => VAT201,
        VatReturnForm::Summary => SUMMARY,
    }
}

fn add_up(activity: &[VatActivity], source: Source) -> Money {
    let pick = |a: &&VatActivity| match source {
        Source::Sales { kinds, capital, .. } => {
            a.side == VatSide::Sales
                && kinds.contains(&a.kind)
                && capital.is_none_or(|c| c == a.capital)
        }
        Source::Purchases { capital, .. } => {
            a.side == VatSide::Purchases
                && a.kind != VatKind::NoVat
                && capital.is_none_or(|c| c == a.capital)
        }
        _ => false,
    };
    let vat = matches!(
        source,
        Source::Sales { vat: true, .. } | Source::Purchases { vat: true, .. }
    );
    activity
        .iter()
        .filter(pick)
        .map(|a| if vat { a.vat } else { a.gross })
        .fold(Money::ZERO, Money::saturating_add)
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
    let mut values: Vec<(&str, Money)> = Vec::new();
    for b in layout(settings.return_form) {
        let get = |id: &str, values: &[(&str, Money)]| {
            values
                .iter()
                .find(|(k, _)| *k == id)
                .map_or(Money::ZERO, |(_, m)| *m)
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
            source => add_up(&activity, source),
        };
        values.push((b.id, value));
        let kind = match b.source {
            Source::Sum(_) => RowKind::Subtotal,
            Source::Less(..) => RowKind::Total,
            _ => RowKind::Detail,
        };
        r.line(
            kind,
            b.label,
            1,
            vec![Cell::Text(b.id.to_string()), Cell::Money(value)],
            None,
        );
    }
    r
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
        let boxed = |id: &str| {
            r.rows
                .iter()
                .find(|row| row.cells.first() == Some(&Cell::Text(id.into())))
                .and_then(|row| match row.cells.get(1) {
                    Some(Cell::Money(m)) => Some(*m),
                    _ => None,
                })
                .unwrap()
        };
        assert_eq!(boxed("1"), Money::from_dollars(11_500));
        assert_eq!(boxed("2"), Money::from_dollars(500));
        assert_eq!(boxed("4"), Money::from_dollars(1_500));
        assert_eq!(boxed("13"), Money::from_dollars(1_500));
        assert_eq!(boxed("14"), Money::from_dollars(3_000));
        assert_eq!(boxed("15"), Money::from_dollars(150));
        assert_eq!(boxed("19"), Money::from_dollars(3_150));
        // More input than output this period: a refund.
        assert_eq!(boxed("20"), Money::from_dollars(-1_650));
        // The control account holds the same: output less input.
        let control = c.vat.as_ref().unwrap().account;
        assert_eq!(
            c.account_balance(control, None),
            Money::from_dollars(-1_650)
        );
        assert!(r.period.contains("4123456789"));
    }

    #[test]
    fn a_company_without_vat_says_so() {
        let c = Company::with_default_accounts("US Co");
        let r = vat_return(&c, d("2026-01-01"), d("2026-12-31"));
        assert_eq!(r.rows.len(), 1);
    }
}
