#![cfg(test)]

use ledgercraft_core::{Date, Money, Qty};
use ledgercraft_ledger::{
    AccountLine, AccountType, Applied, Bill, BudgetLine, Check, Company, Contact, CreditMemo,
    Invoice, Party, ReceivePayment, SalesLine, SalesReceipt, TxnBody,
};
use ledgercraft_reports::{
    ap_aging, ar_aging, balance_sheet, budget_vs_actual, profit_and_loss, profit_and_loss_by_class,
    profit_and_loss_by_customer, profit_and_loss_by_month, trial_balance, Cell, RowKind,
};

fn d(s: &str) -> Date {
    Date::parse(s).unwrap()
}

fn books() -> Company {
    let mut c = Company::with_default_accounts("Report Co");
    let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
    let cust = c
        .add_customer(Contact {
            name: "Zed".into(),
            ..Contact::default()
        })
        .unwrap();
    let vend = c
        .add_vendor(Contact {
            name: "Landlord".into(),
            ..Contact::default()
        })
        .unwrap();
    // Last year: 1,000 of income.
    let inv = TxnBody::Invoice(Invoice {
        vat: None,
        customer: cust,
        due_date: d("2025-07-01"),
        ar_account: id(&c, "Accounts Receivable"),
        ship_to: None,
        tax: None,
        lines: vec![SalesLine {
            item: None,
            description: String::new(),
            qty: Qty::ONE,
            rate: Money::from_dollars(1000),
            taxable: true,
            account: id(&c, "Service Income"),
        }],
    });
    c.post(d("2025-06-01"), "1", "", inv).unwrap();
    // This year: 300 rent by check, 200 bill unpaid.
    let check = TxnBody::Check(Check {
        vat: None,
        payee: None,
        pay_from: id(&c, "Checking"),
        lines: vec![AccountLine {
            account: id(&c, "Rent"),
            description: String::new(),
            amount: Money::from_dollars(300),
        }],
    });
    c.post(d("2026-02-01"), "101", "", check).unwrap();
    let bill = TxnBody::Bill(Bill {
        vat: None,
        vendor: vend,
        due_date: d("2026-03-01"),
        ap_account: id(&c, "Accounts Payable"),
        lines: vec![AccountLine {
            account: id(&c, "Utilities"),
            description: String::new(),
            amount: Money::from_dollars(200),
        }],
    });
    c.post(d("2026-02-15"), "", "", bill).unwrap();
    c
}

fn last_money(r: &ledgercraft_reports::Report, label: &str) -> Money {
    let row = r.rows.iter().rev().find(|row| row.label == label).unwrap();
    match row.cells.last() {
        Some(Cell::Money(m)) => *m,
        _ => Money::ZERO,
    }
}

#[test]
fn trial_balance_balances() {
    let r = trial_balance(&books(), d("2026-12-31"));
    let total = r.rows.last().unwrap();
    assert_eq!(total.kind, RowKind::Total);
    assert_eq!(total.cells[0], total.cells[1]);
    assert_eq!(total.cells[0], Cell::Money(Money::from_dollars(1500)));
}

#[test]
fn profit_and_loss_for_the_year() {
    let r = profit_and_loss(&books(), d("2026-01-01"), d("2026-12-31"));
    assert_eq!(last_money(&r, "Total Income"), Money::ZERO);
    assert_eq!(last_money(&r, "Total Expenses"), Money::from_dollars(500));
    assert_eq!(last_money(&r, "Net Income"), Money::from_dollars(-500));
}

#[test]
fn balance_sheet_balances_with_retained_earnings() {
    let r = balance_sheet(&books(), d("2026-12-31"));
    // Assets: AR 1000 − checking 300 = 700. Liabilities: AP 200.
    assert_eq!(last_money(&r, "Total Assets"), Money::from_dollars(700));
    assert_eq!(
        last_money(&r, "Total Liabilities"),
        Money::from_dollars(200)
    );
    assert_eq!(
        last_money(&r, "3900 · Retained Earnings"),
        Money::from_dollars(1000)
    );
    assert_eq!(last_money(&r, "Net Income"), Money::from_dollars(-500));
    assert_eq!(
        last_money(&r, "Total Liabilities and Equity"),
        Money::from_dollars(700)
    );
}

#[test]
fn aging_buckets() {
    let c = books();
    let ar = ar_aging(&c, d("2025-09-15"));
    assert_eq!(ar.rows[0].label, "Zed");
    assert_eq!(ar.rows[0].cells[3], Cell::Money(Money::from_dollars(1000))); // 76 days → 61-90
    let ap = ap_aging(&c, d("2026-02-20"));
    assert_eq!(ap.rows[0].cells[0], Cell::Money(Money::from_dollars(200))); // not yet due
    let csv = ap.to_csv();
    assert!(csv.starts_with("Vendor,Current,"));
    assert!(csv.contains("Landlord,200.00,"));
}

#[test]
fn register_and_transaction_list_rows_point_at_their_transactions() {
    let c = books();
    let checking = c.account_by_name("Checking").unwrap().id;
    let register = ledgercraft_reports::account_register(&c, checking);
    let detail: Vec<_> = register
        .rows
        .iter()
        .filter(|r| r.kind == RowKind::Detail)
        .collect();
    assert!(!detail.is_empty());
    assert!(detail.iter().all(|r| r.txn.is_some()));
    let list = ledgercraft_reports::transaction_list(&c, d("2025-01-01"), d("2026-12-31"));
    let ids: Vec<_> = list.rows.iter().filter_map(|r| r.txn).collect();
    assert_eq!(ids.len(), c.transactions.len());
    assert!(ids.iter().all(|id| c.txn(*id).is_some()));
}

