//! Bring past transactions into a company from IIF (`TRNS`/`SPL`/`ENDTRNS`)
//! and CSV files.
//!
//! Two open, documented formats are supported:
//! * **IIF** (`!TRNS` / `!SPL` / `!ENDTRNS`): the tab-separated transaction
//!   format documented for QuickBooks Desktop. Standard types (`INVOICE`,
//!   `BILL`, `CHECK`, `CREDIT CARD`, `DEPOSIT`) become native LedgerCraft
//!   forms when their splits fit cleanly, and general journals, transfers,
//!   payments or complex multi-tax entries import as balanced journal entries
//!   preserving every account, amount, memo and customer/vendor. Non-posting
//!   records (`ESTIMATE`, `PURCHORD`, `SALESORD`) are skipped and noted.
//! * **CSV** with a header row, in either of two common layouts:
//!   1. **Multi-line journal / transaction export**: `Date`, `Account`, and
//!      either `Debit`/`Credit` or signed `Amount`, grouped by an optional
//!      transaction ID / number column (or balanced consecutive rows on the
//!      same date).
//!   2. **Two-account register / transfer CSV**: `Date`, `Account`,
//!      `Offset Account` (or `Category` / `To Account`), and `Amount`.
//!
//! Every imported transaction is validated through [`Company::post`] so
//! double-entry balance and A/R / A/P party rules are always enforced. Bad or
//! unbalanced transactions are skipped with a clear reason rather than
//! aborting the rest of the file.

use std::collections::HashMap;
use std::fmt;

use ledgercraft_ledger::{
    AccountId, AccountLine, AccountType, Bill, Check, Company, Contact, CustomerId, Date, Deposit,
    Invoice, JournalEntry, JournalLine, Money, Party, Qty, SalesLine, TxnBody, TxnClassId,
    VendorId,
};
use serde::{Deserialize, Serialize};

use crate::import::parse_csv;

/// Refuse absurdly large inputs (hostile or corrupt files).
const MAX_LINES: usize = 200_000;
/// Cap how many lines one transaction may hold.
const MAX_SPLITS_PER_TXN: usize = 2_000;

/// Format of a transaction import file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TxnFileFormat {
    Iif,
    Csv,
}

impl TxnFileFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Iif => "IIF transactions",
            Self::Csv => "CSV transactions",
        }
    }
}

/// One file's text to import as transactions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxnImportText {
    /// Leave `None` to detect IIF vs CSV from the contents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<TxnFileFormat>,
    pub text: String,
    /// The file's name, for messages.
    #[serde(default)]
    pub name: String,
}

const fn default_true() -> bool {
    true
}

/// Options controlling how transactions are imported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxnImportOptions {
    /// Skip transactions that already match a non-voided transaction in the
    /// company before this import (same date, number and postings).
    #[serde(default = "default_true")]
    pub skip_duplicates: bool,
    /// Create missing customers, vendors and classes referenced by imported
    /// transactions. Accounts must already exist in the chart of accounts.
    #[serde(default = "default_true")]
    pub create_missing_names: bool,
}

impl Default for TxnImportOptions {
    fn default() -> Self {
        Self {
            skip_duplicates: true,
            create_missing_names: true,
        }
    }
}

/// What a transaction import did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TxnImportSummary {
    pub invoices: usize,
    pub bills: usize,
    pub checks: usize,
    pub deposits: usize,
    pub journals: usize,
    pub duplicates: usize,
    pub customers_created: usize,
    pub vendors_created: usize,
    pub classes_created: usize,
    pub earliest: Option<Date>,
    pub latest: Option<Date>,
    /// One line per skipped transaction or unreadable row, with the reason.
    pub skipped: Vec<String>,
}

impl TxnImportSummary {
    pub fn imported(&self) -> usize {
        self.invoices + self.bills + self.checks + self.deposits + self.journals
    }

    pub fn merge(&mut self, other: Self) {
        self.invoices += other.invoices;
        self.bills += other.bills;
        self.checks += other.checks;
        self.deposits += other.deposits;
        self.journals += other.journals;
        self.duplicates += other.duplicates;
        self.customers_created += other.customers_created;
        self.vendors_created += other.vendors_created;
        self.classes_created += other.classes_created;
        self.earliest = match (self.earliest, other.earliest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        self.latest = match (self.latest, other.latest) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        self.skipped.extend(other.skipped);
    }

    fn note_date(&mut self, date: Date) {
        self.earliest = Some(self.earliest.map_or(date, |d| d.min(date)));
        self.latest = Some(self.latest.map_or(date, |d| d.max(date)));
    }
}

impl fmt::Display for TxnImportSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.imported();
        write!(
            f,
            "Imported {total} transaction{}",
            if total == 1 { "" } else { "s" }
        )?;
        let mut parts = Vec::new();
        let push = |parts: &mut Vec<String>, n: usize, one: &str, many: &str| {
            if n > 0 {
                parts.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        };
        push(&mut parts, self.invoices, "invoice", "invoices");
        push(&mut parts, self.bills, "bill", "bills");
        push(&mut parts, self.checks, "check/expense", "checks/expenses");
        push(&mut parts, self.deposits, "deposit", "deposits");
        push(
            &mut parts,
            self.journals,
            "journal entry",
            "journal entries",
        );
        if !parts.is_empty() {
            write!(f, " ({})", parts.join(", "))?;
        }
        if self.duplicates > 0 {
            write!(
                f,
                "; {} duplicate{} skipped",
                self.duplicates,
                if self.duplicates == 1 { "" } else { "s" }
            )?;
        }
        if !self.skipped.is_empty() {
            write!(f, "; {} skipped", self.skipped.len())?;
        }
        Ok(())
    }
}

/// Imports transactions from one or more IIF or CSV files into `company`.
pub fn import_transactions(
    company: &mut Company,
    files: &[TxnImportText],
    options: TxnImportOptions,
) -> Result<TxnImportSummary, String> {
    if files.is_empty() {
        return Err("Choose at least one IIF or CSV file to import.".into());
    }
    let mut existing = if options.skip_duplicates {
        snapshot_fingerprints(company)
    } else {
        HashMap::new()
    };
    let mut summary = TxnImportSummary::default();
    for file in files {
        let format = file.format.unwrap_or_else(|| detect_format(&file.text));
        let part = match format {
            TxnFileFormat::Iif => {
                import_iif_inner(company, &file.text, options, &mut existing, &file.name)
            }
            TxnFileFormat::Csv => {
                import_csv_inner(company, &file.text, options, &mut existing, &file.name)
            }
        }
        .map_err(|e| {
            if file.name.trim().is_empty() {
                e
            } else {
                format!("{}: {e}", file.name)
            }
        })?;
        summary.merge(part);
    }
    Ok(summary)
}

