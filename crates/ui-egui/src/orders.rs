//! Estimates (customer quotes) and Purchase Orders (vendor orders):
//! non-posting documents with inline creation, editing, PDF export, and
//! single-step conversion to posted invoices or vendor bills.

use eframe::egui::{self, RichText, Ui};
use ledgercraft_core::{Date, Money, Qty};
use ledgercraft_engine::Command;
use ledgercraft_ledger::{
    AccountId, Address, Company, CustomerId, Estimate, EstimateId, EstimateSpec, EstimateStatus,
    ItemId, Party, PoLine, PurchaseOrder, PurchaseOrderId, PurchaseOrderSpec, PurchaseOrderStatus,
    SalesLine, TaxGroupId, TxnClassId, VatCodeId, VendorId,
};

use crate::forms::{
    self, class_choice, flex_width, head_grid, inclusive, inclusive_box, line_vat_code, lines_sum,
    tidy_lines, total_row, vat_code_combo, vat_code_of, vat_totals, width_step, SalesLineInput,
    INVOICE_FIXED, LINE_ACCOUNT_WIDTH, TAX_BOX_WIDTH, VAT_COMBO_WIDTH,
};
use crate::widgets::{self, field, money_label};
use crate::{currency, theme, Action, Reset};

const PO_FIXED: f32 = 130.0 + LINE_ACCOUNT_WIDTH + 50.0 + 80.0 + 85.0 + 28.0 + 6.0 * 8.0;

#[derive(Default)]
pub(crate) struct OrdersState {
    pub est_filter: Option<EstimateStatus>,
    pub est_editor: Option<EstimateForm>,
    pub est_convert: Option<ConvertEstimateBar>,
    pub po_filter: Option<PurchaseOrderStatus>,
    pub po_editor: Option<PoForm>,
    pub po_convert: Option<ConvertPoBar>,
}

impl OrdersState {
    pub(crate) fn reset(&mut self, reset: Reset) {
        match reset {
            Reset::Estimate => {
                self.est_editor = None;
                self.est_convert = None;
            }
            Reset::PurchaseOrder => {
                self.po_editor = None;
                self.po_convert = None;
            }
            _ => {}
        }
    }

    pub(crate) fn new_estimate(&mut self, c: &Company, customer: Option<CustomerId>) {
        self.est_convert = None;
        self.est_editor = Some(EstimateForm::new(c, customer));
    }

    pub(crate) fn new_po(&mut self, c: &Company, vendor: Option<VendorId>) {
        self.po_convert = None;
        self.po_editor = Some(PoForm::new(c, vendor));
    }
}

pub(crate) struct EstimateForm {
    pub editing: Option<EstimateId>,
    pub customer: Option<CustomerId>,
    pub date: String,
    pub expiration: String,
    pub number: String,
    pub ship_to: Option<Address>,
    pub lines: Vec<SalesLineInput>,
    pub tax_group: Option<TaxGroupId>,
    pub vat_inclusive: Option<bool>,
    pub memo: String,
    pub class: Option<TxnClassId>,
}

impl EstimateForm {
    fn new(c: &Company, customer: Option<CustomerId>) -> Self {
        let ship_to = customer
            .and_then(|id| c.customer(id))
            .map(|x| x.contact.ship_to.clone())
            .filter(|a| !a.is_empty());
        Self {
            editing: None,
            customer,
            date: forms::today(),
            expiration: String::new(),
            number: String::new(),
            ship_to,
            lines: vec![SalesLineInput::default()],
            tax_group: forms::default_tax_group(c, customer),
            vat_inclusive: None,
            memo: String::new(),
            class: None,
        }
    }

    fn from_estimate(e: &Estimate) -> Self {
        let mut lines: Vec<SalesLineInput> = e
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| SalesLineInput {
                item: l.item,
                description: l.description.clone(),
                qty: l.qty.to_string(),
                rate: l.rate.to_plain_string(),
                account: Some(l.account),
                no_tax: !l.taxable,
                vat_code: vat_code_of(e.vat.as_ref(), i),
                vat_set: e.vat.is_some(),
            })
            .collect();
        tidy_lines(&mut lines, 1, SalesLineInput::is_blank);
        Self {
            editing: Some(e.id),
            customer: Some(e.customer),
            date: e.date.to_string(),
            expiration: e
                .expiration_date
                .map_or_else(String::new, |d| d.to_string()),
            number: e.number.clone(),
            ship_to: e.ship_to.clone(),
            lines,
            tax_group: e.tax.as_ref().map(|t| t.group),
            vat_inclusive: e.vat.as_ref().map(|v| v.inclusive),
            memo: e.memo.clone(),
            class: e.class,
        }
    }

    fn build(&self, c: &Company) -> Result<Command, String> {
        let customer = self.customer.ok_or("Choose a customer")?;
        let date = forms::parse_date("Date", &self.date)?;
        let expiration_date = if self.expiration.trim().is_empty() {
            None
        } else {
            Some(forms::parse_date("Valid until", &self.expiration)?)
        };
        let mut lines = Vec::new();
        let mut codes = Vec::new();
        for (i, l) in self.lines.iter().enumerate().filter(|(_, l)| !l.is_blank()) {
            codes.push(line_vat_code(
                c.sale_vat_code(Some(customer), l.item),
                l.vat_code,
                l.vat_set,
            ));
            let n = i + 1;
            let account = l
                .account
                .ok_or_else(|| format!("Line {n}: choose an income account"))?;
            let qty = if l.qty.trim().is_empty() {
                Qty::ONE
            } else {
                Qty::parse(&l.qty).map_err(|e| format!("Line {n}: {e}"))?
            };
            let rate = Money::parse(&l.rate).map_err(|e| format!("Line {n}: {e}"))?;
            lines.push(SalesLine {
                item: l.item,
                description: l.description.clone(),
                qty,
                rate,
                taxable: !l.no_tax,
                account,
            });
        }
        if lines.is_empty() {
            return Err("Add at least one line".into());
        }
        let vat = if c.uses_vat() {
            let pairs = lines
                .iter()
                .zip(&codes)
                .map(|(l, code)| Ok((l.amount().ok_or("A line's amount is too large")?, *code)))
                .collect::<Result<Vec<_>, String>>()?;
            c.vat_detail(date, inclusive(c, self.vat_inclusive), &pairs)
                .map_err(|e| e.to_string())?
        } else {
            None
        };
        let tax = match self.tax_group.filter(|_| vat.is_none()) {
            Some(group) => {
                let taxable = lines
                    .iter()
                    .filter(|l| l.taxable)
                    .try_fold(Money::ZERO, |acc, l| acc.checked_add(l.amount()?))
                    .ok_or("The taxable total is too large")?;
                if taxable.is_zero() {
                    None
                } else {
                    Some(
                        c.invoice_tax(group, date, taxable)
                            .map_err(|e| e.to_string())?,
                    )
                }
            }
            None => None,
        };
        let spec = EstimateSpec {
            date,
            expiration_date,
            number: self.number.clone(),
            customer,
            ship_to: self.ship_to.clone(),
            lines,
            tax,
            vat,
            memo: self.memo.clone(),
            class: self.class,
        };
        Ok(match self.editing {
            Some(id) => Command::EstimateUpdate { id, spec },
            None => Command::EstimateCreate { spec },
        })
    }
}