/// Sub-accounts sit under their parent, which gets a total line.
#[test]
fn sub_accounts_are_totalled_under_their_parent() {
    let mut c = books();
    let rent = c.account_by_name("Rent").unwrap().id;
    let storage = c
        .add_account(
            "6310",
            "Storage unit",
            ledgercraft_ledger::AccountType::Expense,
            "",
        )
        .unwrap();
    c.set_account_parent(storage, Some(rent)).unwrap();
    let check = TxnBody::Check(Check {
        vat: None,
        payee: None,
        pay_from: c.account_by_name("Checking").unwrap().id,
        lines: vec![AccountLine {
            account: storage,
            description: String::new(),
            amount: Money::from_dollars(50),
        }],
    });
    c.post(d("2026-02-02"), "102", "", check).unwrap();
    let r = profit_and_loss(&c, d("2026-01-01"), d("2026-12-31"));
    let labels: Vec<&str> = r.rows.iter().map(|row| row.label.as_str()).collect();
    let at = labels.iter().position(|l| *l == "6300 · Rent").unwrap();
    // The heading, Rent's own 300, the 50 under it, then the total of 350.
    assert_eq!(r.rows[at].kind, RowKind::Section);
    assert_eq!(labels[at + 1], "6300 · Rent");
    assert_eq!(labels[at + 2], "6310 · Storage unit");
    assert_eq!(labels[at + 3], "Total 6300 · Rent");
    assert_eq!(
        last_money(&r, "Total 6300 · Rent"),
        Money::from_dollars(350)
    );
    assert!(r.rows[at + 2].indent > r.rows[at].indent);
    // The Trial Balance lists it with its parent's name.
    let tb = trial_balance(&c, d("2026-12-31"));
    assert!(tb
        .rows
        .iter()
        .any(|row| row.label == "6310 · Rent:Storage unit"));
}

#[test]
fn profit_and_loss_by_class_splits_the_columns() {
    let mut c = books();
    let shop = c.add_class("Shop").unwrap();
    c.add_class("Never used").unwrap();
    let check = c
        .transactions
        .iter()
        .find(|t| t.number == "101")
        .unwrap()
        .id;
    c.set_txn_class(check, Some(shop)).unwrap();
    let r = profit_and_loss_by_class(&c, d("2026-01-01"), d("2026-12-31"));
    // Classes with no activity in the period get no column.
    assert_eq!(r.columns, ["Shop", "Unclassified", "Total"]);
    let row = |label: &str| {
        r.rows
            .iter()
            .find(|row| row.label.ends_with(label))
            .unwrap()
            .cells
            .clone()
    };
    let m = |n: i64| Cell::Money(Money::from_dollars(n));
    assert_eq!(row("Rent"), [m(300), m(0), m(300)]);
    assert_eq!(row("Utilities"), [m(0), m(200), m(200)]);
    assert_eq!(row("Net Income"), [m(-300), m(-200), m(-500)]);
    // The Total column is the plain Profit & Loss.
    let plain = profit_and_loss(&c, d("2026-01-01"), d("2026-12-31"));
    assert_eq!(
        last_money(&r, "Net Income"),
        last_money(&plain, "Net Income")
    );
}

#[test]
fn profit_and_loss_by_month_spans_years_subaccounts_and_limits() {
    let mut c = books();
    let rent = c.account_by_name("Rent").unwrap().id;
    let parking = c
        .add_account("6320", "Parking", AccountType::Expense, "")
        .unwrap();
    c.set_account_parent(parking, Some(rent)).unwrap();
    let checking = c.account_by_name("Checking").unwrap().id;
    let service = c.account_by_name("Service Income").unwrap().id;
    let zed = c.customers[0].id;

    // Cross-year invoice in Nov 2025 and check in Jan 2026 + sub-account check in Feb 2026.
    c.post(
        d("2025-11-15"),
        "2",
        "",
        TxnBody::Invoice(Invoice {
            vat: None,
            customer: zed,
            due_date: d("2025-12-15"),
            ar_account: c.account_by_name("Accounts Receivable").unwrap().id,
            ship_to: None,
            tax: None,
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(800),
                taxable: true,
                account: service,
            }],
        }),
    )
    .unwrap();
    c.post(
        d("2026-02-20"),
        "102",
        "",
        TxnBody::Check(Check {
            vat: None,
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: parking,
                description: String::new(),
                amount: Money::from_dollars(50),
            }],
        }),
    )
    .unwrap();

    let r = profit_and_loss_by_month(&c, d("2025-11-01"), d("2026-02-28"));
    assert_eq!(
        r.columns,
        ["Nov 2025", "Dec 2025", "Jan 2026", "Feb 2026", "Total"]
    );
    let m = |n: i64| Cell::Money(Money::from_dollars(n));
    let row = |label: &str| {
        r.rows
            .iter()
            .find(|row| row.label == label)
            .unwrap()
            .cells
            .clone()
    };
    assert_eq!(row("Total 6300 · Rent"), [m(0), m(0), m(0), m(350), m(350)]);
    assert_eq!(row("Net Income"), [m(800), m(0), m(0), m(-550), m(250)]);

    let plain = profit_and_loss(&c, d("2025-11-01"), d("2026-02-28"));
    assert_eq!(
        last_money(&r, "Net Income"),
        last_money(&plain, "Net Income")
    );

    // Reversed date range returns Total-only zeroed report without panicking.
    let reversed = profit_and_loss_by_month(&c, d("2026-05-01"), d("2026-01-01"));
    assert_eq!(reversed.columns, ["Total"]);
    assert_eq!(last_money(&reversed, "Net Income"), Money::ZERO);

    // Huge date span is capped cleanly with a "Later" bucket while Total still matches P&L.
    let capped = profit_and_loss_by_month(&c, d("2010-01-01"), d("2030-12-31"));
    assert_eq!(capped.columns.len(), 121);
    assert_eq!(capped.columns[119], "Later");
    assert_eq!(capped.columns[120], "Total");
    let plain_long = profit_and_loss(&c, d("2010-01-01"), d("2030-12-31"));
    assert_eq!(
        last_money(&capped, "Net Income"),
        last_money(&plain_long, "Net Income")
    );
}

