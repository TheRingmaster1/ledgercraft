//! Non-posting customer estimates / quotes and vendor purchase orders, plus
//! single-step conversion to posted invoices and bills.

use std::fmt;

use ledgercraft_core::{Date, Money, Qty};
use serde::{Deserialize, Serialize};

use crate::{
    AccountId, AccountLine, AccountType, Address, Bill, Company, CustomerId, Invoice, InvoiceTax,
    ItemId, LedgerError, LedgerResult, Sale, SalesLine, TxnBody, TxnClassId, TxnId, VatDetail,
    VendorId,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EstimateId(pub u64);

impl fmt::Display for EstimateId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "E{}", self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PurchaseOrderId(pub u64);

impl fmt::Display for PurchaseOrderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "P{}", self.0)
    }
}

/// Workflow state of a non-posting customer estimate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstimateStatus {
    #[default]
    Open,
    Accepted,
    Declined,
    Invoiced,
    Closed,
}

impl EstimateStatus {
    pub const ALL: [Self; 5] = [
        Self::Open,
        Self::Accepted,
        Self::Declined,
        Self::Invoiced,
        Self::Closed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Accepted => "Accepted",
            Self::Declined => "Declined",
            Self::Invoiced => "Invoiced",
            Self::Closed => "Closed",
        }
    }
}

/// Fields editable on a customer estimate before it becomes an invoice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EstimateSpec {
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiration_date: Option<Date>,
    #[serde(default)]
    pub number: String,
    pub customer: CustomerId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_to: Option<Address>,
    pub lines: Vec<SalesLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<InvoiceTax>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<VatDetail>,
    #[serde(default)]
    pub memo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<TxnClassId>,
}

/// A non-posting customer quote that can later convert into an [`Invoice`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estimate {
    pub id: EstimateId,
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiration_date: Option<Date>,
    #[serde(default)]
    pub number: String,
    pub customer: CustomerId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_to: Option<Address>,
    pub lines: Vec<SalesLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tax: Option<InvoiceTax>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<VatDetail>,
    #[serde(default)]
    pub memo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<TxnClassId>,
    #[serde(default)]
    pub status: EstimateStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_to: Option<TxnId>,
}

impl Estimate {
    pub fn sale(&self) -> Sale<'_> {
        Sale {
            customer: Some(self.customer),
            lines: &self.lines,
            tax: self.tax.as_ref(),
            vat: self.vat.as_ref(),
        }
    }

    pub fn subtotal(&self) -> Option<Money> {
        self.sale().subtotal()
    }

    pub fn taxable_amount(&self) -> Option<Money> {
        self.sale().taxable_amount()
    }

    pub fn tax_total(&self) -> Option<Money> {
        self.sale().tax_total()
    }

    pub fn vat_total(&self) -> Option<Money> {
        self.sale().vat_total()
    }

    pub fn net_subtotal(&self) -> Option<Money> {
        self.sale().net_subtotal()
    }

    pub fn total(&self) -> Option<Money> {
        self.sale().total()
    }

    pub fn spec(&self) -> EstimateSpec {
        EstimateSpec {
            date: self.date,
            expiration_date: self.expiration_date,
            number: self.number.clone(),
            customer: self.customer,
            ship_to: self.ship_to.clone(),
            lines: self.lines.clone(),
            tax: self.tax.clone(),
            vat: self.vat.clone(),
            memo: self.memo.clone(),
            class: self.class,
        }
    }
}

/// Workflow state of a non-posting purchase order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurchaseOrderStatus {
    #[default]
    Open,
    Billed,
    Closed,
}

impl PurchaseOrderStatus {
    pub const ALL: [Self; 3] = [Self::Open, Self::Billed, Self::Closed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Billed => "Billed",
            Self::Closed => "Closed",
        }
    }
}

const fn default_qty() -> Qty {
    Qty::ONE
}

/// One line on a purchase order, ordered with quantity and unit cost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoLine {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemId>,
    pub account: AccountId,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_qty")]
    pub qty: Qty,
    pub rate: Money,
}

impl PoLine {
    pub fn amount(&self) -> Option<Money> {
        self.rate.times(self.qty)
    }
}

