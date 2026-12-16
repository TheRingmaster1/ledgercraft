use std::collections::BTreeMap;

use ledgercraft_core::{Date, Money};
use ledgercraft_ledger::{
    Account, AccountId, AccountType, AccountingBasis, Class, Company, Customer, CustomerId, Party,
    TxnClass,
};

use crate::{Cell, ComparePeriod, Report, ReportOptions, RowKind};

/// Net debit-positive activity per account for dates in `[from, to]`.
pub(crate) fn activity_for(
    company: &Company,
    basis: AccountingBasis,
    from: Option<Date>,
    to: Option<Date>,
) -> BTreeMap<AccountId, Money> {
    let mut map: BTreeMap<AccountId, Money> = BTreeMap::new();
    for e in company.ledger_entries_for(basis) {
        if from.is_some_and(|f| e.date < f) || to.is_some_and(|t| e.date > t) {
            continue;
        }
        let slot = map.entry(e.posting.account).or_insert(Money::ZERO);
        *slot = slot.saturating_add(e.posting.amount);
    }
    map
}

/// Converts a debit-positive amount to the account's natural sign.
fn natural(kind: AccountType, raw: Money) -> Money {
    if kind.is_debit_normal() {
        raw
    } else {
        raw.saturating_neg()
    }
}

fn sum(values: impl IntoIterator<Item = Money>) -> Money {
    values.into_iter().fold(Money::ZERO, Money::saturating_add)
}

/// Debit-positive activity per account, one amount per report column.
type Columns = BTreeMap<AccountId, Vec<Money>>;

pub(crate) fn add_into(total: &mut [Money], values: &[Money]) {
    for (t, v) in total.iter_mut().zip(values) {
        *t = t.saturating_add(*v);
    }
}

pub(crate) fn all_zero(values: &[Money]) -> bool {
    values.iter().all(|m| m.is_zero())
}

/// Adds a row per account of the given types with activity across `n` columns,
/// indenting sub-accounts under their parents with a total for each parent, and
/// returning the natural-sign column totals.
fn account_rows_in(
    report: &mut Report,
    company: &Company,
    amounts: &Columns,
    n: usize,
    kinds: &[AccountType],
    indent: u8,
) -> Vec<Money> {
    let mut total = vec![Money::ZERO; n];
    // Top level here: no parent, or a parent of another type (which a
    // damaged file could have).
    let top = company.sorted_accounts().into_iter().filter(|a| {
        kinds.contains(&a.kind)
            && a.parent
                .and_then(|p| company.account(p))
                .is_none_or(|p| !kinds.contains(&p.kind))
    });
    for a in top {
        let value = tree_rows(report, company, amounts, n, a, indent, 0);
        add_into(&mut total, &value);
    }
    total
}

/// The raw activity of an account and everything under it.
fn subtree_raw(
    company: &Company,
    amounts: &Columns,
    n: usize,
    a: &Account,
    depth: usize,
) -> Vec<Money> {
    let mut total = amounts
        .get(&a.id)
        .cloned()
        .unwrap_or_else(|| vec![Money::ZERO; n]);
    // Deeper than the chart is long means a loop in a damaged file.
    if depth > company.accounts.len() {
        return total;
    }
    for child in company.sub_accounts(a.id) {
        add_into(
            &mut total,
            &subtree_raw(company, amounts, n, child, depth + 1),
        );
    }
    total
}

/// One account's rows: a plain line, or, when its sub-accounts have
/// activity, a heading, its own line, its sub-accounts and "Total …".
/// Returns the natural-sign total of the account and its sub-accounts.
fn tree_rows(
    report: &mut Report,
    company: &Company,
    amounts: &Columns,
    n: usize,
    a: &Account,
    indent: u8,
    depth: usize,
) -> Vec<Money> {
    let subtree = subtree_raw(company, amounts, n, a, depth);
    if all_zero(&subtree) {
        return vec![Money::ZERO; n];
    }
    let natural_all =
        |raw: &[Money]| -> Vec<Money> { raw.iter().map(|m| natural(a.kind, *m)).collect() };
    let own = amounts
        .get(&a.id)
        .cloned()
        .unwrap_or_else(|| vec![Money::ZERO; n]);
    let children: Vec<&Account> = if depth > company.accounts.len() {
        Vec::new()
    } else {
        company
            .sub_accounts(a.id)
            .into_iter()
            .filter(|c| !all_zero(&subtree_raw(company, amounts, n, c, depth + 1)))
            .collect()
    };
    let name = a.display_name();
    if children.is_empty() {
        let value = natural_all(&own);
        report.money(RowKind::Detail, &name, indent, &value, Some(a.id));
        return value;
    }
    report.section(&name, indent);
    let inner = indent.saturating_add(1);
    if !all_zero(&own) {
        report.money(
            RowKind::Detail,
            &name,
            inner,
            &natural_all(&own),
            Some(a.id),
        );
    }
    for child in children {
        tree_rows(report, company, amounts, n, child, inner, depth + 1);
    }
    let value = natural_all(&subtree);
    report.money(
        RowKind::Subtotal,
        &format!("Total {name}"),
        indent,
        &value,
        None,
    );
    value
}

