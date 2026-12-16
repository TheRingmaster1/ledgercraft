//! Monthly account budgets for profit-and-loss accounts.
//!
//! Budgets are stored per calendar year (`months[0]` is January through
//! `months[11]` December) in each account's natural sign (positive for income,
//! cost of goods sold and expenses). Fiscal-year editing maps any 12-month
//! period starting on `fiscal_year_start_month` cleanly across the calendar
//! years it spans.

use std::collections::{BTreeMap, BTreeSet};

use ledgercraft_core::{Date, Money, MAX_CENTS};
use serde::{Deserialize, Serialize};

use crate::{AccountId, Company, LedgerError, LedgerResult};

/// One budgeted account across twelve months of a year (in natural sign).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetLine {
    pub account: AccountId,
    pub months: [Money; 12],
}

/// All budgeted accounts for a calendar year (`1..=9999`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Budget {
    pub year: i32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<BudgetLine>,
}

/// Returns the 12 consecutive `(calendar_year, calendar_month)` pairs starting
/// at `(year, start_month)`.
pub fn budget_period_months(year: i32, start_month: u32) -> LedgerResult<[(i32, u32); 12]> {
    if !(1..=12).contains(&start_month) {
        return Err(LedgerError::Invalid(format!(
            "Fiscal year start month {start_month} must be 1 to 12"
        )));
    }
    if !(1..=9999).contains(&year) || (start_month > 1 && year >= 9999) {
        return Err(LedgerError::Invalid(format!(
            "Budget year {year} is out of range"
        )));
    }
    Ok(std::array::from_fn(|i| {
        let idx = (start_month - 1) + u32::try_from(i).unwrap_or(0);
        let y = year + i32::try_from(idx / 12).unwrap_or(0);
        let m = (idx % 12) + 1;
        (y, m)
    }))
}

/// Returns the first and last calendar date of the 12-month budget period
/// starting at `(year, start_month)`.
pub fn budget_period_dates(year: i32, start_month: u32) -> LedgerResult<(Date, Date)> {
    let slots = budget_period_months(year, start_month)?;
    let [first, .., last] = slots;
    let from = Date::from_ymd(first.0, first.1, 1)?;
    let to = if last.1 == 12 {
        Date::from_ymd(last.0, 12, 31)?
    } else {
        Date::from_ymd(last.0, last.1 + 1, 1)?.add_days(-1)
    };
    Ok((from, to))
}

fn validate_months(months: &[Money; 12]) -> LedgerResult<()> {
    for m in months {
        if m.cents().unsigned_abs() > MAX_CENTS.unsigned_abs() {
            return Err(LedgerError::Overflow);
        }
    }
    Ok(())
}

impl Company {
    /// Budgeted amount for `account` in calendar `(year, month)` (`1..=12`),
    /// in the account's natural sign.
    pub fn budget_amount(&self, account: AccountId, year: i32, month: u32) -> Money {
        let Some(idx) = month.checked_sub(1).and_then(|m| usize::try_from(m).ok()) else {
            return Money::ZERO;
        };
        if idx >= 12 {
            return Money::ZERO;
        }
        self.budgets
            .iter()
            .find(|b| b.year == year)
            .and_then(|b| b.lines.iter().find(|l| l.account == account))
            .and_then(|l| l.months.get(idx).copied())
            .unwrap_or(Money::ZERO)
    }

    /// Sorted calendar years that have at least one non-zero budget line.
    pub fn budget_years(&self) -> Vec<i32> {
        let mut years: Vec<i32> = self
            .budgets
            .iter()
            .filter(|b| {
                b.lines
                    .iter()
                    .any(|l| l.months.iter().any(|m| !m.is_zero()))
            })
            .map(|b| b.year)
            .collect();
        years.sort_unstable();
        years.dedup();
        years
    }