pub(crate) struct ConvertEstimateBar {
    pub id: EstimateId,
    pub estimate_number: String,
    pub customer: CustomerId,
    pub customer_name: String,
    pub date: String,
    pub due_date: String,
    pub number: String,
}

impl ConvertEstimateBar {
    fn from_estimate(c: &Company, e: &Estimate) -> Self {
        let today = Date::today();
        let terms = c.customer(e.customer).map_or(0, |x| x.contact.terms_days);
        let due = today.add_days(i64::from(terms));
        Self {
            id: e.id,
            estimate_number: e.number.clone(),
            customer: e.customer,
            customer_name: c
                .customer(e.customer)
                .map_or_else(|| "(unknown)".into(), |x| x.contact.name.clone()),
            date: today.to_string(),
            due_date: due.to_string(),
            number: String::new(),
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct PoLineInput {
    pub item: Option<ItemId>,
    pub account: Option<AccountId>,
    pub description: String,
    pub qty: String,
    pub rate: String,
    pub vat_code: Option<VatCodeId>,
    pub vat_set: bool,
}

impl PoLineInput {
    pub(crate) fn is_blank(&self) -> bool {
        self.item.is_none()
            && self.account.is_none()
            && self.description.trim().is_empty()
            && self.rate.trim().is_empty()
    }
}

pub(crate) struct PoForm {
    pub editing: Option<PurchaseOrderId>,
    pub vendor: Option<VendorId>,
    pub date: String,
    pub expected: String,
    pub number: String,
    pub ship_to: Option<Address>,
    pub lines: Vec<PoLineInput>,
    pub vat_inclusive: Option<bool>,
    pub memo: String,
    pub class: Option<TxnClassId>,
}

impl PoForm {
    fn new(c: &Company, vendor: Option<VendorId>) -> Self {
        let _ = c;
        Self {
            editing: None,
            vendor,
            date: forms::today(),
            expected: String::new(),
            number: String::new(),
            ship_to: None,
            lines: vec![PoLineInput::default()],
            vat_inclusive: None,
            memo: String::new(),
            class: None,
        }
    }

    fn from_po(po: &PurchaseOrder) -> Self {
        let mut lines: Vec<PoLineInput> = po
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| PoLineInput {
                item: l.item,
                account: Some(l.account),
                description: l.description.clone(),
                qty: l.qty.to_string(),
                rate: l.rate.to_plain_string(),
                vat_code: vat_code_of(po.vat.as_ref(), i),
                vat_set: po.vat.is_some(),
            })
            .collect();
        tidy_lines(&mut lines, 1, PoLineInput::is_blank);
        Self {
            editing: Some(po.id),
            vendor: Some(po.vendor),
            date: po.date.to_string(),
            expected: po.expected_date.map_or_else(String::new, |d| d.to_string()),
            number: po.number.clone(),
            ship_to: po.ship_to.clone(),
            lines,
            vat_inclusive: po.vat.as_ref().map(|v| v.inclusive),
            memo: po.memo.clone(),
            class: po.class,
        }
    }

    fn build(&self, c: &Company) -> Result<Command, String> {
        let vendor = self.vendor.ok_or("Choose a vendor")?;
        let date = forms::parse_date("Date", &self.date)?;
        let expected_date = if self.expected.trim().is_empty() {
            None
        } else {
            Some(forms::parse_date("Expected date", &self.expected)?)
        };
        let mut lines = Vec::new();
        let default_vat = if c.uses_vat() {
            c.purchase_vat_code(Some(Party::Vendor(vendor)))
        } else {
            None
        };
        let mut codes = Vec::new();
        for (i, l) in self.lines.iter().enumerate().filter(|(_, l)| !l.is_blank()) {
            let n = i + 1;
            let account = l
                .account
                .ok_or_else(|| format!("Line {n}: choose an account"))?;
            let qty = if l.qty.trim().is_empty() {
                Qty::ONE
            } else {
                Qty::parse(&l.qty).map_err(|e| format!("Line {n}: {e}"))?
            };
            let rate = Money::parse(&l.rate).map_err(|e| format!("Line {n}: {e}"))?;
            codes.push(line_vat_code(default_vat, l.vat_code, l.vat_set));
            lines.push(PoLine {
                item: l.item,
                account,
                description: l.description.clone(),
                qty,
                rate,
            });
        }
        if lines.is_empty() {
            return Err("Add at least one line".into());
        }
        let vat = if c.uses_vat() {
            let pairs = lines
                .iter()
                .zip(&codes)
                .map(|(l, code)| Ok((l.amount().ok_or("A line's amount is too large")?, *code)))
                .collect::<Result<Vec<_>, String>>()?;
            c.vat_detail(date, inclusive(c, self.vat_inclusive), &pairs)
                .map_err(|e| e.to_string())?
        } else {
            None
        };
        let spec = PurchaseOrderSpec {
            date,
            expected_date,
            number: self.number.clone(),
            vendor,
            ship_to: self.ship_to.clone(),
            lines,
            vat,
            memo: self.memo.clone(),
            class: self.class,
        };
        Ok(match self.editing {
            Some(id) => Command::PoUpdate { id, spec },
            None => Command::PoCreate { spec },
        })
    }
}

pub(crate) struct ConvertPoBar {
    pub id: PurchaseOrderId,
    pub po_number: String,
    pub vendor: VendorId,
    pub vendor_name: String,
    pub date: String,
    pub due_date: String,
    pub number: String,
}

impl ConvertPoBar {
    fn from_po(c: &Company, po: &PurchaseOrder) -> Self {
        let today = Date::today();
        let terms = c.vendor(po.vendor).map_or(0, |v| v.contact.terms_days);
        let due = today.add_days(i64::from(terms));
        Self {
            id: po.id,
            po_number: po.number.clone(),
            vendor: po.vendor,
            vendor_name: c
                .vendor(po.vendor)
                .map_or_else(|| "(unknown)".into(), |v| v.contact.name.clone()),
            date: today.to_string(),
            due_date: due.to_string(),
            number: po.number.clone(),
        }
    }
}

// ----- Estimates page -------------------------------------------------------

pub(crate) fn estimates_page(
    ui: &mut Ui,
    c: &Company,
    state: &mut OrdersState,
    out: &mut Vec<Action>,
) {
    ui.label(RichText::new("Estimates").heading().color(theme::accent()));
    ui.label(
        RichText::new(
            "Non-posting customer quotes and bids. Convert accepted estimates into live \
             invoices when the customer approves.",
        )
        .color(theme::muted()),
    );
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        if ui
            .button("New estimate")
            .on_hover_text("Write a new non-posting customer quote")
            .clicked()
        {
            state.new_estimate(c, None);
        }
        ui.add_space(8.0);
        ui.label("Status");
        let filter_label = state.est_filter.map_or("All", EstimateStatus::label);
        egui::ComboBox::from_id_salt("est_filter")
            .selected_text(filter_label)
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.est_filter, None, "All");
                for st in EstimateStatus::ALL {
                    ui.selectable_value(&mut state.est_filter, Some(st), st.label());
                }
            });
    });

    if let Some(mut bar) = state.est_convert.take() {
        let keep = convert_estimate_bar(ui, c, &mut bar, out);
        if keep {
            state.est_convert = Some(bar);
        }
    }

    if let Some(mut editor) = state.est_editor.take() {
        let keep = estimate_editor(ui, c, &mut editor, out);
        if keep {
            state.est_editor = Some(editor);
        }
    }

    ui.add_space(8.0);
    let shown: Vec<&Estimate> = c
        .estimates
        .iter()
        .filter(|e| state.est_filter.is_none_or(|f| e.status == f))
        .collect();
    if shown.is_empty() {
        ui.label(RichText::new("No estimates match this filter.").color(theme::muted()));
        return;
    }

    egui::ScrollArea::horizontal()
        .id_salt("estimates_scroll")
        .show(ui, |ui| {
            egui::Grid::new("estimates_grid")
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "Date",
                        "Estimate #",
                        "Customer",
                        "Valid until",
                        "Status",
                        "Total",
                        "",
                    ] {
                        widgets::column_header(ui, h);
                    }
                    ui.end_row();
                    for est in shown {
                        let live_inv = est
                            .converted_to
                            .filter(|tid| c.txn(*tid).is_some_and(|t| !t.voided));
                        ui.label(est.date.to_string());
                        ui.label(est.number.as_str());
                        let customer = c
                            .customer(est.customer)
                            .map_or("(unknown)", |x| x.contact.name.as_str());
                        ui.label(customer);
                        ui.label(
                            est.expiration_date
                                .map_or_else(|| "-".into(), |d| d.to_string()),
                        );
                        ui.label(est.status.label());
                        money_label(ui, est.total().unwrap_or(Money::ZERO), false);
                        ui.horizontal(|ui| {
                            if live_inv.is_none()
                                && ui
                                    .small_button("Edit")
                                    .on_hover_text("Change this estimate")
                                    .clicked()
                            {
                                state.est_convert = None;
                                state.est_editor = Some(EstimateForm::from_estimate(est));
                            }
                            if matches!(
                                est.status,
                                EstimateStatus::Open
                                    | EstimateStatus::Accepted
                                    | EstimateStatus::Declined
                            ) && ui
                                .small_button("Convert to Invoice")
                                .on_hover_text("Create a posted invoice from this estimate")
                                .clicked()
                            {
                                state.est_editor = None;
                                state.est_convert = Some(ConvertEstimateBar::from_estimate(c, est));
                            }
                            if est.status == EstimateStatus::Open
                                && ui.small_button("Accept").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::EstimateSetStatus {
                                        id: est.id,
                                        status: EstimateStatus::Accepted,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if matches!(est.status, EstimateStatus::Open | EstimateStatus::Accepted)
                                && ui.small_button("Decline").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::EstimateSetStatus {
                                        id: est.id,
                                        status: EstimateStatus::Declined,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if matches!(
                                est.status,
                                EstimateStatus::Open
                                    | EstimateStatus::Accepted
                                    | EstimateStatus::Declined
                            ) && ui.small_button("Close").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::EstimateSetStatus {
                                        id: est.id,
                                        status: EstimateStatus::Closed,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if (est.status == EstimateStatus::Closed
                                || est.status == EstimateStatus::Declined
                                || (est.status == EstimateStatus::Invoiced && live_inv.is_none()))
                                && ui.small_button("Reopen").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::EstimateSetStatus {
                                        id: est.id,
                                        status: EstimateStatus::Open,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if let Some(inv_id) = live_inv {
                                if ui
                                    .small_button("Open Invoice")
                                    .on_hover_text("Open the converted invoice")
                                    .clicked()
                                {
                                    out.push(Action::Open(inv_id));
                                }
                            }
                            if ui
                                .small_button("PDF")
                                .on_hover_text("Save this estimate as a PDF")
                                .clicked()
                            {
                                out.push(Action::EstimatePdf(est.id));
                            }
                            if live_inv.is_none()
                                && ui
                                    .small_button("Delete")
                                    .on_hover_text("Delete this estimate")
                                    .clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::EstimateDelete { id: est.id },
                                    reset: Reset::Nothing,
                                });
                            }
                        });
                        ui.end_row();
                    }
                });
        });
}