#[test]
fn profit_and_loss_by_customer_splits_and_omits_balance_sheet_only_customers() {
    let mut c = Company::with_default_accounts("Customer P&L");
    let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
    let ar = id(&c, "Accounts Receivable");
    let checking = id(&c, "Checking");
    let sales = id(&c, "Sales");
    let rent = id(&c, "Rent");

    let alpha = c
        .add_customer(Contact {
            name: "Alpha Co".into(),
            ..Contact::default()
        })
        .unwrap();
    let beta = c
        .add_customer(Contact {
            name: "Beta Co".into(),
            ..Contact::default()
        })
        .unwrap();
    let paid_only = c
        .add_customer(Contact {
            name: "Gamma Paid Only".into(),
            ..Contact::default()
        })
        .unwrap();

    // Gamma Paid Only has an invoice in 2025 and ONLY a payment in 2026: no P&L column in 2026.
    let old_inv = c
        .post(
            d("2025-12-01"),
            "100",
            "",
            TxnBody::Invoice(Invoice {
                vat: None,
                customer: paid_only,
                due_date: d("2025-12-31"),
                ar_account: ar,
                ship_to: None,
                tax: None,
                lines: vec![SalesLine {
                    item: None,
                    description: String::new(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(400),
                    taxable: false,
                    account: sales,
                }],
            }),
        )
        .unwrap();
    c.post(
        d("2026-01-10"),
        "",
        "",
        TxnBody::ReceivePayment(ReceivePayment {
            customer: paid_only,
            deposit_to: checking,
            ar_account: ar,
            amount: Money::from_dollars(400),
            method: "ACH".into(),
            applied: vec![Applied {
                txn: old_inv,
                amount: Money::from_dollars(400),
            }],
        }),
    )
    .unwrap();

    // Alpha: $1,000 invoice + $200 credit memo = $800 net Sales.
    c.post(
        d("2026-02-01"),
        "101",
        "",
        TxnBody::Invoice(Invoice {
            vat: None,
            customer: alpha,
            due_date: d("2026-02-01"),
            ar_account: ar,
            ship_to: None,
            tax: None,
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(1000),
                taxable: false,
                account: sales,
            }],
        }),
    )
    .unwrap();
    c.post(
        d("2026-02-05"),
        "CM1",
        "",
        TxnBody::CreditMemo(CreditMemo {
            vat: None,
            customer: alpha,
            ar_account: ar,
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(200),
                taxable: false,
                account: sales,
            }],
            tax: None,
            applied: Vec::new(),
        }),
    )
    .unwrap();

    // Beta: $500 named SalesReceipt, plus $150 check assigned to Beta.
    c.post(
        d("2026-02-10"),
        "SR1",
        "",
        TxnBody::SalesReceipt(SalesReceipt {
            vat: None,
            customer: Some(beta),
            deposit_to: checking,
            method: "Card".into(),
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(500),
                taxable: false,
                account: sales,
            }],
            tax: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-02-11"),
        "501",
        "",
        TxnBody::Check(Check {
            vat: None,
            payee: Some(Party::Customer(beta)),
            pay_from: checking,
            lines: vec![AccountLine {
                account: rent,
                description: String::new(),
                amount: Money::from_dollars(150),
            }],
        }),
    )
    .unwrap();

    // Walk-in sales receipt (no customer) + general rent check -> No Customer.
    c.post(
        d("2026-02-12"),
        "SR2",
        "",
        TxnBody::SalesReceipt(SalesReceipt {
            vat: None,
            customer: None,
            deposit_to: checking,
            method: "Cash".into(),
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(300),
                taxable: false,
                account: sales,
            }],
            tax: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-02-15"),
        "502",
        "",
        TxnBody::Check(Check {
            vat: None,
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: rent,
                description: String::new(),
                amount: Money::from_dollars(600),
            }],
        }),
    )
    .unwrap();

    let r = profit_and_loss_by_customer(&c, d("2026-01-01"), d("2026-12-31"));
    assert_eq!(r.columns, ["Alpha Co", "Beta Co", "No Customer", "Total"]);
    let m = |n: i64| Cell::Money(Money::from_dollars(n));
    let row = |label: &str| {
        r.rows
            .iter()
            .find(|row| row.label.ends_with(label))
            .unwrap()
            .cells
            .clone()
    };
    assert_eq!(row("Sales"), [m(800), m(500), m(300), m(1600)]);
    assert_eq!(row("Rent"), [m(0), m(150), m(600), m(750)]);
    assert_eq!(row("Net Income"), [m(800), m(350), m(-300), m(850)]);
    let plain = profit_and_loss(&c, d("2026-01-01"), d("2026-12-31"));
    assert_eq!(
        last_money(&r, "Net Income"),
        last_money(&plain, "Net Income")
    );
}