/// Fields editable on a purchase order before it becomes a vendor bill.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseOrderSpec {
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_date: Option<Date>,
    #[serde(default)]
    pub number: String,
    pub vendor: VendorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_to: Option<Address>,
    pub lines: Vec<PoLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<VatDetail>,
    #[serde(default)]
    pub memo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<TxnClassId>,
}

/// A non-posting vendor purchase order that can later convert into a [`Bill`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PurchaseOrder {
    pub id: PurchaseOrderId,
    pub date: Date,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_date: Option<Date>,
    #[serde(default)]
    pub number: String,
    pub vendor: VendorId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ship_to: Option<Address>,
    pub lines: Vec<PoLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vat: Option<VatDetail>,
    #[serde(default)]
    pub memo: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<TxnClassId>,
    #[serde(default)]
    pub status: PurchaseOrderStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub converted_to: Option<TxnId>,
}

impl PurchaseOrder {
    pub fn subtotal(&self) -> Option<Money> {
        self.lines
            .iter()
            .try_fold(Money::ZERO, |acc, l| acc.checked_add(l.amount()?))
    }

    pub fn vat_total(&self) -> Option<Money> {
        self.vat
            .as_ref()
            .map_or(Some(Money::ZERO), VatDetail::total)
    }

    pub fn net_subtotal(&self) -> Option<Money> {
        match &self.vat {
            Some(v) if v.inclusive => self.subtotal()?.checked_sub(v.total()?),
            _ => self.subtotal(),
        }
    }

    pub fn total(&self) -> Option<Money> {
        let added = self
            .vat
            .as_ref()
            .map_or(Some(Money::ZERO), VatDetail::added)?;
        self.subtotal()?.checked_add(added)
    }

    pub fn spec(&self) -> PurchaseOrderSpec {
        PurchaseOrderSpec {
            date: self.date,
            expected_date: self.expected_date,
            number: self.number.clone(),
            vendor: self.vendor,
            ship_to: self.ship_to.clone(),
            lines: self.lines.clone(),
            vat: self.vat.clone(),
            memo: self.memo.clone(),
            class: self.class,
        }
    }
}

fn next_numeric<I>(nums: I, start: u64) -> String
where
    I: IntoIterator<Item = String>,
{
    let max = nums
        .into_iter()
        .filter_map(|s| s.trim().parse::<u64>().ok())
        .max();
    match max {
        Some(n) => n.saturating_add(1).to_string(),
        None => start.to_string(),
    }
}

impl Company {
    pub fn estimate(&self, id: EstimateId) -> Option<&Estimate> {
        self.estimates.iter().find(|e| e.id == id)
    }

    pub fn purchase_order(&self, id: PurchaseOrderId) -> Option<&PurchaseOrder> {
        self.purchase_orders.iter().find(|p| p.id == id)
    }

    pub fn next_estimate_number(&self) -> String {
        next_numeric(self.estimates.iter().map(|e| e.number.clone()), 1001)
    }

    pub fn next_po_number(&self) -> String {
        next_numeric(self.purchase_orders.iter().map(|p| p.number.clone()), 1001)
    }

    pub fn next_invoice_number(&self) -> String {
        next_numeric(
            self.transactions
                .iter()
                .filter(|t| matches!(t.body, TxnBody::Invoice(_)))
                .map(|t| t.number.clone()),
            1001,
        )
    }

    fn require_order_class(&self, class: Option<TxnClassId>) -> LedgerResult<()> {
        if let Some(id) = class {
            let cls = self
                .class(id)
                .ok_or_else(|| LedgerError::NotFound(format!("Class {id}")))?;
            if !cls.active {
                return Err(LedgerError::Inactive(cls.name.clone()));
            }
        }
        Ok(())
    }

    fn has_live_txn(&self, id: Option<TxnId>) -> bool {
        id.is_some_and(|tid| self.txn(tid).is_some_and(|t| !t.voided))
    }