    /// Returns all accounts with at least one non-zero budgeted month in the
    /// 12-month period starting at `(year, start_month)`, ordered by account id.
    pub fn budget_period_lines(&self, year: i32, start_month: u32) -> Vec<BudgetLine> {
        let Ok(slots) = budget_period_months(year, start_month) else {
            return Vec::new();
        };
        let [first, .., last] = slots;
        let mut accounts = BTreeSet::new();
        for b in &self.budgets {
            if b.year == first.0 || b.year == last.0 {
                for l in &b.lines {
                    accounts.insert(l.account);
                }
            }
        }
        let mut out = Vec::new();
        for account in accounts {
            let months: [Money; 12] = std::array::from_fn(|i| {
                slots
                    .get(i)
                    .map_or(Money::ZERO, |&(y, m)| self.budget_amount(account, y, m))
            });
            if months.iter().any(|m| !m.is_zero()) {
                out.push(BudgetLine { account, months });
            }
        }
        out
    }

    /// Total budgeted amount per account across all calendar months touched by
    /// `[from, to]` (inclusive), in each account's natural sign.
    pub fn budget_for_range(&self, from: Date, to: Date) -> BTreeMap<AccountId, Money> {
        let mut map = BTreeMap::new();
        if from > to {
            return map;
        }
        let from_ym = (from.year(), from.month());
        let to_ym = (to.year(), to.month());
        for b in &self.budgets {
            if b.year < from_ym.0 || b.year > to_ym.0 {
                continue;
            }
            for line in &b.lines {
                for (idx, &amt) in line.months.iter().enumerate() {
                    if amt.is_zero() {
                        continue;
                    }
                    let month = u32::try_from(idx + 1).unwrap_or(1);
                    let ym = (b.year, month);
                    if ym >= from_ym && ym <= to_ym {
                        let slot = map.entry(line.account).or_insert(Money::ZERO);
                        *slot = slot.saturating_add(amt);
                    }
                }
            }
        }
        map
    }

    fn validate_budget_account(&self, account: AccountId) -> LedgerResult<()> {
        let acct = self
            .account(account)
            .ok_or_else(|| LedgerError::NotFound(format!("Account {account}")))?;
        if acct.kind.is_balance_sheet() {
            return Err(LedgerError::Invalid(
                "Only income, cost of goods sold and expense accounts can be budgeted".into(),
            ));
        }
        Ok(())
    }

    fn set_budget_slot(&mut self, account: AccountId, year: i32, month: u32, amount: Money) {
        let Some(idx) = month.checked_sub(1).and_then(|m| usize::try_from(m).ok()) else {
            return;
        };
        if idx >= 12 {
            return;
        }
        if amount.is_zero() {
            if let Some(b) = self.budgets.iter_mut().find(|b| b.year == year) {
                if let Some(line) = b.lines.iter_mut().find(|l| l.account == account) {
                    if let Some(slot) = line.months.get_mut(idx) {
                        *slot = Money::ZERO;
                    }
                }
            }
            return;
        }
        if let Some(b) = self.budgets.iter_mut().find(|b| b.year == year) {
            if let Some(line) = b.lines.iter_mut().find(|l| l.account == account) {
                if let Some(slot) = line.months.get_mut(idx) {
                    *slot = amount;
                }
            } else {
                let mut months = [Money::ZERO; 12];
                if let Some(slot) = months.get_mut(idx) {
                    *slot = amount;
                }
                b.lines.push(BudgetLine { account, months });
            }
        } else {
            let mut months = [Money::ZERO; 12];
            if let Some(slot) = months.get_mut(idx) {
                *slot = amount;
            }
            self.budgets.push(Budget {
                year,
                lines: vec![BudgetLine { account, months }],
            });
        }
    }

    fn prune_budgets(&mut self) {
        for b in &mut self.budgets {
            b.lines.retain(|l| l.months.iter().any(|m| !m.is_zero()));
            b.lines.sort_by_key(|l| l.account);
        }
        self.budgets.retain(|b| !b.lines.is_empty());
        self.budgets.sort_by_key(|b| b.year);
    }

