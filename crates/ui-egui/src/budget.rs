//! Lists > Budgets: monthly targets for income, COGS and expense accounts,
//! saved per 12-month fiscal year and compared against actuals in
//! Reports > Budget vs. Actual.

use std::collections::BTreeMap;

use eframe::egui::{self, Align, Layout, RichText, Ui};
use ledgercraft_core::{Date, Money};
use ledgercraft_engine::Command;
use ledgercraft_ledger::{
    budget_period_dates, budget_period_months, AccountId, AccountType, BudgetLine, Company,
};

use crate::widgets::{self, money_label};
use crate::{theme, Action, Reset};

#[derive(Default)]
pub(crate) struct BudgetState {
    pub year: Option<i32>,
    pub start_month: u32,
    pub rows: BTreeMap<AccountId, [String; 12]>,
    loaded: Option<(i32, u32, Vec<BudgetLine>)>,
}

fn clamp_start_month(month: u32) -> u32 {
    if (1..=12).contains(&month) {
        month
    } else {
        1
    }
}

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

fn month_header(year: i32, month: u32, start_month: u32) -> String {
    if start_month == 1 {
        month_abbr(month).to_string()
    } else {
        format!("{} {year}", month_abbr(month))
    }
}

fn period_title(year: i32, start_month: u32) -> String {
    if start_month == 1 {
        format!("FY {year}")
    } else if let Ok(slots) = budget_period_months(year, start_month) {
        let [first, .., last] = slots;
        format!(
            "FY {}-{} ({} {} – {} {})",
            first.0,
            last.0,
            month_abbr(first.1),
            first.0,
            month_abbr(last.1),
            last.0
        )
    } else {
        format!("FY {year}")
    }
}

impl BudgetState {
    pub(crate) fn force_reload(&mut self) {
        self.loaded = None;
    }

    fn period(&self, c: &Company) -> (i32, u32) {
        let start_month = clamp_start_month(c.info.fiscal_year_start_month);
        let year = self
            .year
            .unwrap_or_else(|| Date::today().fiscal_year_start(start_month).year());
        (year, start_month)
    }

    fn sync(&mut self, c: &Company) -> (i32, u32) {
        let (year, start_month) = self.period(c);
        self.year = Some(year);
        self.start_month = start_month;
        let current = c.budget_period_lines(year, start_month);
        if self
            .loaded
            .as_ref()
            .is_none_or(|(ly, lm, ll)| *ly != year || *lm != start_month || *ll != current)
        {
            self.load_rows(&current);
            self.loaded = Some((year, start_month, current));
        }
        (year, start_month)
    }

    fn load_rows(&mut self, lines: &[BudgetLine]) {
        self.rows.clear();
        for line in lines {
            let cells: [String; 12] = std::array::from_fn(|i| {
                line.months
                    .get(i)
                    .filter(|m| !m.is_zero())
                    .map(|m| m.to_plain_string())
                    .unwrap_or_default()
            });
            self.rows.insert(line.account, cells);
        }
    }

    fn ensure_loaded_snapshot(&mut self, c: &Company) {
        if self.loaded.is_none() {
            let (year, start_month) = self.period(c);
            self.year = Some(year);
            self.start_month = start_month;
            self.loaded = Some((year, start_month, c.budget_period_lines(year, start_month)));
        }
    }

    /// Copies the first non-empty month cell in `account`'s row across all 12 months.
    pub(crate) fn fill_row_across(&mut self, account: AccountId) {
        let Some(cells) = self.rows.get_mut(&account) else {
            return;
        };
        let Some(first) = cells
            .iter()
            .map(|s| s.trim())
            .find(|s| !s.is_empty())
            .map(str::to_string)
        else {
            return;
        };
        for cell in cells.iter_mut() {
            cell.clone_from(&first);
        }
    }