pub fn trial_balance(company: &Company, as_of: Date) -> Report {
    trial_balance_with(company, as_of, AccountingBasis::Accrual)
}

pub fn trial_balance_with(company: &Company, as_of: Date, basis: AccountingBasis) -> Report {
    let mut r = Report::new(
        "Trial Balance",
        &company.info.name,
        format!("As of {as_of} · {}", basis.subtitle()),
        &["Debit", "Credit"],
    );
    r.label_header = "Account".into();
    let amounts = activity_for(company, basis, None, Some(as_of));
    let mut debits = Money::ZERO;
    let mut credits = Money::ZERO;
    for a in company.sorted_accounts() {
        let raw = amounts.get(&a.id).copied().unwrap_or(Money::ZERO);
        if raw.is_zero() {
            continue;
        }
        let (dr, cr) = if raw.is_positive() {
            debits = debits.saturating_add(raw);
            (Cell::Money(raw), Cell::Empty)
        } else {
            let c = raw.saturating_neg();
            credits = credits.saturating_add(c);
            (Cell::Empty, Cell::Money(c))
        };
        r.line(
            RowKind::Detail,
            &company.account_full_name(a.id),
            0,
            vec![dr, cr],
            Some(a.id),
        );
    }
    r.money(RowKind::Total, "Total", 0, &[debits, credits], None);
    r
}

/// Computes the prior comparison `(from, to)` range for `compare`, aligning
/// full calendar month ranges to full calendar month ranges (so e.g. March
/// compares to February, or Q3 compares to Q2).
pub fn comparison_period(from: Date, to: Date, compare: ComparePeriod) -> Option<(Date, Date)> {
    match compare {
        ComparePeriod::None => None,
        ComparePeriod::PreviousPeriod => {
            if from <= to && from.day() == 1 && to.is_end_of_month() {
                let start_idx = i64::from(from.year()) * 12 + i64::from(from.month());
                let end_idx = i64::from(to.year()) * 12 + i64::from(to.month());
                let span_months = (end_idx - start_idx + 1).max(1);
                Some((from.add_months(-span_months), from.add_days(-1)))
            } else {
                let span = from.days_until(to).max(0);
                let prev_to = from.add_days(-1);
                Some((prev_to.add_days(-span), prev_to))
            }
        }
        ComparePeriod::PreviousYear => {
            if from <= to && from.day() == 1 && to.is_end_of_month() {
                Some((from.add_months(-12), to.add_months(-12).last_of_month()))
            } else {
                Some((from.add_months(-12), to.add_months(-12)))
            }
        }
    }
}

/// Computes the prior "as of" comparison date for Balance Sheet reports.
pub fn comparison_as_of(as_of: Date, compare: ComparePeriod) -> Option<Date> {
    match compare {
        ComparePeriod::None => None,
        ComparePeriod::PreviousPeriod => Some(if as_of.is_end_of_month() {
            as_of.first_of_month().add_days(-1)
        } else {
            as_of.add_months(-1)
        }),
        ComparePeriod::PreviousYear => Some(if as_of.is_end_of_month() {
            as_of.add_months(-12).last_of_month()
        } else {
            as_of.add_months(-12)
        }),
    }
}

pub(crate) fn period_col_header(from: Date, to: Date) -> String {
    if from <= to && from.day() == 1 && to.is_end_of_month() {
        if from.year() == to.year() && from.month() == 1 && to.month() == 12 {
            from.year().to_string()
        } else if from.year() == to.year() && from.month() == to.month() {
            format!("{} {}", month_abbr(from.month()), from.year())
        } else if from.year() == to.year() {
            format!(
                "{}–{} {}",
                month_abbr(from.month()),
                month_abbr(to.month()),
                from.year()
            )
        } else {
            format!(
                "{} {}–{} {}",
                month_abbr(from.month()),
                from.year(),
                month_abbr(to.month()),
                to.year()
            )
        }
    } else {
        format!("{from} – {to}")
    }
}