    /// Replaces the budget for the 12-month period starting at `(year, start_month)`.
    /// Months outside that 12-month window (even in the same calendar years when
    /// `start_month > 1`) are left untouched.
    pub fn set_budget_period(
        &mut self,
        year: i32,
        start_month: u32,
        lines: Vec<BudgetLine>,
    ) -> LedgerResult<()> {
        let slots = budget_period_months(year, start_month)?;
        let mut seen = BTreeSet::new();
        for line in &lines {
            self.validate_budget_account(line.account)?;
            if !seen.insert(line.account) {
                return Err(LedgerError::Duplicate(format!(
                    "A budget line for {}",
                    self.account_name(line.account)
                )));
            }
            validate_months(&line.months)?;
        }
        for &(y, m) in &slots {
            if let Some(idx) = m.checked_sub(1).and_then(|v| usize::try_from(v).ok()) {
                if let Some(b) = self.budgets.iter_mut().find(|b| b.year == y) {
                    for line in &mut b.lines {
                        if let Some(slot) = line.months.get_mut(idx) {
                            *slot = Money::ZERO;
                        }
                    }
                }
            }
        }
        for line in lines {
            for (&(y, m), &amt) in slots.iter().zip(line.months.iter()) {
                if !amt.is_zero() {
                    self.set_budget_slot(line.account, y, m, amt);
                }
            }
        }
        self.prune_budgets();
        Ok(())
    }

    /// Sets one account's budget across the 12-month period starting at
    /// `(year, start_month)`, leaving other accounts and months untouched.
    pub fn set_budget_account(
        &mut self,
        year: i32,
        start_month: u32,
        account: AccountId,
        months: [Money; 12],
    ) -> LedgerResult<()> {
        let slots = budget_period_months(year, start_month)?;
        self.validate_budget_account(account)?;
        validate_months(&months)?;
        for (&(y, m), &amt) in slots.iter().zip(months.iter()) {
            self.set_budget_slot(account, y, m, amt);
        }
        self.prune_budgets();
        Ok(())
    }

    /// Clears all budgeted amounts in the 12-month period starting at `(year, start_month)`.
    pub fn clear_budget_period(&mut self, year: i32, start_month: u32) -> LedgerResult<()> {
        self.set_budget_period(year, start_month, Vec::new())
    }

