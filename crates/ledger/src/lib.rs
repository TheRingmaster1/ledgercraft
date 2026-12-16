//! L1 of LedgerCraft: the company model.
//!
//! A [`Company`] holds the chart of accounts, customers, vendors, items and
//! transactions. Every transaction form (invoice, bill, check, …) turns into
//! balanced double-entry [`Posting`]s; reports read only those postings, so
//! the books always balance by construction.

mod account;
mod bankfeed;
mod basis;
mod budget;
mod classes;
mod closing;
mod company;
mod error;
mod ids;
mod item;
mod merge;
mod opening;
mod orders;
mod party;
mod print;
mod reconcile;
mod recurring;
mod salestax;
mod template;
mod txn;
mod vat;

pub use account::{Account, AccountType, Class};
pub use bankfeed::{BankRule, FeedAction, FeedEntry, FeedLine, FeedLink, MATCH_DAYS};
pub use basis::AccountingBasis;
pub use budget::{budget_period_dates, budget_period_months, Budget, BudgetLine};
pub use classes::TxnClass;
pub use closing::{AuditEntry, Closing};
pub use company::{Company, CompanyInfo, LedgerEntry};
pub use error::{LedgerError, LedgerResult};
pub use ids::{
    AccountId, CustomerId, ItemId, RecurringId, TaxComponentId, TaxGroupId, TxnClassId, TxnId,
    VatAdjustmentId, VatCodeId, VendorId,
};
pub use item::{Item, ItemKind, ItemSpec};
pub use opening::{
    takes_opening_balance, OpeningBalances, OPENING_BALANCE_EQUITY, OPENING_BALANCE_MEMO,
};
pub use orders::{
    Estimate, EstimateId, EstimateSpec, EstimateStatus, PoLine, PurchaseOrder, PurchaseOrderId,
    PurchaseOrderSpec, PurchaseOrderStatus,
};
pub use party::{Address, Contact, Customer, Party, Vendor};
pub use print::{base64_decode, base64_encode, Logo, PdfTemplate, PrintStyle, LOGO_MAX_BYTES};
pub use reconcile::{ReconcileItem, Reconciliation};
pub use recurring::{
    can_recur, Frequency, Recurring, RecurringMode, RecurringSpec, TxnTemplate, MAX_CATCH_UP,
};
pub use salestax::{
    rate_publication_date, tax_payment_memo, AgencyOwed, CustomerTax, DatedRate, ImportedTax,
    InvoiceTax, TaxComponent, TaxGroup, TaxLine, TaxRate, TaxReview, SALES_TAX_ACCOUNT,
};
pub use template::{default_chart_of_accounts, AccountTemplate};
pub use txn::{
    AccountLine, Applied, Bill, Check, CreditMemo, Deposit, Invoice, JournalEntry, JournalLine,
    PayBill, Posting, ReceivePayment, Refund, Sale, SalesLine, SalesReceipt, Transaction, TxnBody,
    VendorCredit,
};
pub use vat::{
    is_us_country, vat_on, NewVatCode, VatActivity, VatAdjustment, VatCode, VatDefault, VatDetail,
    VatKind, VatLine, VatRelevance, VatReturnForm, VatSettings, VatSetup, VatSide,
};

pub use ledgercraft_core::{Date, Money, Qty};