    pub fn validate_estimate(&self, spec: &EstimateSpec) -> LedgerResult<()> {
        self.require_customer(spec.customer)?;
        self.require_order_class(spec.class)?;
        if spec.expiration_date.is_some_and(|exp| exp < spec.date) {
            return Err(LedgerError::Invalid(
                "Expiration date cannot be before the estimate date".into(),
            ));
        }
        let sale = Sale {
            customer: Some(spec.customer),
            lines: &spec.lines,
            tax: spec.tax.as_ref(),
            vat: spec.vat.as_ref(),
        };
        self.check_sale(&sale, "The estimate total")?;
        if let Some(vat) = &spec.vat {
            let amounts: Vec<Money> = spec
                .lines
                .iter()
                .map(SalesLine::amount)
                .collect::<Option<Vec<_>>>()
                .ok_or(LedgerError::Overflow)?;
            self.validate_vat_detail(vat, &amounts, spec.tax.is_some())?;
        }
        Ok(())
    }

    pub fn add_estimate(&mut self, mut spec: EstimateSpec) -> LedgerResult<EstimateId> {
        self.validate_estimate(&spec)?;
        if spec.number.trim().is_empty() {
            spec.number = self.next_estimate_number();
        } else {
            spec.number = spec.number.trim().to_string();
        }
        let id = EstimateId(self.alloc());
        self.estimates.push(Estimate {
            id,
            date: spec.date,
            expiration_date: spec.expiration_date,
            number: spec.number,
            customer: spec.customer,
            ship_to: spec.ship_to,
            lines: spec.lines,
            tax: spec.tax,
            vat: spec.vat,
            memo: spec.memo,
            class: spec.class,
            status: EstimateStatus::Open,
            converted_to: None,
        });
        Ok(id)
    }