fn convert_estimate_bar(
    ui: &mut Ui,
    c: &Company,
    bar: &mut ConvertEstimateBar,
    out: &mut Vec<Action>,
) -> bool {
    let mut keep = true;
    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            RichText::new(format!(
                "Convert Estimate #{} ({}) to Invoice",
                bar.estimate_number, bar.customer_name
            ))
            .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            widgets::hint_label(ui, "Date");
            if field(ui, &mut bar.date, 110.0, "YYYY-MM-DD").changed() {
                if let Ok(d) = Date::parse(&bar.date) {
                    let terms = c.customer(bar.customer).map_or(0, |x| x.contact.terms_days);
                    bar.due_date = d.add_days(i64::from(terms)).to_string();
                }
            }
            widgets::hint_label(ui, "Due date");
            field(ui, &mut bar.due_date, 110.0, "YYYY-MM-DD");
            widgets::hint_label(ui, "Invoice #");
            let hint = c.next_invoice_number();
            field(ui, &mut bar.number, 100.0, &hint);
            if ui
                .button(RichText::new("Create Invoice").strong())
                .clicked()
            {
                match parse_convert_dates(&bar.date, &bar.due_date) {
                    Ok((date, due_date)) => {
                        out.push(Action::Run {
                            cmd: Command::EstimateConvertToInvoice {
                                id: bar.id,
                                date,
                                due_date,
                                number: bar.number.clone(),
                            },
                            reset: Reset::Estimate,
                        });
                    }
                    Err(e) => out.push(Action::Error(e)),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
    });
    keep
}

