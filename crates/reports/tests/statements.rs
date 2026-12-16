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
