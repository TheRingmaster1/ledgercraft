//! Indirect-method Statement of Cash Flows.

use std::collections::BTreeMap;

use ledgercraft_core::{Date, Money};
use ledgercraft_ledger::{AccountId, AccountType, AccountingBasis, Company};

use crate::statements::{
    activity_for, add_into, all_zero, apply_comparison, comparison_period, net_income,
    period_col_header,
};
use crate::{ComparePeriod, Report, RowKind};

struct CashPeriod {
    beg_cash: Money,
    net_income: Money,
    activity: BTreeMap<AccountId, Money>,
}

/// Sum of raw (debit-positive) balances across all `AccountType::Bank` accounts.
fn bank_cash_as_of(company: &Company, as_of: Date) -> Money {
    let amounts = activity_for(company, AccountingBasis::Accrual, None, Some(as_of));
    company
        .accounts
        .iter()
        .filter(|a| a.kind == AccountType::Bank)
        .filter_map(|a| amounts.get(&a.id).copied())
        .fold(Money::ZERO, Money::saturating_add)
}

fn period_snapshot(company: &Company, from: Date, to: Date) -> CashPeriod {
    let beg_cash = if from.add_days(-1) == from {
        Money::ZERO
    } else {
        bank_cash_as_of(company, from.add_days(-1))
    };
    let activity = if from <= to {
        activity_for(company, AccountingBasis::Accrual, Some(from), Some(to))
    } else {
        BTreeMap::new()
    };
    let net_income = net_income(company, &activity);
    CashPeriod {
        beg_cash,
        net_income,
        activity,
    }
}

fn cash_adjustment_rows(
    r: &mut Report,
    company: &Company,
    periods: &[CashPeriod],
    kinds: &[AccountType],
    indent: u8,
) -> Vec<Money> {
    let n = periods.len();
    let mut total = vec![Money::ZERO; n];
    for a in company
        .sorted_accounts()
        .into_iter()
        .filter(|a| kinds.contains(&a.kind))
    {
        let vals: Vec<Money> = periods
            .iter()
            .map(|p| {
                p.activity
                    .get(&a.id)
                    .copied()
                    .unwrap_or(Money::ZERO)
                    .saturating_neg()
            })
            .collect();
        if all_zero(&vals) {
            continue;
        }
        add_into(&mut total, &vals);
        r.money(
            RowKind::Detail,
            &company.account_full_name(a.id),
            indent,
            &vals,
            Some(a.id),
        );
    }
    total
}

pub fn cash_flow(company: &Company, from: Date, to: Date) -> Report {
    cash_flow_with(company, from, to, ComparePeriod::None)
}

pub fn cash_flow_with(company: &Company, from: Date, to: Date, compare: ComparePeriod) -> Report {
    let prev = comparison_period(from, to, compare);
    let periods: Vec<CashPeriod> = match prev {
        Some((pf, pt)) => vec![
            period_snapshot(company, from, to),
            period_snapshot(company, pf, pt),
        ],
        None => vec![period_snapshot(company, from, to)],
    };

    let (title, subtitle, c1, c2) = match prev {
        Some((pf, pt)) => {
            let title = match compare {
                ComparePeriod::None => "Statement of Cash Flows",
                ComparePeriod::PreviousPeriod => {
                    "Statement of Cash Flows — Previous Period Comparison"
                }
                ComparePeriod::PreviousYear => "Statement of Cash Flows — Previous Year Comparison",
            };
            (
                title,
                format!("{from} through {to} vs. {pf} through {pt}"),
                period_col_header(from, to),
                period_col_header(pf, pt),
            )
        }
        None => (
            "Statement of Cash Flows",
            format!("{from} through {to}"),
            String::new(),
            String::new(),
        ),
    };
    let mut r = match prev {
        Some(_) => Report::new(
            title,
            &company.info.name,
            subtitle,
            &[c1.as_str(), c2.as_str(), "Change", "% Change"],
        ),
        None => Report::new(title, &company.info.name, subtitle, &["Amount"]),
    };

    use AccountType::*;

    r.section("Operating Activities", 0);
    let net_inc: Vec<Money> = periods.iter().map(|p| p.net_income).collect();
    r.money(RowKind::Detail, "Net Income", 1, &net_inc, None);
    r.section(
        "Adjustments to reconcile Net Income to net cash provided by operations",
        1,
    );
    let op_adj = cash_adjustment_rows(
        &mut r,
        company,
        &periods,
        &[
            AccountsReceivable,
            OtherCurrentAsset,
            AccountsPayable,
            CreditCard,
            OtherCurrentLiability,
        ],
        2,
    );
    let mut operating = net_inc;
    add_into(&mut operating, &op_adj);
    r.money(
        RowKind::Subtotal,
        "Net cash provided by Operating Activities",
        0,
        &operating,
        None,
    );

    r.section("Investing Activities", 0);
    let investing = cash_adjustment_rows(&mut r, company, &periods, &[FixedAsset, OtherAsset], 1);
    r.money(
        RowKind::Subtotal,
        "Net cash provided by Investing Activities",
        0,
        &investing,
        None,
    );

    r.section("Financing Activities", 0);
    let financing =
        cash_adjustment_rows(&mut r, company, &periods, &[LongTermLiability, Equity], 1);
    r.money(
        RowKind::Subtotal,
        "Net cash provided by Financing Activities",
        0,
        &financing,
        None,
    );

    let mut net_change = operating;
    add_into(&mut net_change, &investing);
    add_into(&mut net_change, &financing);
    r.money(
        RowKind::Subtotal,
        "Net cash increase for period",
        0,
        &net_change,
        None,
    );

    let beg_cash: Vec<Money> = periods.iter().map(|p| p.beg_cash).collect();
    r.money(
        RowKind::Detail,
        "Cash at beginning of period",
        0,
        &beg_cash,
        None,
    );

    let mut end_cash = beg_cash;
    add_into(&mut end_cash, &net_change);
    r.money(RowKind::Total, "Cash at end of period", 0, &end_cash, None);

    if prev.is_some() {
        apply_comparison(&mut r);
    }
    r
}