fn estimate_editor(ui: &mut Ui, c: &Company, f: &mut EstimateForm, out: &mut Vec<Action>) -> bool {
    let mut keep = true;
    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let heading = if f.editing.is_some() {
            "Edit Estimate"
        } else {
            "New Estimate"
        };
        ui.label(RichText::new(heading).strong().color(theme::accent()));
        head_grid(ui, "est_head", |ui, pairs| {
            widgets::hint_label(ui, "Customer");
            if widgets::customer_combo(ui, "est_customer", c, &mut f.customer) {
                f.tax_group = forms::default_tax_group(c, f.customer);
                f.ship_to = f
                    .customer
                    .and_then(|id| c.customer(id))
                    .map(|x| x.contact.ship_to.clone())
                    .filter(|a| !a.is_empty());
            }
            pairs.end(ui, false);
            widgets::hint_label(ui, "Estimate #");
            let hint = c.next_estimate_number();
            field(ui, &mut f.number, 110.0, &hint);
            pairs.end(ui, true);
            widgets::hint_label(ui, "Date");
            field(ui, &mut f.date, 110.0, "YYYY-MM-DD");
            pairs.end(ui, false);
            widgets::hint_label(ui, "Valid until");
            field(ui, &mut f.expiration, 110.0, "YYYY-MM-DD (optional)");
            pairs.end(ui, true);
        });
        class_choice(ui, c, &mut f.class);
        if let Some(cust) = f.customer.and_then(|id| c.customer(id)) {
            let addr = cust.contact.address.lines().join(", ");
            if !addr.is_empty() {
                ui.label(RichText::new(format!("Bill to: {addr}")).color(theme::muted()));
            }
        }
        if let Some(ship) = &f.ship_to {
            let text = format!("Ship to: {}", ship.lines().join(", "));
            let mut clear = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(text).color(theme::muted()));
                clear = ui
                    .small_button("Bill-to address")
                    .on_hover_text("Ship to the customer's own address instead")
                    .clicked();
            });
            if clear {
                f.ship_to = None;
            }
        }

        let vat_on = c.uses_vat();
        let taxes_on = !vat_on && (!c.tax_groups.is_empty() || f.tax_group.is_some());
        if taxes_on {
            estimate_tax_choice(ui, c, f);
        }
        if vat_on {
            inclusive_box(ui, c, &mut f.vat_inclusive);
        }
        ui.add_space(6.0);

        let mut vat_lines: Vec<(Money, Option<VatCodeId>)> = Vec::new();
        let mut remove = None;
        let mut total = Money::ZERO;
        let mut taxable = Money::ZERO;
        let fixed = INVOICE_FIXED
            + if taxes_on { TAX_BOX_WIDTH } else { 0.0 }
            + if vat_on { VAT_COMBO_WIDTH } else { 0.0 };
        let description_width = flex_width(ui, fixed, 80.0, 420.0);
        egui::Grid::new(("est_lines", taxes_on, vat_on, width_step(description_width)))
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for h in ["Item", "Description", "Qty", "Rate", "Income account"] {
                    widgets::column_header(ui, h);
                }
                if taxes_on {
                    widgets::column_header(ui, "Tax");
                }
                if vat_on {
                    widgets::column_header(ui, c.vat_label());
                }
                widgets::column_header(ui, "Amount");
                widgets::column_header(ui, "");
                ui.end_row();
                for (i, line) in f.lines.iter_mut().enumerate() {
                    if widgets::item_combo(ui, ("est_item", i), c, &mut line.item) {
                        if let Some(item) = line.item.and_then(|id| c.item(id)) {
                            line.description = item.spec.description.clone();
                            line.rate = item.spec.rate.to_plain_string();
                            line.account = Some(item.spec.income_account);
                            line.no_tax = !item.spec.taxable;
                            if line.qty.trim().is_empty() {
                                line.qty = "1".into();
                            }
                        }
                    }
                    field(ui, &mut line.description, description_width, "");
                    field(ui, &mut line.qty, 50.0, "1");
                    field(ui, &mut line.rate, 80.0, "0.00");
                    widgets::account_combo_width(
                        ui,
                        ("est_acct", i),
                        c,
                        &mut line.account,
                        |k| !k.needs_party(),
                        LINE_ACCOUNT_WIDTH,
                    );
                    if taxes_on {
                        if line.is_blank() {
                            ui.label("");
                        } else {
                            let mut taxed = !line.no_tax;
                            if ui
                                .checkbox(&mut taxed, "")
                                .on_hover_text("Charge sales tax on this line")
                                .changed()
                            {
                                line.no_tax = !taxed;
                            }
                        }
                    }
                    let line_default = if vat_on {
                        c.sale_vat_code(f.customer, line.item)
                    } else {
                        None
                    };
                    if vat_on {
                        if line.is_blank() {
                            ui.label("");
                        } else {
                            vat_code_combo(
                                ui,
                                ("est_vat", i),
                                c,
                                line_default,
                                &mut line.vat_code,
                                &mut line.vat_set,
                            );
                        }
                    }
                    let qty = if line.qty.trim().is_empty() {
                        Ok(Qty::ONE)
                    } else {
                        Qty::parse(&line.qty)
                    };
                    match (qty, Money::parse_or_zero(&line.rate)) {
                        (Ok(q), Ok(r)) => {
                            let amount = r.times(q).unwrap_or(Money::ZERO);
                            total = total.saturating_add(amount);
                            if vat_on && !line.is_blank() {
                                let code = line_vat_code(line_default, line.vat_code, line.vat_set);
                                vat_lines.push((amount, code));
                            }
                            if !line.no_tax {
                                taxable = taxable.saturating_add(amount);
                            }
                            money_label(ui, amount, false);
                        }
                        _ => {
                            ui.label(
                                RichText::new("check qty / rate")
                                    .small()
                                    .color(theme::negative()),
                            );
                        }
                    }
                    if widgets::remove_button(ui) {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            if i < f.lines.len() {
                f.lines.remove(i);
            }
        }
        tidy_lines(&mut f.lines, 1, SalesLineInput::is_blank);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            widgets::hint_label(ui, "Memo");
            field(ui, &mut f.memo, 360.0, "");
        });
        if vat_on {
            let inc = inclusive(c, f.vat_inclusive);
            vat_totals(ui, c, &f.date, inc, &vat_lines, "Estimate total");
        } else {
            estimate_totals(ui, c, f, total, taxable);
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let label = if f.editing.is_some() {
                "Save Changes"
            } else {
                "Save Estimate"
            };
            if ui.button(RichText::new(label).strong()).clicked() {
                match f.build(c) {
                    Ok(cmd) => out.push(Action::Run {
                        cmd,
                        reset: Reset::Estimate,
                    }),
                    Err(e) => out.push(Action::Error(e)),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
    });
    keep
}