#[test]
fn budget_vs_actual_calculates_variance_subaccounts_and_exact_percents() {
    let mut c = books();
    let sales = c.account_by_name("Sales").unwrap().id;
    let service = c.account_by_name("Service Income").unwrap().id;
    let rent = c.account_by_name("Rent").unwrap().id;
    let advertising = c.account_by_name("Advertising and Marketing").unwrap().id;
    let storage = c
        .add_account("6310", "Storage", AccountType::Expense, "")
        .unwrap();
    c.set_account_parent(storage, Some(rent)).unwrap();

    // Actuals in Jan-Feb 2026:
    // Service Income invoice $1,205
    let zed = c.customers[0].id;
    c.post(
        d("2026-01-15"),
        "20",
        "",
        TxnBody::Invoice(Invoice {
            vat: None,
            customer: zed,
            due_date: d("2026-02-15"),
            ar_account: c.account_by_name("Accounts Receivable").unwrap().id,
            ship_to: None,
            tax: None,
            lines: vec![SalesLine {
                item: None,
                description: String::new(),
                qty: Qty::ONE,
                rate: Money::from_dollars(1205),
                taxable: false,
                account: service,
            }],
        }),
    )
    .unwrap();
    // books() already has Rent $300 and Utilities $200 in Feb 2026 (unbudgeted Utilities).

    // Budget for Jan-Feb 2026:
    // - Service Income: $1,000 -> Actual $1,205 (120.5%)
    // - Sales: $500 -> Actual $0 (0.0%), budgeted row with 0 actual appears
    // - Storage (under Rent): $100 -> Actual $0; Rent total: Actual $300, Budget $100 (300.0%)
    // - Advertising: $250 -> Actual $0
    let mut service_m = [Money::ZERO; 12];
    service_m[0] = Money::from_dollars(500);
    service_m[1] = Money::from_dollars(500);
    let mut sales_m = [Money::ZERO; 12];
    sales_m[0] = Money::from_dollars(500);
    let mut storage_m = [Money::ZERO; 12];
    storage_m[1] = Money::from_dollars(100);
    let mut adv_m = [Money::ZERO; 12];
    adv_m[0] = Money::from_dollars(250);

    c.set_budget_period(
        2026,
        1,
        vec![
            BudgetLine {
                account: service,
                months: service_m,
            },
            BudgetLine {
                account: sales,
                months: sales_m,
            },
            BudgetLine {
                account: storage,
                months: storage_m,
            },
            BudgetLine {
                account: advertising,
                months: adv_m,
            },
        ],
    )
    .unwrap();

    let r = budget_vs_actual(&c, d("2026-01-01"), d("2026-02-28"));
    assert_eq!(
        r.columns,
        ["Actual", "Budget", "Over Budget", "% of Budget"]
    );
    let row = |label: &str| {
        r.rows
            .iter()
            .find(|row| row.label == label)
            .unwrap()
            .cells
            .clone()
    };
    let m = |n: i64| Cell::Money(Money::from_dollars(n));

    assert_eq!(
        row("4100 · Service Income"),
        [m(1205), m(1000), m(205), Cell::Percent(1205)]
    );
    assert_eq!(
        row("4000 · Sales"),
        [m(0), m(500), m(-500), Cell::Percent(0)]
    );
    assert_eq!(
        row("Total Income"),
        [m(1205), m(1500), m(-295), Cell::Percent(803)]
    );
    // Unbudgeted Utilities has Empty % of Budget.
    assert_eq!(row("6500 · Utilities"), [m(200), m(0), m(200), Cell::Empty]);
    // Sub-account rolls up under Rent total.
    assert_eq!(
        row("Total 6300 · Rent"),
        [m(300), m(100), m(200), Cell::Percent(3000)]
    );
    // Net Income: Actual = 1205 - 500 = 705; Budget = 1500 - 350 = 1150;
    // Over = -445; 705 / 1150 = 61.304...% -> 61.3%.
    assert_eq!(
        row("Net Income"),
        [m(705), m(1150), m(-445), Cell::Percent(613)]
    );

    let csv = r.to_csv();
    assert!(csv.contains("4100 · Service Income,1205.00,1000.00,205.00,120.5%"));
    assert!(csv.contains("6500 · Utilities,200.00,0.00,200.00,"));
    let text = r.to_text();
    assert!(text.contains("120.5%"));
}

