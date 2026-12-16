use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use ledgercraft_core::Date;
use ledgercraft_file::{FileError, Protection};
use ledgercraft_ledger::{AuditEntry, Company, FeedAction, LedgerError, TxnId};

use crate::Command;

const MAX_UNDO: usize = 200;

#[derive(Debug)]
pub enum EngineError {
    Ledger(LedgerError),
    File(FileError),
    BadCommand(String),
    NoPath,
    Internal(String),
    /// The change is to closed books.
    Closed(String),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ledger(e) => fmt::Display::fmt(e, f),
            Self::File(e) => fmt::Display::fmt(e, f),
            Self::BadCommand(e) => write!(f, "not a valid command: {e}"),
            Self::NoPath => f.write_str("choose where to save the company file first"),
            Self::Internal(e) => write!(f, "internal error, nothing was changed: {e}"),
            Self::Closed(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<LedgerError> for EngineError {
    fn from(e: LedgerError) -> Self {
        Self::Ledger(e)
    }
}

impl From<FileError> for EngineError {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

/// What a successful command did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub command: &'static str,
    /// The id of anything created, e.g. `T42`.
    pub created: Option<String>,
}

/// An open company file with its undo history.
pub struct Session {
    company: Company,
    path: Option<PathBuf>,
    undo: Vec<(String, Company)>,
    redo: Vec<(String, Company)>,
    dirty: bool,
    /// The file's encryption key, when it is password protected.
    protection: Option<Protection>,
    /// The closing date password was entered: closed books can be changed
    /// until the company is closed.
    closing_unlocked: bool,
    /// How many daily backups to keep beside the file (0: none).
    backups: usize,
    /// Why the last save could not make its backup, if it could not.
    backup_problem: Option<String>,
}

impl Session {
    pub fn new(company: Company) -> Self {
        Self {
            company,
            path: None,
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            protection: None,
            closing_unlocked: false,
            backups: 0,
            backup_problem: None,
        }
    }

    /// Keep `keep` daily backups of the file, made before the first save of
    /// each day (0 turns backups off).
    pub fn set_backups(&mut self, keep: usize) {
        self.backups = keep;
    }

    /// Why the last save could not make its backup, once. The save itself
    /// went ahead.
    pub fn take_backup_problem(&mut self) -> Option<String> {
        self.backup_problem.take()
    }

    /// Makes today's backup of `path` if it is due. A backup that fails is
    /// reported, but never stops the save.
    fn backup(&mut self, path: &Path) {
        let result =
            ledgercraft_file::backup::backup_before_save(path, Date::today(), self.backups);
        if let Err(e) = result {
            self.backup_problem = Some(format!("The daily backup could not be made: {e}"));
        }
    }

    /// Forgets where the books came from: the next save asks where to save.
    /// Used when a backup is opened, so saving never overwrites the backup.
    pub fn detach(&mut self) {
        self.path = None;
        self.dirty = true;
    }

    /// Opens a plain company file. A protected one fails with
    /// `FileError::PasswordRequired`; open it with [`Session::open_with_password`].
    pub fn open(path: &Path) -> Result<Self, EngineError> {
        Self::load(path, None)
    }

    pub fn open_with_password(path: &Path, password: &str) -> Result<Self, EngineError> {
        Self::load(path, Some(password))
    }

    fn load(path: &Path, password: Option<&str>) -> Result<Self, EngineError> {
        let (company, protection) = ledgercraft_file::load(path, password)?;
        let mut s = Self::new(company);
        s.path = Some(path.to_path_buf());
        s.protection = protection;
        Ok(s)
    }

    /// True when the company file is password protected.
    pub fn is_protected(&self) -> bool {
        self.protection.is_some()
    }

    /// Whether `password` is the company file's password, to unlock a
    /// company locked while open. False for a file without one.
    pub fn password_matches(&self, password: &str) -> bool {
        self.protection
            .as_ref()
            .is_some_and(|p| p.matches(password))
    }

    /// Sets a new password (or removes it with `None`) and saves the file
    /// straight away if it has a location, so the change takes effect on disk
    /// immediately rather than at the next save.
    pub fn set_password(&mut self, password: Option<&str>) -> Result<(), EngineError> {
        self.protection = match password {
            Some(p) => Some(Protection::new(p)?),
            None => None,
        };
        if self.path.is_some() {
            self.save()
        } else {
            self.dirty = true;
            Ok(())
        }
    }

    pub fn company(&self) -> &Company {
        &self.company
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Window title: `Company — file.lcbooks*`.
    pub fn title(&self) -> String {
        let file = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Unsaved".into());
        let star = if self.dirty { "*" } else { "" };
        format!("{} — {file}{star}", self.company.info.name)
    }

    /// Whether the closing date password has been entered this session.
    pub fn closing_unlocked(&self) -> bool {
        self.closing_unlocked
    }

    /// Enters the closing date password: closed books can be changed until
    /// the company is closed. Without a password set there is nothing to
    /// unlock: the closing date itself has to move.
    pub fn unlock_closing(&mut self, password: &str) -> Result<(), EngineError> {
        let check = self
            .company
            .closing
            .as_ref()
            .and_then(|c| c.password.as_deref())
            .ok_or_else(|| EngineError::Closed("The closing date has no password.".into()))?;
        if ledgercraft_file::password_matches(password, check) {
            self.closing_unlocked = true;
            Ok(())
        } else {
            Err(EngineError::Closed(
                "That is not the closing date password.".into(),
            ))
        }
    }

    /// Refuses a change to transactions dated on or before the closing date,
    /// unless its password has been entered.
    fn check_closing(&self, cmd: &Command) -> Result<(), EngineError> {
        let Some(closing) = &self.company.closing else {
            return Ok(());
        };
        let has_password = closing.password.is_some();
        if has_password && self.closing_unlocked {
            return Ok(());
        }
        let txn_date = |id: &TxnId| self.company.txn(*id).map(|t| t.date);
        let dates: Vec<Date> = match cmd {
            Command::TxnPost { date, .. }
            | Command::RecurringEnter { date, .. }
            | Command::CompanyOpeningBalances { date, .. }
            | Command::VatAddAdjustment { date, .. }
            | Command::EstimateConvertToInvoice { date, .. }
            | Command::PoConvertToBill { date, .. } => vec![*date],
            Command::VatRemoveAdjustment { id } => self
                .company
                .vat_adjustment(*id)
                .map(|a| a.date)
                .into_iter()
                .collect(),
            Command::TxnUpdate { id, date, .. } => {
                txn_date(id).into_iter().chain([*date]).collect()
            }
            Command::TxnVoid { id } => txn_date(id).into_iter().collect(),
            Command::BankImport { entries, .. } => entries
                .iter()
                .filter(|e| matches!(e.action, FeedAction::Add { .. }))
                .map(|e| e.line.date)
                .collect(),
            Command::CompanySetClosing { .. } if has_password => {
                return Err(EngineError::Closed(
                    "Enter the closing date password first (File > Closing Date…).".into(),
                ));
            }
            _ => Vec::new(),
        };
        if dates.iter().any(|d| *d <= closing.date) {
            let how = if has_password {
                "enter the closing date password (File > Closing Date…) to change them"
            } else {
                "move the closing date (File > Closing Date…) to change them"
            };
            return Err(EngineError::Closed(format!(
                "The books are closed through {}: transactions dated then or before are \
                 locked. To change one, {how}.",
                closing.date
            )));
        }
        Ok(())
    }

    /// Why a change that rewrote transactions is refused: it changed one
    /// dated on or before the closing date (compared with `before`), and the
    /// closing date password has not been entered.
    /// `what` starts the message; `also` is added at its end.
    fn closed_changes(&self, before: &Company, what: &str, also: &str) -> Option<EngineError> {
        let closing = self.company.closing.as_ref()?;
        let has_password = closing.password.is_some();
        if has_password && self.closing_unlocked {
            return None;
        }
        let changed = before
            .transactions
            .iter()
            .filter(|t| t.date <= closing.date)
            .any(|t| self.company.txn(t.id).is_none_or(|now| now.body != t.body));
        // Or added one dated then or before.
        let added = self
            .company
            .transactions
            .iter()
            .any(|t| t.date <= closing.date && before.txn(t.id).is_none());
        (changed || added).then(|| {
            let how = if has_password {
                "enter the closing date password (File > Closing Date…) first"
            } else {
                "move the closing date (File > Closing Date…) first"
            };
            EngineError::Closed(format!(
                "{what} dated on or before the closing date ({}): {how}.{also}",
                closing.date
            ))
        })
    }

    /// What an audit trail entry says a command was done to.
    fn audit_detail(&self, cmd: &Command) -> String {
        let describe = |date: Date, number: &str, body: &ledgercraft_ledger::TxnBody| {
            let mut parts = vec![date.to_string(), body.label().to_string()];
            if !number.trim().is_empty() {
                parts.push(number.trim().to_string());
            }
            if let Some(party) = body.party() {
                parts.push(self.company.party_name(party));
            }
            if let Some(total) = body.total() {
                parts.push(total.to_string());
            }
            parts.join(" · ")
        };
        let cust_name = |id| {
            self.company
                .customer(id)
                .map_or_else(|| id.to_string(), |c| c.contact.name.clone())
        };
        let vend_name = |id| {
            self.company
                .vendor(id)
                .map_or_else(|| id.to_string(), |v| v.contact.name.clone())
        };
        match cmd {
            Command::TxnPost {
                date, number, body, ..
            } => describe(*date, number, body),
            Command::TxnUpdate {
                id,
                date,
                number,
                body,
                ..
            } => {
                let was = self
                    .company
                    .txn(*id)
                    .map(|t| describe(t.date, &t.number, &t.body))
                    .unwrap_or_default();
                format!("{} (was {was})", describe(*date, number, body))
            }
            Command::TxnVoid { id } => self
                .company
                .txn(*id)
                .map(|t| describe(t.date, &t.number, &t.body))
                .unwrap_or_default(),
            Command::CompanySetClosing { date: Some(d), .. } => format!("Closed through {d}"),
            Command::VatAddAdjustment {
                date,
                box_id,
                amount,
                ..
            } => format!("{date} · Box {} · {amount}", box_id.trim()),
            Command::VatRemoveAdjustment { id } => self
                .company
                .vat_adjustment(*id)
                .map(|a| format!("{} · Box {} · {}", a.date, a.box_id, a.amount))
                .unwrap_or_default(),
            Command::RecurringEnter {
                id,
                date,
                number,
                body,
                ..
            } => {
                let name = self
                    .company
                    .recurring(*id)
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                format!("{} (recurring {name})", describe(*date, number, body))
            }
            Command::RecurringEnterDue { through } => self
                .company
                .recurring_due(*through)
                .iter()
                .filter(|r| r.mode == ledgercraft_ledger::RecurringMode::Automatic)
                .map(|r| r.name.clone())
                .collect::<Vec<_>>()
                .join(", "),
            Command::ImportTransactions { files, .. } => files
                .iter()
                .map(|f| {
                    if f.name.trim().is_empty() {
                        "transactions".to_string()
                    } else {
                        f.name.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            Command::BudgetSet { year, lines, .. } => {
                format!("{year} · {} accounts", lines.len())
            }
            Command::BudgetSetAccount {
                year,
                account,
                months,
                ..
            } => {
                let total = months.iter().fold(ledgercraft_core::Money::ZERO, |acc, m| {
                    acc.saturating_add(*m)
                });
                format!("{year} · {} · {total}", self.company.account_name(*account))
            }
            Command::BudgetClear { year, .. } => format!("{year}"),
            Command::EstimateCreate { spec } | Command::EstimateUpdate { spec, .. } => {
                let num = spec.number.trim();
                let label = if num.is_empty() { "auto" } else { num };
                format!("{} · #{label} · {}", spec.date, cust_name(spec.customer))
            }
            Command::EstimateSetStatus { id, status } => self
                .company
                .estimate(*id)
                .map(|e| {
                    format!(
                        "{} · {} -> {}",
                        e.number,
                        cust_name(e.customer),
                        status.label()
                    )
                })
                .unwrap_or_else(|| format!("{id} -> {}", status.label())),
            Command::EstimateDelete { id } => self
                .company
                .estimate(*id)
                .map(|e| format!("{} · {}", e.number, cust_name(e.customer)))
                .unwrap_or_else(|| id.to_string()),
            Command::EstimateConvertToInvoice { id, date, .. } => self
                .company
                .estimate(*id)
                .map(|e| format!("{} · {} · {date}", e.number, cust_name(e.customer)))
                .unwrap_or_else(|| format!("{id} · {date}")),
            Command::PoCreate { spec } | Command::PoUpdate { spec, .. } => {
                let num = spec.number.trim();
                let label = if num.is_empty() { "auto" } else { num };
                format!("{} · #{label} · {}", spec.date, vend_name(spec.vendor))
            }
            Command::PoSetStatus { id, status } => self
                .company
                .purchase_order(*id)
                .map(|p| {
                    format!(
                        "{} · {} -> {}",
                        p.number,
                        vend_name(p.vendor),
                        status.label()
                    )
                })
                .unwrap_or_else(|| format!("{id} -> {}", status.label())),
            Command::PoDelete { id } => self
                .company
                .purchase_order(*id)
                .map(|p| format!("{} · {}", p.number, vend_name(p.vendor)))
                .unwrap_or_else(|| id.to_string()),
            Command::PoConvertToBill { id, date, .. } => self
                .company
                .purchase_order(*id)
                .map(|p| format!("{} · {} · {date}", p.number, vend_name(p.vendor)))
                .unwrap_or_else(|| format!("{id} · {date}")),
            _ => String::new(),
        }
    }

    /// Adds a line to the audit trail.
    fn audit(&mut self, action: String, detail: String) {
        self.company.audit.push(AuditEntry {
            at: now_text(),
            action,
            detail,
        });
    }

    /// Runs a command. On any error — including a bug that panics — the books
    /// are restored exactly as they were.
    pub fn execute(&mut self, cmd: Command) -> Result<Outcome, EngineError> {
        self.check_closing(&cmd)?;
        let id = cmd.id();
        let label = cmd.undo_label();
        let detail = self.audit_detail(&cmd);
        let merge = matches!(
            cmd,
            Command::AccountMerge { .. }
                | Command::CustomerMerge { .. }
                | Command::VendorMerge { .. }
                | Command::ItemMerge { .. }
        );
        // Automatic recurring transactions and imported transactions are only
        // known once parsed and applied.
        let entering = matches!(cmd, Command::RecurringEnterDue { .. });
        let importing_txns = matches!(cmd, Command::ImportTransactions { .. });
        let before = self.company.clone();
        let result = catch_unwind(AssertUnwindSafe(|| cmd.apply(&mut self.company)));
        // A merge rewrites the transactions that named what was merged away:
        // closed ones are as locked as for any other change.
        if (merge || entering || importing_txns) && matches!(result, Ok(Ok(_))) {
            let (what, also) = if merge {
                ("This merge would change transactions", "")
            } else if importing_txns {
                ("Imported transactions would be entered", "")
            } else {
                (
                    "Recurring transactions due would be entered",
                    " Or skip them on Lists > Recurring Transactions.",
                )
            };
            if let Some(e) = self.closed_changes(&before, what, also) {
                self.company = before;
                return Err(e);
            }
        }
        match result {
            Ok(Ok(created)) => {
                self.audit(label.clone(), detail);
                self.undo.push((label, before));
                if self.undo.len() > MAX_UNDO {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.dirty = true;
                Ok(Outcome {
                    command: id,
                    created,
                })
            }
            Ok(Err(e)) => {
                self.company = before;
                Err(e.into())
            }
            Err(_) => {
                self.company = before;
                Err(EngineError::Internal(format!("{id} panicked")))
            }
        }
    }

    /// Parses and runs a JSON command.
    pub fn execute_json(&mut self, json: &str) -> Result<Outcome, EngineError> {
        let cmd: Command =
            serde_json::from_str(json).map_err(|e| EngineError::BadCommand(e.to_string()))?;
        self.execute(cmd)
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|(l, _)| l.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|(l, _)| l.as_str())
    }

    /// Undoes the last command, returning its label.
    /// Undo and redo restore the books but not the audit trail, which only
    /// grows: they are recorded in it too.
    pub fn undo(&mut self) -> Option<String> {
        let (label, prev) = self.undo.pop()?;
        let log = std::mem::take(&mut self.company.audit);
        let current = std::mem::replace(&mut self.company, prev);
        self.company.audit = log;
        self.redo.push((label.clone(), current));
        self.audit(format!("Undo {label}"), String::new());
        self.dirty = true;
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let (label, next) = self.redo.pop()?;
        let log = std::mem::take(&mut self.company.audit);
        let current = std::mem::replace(&mut self.company, next);
        self.company.audit = log;
        self.undo.push((label.clone(), current));
        self.audit(format!("Redo {label}"), String::new());
        self.dirty = true;
        Some(label)
    }

    pub fn save(&mut self) -> Result<(), EngineError> {
        let path = self.path.clone().ok_or(EngineError::NoPath)?;
        self.backup(&path);
        ledgercraft_file::save(&path, &self.company, self.protection.as_ref())?;
        self.dirty = false;
        Ok(())
    }

    pub fn save_as(&mut self, path: &Path) -> Result<(), EngineError> {
        let path = ledgercraft_file::with_extension(path);
        self.backup(&path);
        ledgercraft_file::save(&path, &self.company, self.protection.as_ref())?;
        self.path = Some(path);
        self.dirty = false;
        Ok(())
    }
}

/// Now, as the audit trail writes it: `YYYY-MM-DD HH:MM UTC`.
fn now_text() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let time = secs % 86_400;
    format!(
        "{} {:02}:{:02} UTC",
        Date::today(),
        time / 3_600,
        time % 3_600 / 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file saved before encryption existed (format version 1) opens, takes
    /// a password, and is rewritten encrypted in place with its books intact.
    #[test]
    fn older_plain_files_upgrade_to_encrypted() {
        let dir = std::env::temp_dir().join(format!("lc-upgrade-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.lcbooks");
        let company = crate::sample_company().unwrap();
        // Exactly what LedgerCraft wrote before this change: plain version 1 JSON.
        std::fs::write(&path, ledgercraft_file::to_json(&company).unwrap()).unwrap();
        assert!(std::fs::read_to_string(&path)
            .unwrap()
            .contains("\"version\": 1"));

        let mut s = Session::open(&path).unwrap();
        assert!(!s.is_protected());
        s.set_password(Some("upgrade me please")).unwrap();
        assert!(!s.is_dirty(), "the upgrade is saved straight away");

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"version\": 2"));
        assert!(!text.contains("Pine Ridge"));
        let reopened = Session::open_with_password(&path, "upgrade me please").unwrap();
        assert_eq!(reopened.company(), &company);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn protected_sessions_save_encrypted_and_reopen_with_the_password() {
        let dir = std::env::temp_dir().join(format!("lc-session-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("locked.lcbooks");
        let mut s = Session::new(Company::with_default_accounts("Locked Co"));
        s.set_password(Some("open sesame please")).unwrap();
        s.save_as(&path).unwrap();
        assert!(ledgercraft_file::is_protected(&path));
        assert!(matches!(
            Session::open(&path),
            Err(EngineError::File(FileError::PasswordRequired))
        ));
        assert!(Session::open_with_password(&path, "nope nope nope").is_err());
        let mut reopened = Session::open_with_password(&path, "open sesame please").unwrap();
        assert!(reopened.is_protected());
        assert_eq!(reopened.company().info.name, "Locked Co");
        // Removing the password writes a plain file at once.
        reopened.set_password(None).unwrap();
        assert!(!ledgercraft_file::is_protected(&path));
        assert!(Session::open(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_commands_change_nothing_and_undo_works() {
        let mut s = Session::new(Company::with_default_accounts("Undo Co"));
        let before = s.company().clone();
        let bad = s.execute_json(r#"{"command":"account.create","name":"Checking","kind":"bank"}"#);
        assert!(bad.is_err());
        assert_eq!(s.company(), &before);
        assert!(!s.is_dirty());

        let ok = s
            .execute_json(
                r#"{"command":"account.create","number":"6700","name":"Postage","kind":"expense"}"#,
            )
            .unwrap();
        assert!(ok.created.is_some());
        assert!(s.company().account_by_name("Postage").is_some());
        assert_eq!(s.undo().as_deref(), Some("New Account Postage"));
        assert!(s.company().account_by_name("Postage").is_none());
        s.redo();
        assert!(s.company().account_by_name("Postage").is_some());
    }

    #[test]
    fn sales_tax_is_set_up_charged_and_undone_through_commands() {
        let mut s = Session::new(Company::with_default_accounts("Tax Co"));
        let state = s
            .execute_json(r#"{"command":"tax.create","name":"Utah State","agency":"Utah State Tax Commission","from":"2020-01-01","rate":"4.85"}"#)
            .unwrap()
            .created
            .unwrap();
        let id: u64 = state.trim_start_matches('X').parse().unwrap();
        s.execute_json(&format!(
            r#"{{"command":"tax.setRate","id":{id},"from":"2026-10-01","rate":5}}"#
        ))
        .unwrap();
        let group = s
            .execute_json(&format!(
                r#"{{"command":"taxGroup.create","name":"Statewide","components":[{id}]}}"#
            ))
            .unwrap()
            .created
            .unwrap();
        assert!(group.starts_with('G'));
        let c = s.company();
        let t = &c.tax_components[0];
        assert_eq!(t.rates.len(), 2);
        assert!(c.sales_tax_account().is_some());
        assert_eq!(s.undo().as_deref(), Some("New Tax Group Statewide"));
        assert!(s.company().tax_groups.is_empty());
        // Finding a customer's group imports it and assigns it in one step.
        let customer = s
            .execute_json(r#"{"command":"customer.create","contact":{"name":"Cafe"}}"#)
            .unwrap()
            .created
            .unwrap();
        let cid: u64 = customer.trim_start_matches('C').parse().unwrap();
        let find = format!(
            r#"{{"command":"tax.import","group":"Utah location 25-090","on":"2026-10-22","customer":{cid},
                "taxes":[{{"code":"49/45/49","name":"Utah State (file)","rates":[{{"from":"2019-04-01","rate":"4.85"}}]}}]}}"#
        );
        s.execute_json(&find).unwrap();
        let c = s.company();
        let group = c.customers[0]
            .tax
            .group
            .and_then(|g| c.tax_group(g))
            .map(|g| g.name.clone());
        assert_eq!(group.as_deref(), Some("Utah location 25-090"));
        assert_eq!(s.undo().as_deref(), Some("Find Tax Group"));
        assert_eq!(s.company().customers[0].tax.group, None);
        // A rate that is not a percentage is refused.
        let bad =
            format!(r#"{{"command":"tax.setRate","id":{id},"from":"2026-01-01","rate":"lots"}}"#);
        assert!(s.execute_json(&bad).is_err());
    }

    #[test]
    fn company_information_changes_and_undoes() {
        let mut s = Session::new(Company::with_default_accounts("Info Co"));
        let json = r#"{"command":"company.setInfo","name":" Info Co LLC ","phone":"555-0100",
            "address":{"line1":"1 Main St","city":"Provo","region":"UT"}}"#;
        s.execute_json(json).unwrap();
        assert_eq!(s.company().info.name, "Info Co LLC");
        assert_eq!(s.company().info.phone, "555-0100");
        assert_eq!(s.company().info.address.city, "Provo");
        assert_eq!(s.undo().as_deref(), Some("Company Information"));
        assert_eq!(s.company().info.name, "Info Co");
        assert!(s.company().info.address.is_empty());
        let blank = r#"{"command":"company.setInfo","name":"  "}"#;
        assert!(s.execute_json(blank).is_err());
    }

    #[test]
    fn every_command_rejects_empty_params_without_panicking() {
        for info in crate::CATALOG {
            let mut s = Session::new(Company::with_default_accounts("Fuzz"));
            let json = format!(r#"{{"command":"{}"}}"#, info.id);
            assert!(
                s.execute_json(&json).is_err(),
                "{} accepted empty params",
                info.id
            );
        }
    }

    #[test]
    fn editing_a_transaction_can_be_undone() {
        let mut s = Session::new(crate::sample_company().unwrap());
        let t = s
            .company()
            .transactions
            .iter()
            .rev()
            .find(|t| !t.voided && matches!(t.body, ledgercraft_ledger::TxnBody::Invoice(_)))
            .unwrap()
            .clone();
        s.execute(crate::Command::TxnUpdate {
            id: t.id,
            date: t.date,
            number: t.number.clone(),
            memo: "Edited".into(),
            body: t.body.clone(),
            class: None,
        })
        .unwrap();
        assert_eq!(s.company().txn(t.id).unwrap().memo, "Edited");
        assert_eq!(s.undo().as_deref(), Some("Edit Invoice"));
        assert_eq!(s.company().txn(t.id).unwrap().memo, t.memo);
    }

    #[test]
    fn reconciling_through_the_session_can_be_undone() {
        use ledgercraft_core::{Date, Money};
        let mut s = Session::new(crate::sample_company().unwrap());
        let checking = s.company().account_by_name("Checking").unwrap().id;
        let through = Date::parse("2099-12-31").unwrap();
        let items = s.company().unreconciled(checking, through);
        assert!(!items.is_empty());
        let ending = items
            .iter()
            .fold(Money::ZERO, |total, i| total.saturating_add(i.amount));
        s.execute(crate::Command::AccountReconcile {
            account: checking,
            statement_date: through,
            ending_balance: ending,
            cleared: items.iter().map(|i| i.txn).collect(),
        })
        .unwrap();
        assert_eq!(s.company().reconciled_balance(checking), ending);
        assert_eq!(s.undo().as_deref(), Some("Reconcile"));
        assert!(s.company().reconciliations_for(checking).is_empty());
    }

    /// Merging names on closed transactions is refused like editing them.
    #[test]
    fn merges_respect_the_closing_date() {
        let mut s = Session::new(crate::sample_company().unwrap());
        // Two vendors with January (closed) transactions.
        let c = s.company();
        let landlord = c
            .vendors
            .iter()
            .find(|v| v.contact.name == "Riverside Properties")
            .unwrap()
            .id;
        let lumber = c
            .vendors
            .iter()
            .find(|v| v.contact.name == "Canyon Lumber Supply")
            .unwrap()
            .id;
        let merge = crate::Command::VendorMerge {
            from: landlord,
            into: lumber,
        };
        assert!(matches!(
            s.execute(merge.clone()),
            Err(EngineError::Closed(_))
        ));
        assert!(s.company().vendor(landlord).is_some(), "nothing changed");
        // Inactive Old Mill Finishes has no transactions: it merges fine.
        let old_mill = s
            .company()
            .vendors
            .iter()
            .find(|v| v.contact.name == "Old Mill Finishes")
            .unwrap()
            .id;
        s.execute(crate::Command::VendorMerge {
            from: old_mill,
            into: lumber,
        })
        .unwrap();
        assert!(s.company().vendor(old_mill).is_none());
        assert_eq!(s.undo().as_deref(), Some("Merge Vendors"));
        assert!(s.company().vendor(old_mill).is_some());
    }

    /// Closing the books through March locks the sample's January
    /// transactions until the closing date password is entered.
    #[test]
    fn reopening_the_books_has_to_be_asked_for() {
        let mut s = Session::new(crate::sample_company().unwrap());
        assert!(s
            .execute_json(r#"{"command":"company.setClosing"}"#)
            .is_err());
        assert!(s.company().closing.is_some());
        s.execute_json(r#"{"command":"company.setClosing","date":null}"#)
            .unwrap();
        assert!(s.company().closing.is_none());
    }

    #[test]
    fn recurring_transactions_respect_the_closing_date_and_undo() {
        use ledgercraft_core::{Date, Money};
        use ledgercraft_ledger::{
            AccountLine, Check, Company, Frequency, RecurringMode, RecurringSpec, TxnBody,
            TxnTemplate,
        };
        let d = |t: &str| Date::parse(t).unwrap();
        let mut s = Session::new(Company::with_default_accounts("Recurring Co"));
        let id = |s: &Session, n: &str| s.company().account_by_name(n).unwrap().id;
        let create = crate::Command::RecurringCreate {
            spec: RecurringSpec {
                name: "Rent".into(),
                frequency: Frequency::Monthly,
                every: 1,
                next: d("2026-01-31"),
                end: None,
                mode: RecurringMode::Automatic,
            },
            template: TxnTemplate {
                date: d("2026-01-31"),
                memo: "Rent".into(),
                body: TxnBody::Check(Check {
                    vat: None,
                    payee: None,
                    pay_from: id(&s, "Checking"),
                    lines: vec![AccountLine {
                        account: id(&s, "Rent"),
                        description: String::new(),
                        amount: Money::from_dollars(1200),
                    }],
                }),
                class: None,
            },
        };
        // Through JSON, as the CLI sends it.
        let json = serde_json::to_string(&create).unwrap();
        let made = s.execute_json(&json).unwrap().created.unwrap();
        let rent = s.company().recurring[0].id;
        assert_eq!(made, rent.to_string());

        s.execute(crate::Command::CompanySetClosing {
            date: Some(d("2026-02-15")),
            password: None,
            keep_password: false,
        })
        .unwrap();
        let due = crate::Command::RecurringEnterDue {
            through: d("2026-03-31"),
        };
        // January's is in the closed books: nothing is entered.
        assert!(matches!(
            s.execute(due.clone()),
            Err(EngineError::Closed(_))
        ));
        assert!(s.company().transactions.is_empty());
        s.execute(crate::Command::RecurringSkip { id: rent })
            .unwrap();
        s.execute(due).unwrap();
        let dates: Vec<Date> = s.company().transactions.iter().map(|t| t.date).collect();
        assert_eq!(dates, [d("2026-02-28"), d("2026-03-31")]);
        assert_eq!(s.company().recurring[0].next(), Some(d("2026-04-30")));
        // One undo takes them both back, schedule included.
        s.undo();
        assert!(s.company().transactions.is_empty());
        assert_eq!(s.company().recurring[0].next(), Some(d("2026-02-28")));
    }

    #[test]
    fn lists_and_opening_balances_come_in_as_one_undoable_change_each() {
        use ledgercraft_core::{Date, Money};
        use ledgercraft_ledger::Company;
        let mut s = Session::new(Company::with_default_accounts("Moving Co"));
        let import = serde_json::json!({
            "command": "import.lists",
            "files": [
                {"list": "customers", "text": "Name,Terms\nAcme,Net 30\nBeta,15\n", "name": "c.csv"},
                {"list": "accounts", "text": "Name,Type\nChecking,Bank\nPetty Cash,Bank\n"}
            ]
        });
        let outcome = s.execute_json(&import.to_string()).unwrap();
        // Checking was already there: skipped, not an error.
        assert!(outcome.created.unwrap().contains("1 accounts, 2 customers"));
        assert_eq!(s.company().customers.len(), 2);
        assert_eq!(s.undo_label(), Some("Import Lists"));

        let acme = s.company().customers[0].id;
        let petty = s.company().account_by_name("Petty Cash").unwrap().id;
        let opening = crate::Command::CompanyOpeningBalances {
            date: Date::parse("2025-12-31").unwrap(),
            balances: ledgercraft_ledger::OpeningBalances {
                accounts: vec![(petty, Money::from_dollars(50))],
                customers: vec![(acme, Money::from_dollars(400))],
                vendors: Vec::new(),
            },
        };
        // Not into closed books.
        s.execute(crate::Command::CompanySetClosing {
            date: Some(Date::parse("2025-12-31").unwrap()),
            password: None,
            keep_password: false,
        })
        .unwrap();
        assert!(matches!(
            s.execute(opening.clone()),
            Err(EngineError::Closed(_))
        ));
        s.undo();
        s.execute(opening).unwrap();
        assert_eq!(s.company().transactions.len(), 2);
        assert_eq!(s.company().open_invoices(acme).len(), 1);
        s.undo();
        assert!(s.company().transactions.is_empty());
        s.undo();
        assert!(s.company().customers.is_empty());
    }

    #[test]
    fn a_company_switches_to_vat_and_records_it_through_commands() {
        use ledgercraft_core::Money;
        let mut s = Session::new(Company::with_default_accounts("German Engineering"));
        let enable = serde_json::json!({
            "command": "vat.enable",
            "setup": {
                "label": "VAT", "number": "4123456789", "period_months": 2,
                "period_end_month": 2, "return_form": "vat201", "from": "2018-04-01",
                "currency": "ZAR",
                "codes": [
                    {"name": "Standard 15%", "kind": "standard", "rate": "15"},
                    {"name": "Zero-rated", "kind": "zero_rated"}
                ]
            }
        });
        s.execute_json(&enable.to_string()).unwrap();
        assert!(s.company().uses_vat());
        assert!(s.company().info.own_currency);
        let customer = s
            .execute_json(r#"{"command":"customer.create","contact":{"name":"Durban Solar"}}"#)
            .unwrap()
            .created
            .unwrap();
        let c = s.company();
        let standard = c.vat_codes[0].id;
        let income = c.account_by_name("Service Income").unwrap().id;
        let ar = c.account_by_name("Accounts Receivable").unwrap().id;
        let date = ledgercraft_core::Date::parse("2026-11-10").unwrap();
        let vat = c
            .vat_detail(date, true, &[(Money::from_dollars(115), Some(standard))])
            .unwrap()
            .unwrap();
        let post = serde_json::json!({
            "command": "txn.post", "date": "2026-11-10",
            "body": {
                "type": "invoice", "customer": customer.trim_start_matches('C').parse::<u64>().unwrap(),
                "due_date": "2026-12-10", "ar_account": ar,
                "lines": [{"qty": 1000, "rate": 11500, "account": income}],
                "vat": vat
            }
        });
        s.execute_json(&post.to_string()).unwrap();
        let control = s.company().vat.as_ref().unwrap().account;
        assert_eq!(
            s.company().account_balance(control, None),
            Money::from_dollars(15)
        );
        assert_eq!(
            s.company().account_balance(income, None),
            Money::from_dollars(100)
        );
        // Once something has VAT, it cannot be switched off; undo can.
        assert!(s.execute_json(r#"{"command":"vat.disable"}"#).is_err());
        s.undo();
        s.undo();
        s.execute_json(r#"{"command":"vat.disable"}"#).unwrap();
        assert!(!s.company().uses_vat());
    }

    #[test]
    fn closed_books_are_locked() {
        use ledgercraft_core::Date;
        let mut s = Session::new(crate::sample_company().unwrap());
        let d = |t: &str| Date::parse(t).unwrap();
        s.execute(crate::Command::CompanySetClosing {
            date: Some(d("2026-03-31")),
            password: Some("year end".into()),
            keep_password: false,
        })
        .unwrap();
        let stored = s.company().closing.clone().unwrap();
        assert!(!stored.password.clone().unwrap().contains("year end"));
        let january = s
            .company()
            .transactions
            .iter()
            .find(|t| t.date < d("2026-02-01") && !t.voided)
            .unwrap()
            .clone();
        let edit = crate::Command::TxnUpdate {
            id: january.id,
            date: january.date,
            number: january.number.clone(),
            memo: "Changed".into(),
            body: january.body.clone(),
            class: None,
        };
        assert!(matches!(
            s.execute(edit.clone()),
            Err(EngineError::Closed(_))
        ));
        assert!(matches!(
            s.execute(crate::Command::TxnVoid { id: january.id }),
            Err(EngineError::Closed(_))
        ));
        // Moving an edit out of the closed period does not get round it.
        let mut moved = edit.clone();
        if let crate::Command::TxnUpdate { date, .. } = &mut moved {
            *date = d("2026-05-01");
        }
        assert!(s.execute(moved).is_err());
        // Nor can the closing date change without the password.
        let reopen = crate::Command::CompanySetClosing {
            date: None,
            password: None,
            keep_password: false,
        };
        assert!(matches!(
            s.execute(reopen.clone()),
            Err(EngineError::Closed(_))
        ));
        assert!(s.unlock_closing("wrong").is_err());
        s.unlock_closing("year end").unwrap();
        s.execute(edit).unwrap();
        s.execute(reopen).unwrap();
        assert!(s.company().closing.is_none());
    }

    #[test]
    fn every_change_goes_in_the_audit_trail() {
        let mut s = Session::new(crate::sample_company().unwrap());
        assert!(s.company().audit.is_empty());
        let t = s
            .company()
            .transactions
            .iter()
            .rev()
            .find(|t| !t.voided && matches!(t.body, ledgercraft_ledger::TxnBody::Check(_)))
            .unwrap()
            .clone();
        s.execute(crate::Command::TxnVoid { id: t.id }).unwrap();
        s.undo();
        s.redo();
        let log: Vec<&str> = s
            .company()
            .audit
            .iter()
            .map(|e| e.action.as_str())
            .collect();
        let void = format!("Void {}", t.id);
        let undo = format!("Undo {void}");
        let redo = format!("Redo {void}");
        assert_eq!(log, vec![void.as_str(), undo.as_str(), redo.as_str()]);
        let first = &s.company().audit[0];
        assert!(first.at.ends_with(" UTC") && first.date().is_some());
        assert!(
            first.detail.contains(&t.date.to_string()),
            "{}",
            first.detail
        );
    }

    #[test]
    fn saving_makes_the_daily_backup() {
        let dir = std::env::temp_dir().join(format!("lc-session-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Books.lcbooks");
        let mut s = Session::new(crate::sample_company().unwrap());
        s.set_backups(5);
        s.save_as(&path).unwrap();
        // The first save had no earlier file to copy.
        assert!(ledgercraft_file::backup::backups_of(&path).is_empty());
        s.save().unwrap();
        assert_eq!(ledgercraft_file::backup::backups_of(&path).len(), 1);
        assert!(s.take_backup_problem().is_none());
        // A backup opened and saved goes somewhere new, never over itself.
        let backup = ledgercraft_file::backup::backups_of(&path).remove(0);
        let mut restored = Session::open(&backup).unwrap();
        restored.detach();
        assert!(restored.path().is_none() && restored.is_dirty());
        assert!(matches!(restored.save(), Err(EngineError::NoPath)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sample_company_is_valid() {
        let c = crate::sample_company().unwrap();
        assert!(c.transactions.len() > 10);
    }

    /// The sample is meant to show off every feature: if one goes missing
    /// (or stops adding up), this says which.
    #[test]
    fn sample_company_shows_every_feature() {
        use ledgercraft_core::{Date, Money};
        use ledgercraft_ledger::{Party, TxnBody};
        let c = crate::sample_company().unwrap();
        let account = |name: &str| c.account_by_name(name).unwrap().id;
        let today = Date::parse("2026-10-22").unwrap();

        // Sales tax: taxed invoices, an exempt customer, a dated rate change,
        // a payment, and tax still owed.
        let taxed = c
            .transactions
            .iter()
            .filter(|t| matches!(&t.body, TxnBody::Invoice(i) if i.tax.is_some()))
            .count();
        assert!(taxed >= 8, "{taxed} taxed invoices");
        assert!(c.customers.iter().any(|x| x.tax.exempt));
        assert!(c.tax_components.iter().any(|t| t.rates.len() > 1));
        let owed = c.sales_tax_owed(today);
        assert!(owed
            .iter()
            .any(|o| o.paid.is_positive() && o.owed.is_positive()));
        assert!(c.tax_review_due(today).is_none());

        // Every aging column has something in it, on both sides.
        let ar = aging_buckets(&c, today, true);
        assert!(ar.iter().all(|m| m.is_positive()), "A/R aging {ar:?}");
        let ap = aging_buckets(&c, today, false);
        assert!(
            ap[0].is_positive() && ap[1].is_positive(),
            "A/P aging {ap:?}"
        );

        // Money waiting to be deposited, and reconciled card and savings
        // accounts, but Checking left for the Reconcile lesson.
        assert!(c
            .account_balance(account("Undeposited Funds"), None)
            .is_positive());
        assert_eq!(
            c.reconciliations_for(account("Business Credit Card")).len(),
            1
        );
        assert_eq!(c.reconciliations_for(account("Savings")).len(), 1);
        assert!(c.reconciliations_for(account("Checking")).is_empty());
        assert!(c.account_balance(account("Checking"), None).is_positive());

        // Sales paid on the spot, credits applied, refunded and still open.
        assert!(c
            .transactions
            .iter()
            .any(|t| matches!(t.body, TxnBody::SalesReceipt(_))));
        assert!(c
            .transactions
            .iter()
            .any(|t| matches!(&t.body, TxnBody::CreditMemo(m) if !m.applied.is_empty())));
        assert!(c
            .transactions
            .iter()
            .any(|t| matches!(t.body, TxnBody::Refund(_))));
        assert!(c
            .customers
            .iter()
            .any(|x| !c.open_credits_for(x.id, None).is_empty()));

        // Mistakes voided, things retired, rules for the bank download.
        assert!(c
            .transactions
            .iter()
            .any(|t| t.voided && matches!(t.body, TxnBody::Check(_))));
        assert!(c
            .transactions
            .iter()
            .any(|t| t.voided && matches!(t.body, TxnBody::Invoice(_))));
        assert!(c.customers.iter().any(|x| !x.active));
        assert!(c.vendors.iter().any(|x| !x.active));
        assert!(c.items.iter().any(|x| !x.active));
        assert!(!c.bank_rules.is_empty());
        assert!(!c.info.legal_name.is_empty() && !c.info.phone.is_empty());
        assert!(c.info.print.logo.is_some());
        assert!(c.closing.is_some());
        // A sub-account, and a duplicate customer to merge.
        assert!(c.accounts.iter().any(|a| a.parent.is_some()));
        assert!(c
            .customers
            .iter()
            .any(|x| x.contact.name == "Maple St. Cafe"));

        // Recurring: an automatic one not yet due, and a reminder due.
        assert!(c
            .recurring
            .iter()
            .any(|r| r.mode == ledgercraft_ledger::RecurringMode::Automatic));
        assert!(!c.automatic_due(today));
        let due: Vec<&str> = c
            .recurring_due(today)
            .iter()
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(due, ["Loan payment"]);
        for r in &c.recurring {
            c.recurring_body(r.id, r.next().unwrap()).unwrap();
        }

        // Classes: two in use (each on income), one inactive.
        assert!(c.classes.iter().any(|k| !k.active));
        for k in c.classes.iter().filter(|k| k.active) {
            assert!(
                c.transactions.iter().any(|t| t.class == Some(k.id)),
                "{} unused",
                k.name
            );
        }

        // A loan, partly repaid, and depreciation.
        let loan = c.account_balance(account("Loan Payable"), None);
        assert!(
            loan.is_positive() && loan < Money::from_dollars(12_000),
            "{loan}"
        );
        assert!(!c
            .account_balance(account("Accumulated Depreciation"), None)
            .is_zero());
        assert!(c
            .transactions
            .iter()
            .any(|t| matches!(t.body.party(), Some(Party::Vendor(_)))
                && matches!(t.body, TxnBody::PayBill(_))));
        assert!(!c.budgets.is_empty());
        assert!(!c.estimates.is_empty());
        assert!(!c.purchase_orders.is_empty());
    }

    /// Open invoices (or bills) on `as_of`, by how late: current, 1-30,
    /// 31-60, 61-90, over 90 days.
    fn aging_buckets(
        c: &ledgercraft_ledger::Company,
        as_of: ledgercraft_core::Date,
        receivable: bool,
    ) -> [ledgercraft_core::Money; 5] {
        use ledgercraft_ledger::TxnBody;
        let mut buckets = [ledgercraft_core::Money::ZERO; 5];
        for t in c.transactions.iter().filter(|t| !t.voided) {
            let due = match (&t.body, receivable) {
                (TxnBody::Invoice(i), true) => i.due_date,
                (TxnBody::Bill(b), false) => b.due_date,
                _ => continue,
            };
            let open = c.open_balance(t.id, Some(as_of));
            let i = match due.days_until(as_of) {
                i64::MIN..=0 => 0,
                1..=30 => 1,
                31..=60 => 2,
                61..=90 => 3,
                _ => 4,
            };
            buckets[i] = buckets[i].saturating_add(open);
        }
        buckets
    }

    #[test]
    fn vat_adjustments_respect_closing_date_and_undo() {
        use ledgercraft_core::Money;
        use ledgercraft_ledger::{NewVatCode, TaxRate, VatKind, VatReturnForm, VatSetup};
        let d = |s: &str| Date::parse(s).unwrap();
        let mut s = Session::new(Company::with_default_accounts("ZA Co"));
        s.execute(Command::VatEnable {
            setup: VatSetup {
                label: "VAT".into(),
                number: "4123456789".into(),
                inclusive: false,
                period_months: 2,
                period_end_month: 2,
                return_form: VatReturnForm::Vat201,
                from: d("2026-01-01"),
                currency: Some("ZAR".into()),
                codes: vec![NewVatCode {
                    name: "Standard 15%".into(),
                    kind: VatKind::Standard,
                    rate: TaxRate::parse("15").unwrap(),
                }],
            },
        })
        .unwrap();
        s.execute(Command::VatAddAdjustment {
            date: d("2026-11-15"),
            box_id: "17".into(),
            amount: Money::from_dollars(450),
            memo: "Bad debt write-off".into(),
        })
        .unwrap();
        assert_eq!(s.company().vat_adjustments.len(), 1);
        let adj_id = s.company().vat_adjustments[0].id;
        // Close through Nov 30: adding or removing an adjustment in the closed period is blocked.
        s.execute(Command::CompanySetClosing {
            date: Some(d("2026-11-30")),
            password: None,
            keep_password: false,
        })
        .unwrap();
        assert!(matches!(
            s.execute(Command::VatAddAdjustment {
                date: d("2026-11-20"),
                box_id: "12".into(),
                amount: Money::from_dollars(100),
                memo: String::new(),
            }),
            Err(EngineError::Closed(_))
        ));
        assert!(matches!(
            s.execute(Command::VatRemoveAdjustment { id: adj_id }),
            Err(EngineError::Closed(_))
        ));
        // An adjustment after the closing date succeeds and can be undone.
        s.execute(Command::VatAddAdjustment {
            date: d("2026-12-05"),
            box_id: "12".into(),
            amount: Money::from_dollars(200),
            memo: "Imported service".into(),
        })
        .unwrap();
        assert_eq!(s.company().vat_adjustments.len(), 2);
        s.undo();
        assert_eq!(s.company().vat_adjustments.len(), 1);
    }

    #[test]
    fn import_transactions_respects_closing_date_and_undo() {
        use ledgercraft_file::txn_import::{TxnImportOptions, TxnImportText};
        let d = |s: &str| Date::parse(s).unwrap();
        let mut s = Session::new(Company::with_default_accounts("Import Engine Co"));
        let csv = "Date,Account,Category,Amount,Memo\n2026-01-15,Checking,Service Income,250.00,Consulting\n";
        let cmd = || Command::ImportTransactions {
            files: vec![TxnImportText {
                format: None,
                text: csv.into(),
                name: "jan.csv".into(),
            }],
            options: TxnImportOptions::default(),
        };
        // Close through Jan 31: importing a Jan 15 transaction is blocked and leaves books untouched.
        s.execute(Command::CompanySetClosing {
            date: Some(d("2026-01-31")),
            password: None,
            keep_password: false,
        })
        .unwrap();
        assert!(matches!(s.execute(cmd()), Err(EngineError::Closed(_))));
        assert!(s.company().transactions.is_empty());

        // Move closing date earlier, import succeeds, and Undo takes the whole import back.
        s.execute(Command::CompanySetClosing {
            date: Some(d("2025-12-31")),
            password: None,
            keep_password: false,
        })
        .unwrap();
        let outcome = s.execute(cmd()).unwrap();
        assert_eq!(outcome.command, "import.transactions");
        assert_eq!(s.company().transactions.len(), 1);
        s.undo();
        assert!(s.company().transactions.is_empty());
    }

    #[test]
    fn budget_commands_validate_audit_and_undo() {
        use ledgercraft_core::Money;
        let mut s = Session::new(Company::with_default_accounts("Budget Engine Co"));
        let rent = s.company().account_by_name("Rent").unwrap().id;
        let sales = s.company().account_by_name("Sales").unwrap().id;
        let checking = s.company().account_by_name("Checking").unwrap().id;

        // budget.setAccount via JSON (omitting optional start_month defaults to 1).
        let set_acct = format!(
            r#"{{"command":"budget.setAccount","year":2026,"account":{},"months":[{}180000]}}"#,
            rent.0,
            "180000,".repeat(11)
        );
        let outcome = s.execute_json(&set_acct).unwrap();
        assert_eq!(outcome.command, "budget.setAccount");
        assert_eq!(
            s.company().budget_amount(rent, 2026, 6),
            Money::from_dollars(1800)
        );
        assert_eq!(
            s.company().audit.last().map(|a| a.action.as_str()),
            Some("Account Budget 2026")
        );

        // budget.set replaces the whole year; invalid balance-sheet account fails without changing books.
        let bad = format!(
            r#"{{"command":"budget.set","year":2026,"lines":[{{"account":{},"months":[{}100]}}]}}"#,
            checking.0,
            "100,".repeat(11)
        );
        assert!(s.execute_json(&bad).is_err());
        assert_eq!(
            s.company().budget_amount(rent, 2026, 6),
            Money::from_dollars(1800)
        );

        let set_all = format!(
            r#"{{"command":"budget.set","year":2026,"lines":[{{"account":{},"months":[{}500000]}}]}}"#,
            sales.0,
            "500000,".repeat(11)
        );
        s.execute_json(&set_all).unwrap();
        assert_eq!(
            s.company().budget_amount(sales, 2026, 1),
            Money::from_dollars(5000)
        );
        assert_eq!(s.company().budget_amount(rent, 2026, 1), Money::ZERO);

        // Undo & Redo restore cleanly.
        assert_eq!(s.undo().as_deref(), Some("Budget 2026"));
        assert_eq!(
            s.company().budget_amount(rent, 2026, 1),
            Money::from_dollars(1800)
        );
        assert_eq!(s.redo().as_deref(), Some("Budget 2026"));
        assert_eq!(
            s.company().budget_amount(sales, 2026, 1),
            Money::from_dollars(5000)
        );

        // budget.clear clears the period and can be undone.
        s.execute_json(r#"{"command":"budget.clear","year":2026}"#)
            .unwrap();
        assert!(s.company().budgets.is_empty());
        assert_eq!(s.undo().as_deref(), Some("Clear Budget 2026"));
        assert_eq!(
            s.company().budget_amount(sales, 2026, 1),
            Money::from_dollars(5000)
        );
    }

    #[test]
    fn estimate_po_and_vendor_credit_commands_support_undo_and_closing_date() {
        use ledgercraft_core::{Money, Qty};
        use ledgercraft_ledger::{
            AccountLine, AccountType, Applied, Contact, EstimateSpec, EstimateStatus, PoLine,
            PurchaseOrderSpec, PurchaseOrderStatus, SalesLine, TxnBody, VendorCredit,
        };
        let d = |s: &str| Date::parse(s).unwrap();
        let mut s = Session::new(Company::with_default_accounts("Orders Engine Co"));
        let sales = s.company().account_by_name("Sales").unwrap().id;
        let supplies = s.company().account_by_name("Office Supplies").unwrap().id;
        let ap = s
            .company()
            .first_account_of(AccountType::AccountsPayable)
            .unwrap();
        s.execute(Command::CustomerCreate {
            contact: Contact {
                name: "Cafe".into(),
                terms_days: 30,
                ..Contact::default()
            },
        })
        .unwrap();
        let cust = s.company().customers[0].id;
        s.execute(Command::VendorCreate {
            contact: Contact {
                name: "Mill".into(),
                terms_days: 15,
                ..Contact::default()
            },
        })
        .unwrap();
        let vend = s.company().vendors[0].id;

        s.execute(Command::CompanySetClosing {
            date: Some(d("2026-03-31")),
            password: None,
            keep_password: false,
        })
        .unwrap();

        // Create Estimate & PO via commands (non-posting, succeeds even with March date).
        s.execute(Command::EstimateCreate {
            spec: EstimateSpec {
                date: d("2026-03-15"),
                expiration_date: Some(d("2026-04-30")),
                number: String::new(),
                customer: cust,
                ship_to: None,
                lines: vec![SalesLine {
                    item: None,
                    description: "Table".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(1500),
                    account: sales,
                    taxable: false,
                }],
                tax: None,
                vat: None,
                memo: "Custom order".into(),
                class: None,
            },
        })
        .unwrap();
        let est_id = s.company().estimates[0].id;
        s.execute(Command::EstimateSetStatus {
            id: est_id,
            status: EstimateStatus::Accepted,
        })
        .unwrap();

        s.execute(Command::PoCreate {
            spec: PurchaseOrderSpec {
                date: d("2026-03-20"),
                expected_date: Some(d("2026-04-05")),
                number: String::new(),
                vendor: vend,
                ship_to: None,
                lines: vec![PoLine {
                    item: None,
                    account: supplies,
                    description: "Hardware".into(),
                    qty: Qty::from_whole(2),
                    rate: Money::from_dollars(125),
                }],
                vat: None,
                memo: String::new(),
                class: None,
            },
        })
        .unwrap();
        let po_id = s.company().purchase_orders[0].id;

        // Converting onto a closed date is blocked.
        assert!(matches!(
            s.execute(Command::EstimateConvertToInvoice {
                id: est_id,
                date: d("2026-03-25"),
                due_date: None,
                number: String::new(),
            }),
            Err(EngineError::Closed(_))
        ));
        assert!(matches!(
            s.execute(Command::PoConvertToBill {
                id: po_id,
                date: d("2026-03-25"),
                due_date: None,
                number: String::new(),
            }),
            Err(EngineError::Closed(_))
        ));

        // Converting after closing date succeeds and sets links.
        let inv_out = s
            .execute(Command::EstimateConvertToInvoice {
                id: est_id,
                date: d("2026-04-10"),
                due_date: None,
                number: String::new(),
            })
            .unwrap();
        assert_eq!(inv_out.command, "estimate.convertToInvoice");
        assert_eq!(
            s.company().estimate(est_id).unwrap().status,
            EstimateStatus::Invoiced
        );
        assert_eq!(
            s.company().customer_balance(cust),
            Money::from_dollars(1500)
        );

        let bill_out = s
            .execute(Command::PoConvertToBill {
                id: po_id,
                date: d("2026-04-11"),
                due_date: None,
                number: "MILL-4".into(),
            })
            .unwrap();
        assert_eq!(bill_out.command, "po.convertToBill");
        let po = s.company().purchase_order(po_id).unwrap();
        assert_eq!(po.status, PurchaseOrderStatus::Billed);
        let bill_id = po.converted_to.unwrap();
        assert_eq!(s.company().vendor_balance(vend), Money::from_dollars(250));

        // Vendor Credit via JSON txn.post applied to the created bill.
        let vc_json = serde_json::json!({
            "command": "txn.post",
            "date": "2026-04-12",
            "number": "VC-1",
            "memo": "Short shipment",
            "body": TxnBody::VendorCredit(VendorCredit {
                vendor: vend,
                ap_account: ap,
                lines: vec![AccountLine {
                    account: supplies,
                    description: "Damaged batch".into(),
                    amount: Money::from_dollars(50),
                }],
                applied: vec![Applied {
                    txn: bill_id,
                    amount: Money::from_dollars(50),
                }],
                vat: None,
            }),
        })
        .to_string();
        s.execute_json(&vc_json).unwrap();
        assert_eq!(
            s.company().open_balance(bill_id, None),
            Money::from_dollars(200)
        );
        assert_eq!(s.company().vendor_balance(vend), Money::from_dollars(200));

        // Single-step Undo rolls back the Vendor Credit, then PoConvertToBill, then EstimateConvertToInvoice.
        assert_eq!(s.undo().as_deref(), Some("Vendor Credit"));
        assert_eq!(
            s.company().open_balance(bill_id, None),
            Money::from_dollars(250)
        );
        assert_eq!(s.undo().as_deref(), Some("Convert Purchase Order to Bill"));
        assert_eq!(
            s.company().purchase_order(po_id).unwrap().status,
            PurchaseOrderStatus::Open
        );
        assert!(s
            .company()
            .purchase_order(po_id)
            .unwrap()
            .converted_to
            .is_none());
        assert_eq!(s.company().vendor_balance(vend), Money::ZERO);

        assert_eq!(s.undo().as_deref(), Some("Convert Estimate to Invoice"));
        assert_eq!(
            s.company().estimate(est_id).unwrap().status,
            EstimateStatus::Accepted
        );
        assert_eq!(s.company().customer_balance(cust), Money::ZERO);

        // Redo restores Estimate conversion.
        assert_eq!(s.redo().as_deref(), Some("Convert Estimate to Invoice"));
        assert_eq!(
            s.company().estimate(est_id).unwrap().status,
            EstimateStatus::Invoiced
        );
    }
}