    /// Fills the editor from recorded ledger actuals for the 12 months starting
    /// at `(source_year, start_month)`. Returns `false` if none were found.
    pub(crate) fn fill_from_actuals(
        &mut self,
        c: &Company,
        source_year: i32,
        start_month: u32,
    ) -> bool {
        self.ensure_loaded_snapshot(c);
        let Ok(slots) = budget_period_months(source_year, start_month) else {
            return false;
        };
        let Ok((from, to)) = budget_period_dates(source_year, start_month) else {
            return false;
        };
        let mut per_acct: BTreeMap<AccountId, [Money; 12]> = BTreeMap::new();
        for e in c
            .ledger_entries()
            .into_iter()
            .filter(|e| e.date >= from && e.date <= to)
        {
            let Some(acct) = c.account(e.posting.account) else {
                continue;
            };
            if acct.kind.is_balance_sheet() {
                continue;
            }
            let Some(idx) = slots
                .iter()
                .position(|&(y, m)| y == e.date.year() && m == e.date.month())
            else {
                continue;
            };
            let nat = if acct.kind.is_debit_normal() {
                e.posting.amount
            } else {
                e.posting.amount.saturating_neg()
            };
            let row = per_acct.entry(acct.id).or_insert([Money::ZERO; 12]);
            if let Some(slot) = row.get_mut(idx) {
                *slot = slot.saturating_add(nat);
            }
        }
        let lines: Vec<BudgetLine> = per_acct
            .into_iter()
            .filter(|(_, months)| months.iter().any(|m| !m.is_zero()))
            .map(|(account, months)| BudgetLine { account, months })
            .collect();
        if lines.is_empty() {
            return false;
        }
        self.load_rows(&lines);
        true
    }

    /// Fills the editor from the saved budget for `(source_year, start_month)`.
    /// Returns `false` if none was saved.
    pub(crate) fn fill_from_budget(
        &mut self,
        c: &Company,
        source_year: i32,
        start_month: u32,
    ) -> bool {
        self.ensure_loaded_snapshot(c);
        let lines = c.budget_period_lines(source_year, start_month);
        if lines.is_empty() {
            return false;
        }
        self.load_rows(&lines);
        true
    }

    /// Builds `Command::BudgetSet` from the typed cells, or explains which
    /// account and month could not be parsed.
    pub(crate) fn build_command(&self, c: &Company) -> Result<Command, String> {
        let (year, start_month) = self.period(c);
        let slots = budget_period_months(year, start_month).map_err(|e| e.to_string())?;
        let mut lines = Vec::new();
        for (&account, cells) in &self.rows {
            if c.account(account)
                .is_some_and(|a| a.kind.is_balance_sheet())
            {
                continue;
            }
            let mut months = [Money::ZERO; 12];
            let mut any = false;
            for (i, raw) in cells.iter().enumerate() {
                let trimmed = raw.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let m = Money::parse(trimmed).map_err(|e| {
                    let col = slots
                        .get(i)
                        .map(|&(y, mo)| month_header(y, mo, start_month))
                        .unwrap_or_else(|| format!("Month {}", i + 1));
                    format!("{} ({col}): {e}", c.account_full_name(account))
                })?;
                if let Some(slot) = months.get_mut(i) {
                    *slot = m;
                }
                if !m.is_zero() {
                    any = true;
                }
            }
            if any {
                lines.push(BudgetLine { account, months });
            }
        }
        Ok(Command::BudgetSet {
            year,
            start_month,
            lines,
        })
    }
}

fn parsed_row_values(rows: &BTreeMap<AccountId, [String; 12]>, account: AccountId) -> [Money; 12] {
    let Some(cells) = rows.get(&account) else {
        return [Money::ZERO; 12];
    };
    std::array::from_fn(|i| {
        cells
            .get(i)
            .and_then(|s| Money::parse_or_zero(s).ok())
            .unwrap_or(Money::ZERO)
    })
}

fn add_months(into: &mut [Money; 12], add: &[Money; 12]) {
    for (t, v) in into.iter_mut().zip(add.iter()) {
        *t = t.saturating_add(*v);
    }
}

fn sub_months(a: &[Money; 12], b: &[Money; 12]) -> [Money; 12] {
    std::array::from_fn(|i| {
        a.get(i)
            .copied()
            .unwrap_or(Money::ZERO)
            .saturating_sub(b.get(i).copied().unwrap_or(Money::ZERO))
    })
}