/// Imports transactions from a single IIF text into `company`.
pub fn import_iif_transactions(
    company: &mut Company,
    text: &str,
    options: TxnImportOptions,
) -> Result<TxnImportSummary, String> {
    let mut existing = if options.skip_duplicates {
        snapshot_fingerprints(company)
    } else {
        HashMap::new()
    };
    import_iif_inner(company, text, options, &mut existing, "")
}

/// Imports transactions from a single CSV text into `company`.
pub fn import_csv_transactions(
    company: &mut Company,
    text: &str,
    options: TxnImportOptions,
) -> Result<TxnImportSummary, String> {
    let mut existing = if options.skip_duplicates {
        snapshot_fingerprints(company)
    } else {
        HashMap::new()
    };
    import_csv_inner(company, text, options, &mut existing, "")
}

/// Guesses IIF vs CSV from the text's first non-empty lines.
pub fn detect_format(text: &str) -> TxnFileFormat {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for line in text.lines().take(50) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first = trimmed.split('\t').next().unwrap_or("").trim();
        if first.eq_ignore_ascii_case("!TRNS")
            || first.eq_ignore_ascii_case("!SPL")
            || first.eq_ignore_ascii_case("!ACCNT")
            || first.eq_ignore_ascii_case("!CUST")
            || first.eq_ignore_ascii_case("!VEND")
            || first.eq_ignore_ascii_case("!INVITEM")
            || first.eq_ignore_ascii_case("TRNS")
        {
            return TxnFileFormat::Iif;
        }
        break;
    }
    TxnFileFormat::Csv
}

// ----- Duplicate fingerprinting ----------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Fingerprint {
    date: Date,
    number: String,
    postings: Vec<(AccountId, Money, Option<Party>)>,
}

fn fingerprint_for(date: Date, number: &str, body: &TxnBody) -> Option<Fingerprint> {
    let mut postings: Vec<(AccountId, Money, Option<Party>)> = body
        .postings()
        .ok()?
        .into_iter()
        .map(|p| (p.account, p.amount, p.party))
        .collect();
    postings.sort_by_key(|(a, m, p)| {
        let party_key = match p {
            None => (0u8, 0u64),
            Some(Party::Customer(id)) => (1u8, id.0),
            Some(Party::Vendor(id)) => (2u8, id.0),
        };
        (a.0, m.cents(), party_key)
    });
    Some(Fingerprint {
        date,
        number: number.trim().to_string(),
        postings,
    })
}

fn snapshot_fingerprints(company: &Company) -> HashMap<Fingerprint, usize> {
    let mut map = HashMap::new();
    for txn in &company.transactions {
        if txn.voided {
            continue;
        }
        if let Some(fp) = fingerprint_for(txn.date, &txn.number, &txn.body) {
            *map.entry(fp).or_insert(0) += 1;
        }
    }
    map
}

// ----- Shared raw transaction representation ---------------------------------

struct RawLine {
    account_name: String,
    /// Signed amount: positive = debit, negative = credit.
    amount: Money,
    name: String,
    memo: String,
    item: String,
    qty: Option<Qty>,
    price: Option<Money>,
}

struct RawTxn {
    line_no: usize,
    trns_type: String,
    date: Date,
    due_date: Option<Date>,
    number: String,
    memo: String,
    class_name: String,
    /// First line is the header (`TRNS`) line for IIF, or the first split for CSV.
    lines: Vec<RawLine>,
}

// ----- Date & IIF helpers ----------------------------------------------------

/// Parses `YYYY-MM-DD`, `M/D/YYYY`, or 2-digit-year `M/D/YY` (common in IIF).
fn parse_date(input: &str) -> Option<Date> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if s.contains('/') {
        let parts: Vec<&str> = s.split('/').collect();
        if let [m, d, y] = parts.as_slice() {
            let y_trim = y.trim();
            if !y_trim.is_empty() && y_trim.len() <= 2 {
                let month: u32 = m.trim().parse().ok()?;
                let day: u32 = d.trim().parse().ok()?;
                let year_raw: i32 = y_trim.parse().ok()?;
                let year = if (0..=69).contains(&year_raw) {
                    2000 + year_raw
                } else if (70..=99).contains(&year_raw) {
                    1900 + year_raw
                } else {
                    year_raw
                };
                return Date::from_ymd(year, month, day).ok();
            }
        }
    }
    Date::parse(s).ok()
}

fn unquote_iif(s: &str) -> String {
    let t = s.trim();
    match t.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
        Some(inner) => inner.replace("\"\"", "\""),
        None => t.to_string(),
    }
}

struct Record {
    line: usize,
    cols: Vec<String>,
    values: Vec<String>,
}

impl Record {
    fn get(&self, names: &[&str]) -> &str {
        for name in names {
            let found = self
                .cols
                .iter()
                .position(|c| c.eq_ignore_ascii_case(name))
                .and_then(|i| self.values.get(i))
                .map(|v| v.trim())
                .filter(|v| !v.is_empty());
            if let Some(v) = found {
                return v;
            }
        }
        ""
    }
}

fn prefix_label(file_name: &str, line: usize) -> String {
    if file_name.trim().is_empty() {
        format!("Line {line}")
    } else {
        format!("{file_name} line {line}")
    }
}

// ----- IIF transaction parser ------------------------------------------------