fn estimate_tax_choice(ui: &mut Ui, c: &Company, f: &mut EstimateForm) {
    ui.horizontal_wrapped(|ui| {
        widgets::hint_label(ui, "Sales tax");
        let shown = f
            .tax_group
            .and_then(|g| c.tax_group(g))
            .map_or_else(|| "No sales tax".to_string(), |g| g.name.clone());
        egui::ComboBox::from_id_salt("est_tax")
            .selected_text(shown)
            .width(200.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut f.tax_group, None, "No sales tax");
                let chosen = f.tax_group;
                for g in c
                    .tax_groups
                    .iter()
                    .filter(|g| g.active || chosen == Some(g.id))
                {
                    ui.selectable_value(&mut f.tax_group, Some(g.id), g.name.as_str());
                }
            });
        if let Some(x) = f
            .customer
            .and_then(|id| c.customer(id))
            .filter(|x| x.tax.exempt)
        {
            let note = if x.tax.exemption.is_empty() {
                "This customer is tax-exempt.".to_string()
            } else {
                format!("This customer is tax-exempt ({}).", x.tax.exemption)
            };
            ui.label(RichText::new(note).color(theme::muted()));
        }
    });
}

fn estimate_totals(ui: &mut Ui, c: &Company, f: &EstimateForm, subtotal: Money, taxable: Money) {
    let Some(group) = f.tax_group else {
        total_row(ui, "Estimate total", subtotal);
        return;
    };
    total_row(ui, "Subtotal", subtotal);
    let mut tax_total = Money::ZERO;
    match Date::parse(&f.date) {
        Ok(date) => match c.invoice_tax(group, date, taxable) {
            Ok(tax) => {
                for l in &tax.lines {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{} {}", l.name, l.rate)).color(theme::muted()),
                        );
                        ui.label(currency::format(l.amount));
                    });
                }
                tax_total = tax.total().unwrap_or(Money::ZERO);
            }
            Err(e) => {
                ui.label(RichText::new(e.to_string()).color(theme::negative()));
            }
        },
        Err(_) => {
            ui.label(RichText::new("Enter the date to work out the tax.").color(theme::muted()));
        }
    }
    total_row(ui, "Estimate total", subtotal.saturating_add(tax_total));
}