fn add_month_arrays(a: &[Money; 12], b: &[Money; 12]) -> [Money; 12] {
    std::array::from_fn(|i| {
        a.get(i)
            .copied()
            .unwrap_or(Money::ZERO)
            .saturating_add(b.get(i).copied().unwrap_or(Money::ZERO))
    })
}

fn annual_total(months: &[Money; 12]) -> Money {
    months
        .iter()
        .fold(Money::ZERO, |acc, m| acc.saturating_add(*m))
}

fn section_accounts(
    c: &Company,
    rows: &BTreeMap<AccountId, [String; 12]>,
    kind: AccountType,
) -> Vec<(AccountId, String, usize, bool)> {
    c.accounts_in_tree_order()
        .into_iter()
        .filter(|(a, _)| {
            a.kind == kind
                && (a.active
                    || rows
                        .get(&a.id)
                        .is_some_and(|cells| cells.iter().any(|s| !s.trim().is_empty())))
        })
        .map(|(a, depth)| (a.id, a.display_name(), depth, a.active))
        .collect()
}

fn draw_section(
    ui: &mut Ui,
    heading: &str,
    accounts: &[(AccountId, String, usize, bool)],
    s: &mut BudgetState,
) -> [Money; 12] {
    let mut totals = [Money::ZERO; 12];
    ui.label(RichText::new(heading).strong());
    for _ in 0..14 {
        ui.label("");
    }
    ui.end_row();
    let height = ui.spacing().interact_size.y;
    for &(id, ref name, depth, active) in accounts {
        ui.horizontal(|ui| {
            let indent = u16::try_from(depth).unwrap_or(u16::MAX);
            ui.add_space(16.0 * f32::from(indent));
            let label = if active {
                RichText::new(name.as_str())
            } else {
                RichText::new(format!("{name} (inactive)")).color(theme::muted())
            };
            ui.label(label);
        });
        if ui
            .small_button("->")
            .on_hover_text("Copy the first entered month across the rest of this row")
            .clicked()
        {
            s.fill_row_across(id);
        }
        let entry = s.rows.entry(id).or_default();
        for cell in entry.iter_mut() {
            ui.add_sized(
                [72.0, height],
                egui::TextEdit::singleline(cell)
                    .align(egui::Align2::RIGHT_CENTER)
                    .hint_text("0.00"),
            );
        }
        let updated = parsed_row_values(&s.rows, id);
        add_months(&mut totals, &updated);
        money_label(ui, annual_total(&updated), true);
        ui.end_row();
    }
    totals
}

fn draw_subtotal_row(ui: &mut Ui, label: &str, months: &[Money; 12]) {
    ui.label(RichText::new(label).strong());
    ui.label("");
    for m in months {
        money_label(ui, *m, true);
    }
    money_label(ui, annual_total(months), true);
    ui.end_row();
}