fn import_iif_inner(
    company: &mut Company,
    text: &str,
    options: TxnImportOptions,
    existing: &mut HashMap<Fingerprint, usize>,
    file_name: &str,
) -> Result<TxnImportSummary, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut trns_cols: Vec<String> = Vec::new();
    let mut spl_cols: Vec<String> = Vec::new();
    let mut saw_trns_header = false;
    let mut summary = TxnImportSummary::default();

    struct Pending {
        line_no: usize,
        trns: Record,
        splits: Vec<Record>,
    }
    let mut current: Option<Pending> = None;

    let flush = |pending: Pending,
                 company: &mut Company,
                 summary: &mut TxnImportSummary,
                 existing: &mut HashMap<Fingerprint, usize>| {
        let loc = prefix_label(file_name, pending.line_no);
        let trns_type = pending.trns.get(&["TRNSTYPE"]).to_uppercase();
        if matches!(
            trns_type.as_str(),
            "ESTIMATE" | "PURCHORD" | "SALESORD" | "NONPOSTING"
        ) {
            summary
                .skipped
                .push(format!("{loc}: {trns_type} is non-posting and was skipped"));
            return;
        }
        let date_str = pending.trns.get(&["DATE"]);
        let Some(date) = parse_date(date_str) else {
            summary
                .skipped
                .push(format!("{loc}: unreadable date {date_str:?}"));
            return;
        };
        let due_date = {
            let s = pending.trns.get(&["DUEDATE"]);
            if s.is_empty() {
                None
            } else {
                parse_date(s)
            }
        };
        let mut lines = Vec::new();
        let all_records = std::iter::once(&pending.trns).chain(pending.splits.iter());
        for rec in all_records {
            let amt_str = rec.get(&["AMOUNT"]);
            let amount = if amt_str.is_empty() {
                Money::ZERO
            } else {
                match Money::parse(amt_str) {
                    Ok(m) => m,
                    Err(_) => {
                        summary.skipped.push(format!(
                            "{}: unreadable amount {amt_str:?}",
                            prefix_label(file_name, rec.line)
                        ));
                        return;
                    }
                }
            };
            // QuickBooks IIF exports sometimes contain $0 informational/subtotal SPL lines.
            if amount.is_zero() {
                continue;
            }
            let qty = {
                let s = rec.get(&["QNTY", "QTY"]);
                if s.is_empty() {
                    None
                } else {
                    Qty::parse(s)
                        .ok()
                        .map(|q| Qty::from_milli(q.milli().saturating_abs()))
                }
            };
            let price = {
                let s = rec.get(&["PRICE", "RATE"]);
                if s.is_empty() {
                    None
                } else {
                    Money::parse(s).ok().map(Money::abs)
                }
            };
            lines.push(RawLine {
                account_name: rec.get(&["ACCNT", "ACCOUNT"]).to_string(),
                amount,
                name: rec.get(&["NAME"]).to_string(),
                memo: rec.get(&["MEMO", "DESC"]).to_string(),
                item: rec.get(&["INVITEM", "ITEM"]).to_string(),
                qty,
                price,
            });
        }
        let class_name = {
            let c = pending.trns.get(&["CLASS"]);
            if !c.is_empty() {
                c.to_string()
            } else {
                pending
                    .splits
                    .iter()
                    .map(|s| s.get(&["CLASS"]))
                    .find(|c| !c.is_empty())
                    .unwrap_or("")
                    .to_string()
            }
        };
        let raw = RawTxn {
            line_no: pending.line_no,
            trns_type,
            date,
            due_date,
            number: pending.trns.get(&["DOCNUM", "NUM"]).to_string(),
            memo: pending.trns.get(&["MEMO"]).to_string(),
            class_name,
            lines,
        };
        post_raw_txn(company, raw, options, existing, summary, file_name);
    };

    for (n, line) in text.lines().enumerate().take(MAX_LINES) {
        let line_no = n + 1;
        if line.trim().is_empty() {
            continue;
        }
        let fields: Vec<String> = line.split('\t').map(unquote_iif).collect();
        let Some(tag) = fields.first() else {
            continue;
        };
        let tag_upper = tag.to_uppercase();
        match tag_upper.as_str() {
            "!TRNS" => {
                trns_cols = fields.iter().skip(1).map(|h| h.to_uppercase()).collect();
                saw_trns_header = true;
            }
            "!SPL" => {
                spl_cols = fields.iter().skip(1).map(|h| h.to_uppercase()).collect();
            }
            "!ENDTRNS" => {}
            "TRNS" => {
                if let Some(prev) = current.take() {
                    flush(prev, company, &mut summary, existing);
                }
                if trns_cols.is_empty() {
                    summary.skipped.push(format!(
                        "{}: TRNS row found before any !TRNS header",
                        prefix_label(file_name, line_no)
                    ));
                    continue;
                }
                current = Some(Pending {
                    line_no,
                    trns: Record {
                        line: line_no,
                        cols: trns_cols.clone(),
                        values: fields.iter().skip(1).cloned().collect(),
                    },
                    splits: Vec::new(),
                });
            }
            "SPL" => {
                if let Some(p) = current.as_mut() {
                    if p.splits.len() < MAX_SPLITS_PER_TXN && !spl_cols.is_empty() {
                        p.splits.push(Record {
                            line: line_no,
                            cols: spl_cols.clone(),
                            values: fields.iter().skip(1).cloned().collect(),
                        });
                    }
                }
            }
            "ENDTRNS" => {
                if let Some(prev) = current.take() {
                    flush(prev, company, &mut summary, existing);
                }
            }
            _ => {}
        }
    }
    if let Some(prev) = current.take() {
        flush(prev, company, &mut summary, existing);
    }
    if !saw_trns_header {
        return Err(
            "no !TRNS transaction header was found in this IIF file (for lists, use File > Import Lists…)"
                .into(),
        );
    }
    Ok(summary)
}

// ----- CSV transaction parser ------------------------------------------------

#[derive(Default)]
struct CsvCols {
    date: Option<usize>,
    due_date: Option<usize>,
    account: Option<usize>,
    offset_account: Option<usize>,
    debit: Option<usize>,
    credit: Option<usize>,
    amount: Option<usize>,
    group: Option<usize>,
    number: Option<usize>,
    txn_type: Option<usize>,
    name: Option<usize>,
    memo: Option<usize>,
    class: Option<usize>,
    item: Option<usize>,
}

impl CsvCols {
    fn from_header(header: &[String]) -> Self {
        let mut c = Self::default();
        for (i, h) in header.iter().enumerate() {
            let n = h.trim().to_lowercase();
            let slot = match n.as_str() {
                "date" | "transaction date" | "trans date" | "posting date" | "posted date" => {
                    &mut c.date
                }
                "due date" | "duedate" => &mut c.due_date,
                "account" | "account name" | "account number" | "from account" => &mut c.account,
                "offset account" | "counter account" | "to account" | "category"
                | "split account" => &mut c.offset_account,
                "debit" | "debits" => &mut c.debit,
                "credit" | "credits" => &mut c.credit,
                "amount" | "net amount" | "transaction amount" => &mut c.amount,
                "transaction" | "transaction id" | "txn" | "txn id" | "entry" | "entry #"
                | "journal" | "journal #" | "journal no" | "group" => &mut c.group,
                "num" | "no" | "no." | "number" | "ref" | "reference" | "docnum" | "check #"
                | "invoice #" => &mut c.number,
                "type" | "transaction type" | "trnstype" => &mut c.txn_type,
                "name" | "party" | "payee" | "customer" | "vendor" | "customer/vendor" => {
                    &mut c.name
                }
                "memo" | "description" | "memo/description" | "line description" | "notes" => {
                    &mut c.memo
                }
                "class" => &mut c.class,
                "item" | "product/service" | "product" | "service" => &mut c.item,
                _ => continue,
            };
            if slot.is_none() {
                *slot = Some(i);
            }
        }
        c
    }
}