pub(crate) fn percent_change(current: Money, prior: Money) -> Cell {
    if prior.is_zero() {
        return Cell::Empty;
    }
    let diff = i128::from(current.cents()) - i128::from(prior.cents());
    let den = i128::from(prior.cents()).abs();
    let abs_tenths = ((diff * 1000).unsigned_abs() + den.unsigned_abs() / 2) / den.unsigned_abs();
    let clamped = i64::try_from(abs_tenths).unwrap_or(i64::MAX);
    let signed = if diff < 0 && clamped > 0 {
        clamped.saturating_neg()
    } else {
        clamped
    };
    Cell::Percent(signed)
}

pub(crate) fn apply_comparison(r: &mut Report) {
    for row in &mut r.rows {
        if let [Cell::Money(cur), Cell::Money(prev)] = row.cells.as_slice() {
            let cur = *cur;
            let prev = *prev;
            row.cells = vec![
                Cell::Money(cur),
                Cell::Money(prev),
                Cell::Money(cur.saturating_sub(prev)),
                percent_change(cur, prev),
            ];
        }
    }
}

pub fn profit_and_loss(company: &Company, from: Date, to: Date) -> Report {
    profit_and_loss_with(company, from, to, ReportOptions::default())
}

pub fn profit_and_loss_with(
    company: &Company,
    from: Date,
    to: Date,
    opts: ReportOptions,
) -> Report {
    if let Some((pf, pt)) = comparison_period(from, to, opts.compare) {
        let mut amounts = Columns::new();
        for (id, m) in activity_for(company, opts.basis, Some(from), Some(to)) {
            let slot = amounts.entry(id).or_insert_with(|| vec![Money::ZERO; 2]);
            if let Some(cell) = slot.get_mut(0) {
                *cell = m;
            }
        }
        for (id, m) in activity_for(company, opts.basis, Some(pf), Some(pt)) {
            let slot = amounts.entry(id).or_insert_with(|| vec![Money::ZERO; 2]);
            if let Some(cell) = slot.get_mut(1) {
                *cell = m;
            }
        }
        let title = match opts.compare {
            ComparePeriod::None => "Profit & Loss",
            ComparePeriod::PreviousPeriod => "Profit & Loss — Previous Period Comparison",
            ComparePeriod::PreviousYear => "Profit & Loss — Previous Year Comparison",
        };
        let c1 = period_col_header(from, to);
        let c2 = period_col_header(pf, pt);
        let mut r = Report::new(
            title,
            &company.info.name,
            format!(
                "{from} through {to} vs. {pf} through {pt} · {}",
                opts.basis.subtitle()
            ),
            &[c1.as_str(), c2.as_str(), "Change", "% Change"],
        );
        profit_and_loss_rows(&mut r, company, &amounts, 2);
        apply_comparison(&mut r);
        return r;
    }

    let mut r = Report::new(
        "Profit & Loss",
        &company.info.name,
        format!("{from} through {to} · {}", opts.basis.subtitle()),
        &["Amount"],
    );
    let amounts: Columns = activity_for(company, opts.basis, Some(from), Some(to))
        .into_iter()
        .map(|(id, m)| (id, vec![m]))
        .collect();
    profit_and_loss_rows(&mut r, company, &amounts, 1);
    r
}

/// Profit & Loss with a column per class (those used in the period), then
/// Unclassified and Total.
pub fn profit_and_loss_by_class(company: &Company, from: Date, to: Date) -> Report {
    profit_and_loss_by_class_with(company, from, to, AccountingBasis::Accrual)
}

pub fn profit_and_loss_by_class_with(
    company: &Company,
    from: Date,
    to: Date,
    basis: AccountingBasis,
) -> Report {
    let entries: Vec<_> = company
        .ledger_entries_for(basis)
        .into_iter()
        .filter(|e| e.date >= from && e.date <= to)
        .collect();
    // Classes in the period, in list order; then Unclassified, then Total.
    let used: Vec<&TxnClass> = company
        .classes
        .iter()
        .filter(|k| entries.iter().any(|e| e.class == Some(k.id)))
        .collect();
    let mut headers: Vec<&str> = used.iter().map(|k| k.name.as_str()).collect();
    headers.push("Unclassified");
    headers.push("Total");
    let n = headers.len();
    let unclassified = n - 2;
    let mut amounts = Columns::new();
    for e in &entries {
        let col = e
            .class
            .and_then(|k| used.iter().position(|u| u.id == k))
            .unwrap_or(unclassified);
        let slot = amounts
            .entry(e.posting.account)
            .or_insert_with(|| vec![Money::ZERO; n]);
        for i in [col, n - 1] {
            if let Some(m) = slot.get_mut(i) {
                *m = m.saturating_add(e.posting.amount);
            }
        }
    }
    let mut r = Report::new(
        "Profit & Loss by Class",
        &company.info.name,
        format!("{from} through {to} · {}", basis.subtitle()),
        &headers,
    );
    profit_and_loss_rows(&mut r, company, &amounts, n);
    r
}