#[test]
fn cash_basis_reports_and_reconciliation_across_statements() {
    use ledgercraft_ledger::{AccountingBasis, PayBill};
    use ledgercraft_reports::{
        balance_sheet_with, budget_vs_actual_with, comparison_period,
        profit_and_loss_by_class_with, profit_and_loss_by_customer_with,
        profit_and_loss_by_month_with, profit_and_loss_with, trial_balance_with, ComparePeriod,
        ReportOptions,
    };

    let mut c = Company::with_default_accounts("Cash Basis Co");
    let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
    let checking = id(&c, "Checking");
    let ar = id(&c, "Accounts Receivable");
    let ap = id(&c, "Accounts Payable");
    let sales = id(&c, "Sales");
    let rent = id(&c, "Rent");
    let shop = c.add_class("Shop").unwrap();
    let cust = c
        .add_customer(Contact {
            name: "Alpha Co".into(),
            ..Contact::default()
        })
        .unwrap();
    let vend = c
        .add_vendor(Contact {
            name: "Landlord".into(),
            ..Contact::default()
        })
        .unwrap();

    // Invoice $300 in Jan (Class Shop); paid $100 in Jan, $200 in Mar.
    let inv1 = c
        .post(
            d("2026-01-10"),
            "1",
            "",
            TxnBody::Invoice(Invoice {
                customer: cust,
                due_date: d("2026-02-10"),
                ar_account: ar,
                lines: vec![SalesLine {
                    item: None,
                    description: "Batch 1".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(300),
                    account: sales,
                    taxable: false,
                }],
                tax: None,
                ship_to: None,
                vat: None,
            }),
        )
        .unwrap();
    c.set_txn_class(inv1, Some(shop)).unwrap();

    // Unpaid invoice $400 in Feb (ignored on cash basis).
    c.post(
        d("2026-02-05"),
        "2",
        "",
        TxnBody::Invoice(Invoice {
            customer: cust,
            due_date: d("2026-03-05"),
            ar_account: ar,
            lines: vec![SalesLine {
                item: None,
                description: "Batch 2".into(),
                qty: Qty::ONE,
                rate: Money::from_dollars(400),
                account: sales,
                taxable: false,
            }],
            tax: None,
            ship_to: None,
            vat: None,
        }),
    )
    .unwrap();

    // Payments $100 (Jan) and $200 (Mar).
    for (dt, amt) in [("2026-01-20", 100), ("2026-03-15", 200)] {
        c.post(
            d(dt),
            "",
            "",
            TxnBody::ReceivePayment(ReceivePayment {
                customer: cust,
                deposit_to: checking,
                ar_account: ar,
                amount: Money::from_dollars(amt),
                method: "Check".into(),
                applied: vec![Applied {
                    txn: inv1,
                    amount: Money::from_dollars(amt),
                }],
            }),
        )
        .unwrap();
    }

    // Bill $250 in Feb: paid $100 in Mar, $150 unpaid.
    let bill1 = c
        .post(
            d("2026-02-10"),
            "B1",
            "",
            TxnBody::Bill(Bill {
                vendor: vend,
                due_date: d("2026-03-10"),
                ap_account: ap,
                lines: vec![AccountLine {
                    account: rent,
                    description: "Feb rent".into(),
                    amount: Money::from_dollars(250),
                }],
                vat: None,
            }),
        )
        .unwrap();
    c.post(
        d("2026-03-20"),
        "",
        "",
        TxnBody::PayBill(PayBill {
            vendor: vend,
            pay_from: checking,
            ap_account: ap,
            amount: Money::from_dollars(100),
            applied: vec![Applied {
                txn: bill1,
                amount: Money::from_dollars(100),
            }],
        }),
    )
    .unwrap();

    // Budget $200 Sales across Q1 for Budget vs. Actual test.
    let mut sales_m = [Money::ZERO; 12];
    sales_m[0] = Money::from_dollars(200);
    c.set_budget_period(
        2026,
        1,
        vec![BudgetLine {
            account: sales,
            months: sales_m,
        }],
    )
    .unwrap();

    let from = d("2026-01-01");
    let to = d("2026-03-31");
    let cash_opts = ReportOptions {
        basis: AccountingBasis::Cash,
        compare: ComparePeriod::None,
    };

    // Accrual P&L = $700 Sales - $250 Rent = $450.
    // Cash P&L    = $300 Sales - $100 Rent = $200.
    let pl_acc = profit_and_loss(&c, from, to);
    let pl_cash = profit_and_loss_with(&c, from, to, cash_opts);
    assert!(pl_acc.period.contains("Accrual Basis"));
    assert!(pl_cash.period.contains("Cash Basis"));
    assert_eq!(last_money(&pl_acc, "Net Income"), Money::from_dollars(450));
    assert_eq!(last_money(&pl_cash, "Net Income"), Money::from_dollars(200));

    // P&L by Month (Cash): Jan +100, Feb 0, Mar +100, Total +200.
    let pl_m = profit_and_loss_by_month_with(&c, from, to, AccountingBasis::Cash);
    assert!(pl_m.period.contains("Cash Basis"));
    let ni_row = pl_m.rows.iter().find(|r| r.label == "Net Income").unwrap();
    assert_eq!(
        ni_row.cells,
        vec![
            Cell::Money(Money::from_dollars(100)),
            Cell::Money(Money::ZERO),
            Cell::Money(Money::from_dollars(100)),
            Cell::Money(Money::from_dollars(200)),
        ]
    );

    // P&L by Customer & Class (Cash) match Total = $200 and inherit invoice class "Shop".
    let pl_cust = profit_and_loss_by_customer_with(&c, from, to, AccountingBasis::Cash);
    assert_eq!(last_money(&pl_cust, "Net Income"), Money::from_dollars(200));
    let pl_class = profit_and_loss_by_class_with(&c, from, to, AccountingBasis::Cash);
    assert_eq!(pl_class.columns, ["Shop", "Unclassified", "Total"]);
    assert_eq!(
        pl_class
            .rows
            .iter()
            .find(|r| r.label == "4000 · Sales")
            .unwrap()
            .cells,
        vec![
            Cell::Money(Money::from_dollars(300)),
            Cell::Money(Money::ZERO),
            Cell::Money(Money::from_dollars(300)),
        ]
    );
    assert_eq!(
        last_money(&pl_class, "Net Income"),
        Money::from_dollars(200)
    );

    // Budget vs. Actual on Cash basis compares $300 Sales actual vs $200 budget -> 150.0%.
    let bva_cash = budget_vs_actual_with(&c, from, to, AccountingBasis::Cash);
    assert!(bva_cash.period.contains("Cash Basis"));
    assert_eq!(
        bva_cash
            .rows
            .iter()
            .find(|r| r.label == "4000 · Sales")
            .unwrap()
            .cells,
        vec![
            Cell::Money(Money::from_dollars(300)),
            Cell::Money(Money::from_dollars(200)),
            Cell::Money(Money::from_dollars(100)),
            Cell::Percent(1500),
        ]
    );

    // Cash Balance Sheet & Trial Balance have AR = 0, AP = 0, Checking = 200, and balance!
    let bs_cash = balance_sheet_with(&c, to, cash_opts);
    assert!(bs_cash.period.contains("Cash Basis"));
    assert!(
        bs_cash
            .rows
            .iter()
            .all(|r| !r.label.contains("Accounts Receivable")
                && !r.label.contains("Accounts Payable"))
    );
    assert_eq!(
        last_money(&bs_cash, "Total Assets"),
        Money::from_dollars(200)
    );
    assert_eq!(
        last_money(&bs_cash, "Total Liabilities and Equity"),
        Money::from_dollars(200)
    );

    let tb_cash = trial_balance_with(&c, to, AccountingBasis::Cash);
    let tb_tot = tb_cash.rows.last().unwrap();
    assert_eq!(tb_tot.cells[0], tb_tot.cells[1]);
    assert_eq!(tb_tot.cells[0], Cell::Money(Money::from_dollars(300)));

    let _ = comparison_period(from, to, ComparePeriod::None);
}