fn import_csv_inner(
    company: &mut Company,
    text: &str,
    options: TxnImportOptions,
    existing: &mut HashMap<Fingerprint, usize>,
    file_name: &str,
) -> Result<TxnImportSummary, String> {
    let rows = parse_csv(text);
    let mut rows = rows.into_iter();
    let header = rows.next().ok_or("the file is empty")?;
    let cols = CsvCols::from_header(&header);
    let date_col = cols
        .date
        .ok_or("no Date column was found in the header row")?;
    let account_col = cols
        .account
        .ok_or("no Account column was found in the header row")?;
    if cols.debit.is_none() && cols.credit.is_none() && cols.amount.is_none() {
        return Err("no Debit/Credit or Amount column was found in the header row".into());
    }

    let mut summary = TxnImportSummary::default();
    let cell = |row: &[String], col: Option<usize>| -> String {
        col.and_then(|idx| row.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };

    // Shape 2: Two-account CSV (each row has Account + Offset Account + Amount/Debit/Credit).
    if let Some(offset_col) = cols.offset_account {
        for (i, row) in rows.enumerate().take(MAX_LINES) {
            let line_no = i + 2;
            if row.iter().all(|v| v.trim().is_empty()) {
                continue;
            }
            let loc = prefix_label(file_name, line_no);
            let date_str = cell(&row, Some(date_col));
            let Some(date) = parse_date(&date_str) else {
                summary
                    .skipped
                    .push(format!("{loc}: unreadable date {date_str:?}"));
                continue;
            };
            let acct_name = cell(&row, Some(account_col));
            let offset_name = cell(&row, Some(offset_col));
            let amount = match parse_csv_row_amount(&row, &cols) {
                Ok(m) if !m.is_zero() => m,
                Ok(_) => {
                    summary
                        .skipped
                        .push(format!("{loc}: zero amount was skipped"));
                    continue;
                }
                Err(e) => {
                    summary.skipped.push(format!("{loc}: {e}"));
                    continue;
                }
            };
            let memo = cell(&row, cols.memo);
            let name = cell(&row, cols.name);
            let raw = RawTxn {
                line_no,
                trns_type: normalize_csv_type(&cell(&row, cols.txn_type)),
                date,
                due_date: parse_date(&cell(&row, cols.due_date)),
                number: cell(&row, cols.number),
                memo: memo.clone(),
                class_name: cell(&row, cols.class),
                lines: vec![
                    RawLine {
                        account_name: acct_name,
                        amount,
                        name: name.clone(),
                        memo: memo.clone(),
                        item: String::new(),
                        qty: None,
                        price: None,
                    },
                    RawLine {
                        account_name: offset_name,
                        amount: Money::ZERO.saturating_sub(amount),
                        name,
                        memo,
                        item: cell(&row, cols.item),
                        qty: None,
                        price: None,
                    },
                ],
            };
            post_raw_txn(company, raw, options, existing, &mut summary, file_name);
        }
        return Ok(summary);
    }

    // Shape 1: Multi-line journal / transaction CSV.
    // Group key: explicit Transaction/Entry/Group column if present, else Number when
    // non-empty, else accumulate consecutive rows on the same date until balanced.
    struct Group {
        key: Option<String>,
        txn: RawTxn,
        running_sum: Money,
    }
    let mut current: Option<Group> = None;

    for (i, row) in rows.enumerate().take(MAX_LINES) {
        let line_no = i + 2;
        if row.iter().all(|v| v.trim().is_empty()) {
            continue;
        }
        let loc = prefix_label(file_name, line_no);
        let date_str = cell(&row, Some(date_col));
        let Some(date) = parse_date(&date_str) else {
            summary
                .skipped
                .push(format!("{loc}: unreadable date {date_str:?}"));
            continue;
        };
        let amount = match parse_csv_row_amount(&row, &cols) {
            Ok(m) => m,
            Err(e) => {
                summary.skipped.push(format!("{loc}: {e}"));
                continue;
            }
        };
        if amount.is_zero() {
            continue;
        }
        let explicit_group = {
            let g = cell(&row, cols.group);
            if !g.is_empty() {
                Some(g)
            } else {
                let n = cell(&row, cols.number);
                if !n.is_empty() {
                    Some(n)
                } else {
                    None
                }
            }
        };
        let raw_number = cell(&row, cols.number);
        let number = if raw_number.is_empty() {
            explicit_group.clone().unwrap_or_default()
        } else {
            raw_number
        };
        let trns_type = normalize_csv_type(&cell(&row, cols.txn_type));
        let due_date = parse_date(&cell(&row, cols.due_date));
        let memo = cell(&row, cols.memo);
        let class_name = cell(&row, cols.class);
        let line = RawLine {
            account_name: cell(&row, Some(account_col)),
            amount,
            name: cell(&row, cols.name),
            memo: memo.clone(),
            item: cell(&row, cols.item),
            qty: None,
            price: None,
        };

        let same_group = match &current {
            Some(g) => match (&g.key, &explicit_group) {
                (Some(a), Some(b)) => a == b && g.txn.date == date,
                (None, None) => g.txn.date == date && !g.running_sum.is_zero(),
                _ => false,
            },
            None => false,
        };

        if same_group {
            if let Some(g) = current.as_mut() {
                if g.txn.lines.len() < MAX_SPLITS_PER_TXN {
                    g.running_sum = g.running_sum.saturating_add(line.amount);
                    if g.txn.class_name.is_empty() && !class_name.is_empty() {
                        g.txn.class_name = class_name;
                    }
                    g.txn.lines.push(line);
                }
                // When grouping implicitly by date, flush as soon as a multi-line entry balances.
                if g.key.is_none() && g.txn.lines.len() >= 2 && g.running_sum.is_zero() {
                    if let Some(done) = current.take() {
                        post_raw_txn(
                            company,
                            done.txn,
                            options,
                            existing,
                            &mut summary,
                            file_name,
                        );
                    }
                }
            }
        } else {
            if let Some(prev) = current.take() {
                post_raw_txn(
                    company,
                    prev.txn,
                    options,
                    existing,
                    &mut summary,
                    file_name,
                );
            }
            current = Some(Group {
                key: explicit_group,
                running_sum: line.amount,
                txn: RawTxn {
                    line_no,
                    trns_type,
                    date,
                    due_date,
                    number,
                    memo,
                    class_name,
                    lines: vec![line],
                },
            });
        }
    }
    if let Some(prev) = current.take() {
        post_raw_txn(
            company,
            prev.txn,
            options,
            existing,
            &mut summary,
            file_name,
        );
    }

    Ok(summary)
}

fn parse_csv_row_amount(row: &[String], cols: &CsvCols) -> Result<Money, String> {
    let cell = |col: Option<usize>| -> &str {
        col.and_then(|idx| row.get(idx))
            .map(String::as_str)
            .unwrap_or("")
            .trim()
    };
    if cols.debit.is_some() || cols.credit.is_some() {
        let d_str = cell(cols.debit);
        let c_str = cell(cols.credit);
        if !d_str.is_empty() || !c_str.is_empty() {
            let debit =
                Money::parse_or_zero(d_str).map_err(|_| format!("unreadable debit {d_str:?}"))?;
            let credit =
                Money::parse_or_zero(c_str).map_err(|_| format!("unreadable credit {c_str:?}"))?;
            if debit.is_negative() || credit.is_negative() {
                return Err("debits and credits cannot be negative".into());
            }
            if !debit.is_zero() && !credit.is_zero() {
                return Err("a row cannot have both a debit and a credit".into());
            }
            return Ok(debit.saturating_sub(credit));
        }
    }
    if cols.amount.is_some() {
        let a_str = cell(cols.amount);
        return Money::parse_or_zero(a_str).map_err(|_| format!("unreadable amount {a_str:?}"));
    }
    Ok(Money::ZERO)
}

fn normalize_csv_type(text: &str) -> String {
    match text.trim().to_uppercase().as_str() {
        "INVOICE" => "INVOICE".into(),
        "BILL" => "BILL".into(),
        "CHECK" | "CHEQUE" | "EXPENSE" | "CASH" => "CHECK".into(),
        "CREDIT CARD" | "CREDIT CARD CHARGE" | "CCARD" => "CREDIT CARD".into(),
        "DEPOSIT" => "DEPOSIT".into(),
        "JOURNAL" | "JOURNAL ENTRY" | "GENERAL JOURNAL" => "GENERAL JOURNAL".into(),
        other => other.to_string(),
    }
}

// ----- Account, party, class resolution and posting --------------------------

/// Looks up an account by exact name/number, colon-delimited sub-account path
/// (`Parent:Child`), LedgerCraft display label (`1000 · Checking`), or unique
/// leaf name after `:`.
fn find_account(company: &Company, raw: &str) -> Option<AccountId> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Some(a) = company.account_by_name(raw) {
        return Some(a.id);
    }
    // LedgerCraft exports display names like "1000 · Checking".
    if let Some((num, name)) = raw.split_once(" · ") {
        if let Some(a) = company
            .account_by_name(num.trim())
            .or_else(|| company.account_by_name(name.trim()))
        {
            return Some(a.id);
        }
    }
    // Match full colon path (e.g. "Utilities:Electric") built from parent chain.
    if raw.contains(':') {
        for acct in &company.accounts {
            if account_colon_path(company, acct.id).eq_ignore_ascii_case(raw) {
                return Some(acct.id);
            }
        }
        // Fallback: unique leaf segment after the last ':'.
        if let Some(leaf) = raw
            .rsplit(':')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let matches: Vec<AccountId> = company
                .accounts
                .iter()
                .filter(|a| a.name.eq_ignore_ascii_case(leaf))
                .map(|a| a.id)
                .collect();
            if matches.len() == 1 {
                return matches.first().copied();
            }
        }
    }
    None
}