pub(crate) fn page(ui: &mut Ui, c: &Company, s: &mut BudgetState, out: &mut Vec<Action>) {
    let (year, start_month) = s.sync(c);
    let max_year = if start_month == 1 { 9999 } else { 9998 };
    let Ok(slots) = budget_period_months(year, start_month) else {
        return;
    };
    let saved_periods: Vec<i32> = if start_month == 1 {
        c.budget_years()
    } else {
        let years = c.budget_years();
        if let (Some(&lo), Some(&hi)) = (years.first(), years.last()) {
            (lo.saturating_sub(1).max(1)..=hi.min(9998))
                .filter(|&y| !c.budget_period_lines(y, start_month).is_empty())
                .collect()
        } else {
            Vec::new()
        }
    };

    ui.label(RichText::new("Budgets").heading().color(theme::accent()));
    ui.label(
        RichText::new(
            "Enter monthly targets in each account's normal sign (positive for income and \
             expenses), then compare against your books in Reports > Budget vs. Actual.",
        )
        .color(theme::muted()),
    );
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(year > 1, egui::Button::new("<"))
            .on_hover_text("Previous fiscal year")
            .clicked()
        {
            s.year = Some(year.saturating_sub(1).max(1));
        }
        ui.label(RichText::new(period_title(year, start_month)).strong());
        if ui
            .add_enabled(year < max_year, egui::Button::new(">"))
            .on_hover_text("Next fiscal year")
            .clicked()
        {
            s.year = Some(year.saturating_add(1).min(max_year));
        }
        if !saved_periods.is_empty() {
            ui.separator();
            ui.label(RichText::new("Saved:").small().color(theme::muted()));
            for &y in &saved_periods {
                let tag = if start_month == 1 {
                    y.to_string()
                } else {
                    format!("{y}-{}", y + 1)
                };
                if ui.selectable_label(y == year, tag).clicked() {
                    s.year = Some(y);
                }
            }
        }
        ui.separator();
        if ui
            .button("View Budget vs. Actual")
            .on_hover_text("Open the Budget vs. Actual report for this year")
            .clicked()
        {
            if let Ok((from, to)) = budget_period_dates(year, start_month) {
                out.push(Action::BudgetReport(from, to));
            }
        }
    });
    ui.add_space(4.0);

    ui.horizontal_wrapped(|ui| {
        if ui
            .button(RichText::new("Save Budget").strong())
            .on_hover_text("Save this year's monthly targets. Edit > Undo takes it back.")
            .clicked()
        {
            match s.build_command(c) {
                Ok(cmd) => out.push(Action::Run {
                    cmd,
                    reset: Reset::Budget,
                }),
                Err(e) => out.push(Action::Error(e)),
            }
        }
        if ui
            .add_enabled(
                year > 1,
                egui::Button::new("Fill from prior year's actuals"),
            )
            .on_hover_text("Copy actual monthly income and expenses from the prior fiscal year")
            .clicked()
            && !s.fill_from_actuals(c, year.saturating_sub(1), start_month)
        {
            out.push(Action::Error(format!(
                "No income or expense transactions found for {}.",
                period_title(year.saturating_sub(1), start_month)
            )));
        }
        let has_prior_budget = year > 1 && !c.budget_period_lines(year - 1, start_month).is_empty();
        if ui
            .add_enabled(
                has_prior_budget,
                egui::Button::new("Copy prior year's budget"),
            )
            .on_hover_text("Copy targets saved for the prior fiscal year into this year")
            .clicked()
        {
            s.fill_from_budget(c, year - 1, start_month);
        }
        let has_saved = !c.budget_period_lines(year, start_month).is_empty();
        if ui
            .button("Clear Year")
            .on_hover_text("Remove all budgeted amounts for this year")
            .clicked()
        {
            if has_saved {
                out.push(Action::Run {
                    cmd: Command::BudgetClear { year, start_month },
                    reset: Reset::Budget,
                });
            } else {
                s.rows.clear();
            }
        }
    });
    ui.add_space(6.0);

    let income_accts = section_accounts(c, &s.rows, AccountType::Income);
    let cogs_accts = section_accounts(c, &s.rows, AccountType::CostOfGoodsSold);
    let expense_accts = section_accounts(c, &s.rows, AccountType::Expense);
    let other_income_accts = section_accounts(c, &s.rows, AccountType::OtherIncome);
    let other_expense_accts = section_accounts(c, &s.rows, AccountType::OtherExpense);

    egui::ScrollArea::both()
        .id_salt("budget_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new(("budget_grid", year, start_month))
                .striped(true)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    widgets::column_header(ui, "Account");
                    ui.label("");
                    for &(y, m) in &slots {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            widgets::column_header(ui, &month_header(y, m, start_month));
                        });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        widgets::column_header(ui, "Total");
                    });
                    ui.end_row();

                    let income = draw_section(ui, "Income", &income_accts, s);
                    draw_subtotal_row(ui, "Total Income", &income);

                    let gross = if cogs_accts.is_empty() {
                        income
                    } else {
                        let cogs = draw_section(ui, "Cost of Goods Sold", &cogs_accts, s);
                        draw_subtotal_row(ui, "Total COGS", &cogs);
                        let g = sub_months(&income, &cogs);
                        draw_subtotal_row(ui, "Gross Profit", &g);
                        g
                    };

                    let expenses = draw_section(ui, "Expenses", &expense_accts, s);
                    draw_subtotal_row(ui, "Total Expenses", &expenses);
                    let operating = sub_months(&gross, &expenses);
                    draw_subtotal_row(ui, "Net Operating Income", &operating);

                    let net_other =
                        if other_income_accts.is_empty() && other_expense_accts.is_empty() {
                            [Money::ZERO; 12]
                        } else {
                            let oi = if other_income_accts.is_empty() {
                                [Money::ZERO; 12]
                            } else {
                                draw_section(ui, "Other Income", &other_income_accts, s)
                            };
                            let oe = if other_expense_accts.is_empty() {
                                [Money::ZERO; 12]
                            } else {
                                draw_section(ui, "Other Expense", &other_expense_accts, s)
                            };
                            let no = sub_months(&oi, &oe);
                            draw_subtotal_row(ui, "Net Other Income", &no);
                            no
                        };

                    let net = add_month_arrays(&operating, &net_other);
                    draw_subtotal_row(ui, "Budgeted Net Income", &net);
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_command_and_reports_bad_cell_with_account_and_month() {
        let c = ledgercraft_engine::sample_company().unwrap();
        let rent = c.account_by_name("Rent").unwrap().id;
        let mut s = BudgetState {
            year: Some(2027),
            start_month: 1,
            ..BudgetState::default()
        };
        let mut row: [String; 12] = std::array::from_fn(|_| String::new());
        row[0] = "1,850.00".into();
        row[11] = "2,000".into();
        s.rows.insert(rent, row);

        let cmd = s.build_command(&c).unwrap();
        assert!(matches!(
            cmd,
            Command::BudgetSet { year: 2027, start_month: 1, ref lines }
                if lines.len() == 1
                    && lines[0].account == rent
                    && lines[0].months[0] == Money::from_dollars(1850)
                    && lines[0].months[11] == Money::from_dollars(2000)
        ));

        s.rows.get_mut(&rent).unwrap()[3] = "nope".into();
        let err = s.build_command(&c).unwrap_err();
        assert!(err.contains("Rent"), "{err}");
        assert!(err.contains("Apr"), "{err}");
    }

    #[test]
    fn fill_row_across_copies_first_non_empty_cell() {
        let mut s = BudgetState::default();
        let rent = AccountId(42);
        let mut row: [String; 12] = std::array::from_fn(|_| String::new());
        row[2] = "  450.50  ".into();
        s.rows.insert(rent, row);
        s.fill_row_across(rent);
        assert!(s.rows[&rent].iter().all(|c| c == "450.50"));
    }

    #[test]
    fn fill_from_actuals_and_prior_budget_populate_rows() {
        let c = ledgercraft_engine::sample_company().unwrap();
        let rent = c.account_by_name("Rent").unwrap().id;
        let mut s = BudgetState {
            year: Some(2027),
            start_month: 1,
            ..BudgetState::default()
        };
        assert!(!s.fill_from_actuals(&c, 2020, 1));
        assert!(s.fill_from_actuals(&c, 2026, 1));
        assert_eq!(s.rows[&rent][0], "1800.00");

        let sales = c.account_by_name("Sales").unwrap().id;
        assert!(s.fill_from_budget(&c, 2026, 1));
        assert_eq!(s.rows[&sales][0], "5000.00");
        assert_eq!(s.rows[&sales][3], "6500.00");
    }

    #[test]
    fn budgets_page_draws_with_sample_company() {
        let c = ledgercraft_engine::sample_company().unwrap();
        let mut s = BudgetState {
            year: Some(2026),
            start_month: 1,
            ..BudgetState::default()
        };
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        let mut out = Vec::new();
        theme::test_frame(&ctx, |ui| {
            page(ui, &c, &mut s, &mut out);
        });
        assert!(out.is_empty());
        assert!(!s.rows.is_empty());
    }
}