// ----- Purchase Orders page -------------------------------------------------

pub(crate) fn purchase_orders_page(
    ui: &mut Ui,
    c: &Company,
    state: &mut OrdersState,
    out: &mut Vec<Action>,
) {
    ui.label(
        RichText::new("Purchase Orders")
            .heading()
            .color(theme::accent()),
    );
    ui.label(
        RichText::new(
            "Non-posting orders sent to vendors. Convert an open purchase order into a \
             vendor bill when goods or services arrive.",
        )
        .color(theme::muted()),
    );
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        if ui
            .button("New purchase order")
            .on_hover_text("Write a new non-posting vendor purchase order")
            .clicked()
        {
            state.new_po(c, None);
        }
        ui.add_space(8.0);
        ui.label("Status");
        let filter_label = state
            .po_filter
            .map_or_else(|| "All".to_string(), |s| s.label().to_string());
        egui::ComboBox::from_id_salt("po_filter")
            .selected_text(filter_label)
            .width(120.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.po_filter, None, "All");
                for st in PurchaseOrderStatus::ALL {
                    ui.selectable_value(&mut state.po_filter, Some(st), st.label());
                }
            });
    });

    if let Some(mut bar) = state.po_convert.take() {
        let keep = convert_po_bar(ui, c, &mut bar, out);
        if keep {
            state.po_convert = Some(bar);
        }
    }

    if let Some(mut editor) = state.po_editor.take() {
        let keep = po_editor(ui, c, &mut editor, out);
        if keep {
            state.po_editor = Some(editor);
        }
    }

    ui.add_space(8.0);
    let shown: Vec<&PurchaseOrder> = c
        .purchase_orders
        .iter()
        .filter(|p| state.po_filter.is_none_or(|f| p.status == f))
        .collect();
    if shown.is_empty() {
        ui.label(RichText::new("No purchase orders match this filter.").color(theme::muted()));
        return;
    }

    egui::ScrollArea::horizontal()
        .id_salt("po_scroll")
        .show(ui, |ui| {
            egui::Grid::new("po_grid")
                .striped(true)
                .spacing([14.0, 6.0])
                .show(ui, |ui| {
                    for h in [
                        "Date",
                        "P.O. #",
                        "Vendor",
                        "Expected date",
                        "Status",
                        "Total",
                        "",
                    ] {
                        widgets::column_header(ui, h);
                    }
                    ui.end_row();
                    for po in shown {
                        let live_bill = po
                            .converted_to
                            .filter(|tid| c.txn(*tid).is_some_and(|t| !t.voided));
                        ui.label(po.date.to_string());
                        ui.label(po.number.as_str());
                        let vendor = c
                            .vendor(po.vendor)
                            .map_or("(unknown)", |v| v.contact.name.as_str());
                        ui.label(vendor);
                        ui.label(
                            po.expected_date
                                .map_or_else(|| "-".into(), |d| d.to_string()),
                        );
                        ui.label(po.status.label());
                        money_label(ui, po.total().unwrap_or(Money::ZERO), false);
                        ui.horizontal(|ui| {
                            if live_bill.is_none()
                                && ui
                                    .small_button("Edit")
                                    .on_hover_text("Change this purchase order")
                                    .clicked()
                            {
                                state.po_convert = None;
                                state.po_editor = Some(PoForm::from_po(po));
                            }
                            if po.status == PurchaseOrderStatus::Open
                                && ui
                                    .small_button("Convert to Bill")
                                    .on_hover_text("Create a vendor bill from this purchase order")
                                    .clicked()
                            {
                                state.po_editor = None;
                                state.po_convert = Some(ConvertPoBar::from_po(c, po));
                            }
                            if po.status == PurchaseOrderStatus::Open
                                && ui.small_button("Close").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::PoSetStatus {
                                        id: po.id,
                                        status: PurchaseOrderStatus::Closed,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if (po.status == PurchaseOrderStatus::Closed
                                || (po.status == PurchaseOrderStatus::Billed
                                    && live_bill.is_none()))
                                && ui.small_button("Reopen").clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::PoSetStatus {
                                        id: po.id,
                                        status: PurchaseOrderStatus::Open,
                                    },
                                    reset: Reset::Nothing,
                                });
                            }
                            if let Some(bill_id) = live_bill {
                                if ui
                                    .small_button("Open Bill")
                                    .on_hover_text("Open the converted vendor bill")
                                    .clicked()
                                {
                                    out.push(Action::Open(bill_id));
                                }
                            }
                            if ui
                                .small_button("PDF")
                                .on_hover_text("Save this purchase order as a PDF")
                                .clicked()
                            {
                                out.push(Action::PoPdf(po.id));
                            }
                            if live_bill.is_none()
                                && ui
                                    .small_button("Delete")
                                    .on_hover_text("Delete this purchase order")
                                    .clicked()
                            {
                                out.push(Action::Run {
                                    cmd: Command::PoDelete { id: po.id },
                                    reset: Reset::Nothing,
                                });
                            }
                        });
                        ui.end_row();
                    }
                });
        });
}