fn account_colon_path(company: &Company, id: AccountId) -> String {
    let mut parts = Vec::new();
    let mut cur = Some(id);
    for _ in 0..16 {
        let Some(acct) = cur.and_then(|a| company.account(a)) else {
            break;
        };
        parts.push(acct.name.as_str());
        cur = acct.parent;
    }
    parts.reverse();
    parts.join(":")
}

fn find_customer(company: &Company, name: &str) -> Option<CustomerId> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    company
        .customers
        .iter()
        .find(|c| c.contact.name.eq_ignore_ascii_case(name))
        .map(|c| c.id)
}

fn find_vendor(company: &Company, name: &str) -> Option<VendorId> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    company
        .vendors
        .iter()
        .find(|v| v.contact.name.eq_ignore_ascii_case(name))
        .map(|v| v.id)
}

fn find_class(company: &Company, name: &str) -> Option<TxnClassId> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    company
        .classes
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(name))
        .map(|c| c.id)
}

fn resolve_customer(
    company: &mut Company,
    name: &str,
    options: TxnImportOptions,
    summary: &mut TxnImportSummary,
) -> Result<CustomerId, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("an Accounts Receivable line requires a customer name".into());
    }
    if let Some(id) = find_customer(company, name) {
        return Ok(id);
    }
    if !options.create_missing_names {
        return Err(format!("customer {name:?} is not in the company"));
    }
    let id = company
        .add_customer(Contact {
            name: name.to_string(),
            ..Contact::default()
        })
        .map_err(|e| format!("could not add customer {name:?}: {e}"))?;
    summary.customers_created += 1;
    Ok(id)
}

fn resolve_vendor(
    company: &mut Company,
    name: &str,
    options: TxnImportOptions,
    summary: &mut TxnImportSummary,
) -> Result<VendorId, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("an Accounts Payable line requires a vendor name".into());
    }
    if let Some(id) = find_vendor(company, name) {
        return Ok(id);
    }
    if !options.create_missing_names {
        return Err(format!("vendor {name:?} is not in the company"));
    }
    let id = company
        .add_vendor(Contact {
            name: name.to_string(),
            ..Contact::default()
        })
        .map_err(|e| format!("could not add vendor {name:?}: {e}"))?;
    summary.vendors_created += 1;
    Ok(id)
}