#[test]
fn statement_of_cash_flows_reconciles_operating_investing_and_financing() {
    use ledgercraft_ledger::{JournalEntry, JournalLine};
    use ledgercraft_reports::cash_flow;

    let mut c = Company::with_default_accounts("CF Co");
    let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
    let checking = id(&c, "Checking");
    let savings = id(&c, "Savings");
    let undep = id(&c, "Undeposited Funds");
    let ar = id(&c, "Accounts Receivable");
    let ap = id(&c, "Accounts Payable");
    let card = id(&c, "Business Credit Card");
    let equip = id(&c, "Equipment");
    let accum = id(&c, "Accumulated Depreciation");
    let loan = id(&c, "Loan Payable");
    let equity = id(&c, "Owner's Equity");
    let draw = id(&c, "Owner's Draw");
    let sales = id(&c, "Sales");
    let supplies = id(&c, "Office Supplies");
    let depr = c
        .add_account("6700", "Depreciation Expense", AccountType::Expense, "")
        .unwrap();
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

    // 2025: Owner invests $10,000 in Checking -> Beginning Cash on 2026-01-01 = $10,000.
    c.post(
        d("2025-12-15"),
        "JE0",
        "",
        TxnBody::Journal(JournalEntry {
            lines: vec![
                JournalLine {
                    account: checking,
                    debit: Money::from_dollars(10_000),
                    credit: Money::ZERO,
                    memo: String::new(),
                    party: None,
                },
                JournalLine {
                    account: equity,
                    debit: Money::ZERO,
                    credit: Money::from_dollars(10_000),
                    memo: String::new(),
                    party: None,
                },
            ],
        }),
    )
    .unwrap();

    // 2026 Q1:
    // - Invoice $1,500 (unpaid -> AR +1,500 => cash impact -1,500)
    c.post(
        d("2026-01-15"),
        "INV1",
        "",
        TxnBody::Invoice(Invoice {
            customer: cust,
            due_date: d("2026-02-15"),
            ar_account: ar,
            lines: vec![SalesLine {
                item: None,
                description: "Work".into(),
                qty: Qty::ONE,
                rate: Money::from_dollars(1_500),
                account: sales,
                taxable: false,
            }],
            tax: None,
            ship_to: None,
            vat: None,
        }),
    )
    .unwrap();
    // - ReceivePayment $500 into Undeposited Funds -> AR drops to $1,000, Undep +500 => net AR/Undep = -1,500
    c.post(
        d("2026-01-20"),
        "",
        "",
        TxnBody::ReceivePayment(ReceivePayment {
            customer: cust,
            deposit_to: undep,
            ar_account: ar,
            amount: Money::from_dollars(500),
            method: "Check".into(),
            applied: Vec::new(),
        }),
    )
    .unwrap();
    // - Bill $600 Supplies (unpaid -> AP +600)
    c.post(
        d("2026-02-10"),
        "B1",
        "",
        TxnBody::Bill(Bill {
            vendor: vend,
            due_date: d("2026-03-10"),
            ap_account: ap,
            lines: vec![AccountLine {
                account: supplies,
                description: "Paper".into(),
                amount: Money::from_dollars(600),
            }],
            vat: None,
        }),
    )
    .unwrap();
    // - Credit card charge $200 Supplies (CC +200)
    c.post(
        d("2026-02-12"),
        "",
        "",
        TxnBody::Check(Check {
            payee: Some(Party::Vendor(vend)),
            pay_from: card,
            lines: vec![AccountLine {
                account: supplies,
                description: "Ink".into(),
                amount: Money::from_dollars(200),
            }],
            vat: None,
        }),
    )
    .unwrap();
    // - Buy Equipment $4,000 from Checking (Investing -4,000)
    c.post(
        d("2026-03-01"),
        "101",
        "",
        TxnBody::Check(Check {
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: equip,
                description: "Saw".into(),
                amount: Money::from_dollars(4_000),
            }],
            vat: None,
        }),
    )
    .unwrap();
    // - Non-cash depreciation $300
    c.post(
        d("2026-03-31"),
        "JE1",
        "",
        TxnBody::Journal(JournalEntry {
            lines: vec![
                JournalLine {
                    account: depr,
                    debit: Money::from_dollars(300),
                    credit: Money::ZERO,
                    memo: String::new(),
                    party: None,
                },
                JournalLine {
                    account: accum,
                    debit: Money::ZERO,
                    credit: Money::from_dollars(300),
                    memo: String::new(),
                    party: None,
                },
            ],
        }),
    )
    .unwrap();

    // 2026 Q2:
    // - Borrow $5,000 into Savings (Financing +5,000), then repay $1,000 loan & draw $750 from Checking.
    c.post(
        d("2026-04-05"),
        "JE2",
        "",
        TxnBody::Journal(JournalEntry {
            lines: vec![
                JournalLine {
                    account: savings,
                    debit: Money::from_dollars(5_000),
                    credit: Money::ZERO,
                    memo: String::new(),
                    party: None,
                },
                JournalLine {
                    account: loan,
                    debit: Money::ZERO,
                    credit: Money::from_dollars(5_000),
                    memo: String::new(),
                    party: None,
                },
            ],
        }),
    )
    .unwrap();
    c.post(
        d("2026-05-15"),
        "102",
        "",
        TxnBody::Check(Check {
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: loan,
                description: "Principal".into(),
                amount: Money::from_dollars(1_000),
            }],
            vat: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-06-01"),
        "103",
        "",
        TxnBody::Check(Check {
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: draw,
                description: "Draw".into(),
                amount: Money::from_dollars(750),
            }],
            vat: None,
        }),
    )
    .unwrap();

    // Full H1: Beg $10,000, Operating = +400 - 1,000 - 500 + 600 + 200 = -300,
    // Investing = -4,000 + 300 = -3,700, Financing = +4,000 - 750 = +3,250.
    // Net change = -750; End = $9,250 ($4,250 Checking + $5,000 Savings).
    let cf_h1 = cash_flow(&c, d("2026-01-01"), d("2026-06-30"));
    assert_eq!(last_money(&cf_h1, "Net Income"), Money::from_dollars(400));
    assert_eq!(
        last_money(&cf_h1, "Net cash provided by Operating Activities"),
        Money::from_dollars(-300)
    );
    assert_eq!(
        last_money(&cf_h1, "Net cash provided by Investing Activities"),
        Money::from_dollars(-3_700)
    );
    assert_eq!(
        last_money(&cf_h1, "Net cash provided by Financing Activities"),
        Money::from_dollars(3_250)
    );
    assert_eq!(
        last_money(&cf_h1, "Net cash increase for period"),
        Money::from_dollars(-750)
    );
    assert_eq!(
        last_money(&cf_h1, "Cash at beginning of period"),
        Money::from_dollars(10_000)
    );
    assert_eq!(
        last_money(&cf_h1, "Cash at end of period"),
        Money::from_dollars(9_250)
    );

    // Mid-year Q2: Beg = $6,000 ($10,000 - $4,000 equipment), Net change = +$3,250, End = $9,250.
    let cf_q2 = cash_flow(&c, d("2026-04-01"), d("2026-06-30"));
    assert_eq!(
        last_money(&cf_q2, "Cash at beginning of period"),
        Money::from_dollars(6_000)
    );
    assert_eq!(
        last_money(&cf_q2, "Net cash increase for period"),
        Money::from_dollars(3_250)
    );
    assert_eq!(
        last_money(&cf_q2, "Cash at end of period"),
        Money::from_dollars(9_250)
    );

    // Reversed date range (`from > to`) yields zero activity and preserves beginning cash.
    let cf_rev = cash_flow(&c, d("2026-10-31"), d("2026-01-01"));
    assert_eq!(
        last_money(&cf_rev, "Net cash increase for period"),
        Money::ZERO
    );
    assert_eq!(
        last_money(&cf_rev, "Cash at beginning of period"),
        last_money(&cf_rev, "Cash at end of period")
    );
}