fn convert_po_bar(ui: &mut Ui, c: &Company, bar: &mut ConvertPoBar, out: &mut Vec<Action>) -> bool {
    let mut keep = true;
    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.label(
            RichText::new(format!(
                "Convert Purchase Order #{} ({}) to Bill",
                bar.po_number, bar.vendor_name
            ))
            .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            widgets::hint_label(ui, "Date");
            if field(ui, &mut bar.date, 110.0, "YYYY-MM-DD").changed() {
                if let Ok(d) = Date::parse(&bar.date) {
                    let terms = c.vendor(bar.vendor).map_or(0, |v| v.contact.terms_days);
                    bar.due_date = d.add_days(i64::from(terms)).to_string();
                }
            }
            widgets::hint_label(ui, "Due date");
            field(ui, &mut bar.due_date, 110.0, "YYYY-MM-DD");
            widgets::hint_label(ui, "Ref no.");
            field(ui, &mut bar.number, 110.0, "vendor's invoice #");
            if ui.button(RichText::new("Create Bill").strong()).clicked() {
                match parse_convert_dates(&bar.date, &bar.due_date) {
                    Ok((date, due_date)) => {
                        out.push(Action::Run {
                            cmd: Command::PoConvertToBill {
                                id: bar.id,
                                date,
                                due_date,
                                number: bar.number.clone(),
                            },
                            reset: Reset::PurchaseOrder,
                        });
                    }
                    Err(e) => out.push(Action::Error(e)),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
    });
    keep
}

fn po_editor(ui: &mut Ui, c: &Company, f: &mut PoForm, out: &mut Vec<Action>) -> bool {
    let mut keep = true;
    ui.add_space(6.0);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let heading = if f.editing.is_some() {
            "Edit Purchase Order"
        } else {
            "New Purchase Order"
        };
        ui.label(RichText::new(heading).strong().color(theme::accent()));
        head_grid(ui, "po_head", |ui, pairs| {
            widgets::hint_label(ui, "Vendor");
            widgets::vendor_combo(ui, "po_vendor", c, &mut f.vendor);
            pairs.end(ui, false);
            widgets::hint_label(ui, "P.O. #");
            let hint = c.next_po_number();
            field(ui, &mut f.number, 110.0, &hint);
            pairs.end(ui, true);
            widgets::hint_label(ui, "Date");
            field(ui, &mut f.date, 110.0, "YYYY-MM-DD");
            pairs.end(ui, false);
            widgets::hint_label(ui, "Expected date");
            field(ui, &mut f.expected, 110.0, "YYYY-MM-DD (optional)");
            pairs.end(ui, true);
        });
        class_choice(ui, c, &mut f.class);
        let vat_on = c.uses_vat();
        if vat_on {
            inclusive_box(ui, c, &mut f.vat_inclusive);
        }
        let default_vat = if vat_on {
            c.purchase_vat_code(f.vendor.map(Party::Vendor))
        } else {
            None
        };
        ui.add_space(6.0);

        let mut vat_lines: Vec<(Money, Option<VatCodeId>)> = Vec::new();
        let mut remove = None;
        let fixed = PO_FIXED + if vat_on { VAT_COMBO_WIDTH } else { 0.0 };
        let description_width = flex_width(ui, fixed, 80.0, 420.0);
        egui::Grid::new(("po_lines", vat_on, width_step(description_width)))
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                for h in ["Item", "Description", "Account", "Qty", "Rate"] {
                    widgets::column_header(ui, h);
                }
                if vat_on {
                    widgets::column_header(ui, c.vat_label());
                }
                widgets::column_header(ui, "Amount");
                widgets::column_header(ui, "");
                ui.end_row();
                for (i, line) in f.lines.iter_mut().enumerate() {
                    if widgets::item_combo(ui, ("po_item", i), c, &mut line.item) {
                        if let Some(item) = line.item.and_then(|id| c.item(id)) {
                            line.description = item.spec.description.clone();
                            line.rate = item.spec.rate.to_plain_string();
                            if line.account.is_none() {
                                line.account = c
                                    .first_account_of(ledgercraft_ledger::AccountType::Expense)
                                    .or_else(|| {
                                        c.first_account_of(
                                            ledgercraft_ledger::AccountType::CostOfGoodsSold,
                                        )
                                    });
                            }
                            if line.qty.trim().is_empty() {
                                line.qty = "1".into();
                            }
                        }
                    }
                    field(ui, &mut line.description, description_width, "");
                    widgets::account_combo_width(
                        ui,
                        ("po_acct", i),
                        c,
                        &mut line.account,
                        |k| !k.needs_party(),
                        LINE_ACCOUNT_WIDTH,
                    );
                    field(ui, &mut line.qty, 50.0, "1");
                    field(ui, &mut line.rate, 80.0, "0.00");
                    if vat_on {
                        if line.is_blank() {
                            ui.label("");
                        } else {
                            vat_code_combo(
                                ui,
                                ("po_vat", i),
                                c,
                                default_vat,
                                &mut line.vat_code,
                                &mut line.vat_set,
                            );
                        }
                    }
                    let qty = if line.qty.trim().is_empty() {
                        Ok(Qty::ONE)
                    } else {
                        Qty::parse(&line.qty)
                    };
                    match (qty, Money::parse_or_zero(&line.rate)) {
                        (Ok(q), Ok(r)) => {
                            let amount = r.times(q).unwrap_or(Money::ZERO);
                            if !line.is_blank() {
                                vat_lines.push((
                                    amount,
                                    line_vat_code(default_vat, line.vat_code, line.vat_set),
                                ));
                            }
                            money_label(ui, amount, false);
                        }
                        _ => {
                            ui.label(
                                RichText::new("check qty / rate")
                                    .small()
                                    .color(theme::negative()),
                            );
                        }
                    }
                    if widgets::remove_button(ui) {
                        remove = Some(i);
                    }
                    ui.end_row();
                }
            });
        if let Some(i) = remove {
            if i < f.lines.len() {
                f.lines.remove(i);
            }
        }
        tidy_lines(&mut f.lines, 1, PoLineInput::is_blank);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            widgets::hint_label(ui, "Memo");
            field(ui, &mut f.memo, 360.0, "");
        });
        if vat_on {
            let inc = inclusive(c, f.vat_inclusive);
            vat_totals(ui, c, &f.date, inc, &vat_lines, "P.O. total");
        } else {
            total_row(ui, "P.O. total", lines_sum(&vat_lines));
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            let label = if f.editing.is_some() {
                "Save Changes"
            } else {
                "Save Purchase Order"
            };
            if ui.button(RichText::new(label).strong()).clicked() {
                match f.build(c) {
                    Ok(cmd) => out.push(Action::Run {
                        cmd,
                        reset: Reset::PurchaseOrder,
                    }),
                    Err(e) => out.push(Action::Error(e)),
                }
            }
            if ui.button("Cancel").clicked() {
                keep = false;
            }
        });
    });
    keep
}