const MAX_MONTH_COLUMNS: usize = 120;

fn month_abbr(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

/// Profit & Loss with one column per month in `[from, to]`, then Total.
/// Ranges spanning more than 120 months fold the tail into a `"Later"` column.
pub fn profit_and_loss_by_month(company: &Company, from: Date, to: Date) -> Report {
    profit_and_loss_by_month_with(company, from, to, AccountingBasis::Accrual)
}

pub fn profit_and_loss_by_month_with(
    company: &Company,
    from: Date,
    to: Date,
    basis: AccountingBasis,
) -> Report {
    if from > to {
        let mut r = Report::new(
            "Profit & Loss by Month",
            &company.info.name,
            format!("{from} through {to} · {}", basis.subtitle()),
            &["Total"],
        );
        let amounts = Columns::new();
        profit_and_loss_rows(&mut r, company, &amounts, 1);
        return r;
    }
    let start_idx = i64::from(from.year()) * 12 + i64::from(from.month()) - 1;
    let end_idx = i64::from(to.year()) * 12 + i64::from(to.month()) - 1;
    let span = usize::try_from(end_idx - start_idx + 1).unwrap_or(1);
    let mut headers: Vec<String> = Vec::with_capacity(span.min(MAX_MONTH_COLUMNS) + 1);
    let limit = if span <= MAX_MONTH_COLUMNS {
        span
    } else {
        MAX_MONTH_COLUMNS - 1
    };
    for offset in 0..limit {
        let idx = start_idx + i64::try_from(offset).unwrap_or(0);
        let y = i32::try_from(idx.div_euclid(12)).unwrap_or(from.year());
        let m = u32::try_from(idx.rem_euclid(12) + 1).unwrap_or(1);
        headers.push(format!("{} {y}", month_abbr(m)));
    }
    if span > MAX_MONTH_COLUMNS {
        headers.push("Later".to_string());
    }
    headers.push("Total".to_string());
    let header_refs: Vec<&str> = headers.iter().map(String::as_str).collect();
    let n = header_refs.len();
    let month_cols = n.saturating_sub(1);
    let total_col = n.saturating_sub(1);
    let mut amounts = Columns::new();
    for e in company
        .ledger_entries_for(basis)
        .into_iter()
        .filter(|e| e.date >= from && e.date <= to)
    {
        let e_idx = i64::from(e.date.year()) * 12 + i64::from(e.date.month()) - 1;
        let col = usize::try_from(e_idx - start_idx)
            .unwrap_or(0)
            .min(month_cols.saturating_sub(1));
        let slot = amounts
            .entry(e.posting.account)
            .or_insert_with(|| vec![Money::ZERO; n]);
        for i in [col, total_col] {
            if let Some(m) = slot.get_mut(i) {
                *m = m.saturating_add(e.posting.amount);
            }
        }
    }
    let mut r = Report::new(
        "Profit & Loss by Month",
        &company.info.name,
        format!("{from} through {to} · {}", basis.subtitle()),
        &header_refs,
    );
    profit_and_loss_rows(&mut r, company, &amounts, n);
    r
}

/// Profit & Loss with a column per customer that has non-zero P&L activity
/// in `[from, to]`, then No Customer and Total.
pub fn profit_and_loss_by_customer(company: &Company, from: Date, to: Date) -> Report {
    profit_and_loss_by_customer_with(company, from, to, AccountingBasis::Accrual)
}

pub fn profit_and_loss_by_customer_with(
    company: &Company,
    from: Date,
    to: Date,
    basis: AccountingBasis,
) -> Report {
    let entries: Vec<_> = company
        .ledger_entries_for(basis)
        .into_iter()
        .filter(|e| {
            e.date >= from
                && e.date <= to
                && company
                    .account(e.posting.account)
                    .is_some_and(|a| !a.kind.is_balance_sheet())
        })
        .collect();
    let mut per_cust_acct: BTreeMap<(CustomerId, AccountId), Money> = BTreeMap::new();
    for e in &entries {
        if let Some(Party::Customer(cid)) = e.posting.party {
            let slot = per_cust_acct
                .entry((cid, e.posting.account))
                .or_insert(Money::ZERO);
            *slot = slot.saturating_add(e.posting.amount);
        }
    }
    let mut used: Vec<&Customer> = company
        .customers
        .iter()
        .filter(|c| {
            per_cust_acct
                .range((c.id, AccountId(0))..=(c.id, AccountId(u64::MAX)))
                .any(|(_, m)| !m.is_zero())
        })
        .collect();
    used.sort_by(|a, b| {
        (a.contact.name.to_lowercase(), a.id).cmp(&(b.contact.name.to_lowercase(), b.id))
    });
    let mut headers: Vec<&str> = used.iter().map(|c| c.contact.name.as_str()).collect();
    headers.push("No Customer");
    headers.push("Total");
    let n = headers.len();
    let no_customer = n - 2;
    let total_col = n - 1;
    let mut amounts = Columns::new();
    for e in &entries {
        let col = match e.posting.party {
            Some(Party::Customer(cid)) => {
                used.iter().position(|u| u.id == cid).unwrap_or(no_customer)
            }
            _ => no_customer,
        };
        let slot = amounts
            .entry(e.posting.account)
            .or_insert_with(|| vec![Money::ZERO; n]);
        for i in [col, total_col] {
            if let Some(m) = slot.get_mut(i) {
                *m = m.saturating_add(e.posting.amount);
            }
        }
    }
    let mut r = Report::new(
        "Profit & Loss by Customer",
        &company.info.name,
        format!("{from} through {to} · {}", basis.subtitle()),
        &headers,
    );
    profit_and_loss_rows(&mut r, company, &amounts, n);
    r
}

fn percent_of_budget(actual: Money, budget: Money) -> Cell {
    if budget.is_zero() {
        return Cell::Empty;
    }
    let num = i128::from(actual.cents()) * 1000;
    let den = i128::from(budget.cents());
    let neg = (num < 0) ^ (den < 0);
    let a = num.unsigned_abs();
    let b = den.unsigned_abs();
    let tenths = (a + b / 2) / b;
    let clamped = i64::try_from(tenths).unwrap_or(i64::MAX);
    let signed = if neg && clamped > 0 {
        clamped.saturating_neg()
    } else {
        clamped
    };
    Cell::Percent(signed)
}

/// Actual vs. monthly budget across `[from, to]`, showing Actual, Budget,
/// Over Budget (`Actual - Budget`), and `% of Budget`.
pub fn budget_vs_actual(company: &Company, from: Date, to: Date) -> Report {
    budget_vs_actual_with(company, from, to, AccountingBasis::Accrual)
}

pub fn budget_vs_actual_with(
    company: &Company,
    from: Date,
    to: Date,
    basis: AccountingBasis,
) -> Report {
    let mut amounts = Columns::new();
    for (id, m) in activity_for(company, basis, Some(from), Some(to)) {
        amounts.entry(id).or_insert_with(|| vec![Money::ZERO; 2]);
        if let Some(slot) = amounts.get_mut(&id).and_then(|v| v.get_mut(0)) {
            *slot = m;
        }
    }
    for (id, nat) in company.budget_for_range(from, to) {
        let Some(acct) = company.account(id) else {
            continue;
        };
        if acct.kind.is_balance_sheet() {
            continue;
        }
        let raw = natural(acct.kind, nat);
        amounts.entry(id).or_insert_with(|| vec![Money::ZERO; 2]);
        if let Some(slot) = amounts.get_mut(&id).and_then(|v| v.get_mut(1)) {
            *slot = raw;
        }
    }
    let mut r = Report::new(
        "Budget vs. Actual",
        &company.info.name,
        format!("{from} through {to} · {}", basis.subtitle()),
        &["Actual", "Budget", "Over Budget", "% of Budget"],
    );
    profit_and_loss_rows(&mut r, company, &amounts, 2);
    for row in &mut r.rows {
        if let [Cell::Money(actual), Cell::Money(budget)] = row.cells.as_slice() {
            let actual = *actual;
            let budget = *budget;
            row.cells = vec![
                Cell::Money(actual),
                Cell::Money(budget),
                Cell::Money(actual.saturating_sub(budget)),
                percent_of_budget(actual, budget),
            ];
        }
    }
    r
}

fn minus(a: &[Money], b: &[Money]) -> Vec<Money> {
    a.iter().zip(b).map(|(x, y)| x.saturating_sub(*y)).collect()
}

/// The sections of a Profit & Loss, over `n` columns.
fn profit_and_loss_rows(r: &mut Report, company: &Company, amounts: &Columns, n: usize) {
    r.section("Income", 0);
    let income = account_rows_in(r, company, amounts, n, &[AccountType::Income], 1);
    r.money(RowKind::Subtotal, "Total Income", 0, &income, None);

    r.section("Cost of Goods Sold", 0);
    let cogs = account_rows_in(r, company, amounts, n, &[AccountType::CostOfGoodsSold], 1);
    r.money(RowKind::Subtotal, "Total COGS", 0, &cogs, None);
    let gross = minus(&income, &cogs);
    r.money(RowKind::Subtotal, "Gross Profit", 0, &gross, None);

    r.section("Expenses", 0);
    let expenses = account_rows_in(r, company, amounts, n, &[AccountType::Expense], 1);
    r.money(RowKind::Subtotal, "Total Expenses", 0, &expenses, None);
    let operating = minus(&gross, &expenses);
    r.money(
        RowKind::Subtotal,
        "Net Operating Income",
        0,
        &operating,
        None,
    );

    r.section("Other Income and Expense", 0);
    let other_income = account_rows_in(r, company, amounts, n, &[AccountType::OtherIncome], 1);
    let other_expense = account_rows_in(r, company, amounts, n, &[AccountType::OtherExpense], 1);
    let net_other = minus(&other_income, &other_expense);
    r.money(RowKind::Subtotal, "Net Other Income", 0, &net_other, None);

    let net: Vec<Money> = operating
        .iter()
        .zip(&net_other)
        .map(|(a, b)| a.saturating_add(*b))
        .collect();
    r.money(RowKind::Total, "Net Income", 0, &net, None);
}

/// Net income (income less expenses) from the given activity.
pub(crate) fn net_income(company: &Company, amounts: &BTreeMap<AccountId, Money>) -> Money {
    sum(company.accounts.iter().filter_map(|a| {
        let raw = amounts.get(&a.id).copied()?;
        match a.kind.class() {
            // Income is credit-normal, so its raw (debit-positive) value is negative.
            Class::Income | Class::Expense => Some(raw.saturating_neg()),
            _ => None,
        }
    }))
}

pub fn balance_sheet(company: &Company, as_of: Date) -> Report {
    balance_sheet_with(company, as_of, ReportOptions::default())
}

pub fn balance_sheet_with(company: &Company, as_of: Date, opts: ReportOptions) -> Report {
    if let Some(prev_as_of) = comparison_as_of(as_of, opts.compare) {
        let title = match opts.compare {
            ComparePeriod::None => "Balance Sheet",
            ComparePeriod::PreviousPeriod => "Balance Sheet — Previous Period Comparison",
            ComparePeriod::PreviousYear => "Balance Sheet — Previous Year Comparison",
        };
        let c1 = as_of.to_string();
        let c2 = prev_as_of.to_string();
        let mut r = Report::new(
            title,
            &company.info.name,
            format!("As of {as_of} vs. {prev_as_of} · {}", opts.basis.subtitle()),
            &[c1.as_str(), c2.as_str(), "Change", "% Change"],
        );
        balance_sheet_rows(&mut r, company, opts.basis, &[as_of, prev_as_of]);
        apply_comparison(&mut r);
        return r;
    }

    let mut r = Report::new(
        "Balance Sheet",
        &company.info.name,
        format!("As of {as_of} · {}", opts.basis.subtitle()),
        &["Amount"],
    );
    balance_sheet_rows(&mut r, company, opts.basis, &[as_of]);
    r
}

fn balance_sheet_rows(r: &mut Report, company: &Company, basis: AccountingBasis, dates: &[Date]) {
    let n = dates.len();
    let mut amounts_per_col: Vec<BTreeMap<AccountId, Money>> = Vec::with_capacity(n);
    let mut retained_per_col: Vec<Money> = Vec::with_capacity(n);
    let mut this_year_per_col: Vec<Money> = Vec::with_capacity(n);
    let mut cols = Columns::new();

    for (i, &d) in dates.iter().enumerate() {
        let amounts = activity_for(company, basis, None, Some(d));
        let fy_start = d.fiscal_year_start(company.info.fiscal_year_start_month);
        let prior = if fy_start.add_days(-1) == fy_start {
            BTreeMap::new()
        } else {
            activity_for(company, basis, None, Some(fy_start.add_days(-1)))
        };
        let current = activity_for(company, basis, Some(fy_start), Some(d));
        retained_per_col.push(net_income(company, &prior));
        this_year_per_col.push(net_income(company, &current));
        for (id, m) in &amounts {
            let slot = cols.entry(*id).or_insert_with(|| vec![Money::ZERO; n]);
            if let Some(cell) = slot.get_mut(i) {
                *cell = *m;
            }
        }
        amounts_per_col.push(amounts);
    }

    use AccountType::*;
    r.section("Assets", 0);
    r.section("Current Assets", 1);
    let current_assets = account_rows_in(
        r,
        company,
        &cols,
        n,
        &[Bank, AccountsReceivable, OtherCurrentAsset],
        2,
    );
    r.money(
        RowKind::Subtotal,
        "Total Current Assets",
        1,
        &current_assets,
        None,
    );
    let fixed = account_rows_in(r, company, &cols, n, &[FixedAsset], 1);
    let other_assets = account_rows_in(r, company, &cols, n, &[OtherAsset], 1);
    let mut assets = current_assets;
    add_into(&mut assets, &fixed);
    add_into(&mut assets, &other_assets);
    r.money(RowKind::Total, "Total Assets", 0, &assets, None);

    r.section("Liabilities and Equity", 0);
    r.section("Liabilities", 1);
    let current_liab = account_rows_in(
        r,
        company,
        &cols,
        n,
        &[AccountsPayable, CreditCard, OtherCurrentLiability],
        2,
    );
    let long_term = account_rows_in(r, company, &cols, n, &[LongTermLiability], 2);
    let mut liabilities = current_liab;
    add_into(&mut liabilities, &long_term);
    r.money(
        RowKind::Subtotal,
        "Total Liabilities",
        1,
        &liabilities,
        None,
    );

    r.section("Equity", 1);
    // Earlier years' profit folds into Retained Earnings, as on paper books.
    let re_account: Option<&Account> = company
        .accounts
        .iter()
        .find(|a| a.kind == Equity && a.name.eq_ignore_ascii_case("Retained Earnings"));
    let mut equity = vec![Money::ZERO; n];
    for a in company
        .sorted_accounts()
        .into_iter()
        .filter(|a| a.kind == Equity)
    {
        let vals: Vec<Money> = (0..n)
            .map(|i| {
                let raw = amounts_per_col
                    .get(i)
                    .and_then(|m| m.get(&a.id).copied())
                    .unwrap_or(Money::ZERO);
                let mut v = natural(a.kind, raw);
                if Some(a.id) == re_account.map(|x| x.id) {
                    v = v.saturating_add(retained_per_col.get(i).copied().unwrap_or(Money::ZERO));
                }
                v
            })
            .collect();
        if all_zero(&vals) {
            continue;
        }
        add_into(&mut equity, &vals);
        r.money(RowKind::Detail, &a.display_name(), 2, &vals, Some(a.id));
    }
    if re_account.is_none() && !all_zero(&retained_per_col) {
        add_into(&mut equity, &retained_per_col);
        r.money(
            RowKind::Detail,
            "Retained Earnings",
            2,
            &retained_per_col,
            None,
        );
    }
    add_into(&mut equity, &this_year_per_col);
    r.money(RowKind::Detail, "Net Income", 2, &this_year_per_col, None);
    r.money(RowKind::Subtotal, "Total Equity", 1, &equity, None);
    let mut liab_and_eq = liabilities;
    add_into(&mut liab_and_eq, &equity);
    r.money(
        RowKind::Total,
        "Total Liabilities and Equity",
        0,
        &liab_and_eq,
        None,
    );
}

/// Every posting to one account with a running balance (natural sign).
pub fn account_register(company: &Company, account: AccountId) -> Report {
    let name = company.account_name(account);
    let mut r = Report::new(
        &format!("Register: {name}"),
        &company.info.name,
        "All dates".into(),
        &["Type", "Num", "Name", "Memo", "Amount", "Balance", "Rec"],
    );
    r.label_header = "Date".into();
    let Some(acct) = company.account(account) else {
        return r;
    };
    let mut balance = Money::ZERO;
    for e in company
        .ledger_entries()
        .into_iter()
        .filter(|e| e.posting.account == account)
    {
        let Some(t) = company.txn(e.txn) else {
            continue;
        };
        let amount = natural(acct.kind, e.posting.amount);
        balance = balance.saturating_add(amount);
        let party = e
            .posting
            .party
            .map(|p| company.party_name(p))
            .unwrap_or_default();
        let memo = if e.posting.memo.is_empty() {
            t.memo.clone()
        } else {
            e.posting.memo.clone()
        };
        r.txn_line(
            &e.date.to_string(),
            vec![
                Cell::Text(company.txn_type_label(t).into()),
                Cell::Text(t.number.clone()),
                Cell::Text(party),
                Cell::Text(memo),
                Cell::Money(amount),
                Cell::Money(balance),
                // R: reconciled against a statement.
                Cell::Text(if company.is_reconciled(t.id, account) {
                    "R".into()
                } else {
                    String::new()
                }),
            ],
            t.id,
        );
    }
    r
}

/// All live transactions in a date range.
pub fn transaction_list(company: &Company, from: Date, to: Date) -> Report {
    let mut r = Report::new(
        "Transaction List by Date",
        &company.info.name,
        format!("{from} through {to}"),
        &["Type", "Num", "Name", "Memo", "Amount"],
    );
    r.label_header = "Date".into();
    let mut txns: Vec<_> = company
        .transactions
        .iter()
        .filter(|t| !t.voided && t.date >= from && t.date <= to)
        .collect();
    txns.sort_by_key(|t| (t.date, t.id));
    for t in txns {
        let party = t
            .body
            .party()
            .map(|p| company.party_name(p))
            .unwrap_or_default();
        r.txn_line(
            &t.date.to_string(),
            vec![
                Cell::Text(company.txn_type_label(t).into()),
                Cell::Text(t.number.clone()),
                Cell::Text(party),
                Cell::Text(t.memo.clone()),
                t.body.total().map_or(Cell::Empty, Cell::Money),
            ],
            t.id,
        );
    }
    r
}

/// One reconciliation of a bank or credit card account (`index`, oldest
/// first): the beginning balance, the items it cleared, the cleared balance
/// that matched the statement, and what was still uncleared on that date.
pub fn reconciliation_report(company: &Company, account: AccountId, index: usize) -> Report {
    let name = company.account_name(account);
    let recs = company.reconciliations_for(account);
    let Some(rec) = recs.get(index) else {
        return Report::new(
            &format!("Reconciliation: {name}"),
            &company.info.name,
            "Not found".into(),
            &["Type", "Num", "Name", "Amount"],
        );
    };
    let mut r = Report::new(
        &format!("Reconciliation: {name}"),
        &company.info.name,
        format!("Statement ending {}", rec.statement_date),
        &["Type", "Num", "Name", "Amount"],
    );
    r.label_header = "Date".into();
    let row = |r: &mut Report, id: ledgercraft_ledger::TxnId, amount: Money| {
        let Some(t) = company.txn(id) else {
            return;
        };
        let party = t
            .body
            .party()
            .map(|p| company.party_name(p))
            .unwrap_or_default();
        r.txn_line(
            &t.date.to_string(),
            vec![
                Cell::Text(company.txn_type_label(t).into()),
                Cell::Text(t.number.clone()),
                Cell::Text(party),
                Cell::Money(amount),
            ],
            id,
        );
    };
    // Totals go in the Amount column (the fourth), like the items above them.
    let total = |r: &mut Report, kind: RowKind, label: &str, m: Money| {
        r.line(
            kind,
            label,
            0,
            vec![Cell::Empty, Cell::Empty, Cell::Empty, Cell::Money(m)],
            None,
        );
    };
    let amount_of = |id: ledgercraft_ledger::TxnId| {
        company
            .txn(id)
            .and_then(|t| company.amount_in(&t.body, account))
            .unwrap_or(Money::ZERO)
    };
    total(
        &mut r,
        RowKind::Detail,
        "Beginning balance",
        rec.beginning_balance,
    );
    let mut cleared: Vec<_> = rec.cleared.iter().map(|id| (*id, amount_of(*id))).collect();
    cleared.sort_by_key(|(id, _)| (company.txn(*id).map(|t| t.date), *id));
    for (title, increases) in [("Cleared increases", true), ("Cleared decreases", false)] {
        let items: Vec<_> = cleared
            .iter()
            .filter(|(_, a)| a.is_positive() == increases && !a.is_zero())
            .collect();
        if items.is_empty() {
            continue;
        }
        r.section(title, 0);
        for (id, amount) in &items {
            row(&mut r, *id, *amount);
        }
        let subtotal = sum(items.iter().map(|(_, a)| *a));
        total(
            &mut r,
            RowKind::Subtotal,
            &format!("Total {}", title.to_lowercase()),
            subtotal,
        );
    }
    total(
        &mut r,
        RowKind::Total,
        "Cleared balance",
        rec.ending_balance,
    );
    total(
        &mut r,
        RowKind::Detail,
        "Statement ending balance",
        rec.ending_balance,
    );
    // What had not cleared by the statement date (and is still not reconciled).
    let uncleared = company.unreconciled(account, rec.statement_date);
    if !uncleared.is_empty() {
        r.section(&format!("Uncleared as of {}", rec.statement_date), 0);
        for item in &uncleared {
            row(&mut r, item.txn, item.amount);
        }
        let uncleared_total = sum(uncleared.iter().map(|i| i.amount));
        total(
            &mut r,
            RowKind::Subtotal,
            "Total uncleared",
            uncleared_total,
        );
    }
    r
}