#[test]
fn period_comparisons_and_date_alignment() {
    use ledgercraft_ledger::AccountingBasis;
    use ledgercraft_reports::{
        balance_sheet_with, cash_flow_with, comparison_as_of, comparison_period,
        profit_and_loss_with, ComparePeriod, ReportOptions,
    };

    // Comparison date alignment edge cases.
    assert_eq!(
        comparison_period(
            d("2026-03-01"),
            d("2026-03-31"),
            ComparePeriod::PreviousPeriod
        ),
        Some((d("2026-02-01"), d("2026-02-28")))
    );
    assert_eq!(
        comparison_period(
            d("2024-03-01"),
            d("2024-03-31"),
            ComparePeriod::PreviousPeriod
        ),
        Some((d("2024-02-01"), d("2024-02-29")))
    );
    assert_eq!(
        comparison_period(
            d("2025-02-01"),
            d("2025-02-28"),
            ComparePeriod::PreviousYear
        ),
        Some((d("2024-02-01"), d("2024-02-29")))
    );
    assert_eq!(
        comparison_period(
            d("2024-02-01"),
            d("2024-02-29"),
            ComparePeriod::PreviousYear
        ),
        Some((d("2023-02-01"), d("2023-02-28")))
    );
    assert_eq!(
        comparison_period(
            d("2026-07-01"),
            d("2026-09-30"),
            ComparePeriod::PreviousPeriod
        ),
        Some((d("2026-04-01"), d("2026-06-30")))
    );
    assert_eq!(
        comparison_period(
            d("2026-01-01"),
            d("2026-12-31"),
            ComparePeriod::PreviousYear
        ),
        Some((d("2025-01-01"), d("2025-12-31")))
    );
    // Arbitrary 11-day span: 2026-03-05..2026-03-15 -> 2026-02-22..2026-03-04.
    assert_eq!(
        comparison_period(
            d("2026-03-05"),
            d("2026-03-15"),
            ComparePeriod::PreviousPeriod
        ),
        Some((d("2026-02-22"), d("2026-03-04")))
    );
    assert_eq!(
        comparison_as_of(d("2026-03-31"), ComparePeriod::PreviousPeriod),
        Some(d("2026-02-28"))
    );
    assert_eq!(
        comparison_as_of(d("2025-02-28"), ComparePeriod::PreviousYear),
        Some(d("2024-02-29"))
    );
    assert_eq!(
        comparison_as_of(d("2024-02-29"), ComparePeriod::PreviousYear),
        Some(d("2023-02-28"))
    );

    // Company with Fiscal Year starting July 1, sub-accounts, negative-to-positive turn, and zero prior.
    let mut c = Company::with_default_accounts("Compare Co");
    c.info.fiscal_year_start_month = 7;
    let id = |c: &Company, n: &str| c.account_by_name(n).unwrap().id;
    let checking = id(&c, "Checking");
    let ar = id(&c, "Accounts Receivable");
    let sales = id(&c, "Sales");
    let service = id(&c, "Service Income");
    let rent = id(&c, "Rent");
    let storage = c
        .add_account("6310", "Storage", AccountType::Expense, "")
        .unwrap();
    c.set_account_parent(storage, Some(rent)).unwrap();
    let ads = id(&c, "Advertising and Marketing");
    let cust = c
        .add_customer(Contact {
            name: "Cust".into(),
            ..Contact::default()
        })
        .unwrap();

    // Prior period (2026-06-01..2026-06-30, FY 2025):
    // $200 Sales (paid cash), $300 Ads check (prior-only expense) -> Net Income = -$100.
    c.post(
        d("2026-06-10"),
        "SR1",
        "",
        TxnBody::SalesReceipt(SalesReceipt {
            customer: Some(cust),
            deposit_to: checking,
            method: "Cash".into(),
            lines: vec![SalesLine {
                item: None,
                description: "Sale".into(),
                qty: Qty::ONE,
                rate: Money::from_dollars(200),
                account: sales,
                taxable: false,
            }],
            tax: None,
            vat: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-06-15"),
        "101",
        "",
        TxnBody::Check(Check {
            payee: None,
            pay_from: checking,
            lines: vec![AccountLine {
                account: ads,
                description: "Ad".into(),
                amount: Money::from_dollars(300),
            }],
            vat: None,
        }),
    )
    .unwrap();

    // Current period (2026-07-01..2026-07-31, FY 2026):
    // $250 Service invoice (unpaid -> Accrual includes it, Cash omits it),
    // $150 Sales cash receipt, $100 Rent check, $150 Storage sub-account check.
    // Accrual Current: Income $400 - Expenses $250 = +$150. (Wait: let's check Net Income = +$50 or +$150!)
    c.post(
        d("2026-07-05"),
        "INV1",
        "",
        TxnBody::Invoice(Invoice {
            customer: cust,
            due_date: d("2026-08-05"),
            ar_account: ar,
            lines: vec![SalesLine {
                item: None,
                description: "Svc".into(),
                qty: Qty::ONE,
                rate: Money::from_dollars(250),
                account: service,
                taxable: false,
            }],
            tax: None,
            ship_to: None,
            vat: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-07-10"),
        "SR2",
        "",
        TxnBody::SalesReceipt(SalesReceipt {
            customer: Some(cust),
            deposit_to: checking,
            method: "Cash".into(),
            lines: vec![SalesLine {
                item: None,
                description: "Item".into(),
                qty: Qty::ONE,
                rate: Money::from_dollars(150),
                account: sales,
                taxable: false,
            }],
            tax: None,
            vat: None,
        }),
    )
    .unwrap();
    c.post(
        d("2026-07-20"),
        "102",
        "",
        TxnBody::Check(Check {
            payee: None,
            pay_from: checking,
            lines: vec![
                AccountLine {
                    account: rent,
                    description: "Rent".into(),
                    amount: Money::from_dollars(100),
                },
                AccountLine {
                    account: storage,
                    description: "Unit".into(),
                    amount: Money::from_dollars(150),
                },
            ],
            vat: None,
        }),
    )
    .unwrap();

    // P&L Accrual Previous Period comparison: Jul 2026 vs Jun 2026.
    // Net Income: +$150 vs -$100 => Change = +$250, % Change = +250.0% (Percent(2500))!
    let pl_cmp = profit_and_loss_with(
        &c,
        d("2026-07-01"),
        d("2026-07-31"),
        ReportOptions {
            basis: AccountingBasis::Accrual,
            compare: ComparePeriod::PreviousPeriod,
        },
    );
    assert_eq!(
        pl_cmp.columns,
        ["Jul 2026", "Jun 2026", "Change", "% Change"]
    );
    let find_row = |r: &ledgercraft_reports::Report, label: &str| {
        r.rows
            .iter()
            .find(|row| row.label == label)
            .unwrap()
            .cells
            .clone()
    };
    let m = |n: i64| Cell::Money(Money::from_dollars(n));
    assert_eq!(
        find_row(&pl_cmp, "Net Income"),
        vec![m(150), m(-100), m(250), Cell::Percent(2500)]
    );
    // Prior-only Ads appears with $0 vs $300 -> -$300, -100.0%.
    assert_eq!(
        find_row(&pl_cmp, "6000 · Advertising and Marketing"),
        vec![m(0), m(300), m(-300), Cell::Percent(-1000)]
    );
    // Current-only Service Income has Empty % Change.
    assert_eq!(
        find_row(&pl_cmp, "4100 · Service Income"),
        vec![m(250), m(0), m(250), Cell::Empty]
    );
    // Sub-accounts roll up into Total 6300 · Rent.
    assert_eq!(
        find_row(&pl_cmp, "Total 6300 · Rent"),
        vec![m(250), m(0), m(250), Cell::Empty]
    );

    // Cash-basis P&L comparison omits the unpaid $250 invoice -> Cash Net Income = -$100 vs -$100 (0.0%).
    let pl_cash_cmp = profit_and_loss_with(
        &c,
        d("2026-07-01"),
        d("2026-07-31"),
        ReportOptions {
            basis: AccountingBasis::Cash,
            compare: ComparePeriod::PreviousPeriod,
        },
    );
    assert!(pl_cash_cmp.period.contains("Cash Basis"));
    assert_eq!(
        find_row(&pl_cash_cmp, "Net Income"),
        vec![m(-100), m(-100), m(0), Cell::Percent(0)]
    );

    // Balance Sheet comparison across FY boundary (2026-07-31 FY26 vs 2026-06-30 FY25):
    // Both columns balance independently AND Change column balances!
    let bs_cmp = balance_sheet_with(
        &c,
        d("2026-07-31"),
        ReportOptions {
            basis: AccountingBasis::Accrual,
            compare: ComparePeriod::PreviousPeriod,
        },
    );
    assert_eq!(
        bs_cmp.columns,
        ["2026-07-31", "2026-06-30", "Change", "% Change"]
    );
    let bs_assets = find_row(&bs_cmp, "Total Assets");
    let bs_liab_eq = find_row(&bs_cmp, "Total Liabilities and Equity");
    assert_eq!(bs_assets[..3], bs_liab_eq[..3]);
    assert_eq!(bs_assets[0], m(50)); // Checking -200 + AR 250 = +50
    assert_eq!(bs_assets[1], m(-100)); // Checking -100 on Jun 30

    // Statement of Cash Flows Previous Period comparison + Excel/CSV export.
    let cf_cmp = cash_flow_with(
        &c,
        d("2026-07-01"),
        d("2026-07-31"),
        ComparePeriod::PreviousPeriod,
    );
    assert_eq!(
        cf_cmp.columns,
        ["Jul 2026", "Jun 2026", "Change", "% Change"]
    );
    let end_cells = find_row(&cf_cmp, "Cash at end of period");
    assert_eq!(end_cells[0], m(-200));
    assert_eq!(end_cells[1], m(-100));
    assert_eq!(end_cells[2], m(-100));
    assert_eq!(end_cells[3], Cell::Percent(-1000));

    let xlsx = cf_cmp.to_xlsx("$").unwrap();
    assert_eq!(xlsx.get(0..2), Some(&b"PK"[..]));
    let csv = pl_cmp.to_csv();
    assert!(csv.contains("Net Income,150.00,-100.00,250.00,250.0%"));
    assert!(csv.contains("6000 · Advertising and Marketing,0.00,300.00,-300.00,-100.0%"));
    assert!(csv.contains("4100 · Service Income,250.00,0.00,250.00,"));

    // Previous Year comparison compiles and aligns year-over-year.
    let pl_yoy = profit_and_loss_with(
        &c,
        d("2026-07-01"),
        d("2026-07-31"),
        ReportOptions {
            basis: AccountingBasis::Accrual,
            compare: ComparePeriod::PreviousYear,
        },
    );
    assert_eq!(
        pl_yoy.columns,
        ["Jul 2026", "Jul 2025", "Change", "% Change"]
    );
}