fn resolve_check_payee(
    company: &mut Company,
    name: &str,
    options: TxnImportOptions,
    summary: &mut TxnImportSummary,
) -> Option<Party> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    if let Some(id) = find_vendor(company, name) {
        return Some(Party::Vendor(id));
    }
    if let Some(id) = find_customer(company, name) {
        return Some(Party::Customer(id));
    }
    if options.create_missing_names {
        if let Ok(id) = company.add_vendor(Contact {
            name: name.to_string(),
            ..Contact::default()
        }) {
            summary.vendors_created += 1;
            return Some(Party::Vendor(id));
        }
    }
    None
}

struct ResolvedLine {
    account: AccountId,
    kind: AccountType,
    amount: Money,
    name: String,
    memo: String,
    item: String,
    qty: Option<Qty>,
    price: Option<Money>,
}

fn post_raw_txn(
    company: &mut Company,
    raw: RawTxn,
    options: TxnImportOptions,
    existing: &mut HashMap<Fingerprint, usize>,
    summary: &mut TxnImportSummary,
    file_name: &str,
) {
    let loc = prefix_label(file_name, raw.line_no);
    if raw.lines.len() < 2 {
        summary
            .skipped
            .push(format!("{loc}: transaction needs at least two lines"));
        return;
    }

    // 1. Validate all accounts and double-entry balance BEFORE creating any names.
    let mut resolved = Vec::with_capacity(raw.lines.len());
    let mut total = Money::ZERO;
    for l in &raw.lines {
        let Some(acct_id) = find_account(company, &l.account_name) else {
            summary.skipped.push(format!(
                "{loc}: account {:?} not found (import your chart of accounts first)",
                l.account_name
            ));
            return;
        };
        let Some(acct) = company.account(acct_id) else {
            return;
        };
        if !acct.active {
            summary.skipped.push(format!(
                "{loc}: account {:?} is inactive",
                acct.display_name()
            ));
            return;
        }
        let Some(next) = total.checked_add(l.amount) else {
            summary.skipped.push(format!("{loc}: amount overflow"));
            return;
        };
        total = next;
        resolved.push(ResolvedLine {
            account: acct_id,
            kind: acct.kind,
            amount: l.amount,
            name: l.name.clone(),
            memo: l.memo.clone(),
            item: l.item.clone(),
            qty: l.qty,
            price: l.price,
        });
    }
    if !total.is_zero() {
        summary.skipped.push(format!(
            "{loc}: debits and credits are out of balance by {}",
            total.abs()
        ));
        return;
    }

    // Check A/R & A/P party presence before mutating anything.
    let head_name = resolved
        .first()
        .map(|l| l.name.trim().to_string())
        .unwrap_or_default();
    for l in &resolved {
        let party_name = if l.name.trim().is_empty() {
            head_name.as_str()
        } else {
            l.name.trim()
        };
        match l.kind {
            AccountType::AccountsReceivable => {
                if party_name.is_empty() {
                    summary.skipped.push(format!(
                        "{loc}: Accounts Receivable line has no customer name"
                    ));
                    return;
                }
                if !options.create_missing_names && find_customer(company, party_name).is_none() {
                    summary.skipped.push(format!(
                        "{loc}: customer {party_name:?} is not in the company"
                    ));
                    return;
                }
            }
            AccountType::AccountsPayable => {
                if party_name.is_empty() {
                    summary
                        .skipped
                        .push(format!("{loc}: Accounts Payable line has no vendor name"));
                    return;
                }
                if !options.create_missing_names && find_vendor(company, party_name).is_none() {
                    summary.skipped.push(format!(
                        "{loc}: vendor {party_name:?} is not in the company"
                    ));
                    return;
                }
            }
            _ => {}
        }
    }

    // 2. Build the best matching native LedgerCraft TxnBody (falling back to Journal).
    let body = match build_txn_body(company, &raw, &resolved, &head_name, options, summary) {
        Ok(b) => b,
        Err(e) => {
            summary.skipped.push(format!("{loc}: {e}"));
            return;
        }
    };

    // 3. Skip duplicates against transactions that existed before this import.
    if options.skip_duplicates {
        if let Some(fp) = fingerprint_for(raw.date, &raw.number, &body) {
            if let Some(count) = existing.get_mut(&fp) {
                if *count > 0 {
                    *count -= 1;
                    summary.duplicates += 1;
                    return;
                }
            }
        }
    }

    // 4. Post via Company::post (enforcing every ledger invariant).
    let kind_bucket = match &body {
        TxnBody::Invoice(_) => 0,
        TxnBody::Bill(_) => 1,
        TxnBody::Check(_) => 2,
        TxnBody::Deposit(_) => 3,
        _ => 4,
    };
    let txn_id = match company.post(raw.date, &raw.number, &raw.memo, body) {
        Ok(id) => id,
        Err(e) => {
            summary.skipped.push(format!("{loc}: {e}"));
            return;
        }
    };

    // 5. Attach class if provided.
    let class_trimmed = raw.class_name.trim();
    if !class_trimmed.is_empty() {
        let class_id = find_class(company, class_trimmed).or_else(|| {
            if options.create_missing_names {
                company.add_class(class_trimmed).ok().inspect(|_| {
                    summary.classes_created += 1;
                })
            } else {
                None
            }
        });
        if let Some(cid) = class_id {
            let _ = company.set_txn_class(txn_id, Some(cid));
        }
    }

    summary.note_date(raw.date);
    match kind_bucket {
        0 => summary.invoices += 1,
        1 => summary.bills += 1,
        2 => summary.checks += 1,
        3 => summary.deposits += 1,
        _ => summary.journals += 1,
    }
}