    pub fn update_estimate(&mut self, id: EstimateId, mut spec: EstimateSpec) -> LedgerResult<()> {
        let existing = self
            .estimate(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?;
        if existing.status == EstimateStatus::Invoiced && self.has_live_txn(existing.converted_to) {
            return Err(LedgerError::InUse(format!(
                "Estimate {id} has already been converted to an invoice"
            )));
        }
        self.validate_estimate(&spec)?;
        if spec.number.trim().is_empty() {
            spec.number = existing.number.clone();
        } else {
            spec.number = spec.number.trim().to_string();
        }
        let est = self
            .estimates
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?;
        est.date = spec.date;
        est.expiration_date = spec.expiration_date;
        est.number = spec.number;
        est.customer = spec.customer;
        est.ship_to = spec.ship_to;
        est.lines = spec.lines;
        est.tax = spec.tax;
        est.vat = spec.vat;
        est.memo = spec.memo;
        est.class = spec.class;
        if est.status == EstimateStatus::Invoiced {
            est.status = EstimateStatus::Open;
            est.converted_to = None;
        }
        Ok(())
    }

    pub fn set_estimate_status(
        &mut self,
        id: EstimateId,
        status: EstimateStatus,
    ) -> LedgerResult<()> {
        if status == EstimateStatus::Invoiced {
            return Err(LedgerError::Invalid(
                "Convert the estimate to an invoice instead of setting Invoiced directly".into(),
            ));
        }
        let existing = self
            .estimate(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?;
        let live_invoice = existing
            .converted_to
            .filter(|tid| self.txn(*tid).is_some_and(|t| !t.voided));
        if existing.status == EstimateStatus::Invoiced {
            if let Some(inv_id) = live_invoice {
                return Err(LedgerError::InUse(format!(
                    "Estimate {id} is linked to Invoice {inv_id}; void that invoice before \
                     changing the estimate's status"
                )));
            }
        }
        let est = self
            .estimates
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?;
        est.status = status;
        if live_invoice.is_none() {
            est.converted_to = None;
        }
        Ok(())
    }

    pub fn delete_estimate(&mut self, id: EstimateId) -> LedgerResult<()> {
        let existing = self
            .estimate(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?;
        if let Some(inv_id) = existing
            .converted_to
            .filter(|tid| self.txn(*tid).is_some_and(|t| !t.voided))
        {
            return Err(LedgerError::InUse(format!(
                "Estimate {id} converted to Invoice {inv_id}; void the invoice or close the \
                 estimate instead"
            )));
        }
        self.estimates.retain(|e| e.id != id);
        Ok(())
    }

    /// Converts an estimate into a live [`Invoice`], recording the link so the
    /// estimate becomes [`EstimateStatus::Invoiced`].
    pub fn convert_estimate_to_invoice(
        &mut self,
        id: EstimateId,
        date: Date,
        due_date: Option<Date>,
        number: &str,
    ) -> LedgerResult<TxnId> {
        let est = self
            .estimate(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Estimate {id}")))?
            .clone();
        if est.status == EstimateStatus::Invoiced && self.has_live_txn(est.converted_to) {
            return Err(LedgerError::InUse(format!(
                "Estimate {id} was already converted to an invoice"
            )));
        }
        if matches!(
            est.status,
            EstimateStatus::Declined | EstimateStatus::Closed
        ) {
            return Err(LedgerError::Invalid(format!(
                "Reopen Estimate {id} before converting it to an invoice"
            )));
        }
        let customer = self.require_customer(est.customer)?;
        let terms = customer.contact.terms_days;
        let ar_account = self
            .first_account_of(AccountType::AccountsReceivable)
            .ok_or(LedgerError::Required(
                "Add an Accounts Receivable account first",
            ))?;
        let due_date = due_date.unwrap_or_else(|| date.add_days(i64::from(terms)));
        let inv_number = if number.trim().is_empty() {
            self.next_invoice_number()
        } else {
            number.trim().to_string()
        };
        let tax = match &est.tax {
            Some(t) => {
                let taxable = est.sale().taxable_amount().ok_or(LedgerError::Overflow)?;
                self.invoice_tax(t.group, date, taxable)
                    .ok()
                    .or_else(|| Some(t.clone()))
            }
            None => None,
        };
        let vat = match &est.vat {
            Some(v) => {
                let amounts: Vec<Money> = est
                    .lines
                    .iter()
                    .map(SalesLine::amount)
                    .collect::<Option<Vec<_>>>()
                    .ok_or(LedgerError::Overflow)?;
                self.revat(v, date, &amounts)?
            }
            None => None,
        };
        let memo = if est.memo.trim().is_empty() {
            if est.number.trim().is_empty() {
                String::new()
            } else {
                format!("Estimate #{}", est.number.trim())
            }
        } else {
            est.memo.clone()
        };
        let inv_id = self.post(
            date,
            &inv_number,
            &memo,
            TxnBody::Invoice(Invoice {
                customer: est.customer,
                due_date,
                ar_account,
                lines: est.lines,
                tax,
                ship_to: est.ship_to,
                vat,
            }),
        )?;
        if let Some(class) = est.class {
            if let Some(t) = self.transactions.iter_mut().find(|t| t.id == inv_id) {
                t.class = Some(class);
            }
        }
        if let Some(e) = self.estimates.iter_mut().find(|e| e.id == id) {
            e.status = EstimateStatus::Invoiced;
            e.converted_to = Some(inv_id);
        }
        Ok(inv_id)
    }

    pub fn validate_purchase_order(&self, spec: &PurchaseOrderSpec) -> LedgerResult<()> {
        self.require_vendor(spec.vendor)?;
        self.require_order_class(spec.class)?;
        if spec.expected_date.is_some_and(|exp| exp < spec.date) {
            return Err(LedgerError::Invalid(
                "Expected date cannot be before the purchase order date".into(),
            ));
        }
        if spec.lines.is_empty() {
            return Err(LedgerError::Required("At least one line"));
        }
        let mut amounts = Vec::with_capacity(spec.lines.len());
        let mut total = Money::ZERO;
        for l in &spec.lines {
            self.require_kind(
                l.account,
                |k| !k.needs_party(),
                "an account other than AR or AP",
            )?;
            if let Some(item) = l.item {
                self.item(item)
                    .ok_or_else(|| LedgerError::NotFound(format!("Item {item}")))?;
            }
            if l.qty.milli() <= 0 {
                return Err(LedgerError::NotPositive("Line quantity"));
            }
            if l.rate.is_negative() {
                return Err(LedgerError::Invalid(
                    "Purchase order unit costs cannot be negative".into(),
                ));
            }
            let amount = l.amount().ok_or(LedgerError::Overflow)?;
            amounts.push(amount);
            total = total.checked_add(amount).ok_or(LedgerError::Overflow)?;
        }
        if !total.is_positive() {
            return Err(LedgerError::NotPositive("The purchase order total"));
        }
        if let Some(vat) = &spec.vat {
            self.validate_vat_detail(vat, &amounts, false)?;
        }
        Ok(())
    }

    pub fn add_purchase_order(
        &mut self,
        mut spec: PurchaseOrderSpec,
    ) -> LedgerResult<PurchaseOrderId> {
        self.validate_purchase_order(&spec)?;
        if spec.number.trim().is_empty() {
            spec.number = self.next_po_number();
        } else {
            spec.number = spec.number.trim().to_string();
        }
        let id = PurchaseOrderId(self.alloc());
        self.purchase_orders.push(PurchaseOrder {
            id,
            date: spec.date,
            expected_date: spec.expected_date,
            number: spec.number,
            vendor: spec.vendor,
            ship_to: spec.ship_to,
            lines: spec.lines,
            vat: spec.vat,
            memo: spec.memo,
            class: spec.class,
            status: PurchaseOrderStatus::Open,
            converted_to: None,
        });
        Ok(id)
    }

    pub fn update_purchase_order(
        &mut self,
        id: PurchaseOrderId,
        mut spec: PurchaseOrderSpec,
    ) -> LedgerResult<()> {
        let existing = self
            .purchase_order(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?;
        if existing.status == PurchaseOrderStatus::Billed
            && self.has_live_txn(existing.converted_to)
        {
            return Err(LedgerError::InUse(format!(
                "Purchase Order {id} has already been converted to a bill"
            )));
        }
        self.validate_purchase_order(&spec)?;
        if spec.number.trim().is_empty() {
            spec.number = existing.number.clone();
        } else {
            spec.number = spec.number.trim().to_string();
        }
        let po = self
            .purchase_orders
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?;
        po.date = spec.date;
        po.expected_date = spec.expected_date;
        po.number = spec.number;
        po.vendor = spec.vendor;
        po.ship_to = spec.ship_to;
        po.lines = spec.lines;
        po.vat = spec.vat;
        po.memo = spec.memo;
        po.class = spec.class;
        if po.status == PurchaseOrderStatus::Billed {
            po.status = PurchaseOrderStatus::Open;
            po.converted_to = None;
        }
        Ok(())
    }

    pub fn set_purchase_order_status(
        &mut self,
        id: PurchaseOrderId,
        status: PurchaseOrderStatus,
    ) -> LedgerResult<()> {
        if status == PurchaseOrderStatus::Billed {
            return Err(LedgerError::Invalid(
                "Convert the purchase order to a bill instead of setting Billed directly".into(),
            ));
        }
        let existing = self
            .purchase_order(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?;
        let live_bill = existing
            .converted_to
            .filter(|tid| self.txn(*tid).is_some_and(|t| !t.voided));
        if existing.status == PurchaseOrderStatus::Billed {
            if let Some(bill_id) = live_bill {
                return Err(LedgerError::InUse(format!(
                    "Purchase Order {id} is linked to Bill {bill_id}; void that bill before \
                     changing the purchase order's status"
                )));
            }
        }
        let po = self
            .purchase_orders
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?;
        po.status = status;
        if live_bill.is_none() {
            po.converted_to = None;
        }
        Ok(())
    }

    pub fn delete_purchase_order(&mut self, id: PurchaseOrderId) -> LedgerResult<()> {
        let existing = self
            .purchase_order(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?;
        if let Some(bill_id) = existing
            .converted_to
            .filter(|tid| self.txn(*tid).is_some_and(|t| !t.voided))
        {
            return Err(LedgerError::InUse(format!(
                "Purchase Order {id} converted to Bill {bill_id}; void the bill or close the \
                 purchase order instead"
            )));
        }
        self.purchase_orders.retain(|p| p.id != id);
        Ok(())
    }

    /// Converts a purchase order into a live [`Bill`], recording the link so
    /// the purchase order becomes [`PurchaseOrderStatus::Billed`].
    pub fn convert_po_to_bill(
        &mut self,
        id: PurchaseOrderId,
        date: Date,
        due_date: Option<Date>,
        number: &str,
    ) -> LedgerResult<TxnId> {
        let po = self
            .purchase_order(id)
            .ok_or_else(|| LedgerError::NotFound(format!("Purchase Order {id}")))?
            .clone();
        if po.status == PurchaseOrderStatus::Billed && self.has_live_txn(po.converted_to) {
            return Err(LedgerError::InUse(format!(
                "Purchase Order {id} was already converted to a bill"
            )));
        }
        if po.status == PurchaseOrderStatus::Closed {
            return Err(LedgerError::Invalid(format!(
                "Reopen Purchase Order {id} before converting it to a bill"
            )));
        }
        let vendor = self.require_vendor(po.vendor)?;
        let terms = vendor.contact.terms_days;
        let ap_account =
            self.first_account_of(AccountType::AccountsPayable)
                .ok_or(LedgerError::Required(
                    "Add an Accounts Payable account first",
                ))?;
        let due_date = due_date.unwrap_or_else(|| date.add_days(i64::from(terms)));
        let bill_number = if number.trim().is_empty() {
            po.number.trim().to_string()
        } else {
            number.trim().to_string()
        };
        let mut lines = Vec::with_capacity(po.lines.len());
        let mut amounts = Vec::with_capacity(po.lines.len());
        for l in &po.lines {
            let amount = l.amount().ok_or(LedgerError::Overflow)?;
            let description = if !l.description.trim().is_empty() {
                l.description.clone()
            } else if let Some(item_id) = l.item {
                self.item(item_id)
                    .map(|i| i.spec.name.clone())
                    .unwrap_or_default()
            } else {
                String::new()
            };
            amounts.push(amount);
            lines.push(AccountLine {
                account: l.account,
                description,
                amount,
            });
        }
        let vat = match &po.vat {
            Some(v) => self.revat(v, date, &amounts)?,
            None => None,
        };
        let memo = if po.memo.trim().is_empty() {
            if po.number.trim().is_empty() {
                String::new()
            } else {
                format!("PO #{}", po.number.trim())
            }
        } else {
            po.memo.clone()
        };
        let bill_id = self.post(
            date,
            &bill_number,
            &memo,
            TxnBody::Bill(Bill {
                vendor: po.vendor,
                due_date,
                ap_account,
                lines,
                vat,
            }),
        )?;
        if let Some(class) = po.class {
            if let Some(t) = self.transactions.iter_mut().find(|t| t.id == bill_id) {
                t.class = Some(class);
            }
        }
        if let Some(p) = self.purchase_orders.iter_mut().find(|p| p.id == id) {
            p.status = PurchaseOrderStatus::Billed;
            p.converted_to = Some(bill_id);
        }
        Ok(bill_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Applied, Contact, ItemKind, ItemSpec, NewVatCode, TaxRate, VatKind, VatReturnForm,
        VatSetup, VendorCredit,
    };

    fn d(s: &str) -> Date {
        Date::parse(s).unwrap()
    }

    fn setup() -> (Company, CustomerId, VendorId, AccountId, AccountId, ItemId) {
        let mut c = Company::with_default_accounts("Orders Test Co");
        let sales = c.account_by_name("Sales").unwrap().id;
        let supplies = c.account_by_name("Office Supplies").unwrap().id;
        let cust = c
            .add_customer(Contact {
                name: "Maple Street Cafe".into(),
                terms_days: 30,
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Canyon Lumber".into(),
                terms_days: 20,
                ..Contact::default()
            })
            .unwrap();
        let table = c
            .add_item(ItemSpec {
                name: "Dining Table".into(),
                description: "Solid oak table".into(),
                kind: ItemKind::NonInventory,
                rate: Money::from_dollars(1200),
                income_account: sales,
                taxable: true,
                vat_default: crate::VatDefault::Company,
            })
            .unwrap();
        (c, cust, vend, sales, supplies, table)
    }

    #[test]
    fn estimate_lifecycle_and_conversion_with_sales_tax() {
        let (mut c, cust, _, sales, _, table) = setup();
        let state = c
            .add_tax_component(
                "Utah State",
                "State Tax",
                "",
                d("2025-01-01"),
                TaxRate::parse("5").unwrap(),
            )
            .unwrap();
        let group = c.add_tax_group("UT", vec![state]).unwrap();
        let tax = c
            .invoice_tax(group, d("2026-04-01"), Money::from_dollars(2400))
            .unwrap();

        let est_id = c
            .add_estimate(EstimateSpec {
                date: d("2026-04-01"),
                expiration_date: Some(d("2026-05-01")),
                number: String::new(),
                customer: cust,
                ship_to: None,
                lines: vec![SalesLine {
                    item: Some(table),
                    description: "Custom oak table".into(),
                    qty: Qty::from_whole(2),
                    rate: Money::from_dollars(1200),
                    account: sales,
                    taxable: true,
                }],
                tax: Some(tax),
                vat: None,
                memo: "Includes delivery".into(),
                class: None,
            })
            .unwrap();

        let est = c.estimate(est_id).unwrap();
        assert_eq!(est.number, "1001");
        assert_eq!(est.status, EstimateStatus::Open);
        assert_eq!(est.subtotal(), Some(Money::from_dollars(2400)));
        assert_eq!(est.tax_total(), Some(Money::from_dollars(120)));
        assert_eq!(est.total(), Some(Money::from_dollars(2520)));

        // Non-posting: ledger entries and balances stay zero.
        assert!(c.ledger_entries().is_empty());
        assert_eq!(c.customer_balance(cust), Money::ZERO);

        // Status transitions: Accept ok; Direct Invoiced refused.
        c.set_estimate_status(est_id, EstimateStatus::Accepted)
            .unwrap();
        assert!(c
            .set_estimate_status(est_id, EstimateStatus::Invoiced)
            .is_err());

        // Rate change between estimate date and invoice date updates converted invoice tax.
        c.set_tax_rate(state, d("2026-05-01"), TaxRate::parse("6").unwrap())
            .unwrap();

        let inv_id = c
            .convert_estimate_to_invoice(est_id, d("2026-05-10"), None, "")
            .unwrap();
        let est = c.estimate(est_id).unwrap();
        assert_eq!(est.status, EstimateStatus::Invoiced);
        assert_eq!(est.converted_to, Some(inv_id));
        let est_spec = est.spec();

        let inv_txn = c.txn(inv_id).unwrap();
        assert_eq!(inv_txn.number, "1001");
        assert_eq!(inv_txn.body.total(), Some(Money::from_dollars(2544)));
        assert!(matches!(
            &inv_txn.body,
            TxnBody::Invoice(inv) if inv.due_date == d("2026-06-09")
        ));
        assert_eq!(c.customer_balance(cust), Money::from_dollars(2544));

        // Cannot double-convert, edit, change status, or delete while linked invoice is live.
        assert!(c
            .convert_estimate_to_invoice(est_id, d("2026-05-11"), None, "")
            .is_err());
        assert!(c.set_estimate_status(est_id, EstimateStatus::Open).is_err());
        assert!(c.delete_estimate(est_id).is_err());
        assert!(c.update_estimate(est_id, est_spec).is_err());

        // Voiding the linked invoice allows reopening or deleting.
        c.void(inv_id).unwrap();
        c.set_estimate_status(est_id, EstimateStatus::Open).unwrap();
        assert!(c.estimate(est_id).unwrap().converted_to.is_none());
        c.delete_estimate(est_id).unwrap();
        assert!(c.estimate(est_id).is_none());
    }

    #[test]
    fn purchase_order_lifecycle_and_conversion_to_bill() {
        let (mut c, _, vend, _, supplies, table) = setup();
        let po_id = c
            .add_purchase_order(PurchaseOrderSpec {
                date: d("2026-04-02"),
                expected_date: Some(d("2026-04-16")),
                number: String::new(),
                vendor: vend,
                ship_to: None,
                lines: vec![PoLine {
                    item: Some(table),
                    account: supplies,
                    description: "Kiln-dried oak boards".into(),
                    qty: Qty::from_whole(10),
                    rate: Money::from_dollars(45),
                }],
                vat: None,
                memo: String::new(),
                class: None,
            })
            .unwrap();
        assert_eq!(c.purchase_order(po_id).unwrap().number, "1001");
        assert_eq!(
            c.purchase_order(po_id).unwrap().total(),
            Some(Money::from_dollars(450))
        );
        assert!(c.ledger_entries().is_empty());

        // Closed POs cannot convert until reopened.
        c.set_purchase_order_status(po_id, PurchaseOrderStatus::Closed)
            .unwrap();
        assert!(c
            .convert_po_to_bill(po_id, d("2026-04-15"), None, "INV-88")
            .is_err());
        c.set_purchase_order_status(po_id, PurchaseOrderStatus::Open)
            .unwrap();

        let bill_id = c
            .convert_po_to_bill(po_id, d("2026-04-15"), None, "V-991")
            .unwrap();
        let po = c.purchase_order(po_id).unwrap();
        assert_eq!(po.status, PurchaseOrderStatus::Billed);
        assert_eq!(po.converted_to, Some(bill_id));
        let bill = c.txn(bill_id).unwrap();
        assert_eq!(bill.number, "V-991");
        assert_eq!(bill.memo, "PO #1001");
        assert_eq!(bill.body.total(), Some(Money::from_dollars(450)));
        assert!(matches!(
            &bill.body,
            TxnBody::Bill(b)
                if b.due_date == d("2026-05-05")
                    && b.lines[0].description == "Kiln-dried oak boards"
        ));
        assert_eq!(c.vendor_balance(vend), Money::from_dollars(450));
        assert!(c.delete_purchase_order(po_id).is_err());
    }

    #[test]
    fn vendor_credit_lowers_ap_applies_to_bills_and_reduces_input_vat() {
        let (mut c, _, vend, _, supplies, _) = setup();
        c.enable_vat(&VatSetup {
            label: "VAT".into(),
            number: "ZA4001".into(),
            inclusive: false,
            period_months: 2,
            period_end_month: 2,
            return_form: VatReturnForm::Vat201,
            from: d("2025-01-01"),
            currency: Some("ZAR".into()),
            codes: vec![NewVatCode {
                name: "Standard 15%".into(),
                kind: VatKind::Standard,
                rate: TaxRate::parse("15").unwrap(),
            }],
        })
        .unwrap();
        let std_code = c.vat_codes[0].id;
        let ap = c.first_account_of(AccountType::AccountsPayable).unwrap();
        let vat_acct = c.vat.as_ref().unwrap().account;

        // $1,000 + 15% VAT = $1,150 bill.
        let b_vat = c
            .vat_detail(
                d("2026-05-01"),
                false,
                &[(Money::from_dollars(1000), Some(std_code))],
            )
            .unwrap();
        let bill_id = c
            .post(
                d("2026-05-01"),
                "BILL-1",
                "",
                TxnBody::Bill(Bill {
                    vendor: vend,
                    due_date: d("2026-05-31"),
                    ap_account: ap,
                    lines: vec![AccountLine {
                        account: supplies,
                        description: "Timber".into(),
                        amount: Money::from_dollars(1000),
                    }],
                    vat: b_vat,
                }),
            )
            .unwrap();

        // $200 + 15% VAT = $230 vendor credit, with $150 applied to BILL-1 ($80 remains open on credit).
        let vc_vat = c
            .vat_detail(
                d("2026-05-05"),
                false,
                &[(Money::from_dollars(200), Some(std_code))],
            )
            .unwrap();
        let vc_id = c
            .post(
                d("2026-05-05"),
                "VC-1",
                "",
                TxnBody::VendorCredit(VendorCredit {
                    vendor: vend,
                    ap_account: ap,
                    lines: vec![AccountLine {
                        account: supplies,
                        description: "Returned warped planks".into(),
                        amount: Money::from_dollars(200),
                    }],
                    applied: vec![Applied {
                        txn: bill_id,
                        amount: Money::from_dollars(150),
                    }],
                    vat: vc_vat,
                }),
            )
            .unwrap();

        assert_eq!(c.vendor_balance(vend), Money::from_dollars(920));
        assert_eq!(c.open_balance(bill_id, None), Money::from_dollars(1000));
        assert_eq!(c.open_balance(vc_id, None), Money::from_dollars(80));
        assert_eq!(c.open_vendor_credits_for(vend, None).len(), 1);
        assert_eq!(c.account_balance(supplies, None), Money::from_dollars(800));
        // Input VAT control: debit 150 - credit 30 = 120 debit (negative liability normal balance = -120).
        assert_eq!(c.account_balance(vat_acct, None), Money::from_dollars(-120));

        let activity = c.vat_activity(d("2026-05-01"), d("2026-06-30")).unwrap();
        assert_eq!(activity.len(), 1);
        assert_eq!(activity[0].vat, Money::from_dollars(120));
        assert_eq!(activity[0].gross, Money::from_dollars(920));

        // Voiding the credit restores BILL-1's full balance.
        c.void(vc_id).unwrap();
        assert_eq!(c.open_balance(bill_id, None), Money::from_dollars(1150));
        assert_eq!(c.vendor_balance(vend), Money::from_dollars(1150));
    }
}