    /// Combines account `from`'s budgets into `into`'s when merging accounts.
    pub(crate) fn merge_account_budgets(&mut self, from: AccountId, into: AccountId) {
        for b in &mut self.budgets {
            let Some(pos) = b.lines.iter().position(|l| l.account == from) else {
                continue;
            };
            let removed = b.lines.remove(pos);
            if let Some(target) = b.lines.iter_mut().find(|l| l.account == into) {
                for (t, f) in target.months.iter_mut().zip(removed.months.iter()) {
                    *t = t.saturating_add(*f);
                }
            } else {
                b.lines.push(BudgetLine {
                    account: into,
                    months: removed.months,
                });
            }
        }
        self.prune_budgets();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acct(c: &Company, name: &str) -> AccountId {
        c.account_by_name(name).unwrap().id
    }

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    #[test]
    fn calendar_year_budget_set_get_and_prune() {
        let mut c = Company::with_default_accounts("Budget Co");
        let sales = acct(&c, "Sales");
        let rent = acct(&c, "Rent");
        let utilities = acct(&c, "Utilities");

        let mut sales_months = [Money::ZERO; 12];
        sales_months[0] = Money::from_dollars(10_000);
        sales_months[1] = Money::from_dollars(12_000);
        let rent_months = [Money::from_dollars(1_800); 12];
        let zero_months = [Money::ZERO; 12];

        c.set_budget_period(
            2026,
            1,
            vec![
                BudgetLine {
                    account: sales,
                    months: sales_months,
                },
                BudgetLine {
                    account: rent,
                    months: rent_months,
                },
                BudgetLine {
                    account: utilities,
                    months: zero_months,
                },
            ],
        )
        .unwrap();

        assert_eq!(c.budget_years(), vec![2026]);
        assert_eq!(c.budget_amount(sales, 2026, 1), Money::from_dollars(10_000));
        assert_eq!(c.budget_amount(sales, 2026, 2), Money::from_dollars(12_000));
        assert_eq!(c.budget_amount(sales, 2026, 3), Money::ZERO);
        assert_eq!(c.budget_amount(rent, 2026, 12), Money::from_dollars(1_800));
        assert_eq!(c.budget_amount(utilities, 2026, 1), Money::ZERO);
        // Out of range month safely returns zero.
        assert_eq!(c.budget_amount(rent, 2026, 0), Money::ZERO);
        assert_eq!(c.budget_amount(rent, 2026, 13), Money::ZERO);

        // Zero-only line was pruned from period lines.
        let lines = c.budget_period_lines(2026, 1);
        assert_eq!(lines.len(), 2);

        // Clearing removes the empty year completely.
        c.clear_budget_period(2026, 1).unwrap();
        assert!(c.budgets.is_empty());
        assert!(c.budget_years().is_empty());
    }

    #[test]
    fn fiscal_year_spanning_two_calendar_years_preserves_other_months() {
        let mut c = Company::with_default_accounts("Fiscal Co");
        let sales = acct(&c, "Sales");
        let rent = acct(&c, "Rent");

        // Pre-populate Jan-Jun 2026 and Jul-Dec 2027.
        c.set_budget_account(2026, 1, sales, [Money::from_dollars(100); 12])
            .unwrap();
        c.set_budget_account(2027, 1, sales, [Money::from_dollars(200); 12])
            .unwrap();

        // Set fiscal year Jul 2026 - Jun 2027 (`start_month = 7`).
        c.set_budget_period(
            2026,
            7,
            vec![
                BudgetLine {
                    account: sales,
                    months: [Money::from_dollars(500); 12],
                },
                BudgetLine {
                    account: rent,
                    months: [Money::from_dollars(1_000); 12],
                },
            ],
        )
        .unwrap();

        // Months outside Jul 2026 .. Jun 2027 stay intact.
        assert_eq!(c.budget_amount(sales, 2026, 6), Money::from_dollars(100));
        assert_eq!(c.budget_amount(sales, 2027, 7), Money::from_dollars(200));
        // Months inside Jul 2026 .. Jun 2027 have the new values.
        assert_eq!(c.budget_amount(sales, 2026, 7), Money::from_dollars(500));
        assert_eq!(c.budget_amount(sales, 2027, 6), Money::from_dollars(500));
        assert_eq!(c.budget_amount(rent, 2026, 12), Money::from_dollars(1_000));
        assert_eq!(c.budget_amount(rent, 2027, 1), Money::from_dollars(1_000));

        let (from, to) = budget_period_dates(2026, 7).unwrap();
        assert_eq!(from, d("2026-07-01"));
        assert_eq!(to, d("2027-06-30"));

        let (_, feb_end) = budget_period_dates(2027, 3).unwrap();
        assert_eq!(feb_end, d("2028-02-29"), "handles leap year February");

        // Clearing the fiscal year clears only Jul 2026 .. Jun 2027.
        c.clear_budget_period(2026, 7).unwrap();
        assert_eq!(c.budget_amount(sales, 2026, 6), Money::from_dollars(100));
        assert_eq!(c.budget_amount(sales, 2026, 7), Money::ZERO);
        assert_eq!(c.budget_amount(sales, 2027, 6), Money::ZERO);
        assert_eq!(c.budget_amount(sales, 2027, 7), Money::from_dollars(200));
    }

    #[test]
    fn set_budget_account_updates_one_without_wiping_others() {
        let mut c = Company::with_default_accounts("Single Co");
        let sales = acct(&c, "Sales");
        let rent = acct(&c, "Rent");

        c.set_budget_account(2026, 1, sales, [Money::from_dollars(4_000); 12])
            .unwrap();
        c.set_budget_account(2026, 1, rent, [Money::from_dollars(1_200); 12])
            .unwrap();
        assert_eq!(c.budget_amount(sales, 2026, 5), Money::from_dollars(4_000));
        assert_eq!(c.budget_amount(rent, 2026, 5), Money::from_dollars(1_200));

        // Zeroing rent removes only rent.
        c.set_budget_account(2026, 1, rent, [Money::ZERO; 12])
            .unwrap();
        assert_eq!(c.budget_amount(sales, 2026, 5), Money::from_dollars(4_000));
        assert_eq!(c.budget_amount(rent, 2026, 5), Money::ZERO);
    }

    #[test]
    fn budget_validation_rejects_bad_inputs() {
        let mut c = Company::with_default_accounts("Bad Co");
        let checking = acct(&c, "Checking");
        let equity = acct(&c, "Owner's Equity");
        let rent = acct(&c, "Rent");

        assert!(c
            .set_budget_account(2026, 1, checking, [Money::from_dollars(100); 12])
            .is_err());
        assert!(c
            .set_budget_account(2026, 1, equity, [Money::from_dollars(100); 12])
            .is_err());
        assert!(c
            .set_budget_account(2026, 1, AccountId(9999), [Money::from_dollars(100); 12])
            .is_err());
        assert!(c
            .set_budget_period(
                2026,
                1,
                vec![
                    BudgetLine {
                        account: rent,
                        months: [Money::from_dollars(100); 12],
                    },
                    BudgetLine {
                        account: rent,
                        months: [Money::from_dollars(200); 12],
                    },
                ],
            )
            .is_err());
        assert!(budget_period_months(2026, 0).is_err());
        assert!(budget_period_months(2026, 13).is_err());
        assert!(budget_period_months(0, 1).is_err());
        assert!(budget_period_months(9999, 2).is_err());
        assert!(budget_period_months(9999, 1).is_ok());
        assert!(c
            .set_budget_account(2026, 1, rent, [Money::from_cents(MAX_CENTS + 1); 12])
            .is_err());
    }

    #[test]
    fn budget_for_range_handles_partial_cross_year_reversed_and_huge_ranges() {
        let mut c = Company::with_default_accounts("Range Co");
        let rent = acct(&c, "Rent");
        let mut m25 = [Money::ZERO; 12];
        m25[11] = Money::from_dollars(1_000);
        c.set_budget_account(2025, 1, rent, m25).unwrap();
        let mut m26 = [Money::ZERO; 12];
        m26[0] = Money::from_dollars(1_100);
        m26[1] = Money::from_dollars(1_200);
        c.set_budget_account(2026, 1, rent, m26).unwrap();

        // Mid-month range covers all calendar months touched.
        let r = c.budget_for_range(d("2025-12-15"), d("2026-02-02"));
        assert_eq!(r.get(&rent), Some(&Money::from_dollars(3_300)));

        // Single month range.
        let single = c.budget_for_range(d("2026-02-01"), d("2026-02-28"));
        assert_eq!(single.get(&rent), Some(&Money::from_dollars(1_200)));

        // Reversed range returns empty map.
        assert!(c
            .budget_for_range(d("2026-03-01"), d("2026-01-01"))
            .is_empty());

        // Hostile full-calendar range completes instantly with exact sum.
        let hostile = c.budget_for_range(d("0001-01-01"), d("9999-12-31"));
        assert_eq!(hostile.get(&rent), Some(&Money::from_dollars(3_300)));
    }

    #[test]
    fn empty_budgets_are_omitted_and_old_files_open() {
        let mut c = Company::with_default_accounts("Serde Co");
        let json = serde_json::to_string(&c).unwrap();
        assert!(!json.contains("\"budgets\""));
        let back: Company = serde_json::from_str(&json).unwrap();
        assert_eq!(back, c);

        let rent = acct(&c, "Rent");
        c.set_budget_account(2026, 1, rent, [Money::from_dollars(500); 12])
            .unwrap();
        let with_budget = serde_json::to_string(&c).unwrap();
        assert!(with_budget.contains("\"budgets\""));
        let back_with: Company = serde_json::from_str(&with_budget).unwrap();
        assert_eq!(back_with, c);
    }
}