fn build_txn_body(
    company: &mut Company,
    raw: &RawTxn,
    lines: &[ResolvedLine],
    head_name: &str,
    options: TxnImportOptions,
    summary: &mut TxnImportSummary,
) -> Result<TxnBody, String> {
    let Some(head) = lines.first() else {
        return Err("transaction has no lines".into());
    };
    let splits = lines.get(1..).unwrap_or_default();
    let all_splits_non_party = splits.iter().all(|l| !l.kind.needs_party());

    // Native Check / Credit Card Charge
    if matches!(
        raw.trns_type.as_str(),
        "CHECK" | "CREDIT CARD" | "CCARD" | "CASH"
    ) && matches!(head.kind, AccountType::Bank | AccountType::CreditCard)
        && head.amount.is_negative()
        && all_splits_non_party
        && splits.iter().all(|l| l.amount.is_positive())
    {
        let payee = resolve_check_payee(company, head_name, options, summary);
        let acct_lines = splits
            .iter()
            .map(|l| AccountLine {
                account: l.account,
                description: l.memo.clone(),
                amount: l.amount,
            })
            .collect();
        return Ok(TxnBody::Check(Check {
            pay_from: head.account,
            payee,
            lines: acct_lines,
            vat: None,
        }));
    }

    // Native Deposit
    if raw.trns_type == "DEPOSIT"
        && matches!(
            head.kind,
            AccountType::Bank | AccountType::OtherCurrentAsset
        )
        && head.amount.is_positive()
        && all_splits_non_party
        && splits.iter().all(|l| l.amount.is_negative())
    {
        let acct_lines = splits
            .iter()
            .map(|l| AccountLine {
                account: l.account,
                description: l.memo.clone(),
                amount: l.amount.abs(),
            })
            .collect();
        return Ok(TxnBody::Deposit(Deposit {
            deposit_to: head.account,
            lines: acct_lines,
        }));
    }

    // Native Invoice (when splits are pure positive income lines without separate tax/discount quirks)
    if raw.trns_type == "INVOICE"
        && head.kind == AccountType::AccountsReceivable
        && head.amount.is_positive()
        && !head_name.is_empty()
        && all_splits_non_party
        && splits.iter().all(|l| l.amount.is_negative())
    {
        let customer = resolve_customer(company, head_name, options, summary)?;
        let terms_days = company
            .customer(customer)
            .map_or(0, |c| c.contact.terms_days);
        let due_date = raw
            .due_date
            .unwrap_or_else(|| raw.date.add_days(i64::from(terms_days)));
        let sales_lines = splits
            .iter()
            .map(|l| {
                let line_total = l.amount.abs();
                let item = if l.item.is_empty() {
                    None
                } else {
                    company
                        .items
                        .iter()
                        .find(|i| i.spec.name.eq_ignore_ascii_case(&l.item))
                        .map(|i| i.id)
                };
                // Only keep imported qty/price when they multiply cleanly to line_total
                // so integer-cent totals never drift.
                let (qty, rate) = match (l.qty, l.price) {
                    (Some(q), Some(r)) if q.milli() != 0 && r.times(q) == Some(line_total) => {
                        (q, r)
                    }
                    _ => (Qty::ONE, line_total),
                };
                SalesLine {
                    item,
                    description: l.memo.clone(),
                    qty,
                    rate,
                    account: l.account,
                    taxable: false,
                }
            })
            .collect();
        return Ok(TxnBody::Invoice(Invoice {
            customer,
            due_date,
            ar_account: head.account,
            lines: sales_lines,
            tax: None,
            ship_to: None,
            vat: None,
        }));
    }

    // Native Bill
    if raw.trns_type == "BILL"
        && head.kind == AccountType::AccountsPayable
        && head.amount.is_negative()
        && !head_name.is_empty()
        && all_splits_non_party
        && splits.iter().all(|l| l.amount.is_positive())
    {
        let vendor = resolve_vendor(company, head_name, options, summary)?;
        let terms_days = company.vendor(vendor).map_or(0, |v| v.contact.terms_days);
        let due_date = raw
            .due_date
            .unwrap_or_else(|| raw.date.add_days(i64::from(terms_days)));
        let bill_lines = splits
            .iter()
            .map(|l| AccountLine {
                account: l.account,
                description: l.memo.clone(),
                amount: l.amount,
            })
            .collect();
        return Ok(TxnBody::Bill(Bill {
            vendor,
            due_date,
            ap_account: head.account,
            lines: bill_lines,
            vat: None,
        }));
    }

    // General Journal Entry (handles GENERAL JOURNAL, TRANSFER, PAYMENT, BILLPMT,
    // CREDIT MEMO, complex multi-split tax/discount transactions, and CSV journals).
    let mut journal_lines = Vec::with_capacity(lines.len());
    for l in lines {
        let party_name = if l.name.trim().is_empty() {
            head_name
        } else {
            l.name.trim()
        };
        let party = match l.kind {
            AccountType::AccountsReceivable => Some(Party::Customer(resolve_customer(
                company, party_name, options, summary,
            )?)),
            AccountType::AccountsPayable => Some(Party::Vendor(resolve_vendor(
                company, party_name, options, summary,
            )?)),
            _ => None,
        };
        let (debit, credit) = if l.amount.is_positive() {
            (l.amount, Money::ZERO)
        } else {
            (Money::ZERO, l.amount.abs())
        };
        journal_lines.push(JournalLine {
            account: l.account,
            debit,
            credit,
            memo: l.memo.clone(),
            party,
        });
    }
    Ok(TxnBody::Journal(JournalEntry {
        lines: journal_lines,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    const SAMPLE_IIF: &str = "\
!TRNS\tTRNSID\tTRNSTYPE\tDATE\tACCNT\tNAME\tCLASS\tAMOUNT\tDOCNUM\tMEMO\tDUEDATE
!SPL\tSPLID\tTRNSTYPE\tDATE\tACCNT\tNAME\tCLASS\tAMOUNT\tDOCNUM\tMEMO\tQNTY\tPRICE\tINVITEM
!ENDTRNS
TRNS\t1\tINVOICE\t01/15/26\tAccounts Receivable\tAcme Corp\tWest\t1200.00\t1001\tWebsite redesign\t02/14/26
SPL\t2\tINVOICE\t01/15/26\tService Income\t\tWest\t-1200.00\t\tDesign hours\t-10\t120.00\t
SPL\t3\tINVOICE\t01/15/26\tService Income\t\tWest\t0.00\t\tSubtotal\t\t\t
ENDTRNS
TRNS\t4\tBILL\t01/18/26\tAccounts Payable\tTimber Co\t\t-450.00\tB-99\tOak lumber\t02/17/26
SPL\t5\tBILL\t01/18/26\tCost of Goods Sold\t\t\t450.00\t\tHardwood\t\t\t
ENDTRNS
TRNS\t6\tCHECK\t01/20/26\tChecking\tCity Power\t\t-185.50\t501\tJanuary electricity\t
SPL\t7\tCHECK\t01/20/26\tUtilities\t\t\t185.50\t\tPower bill\t\t\t
ENDTRNS
TRNS\t8\tDEPOSIT\t01/22/26\tChecking\t\t\t500.00\t\tOwner contribution\t
SPL\t9\tDEPOSIT\t01/22/26\tOwner's Equity\t\t\t-500.00\t\tCapital\t\t\t
ENDTRNS
TRNS\t10\tGENERAL JOURNAL\t01/31/26\tRent\t\t\t1500.00\tGJ-1\tJanuary rent\t
SPL\t11\tGENERAL JOURNAL\t01/31/26\tChecking\t\t\t-1500.00\t\tJanuary rent\t\t\t
ENDTRNS
TRNS\t12\tESTIMATE\t01/25/26\tEstimates\tAcme Corp\t\t900.00\tE-1\tQuote\t
SPL\t13\tESTIMATE\t01/25/26\tService Income\t\t\t-900.00\t\tQuote line\t\t\t
ENDTRNS
";

    #[test]
    fn iif_imports_native_forms_journals_classes_and_skips_duplicates() {
        let mut c = Company::with_default_accounts("Migration Co");
        let s = import_iif_transactions(&mut c, SAMPLE_IIF, TxnImportOptions::default()).unwrap();
        assert_eq!(
            (s.invoices, s.bills, s.checks, s.deposits, s.journals),
            (1, 1, 1, 1, 1),
            "{s:?}"
        );
        assert_eq!(s.imported(), 5);
        assert_eq!(s.customers_created, 1);
        assert_eq!(s.vendors_created, 2); // Timber Co + City Power
        assert_eq!(s.classes_created, 1); // West
        assert_eq!(s.skipped.len(), 1); // ESTIMATE
        assert_eq!(s.earliest, Some(d("2026-01-15")));
        assert_eq!(s.latest, Some(d("2026-01-31")));

        // Verify the invoice kept its 10 x $120.00 qty/rate and West class.
        let inv = c.transactions.iter().find(|t| t.number == "1001").unwrap();
        assert!(inv.class.is_some());
        match &inv.body {
            TxnBody::Invoice(i) => {
                assert_eq!(i.due_date, d("2026-02-14"));
                assert_eq!(i.lines[0].qty, Qty::from_whole(10));
                assert_eq!(i.lines[0].rate, Money::from_dollars(120));
            }
            other => assert!(matches!(other, TxnBody::Invoice(_))),
        }

        // Re-importing the exact same IIF file skips every transaction as a duplicate.
        let again =
            import_iif_transactions(&mut c, SAMPLE_IIF, TxnImportOptions::default()).unwrap();
        assert_eq!(again.imported(), 0);
        assert_eq!(again.duplicates, 5);
        assert_eq!(c.transactions.len(), 5);
    }

    #[test]
    fn iif_subaccount_paths_and_unbalanced_entries_are_handled() {
        let mut c = Company::with_default_accounts("Sub Co");
        let util = c.account_by_name("Utilities").unwrap().id;
        let elec = c
            .add_account("6510", "Electric", AccountType::Expense, "")
            .unwrap();
        c.set_account_parent(elec, Some(util)).unwrap();

        let iif = "\
!TRNS\tTRNSTYPE\tDATE\tACCNT\tAMOUNT\tMEMO
!SPL\tTRNSTYPE\tDATE\tACCNT\tAMOUNT\tMEMO
!ENDTRNS
TRNS\tCHECK\t2026-02-01\tChecking\t-75.00\tElectric bill
SPL\tCHECK\t2026-02-01\tUtilities:Electric\t75.00\tSub-account
ENDTRNS
TRNS\tGENERAL JOURNAL\t2026-02-02\tRent\t100.00\tUnbalanced
SPL\tGENERAL JOURNAL\t2026-02-02\tChecking\t-90.00\tShort by 10
ENDTRNS
";
        let s = import_iif_transactions(&mut c, iif, TxnImportOptions::default()).unwrap();
        assert_eq!(s.checks, 1);
        assert_eq!(s.skipped.len(), 1);
        assert!(s.skipped[0].contains("out of balance"));
        assert_eq!(c.account_balance(elec, None), Money::from_dollars(75));
    }

    #[test]
    fn csv_multiline_journal_and_two_account_csv_both_import() {
        let mut c = Company::with_default_accounts("CSV Co");
        let journal_csv = "\
Date,Entry,Account,Debit,Credit,Name,Memo
2026-03-01,JE-1,1000 · Checking,2500.00,,Owner,Seed capital
2026-03-01,JE-1,Owner's Equity,,2500.00,,Seed capital
2026-03-02,,Rent,800.00,,,March rent
2026-03-02,,Checking,,800.00,,March rent
2026-03-03,,Accounts Receivable,300.00,,Northwind,Retainer
2026-03-03,,Service Income,,300.00,,Retainer
";
        let s = import_csv_transactions(&mut c, journal_csv, TxnImportOptions::default()).unwrap();
        assert_eq!(s.journals, 3, "{s:?}");
        assert!(s.skipped.is_empty());
        assert_eq!(s.customers_created, 1);

        // Two-account register CSV (Account + Category + Amount)
        let register_csv = "\
Date,Type,Account,Category,Amount,Payee,Number,Memo
2026-03-05,Check,Checking,Office Supplies,-42.50,Paper Co,102,Envelopes
2026-03-06,Deposit,Checking,Service Income,600.00,Walk-in,,Cash sale
";
        let s2 =
            import_csv_transactions(&mut c, register_csv, TxnImportOptions::default()).unwrap();
        assert_eq!(s2.checks, 1, "{s2:?}");
        assert_eq!(s2.deposits, 1, "{s2:?}");
        assert!(s2.skipped.is_empty());
        assert_eq!(
            c.account_balance(c.account_by_name("Checking").unwrap().id, None),
            Money::from_cents(250_000 - 80_000 - 4_250 + 60_000)
        );
    }

    #[test]
    fn identical_transactions_inside_one_file_both_import_while_reimport_skips() {
        let mut c = Company::with_default_accounts("Coffee Co");
        let csv = "\
Date,Type,Account,Category,Amount,Payee,Memo
2026-04-01,Check,Checking,Meals,-5.00,Cafe,Coffee
2026-04-01,Check,Checking,Meals,-5.00,Cafe,Coffee
";
        let first = import_csv_transactions(&mut c, csv, TxnImportOptions::default()).unwrap();
        assert_eq!(first.checks, 2);
        assert_eq!(first.duplicates, 0);

        let second = import_csv_transactions(&mut c, csv, TxnImportOptions::default()).unwrap();
        assert_eq!(second.checks, 0);
        assert_eq!(second.duplicates, 2);
    }

    #[test]
    fn detect_format_distinguishes_iif_and_csv() {
        assert_eq!(detect_format(SAMPLE_IIF), TxnFileFormat::Iif);
        assert_eq!(
            detect_format("Date,Account,Debit,Credit\n2026-01-01,Checking,10,0\n"),
            TxnFileFormat::Csv
        );
    }
}