fn parse_convert_dates(date: &str, due: &str) -> Result<(Date, Option<Date>), String> {
    let date = forms::parse_date("Date", date)?;
    let due_date = if due.trim().is_empty() {
        None
    } else {
        Some(forms::parse_date("Due date", due)?)
    };
    Ok((date, due_date))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledgercraft_ledger::AccountType;

    #[test]
    fn estimates_and_purchase_orders_pages_draw_in_all_modes() {
        let c = ledgercraft_engine::sample_company().unwrap();
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        for width in [420.0, 1400.0] {
            let mut state = OrdersState::default();
            let mut out = Vec::new();
            crate::theme::test_frame_sized(&ctx, egui::vec2(width, 900.0), |ui| {
                estimates_page(ui, &c, &mut state, &mut out);
                purchase_orders_page(ui, &c, &mut state, &mut out);
            });
            assert!(out.is_empty());

            state.new_estimate(&c, c.customers.first().map(|x| x.id));
            state.new_po(&c, c.vendors.first().map(|x| x.id));
            crate::theme::test_frame_sized(&ctx, egui::vec2(width, 900.0), |ui| {
                estimates_page(ui, &c, &mut state, &mut out);
                purchase_orders_page(ui, &c, &mut state, &mut out);
            });
            assert!(out.is_empty());

            state.est_editor = None;
            state.po_editor = None;
            state.est_convert = c
                .estimates
                .first()
                .map(|e| ConvertEstimateBar::from_estimate(&c, e));
            state.po_convert = c
                .purchase_orders
                .first()
                .map(|p| ConvertPoBar::from_po(&c, p));
            crate::theme::test_frame_sized(&ctx, egui::vec2(width, 900.0), |ui| {
                estimates_page(ui, &c, &mut state, &mut out);
                purchase_orders_page(ui, &c, &mut state, &mut out);
            });
            assert!(out.is_empty());
        }
    }

    #[test]
    fn estimate_and_po_forms_build_create_load_and_update() {
        let mut c = ledgercraft_engine::sample_company().unwrap();
        let customer = c.customers[0].id;
        let vendor = c.vendors[0].id;
        let income = c
            .accounts
            .iter()
            .find(|a| a.active && a.kind == AccountType::Income)
            .unwrap()
            .id;
        let expense = c
            .accounts
            .iter()
            .find(|a| a.active && a.kind == AccountType::Expense)
            .unwrap()
            .id;

        let est_form = EstimateForm {
            customer: Some(customer),
            date: "2026-11-10".into(),
            expiration: "2026-12-10".into(),
            lines: vec![SalesLineInput {
                description: "Deck rebuild".into(),
                qty: "2".into(),
                rate: "150.00".into(),
                account: Some(income),
                no_tax: true,
                ..SalesLineInput::default()
            }],
            memo: "Quote for deck".into(),
            ..EstimateForm::new(&c, Some(customer))
        };
        let est_cmd = est_form.build(&c).unwrap();
        assert!(matches!(est_cmd, Command::EstimateCreate { .. }));
        if let Command::EstimateCreate { spec } = est_cmd {
            let est_id = c.add_estimate(spec).unwrap();
            let loaded = EstimateForm::from_estimate(c.estimate(est_id).unwrap());
            let upd = loaded.build(&c).unwrap();
            assert!(matches!(upd, Command::EstimateUpdate { id, .. } if id == est_id));
        }

        let po_form = PoForm {
            vendor: Some(vendor),
            date: "2026-11-12".into(),
            expected: "2026-11-25".into(),
            lines: vec![PoLineInput {
                account: Some(expense),
                description: "Cedar boards".into(),
                qty: "10".into(),
                rate: "18.50".into(),
                ..PoLineInput::default()
            }],
            memo: "Urgent order".into(),
            ..PoForm::new(&c, Some(vendor))
        };
        let po_cmd = po_form.build(&c).unwrap();
        assert!(matches!(po_cmd, Command::PoCreate { .. }));
        if let Command::PoCreate { spec } = po_cmd {
            let po_id = c.add_purchase_order(spec).unwrap();
            let loaded = PoForm::from_po(c.purchase_order(po_id).unwrap());
            let upd = loaded.build(&c).unwrap();
            assert!(matches!(upd, Command::PoUpdate { id, .. } if id == po_id));
        }

        let mut state = OrdersState::default();
        state.new_estimate(&c, Some(customer));
        state.reset(Reset::Estimate);
        assert!(state.est_editor.is_none() && state.est_convert.is_none());
        state.new_po(&c, Some(vendor));
        state.reset(Reset::PurchaseOrder);
        assert!(state.po_editor.is_none() && state.po_convert.is_none());
    }
}
