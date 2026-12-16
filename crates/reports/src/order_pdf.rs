//! Estimates and Purchase Orders rendered as PDFs, sharing the invoice
//! layout, letterhead, templates, and logo.

use ledgercraft_core::Money;
use ledgercraft_ledger::{
    Company, Estimate, EstimateId, PoLine, PurchaseOrder, PurchaseOrderId, VendorId,
};

use crate::invoice_pdf::{
    bill_to, company_lines, layout, push_vat_totals, sale_print_lines, PrintLine, Sheet, TotalLine,
};
use crate::look::{logo, Look};
use crate::pdf::finish_with;

/// Suggested file name: `Estimate 1001.pdf`, or `Estimate.pdf` without a number.
pub fn estimate_pdf_name(company: &Company, id: EstimateId) -> String {
    match company.estimate(id) {
        Some(e) if !e.number.trim().is_empty() => format!("Estimate {}.pdf", e.number.trim()),
        _ => "Estimate.pdf".into(),
    }
}

/// Suggested file name: `Purchase Order 1001.pdf`, or `Purchase Order.pdf`.
pub fn po_pdf_name(company: &Company, id: PurchaseOrderId) -> String {
    match company.purchase_order(id) {
        Some(p) if !p.number.trim().is_empty() => {
            format!("Purchase Order {}.pdf", p.number.trim())
        }
        _ => "Purchase Order.pdf".into(),
    }
}

/// Renders an estimate as a PDF document.
pub fn estimate_pdf(company: &Company, id: EstimateId, currency: &str) -> Result<Vec<u8>, String> {
    let est = company
        .estimate(id)
        .ok_or_else(|| format!("Estimate {id} was not found."))?;
    let sheet = gather_estimate(company, est, currency)?;
    let title = if sheet.number.is_empty() {
        format!(
            "Estimate for {}",
            sheet.bill_to.first().map_or("", String::as_str)
        )
    } else {
        format!("Estimate {}", sheet.number)
    };
    Ok(finish_with(&layout(&sheet), &title, sheet.logo.as_slice()))
}

/// Renders a purchase order as a PDF document.
pub fn po_pdf(company: &Company, id: PurchaseOrderId, currency: &str) -> Result<Vec<u8>, String> {
    let po = company
        .purchase_order(id)
        .ok_or_else(|| format!("Purchase Order {id} was not found."))?;
    let sheet = gather_po(company, po, currency)?;
    let title = if sheet.number.is_empty() {
        format!(
            "Purchase Order for {}",
            sheet.bill_to.first().map_or("", String::as_str)
        )
    } else {
        format!("Purchase Order {}", sheet.number)
    };
    Ok(finish_with(&layout(&sheet), &title, sheet.logo.as_slice()))
}

fn vendor_to(c: &Company, vendor: VendorId) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(vendor) = c.vendor(vendor) {
        let contact = &vendor.contact;
        for name in [&contact.company, &contact.name] {
            let name = name.trim();
            if !name.is_empty() && !lines.iter().any(|b: &String| b == name) {
                lines.push(name.to_string());
            }
        }
        lines.extend(contact.address.lines());
        if !contact.email.trim().is_empty() {
            lines.push(contact.email.trim().to_string());
        }
        if c.uses_vat() && !contact.vat_number.trim().is_empty() {
            lines.push(format!(
                "{} no. {}",
                c.vat_label(),
                contact.vat_number.trim()
            ));
        }
    }
    if lines.is_empty() {
        lines.push("Vendor".into());
    }
    lines
}

fn gather_estimate(c: &Company, est: &Estimate, currency: &str) -> Result<Sheet, String> {
    let money = |m: Money| m.format_with(currency);
    let too_large = || "The Estimate total is too large to print.".to_string();
    let sale = est.sale();
    let total = sale.total().ok_or_else(too_large)?;
    let bill_to = bill_to(c, est.customer);
    let number = est.number.trim().to_string();
    let vat = sale.vat.is_some();

    let mut facts = Vec::new();
    if !number.is_empty() {
        facts.push(("Estimate #", number.clone()));
    }
    if let Some(n) = c
        .vat
        .as_ref()
        .filter(|v| vat && !v.number.is_empty())
        .map(|v| v.number.clone())
    {
        facts.push(("VAT no.", n));
    }
    facts.push(("Date", est.date.to_string()));
    if let Some(exp) = est.expiration_date {
        facts.push(("Valid until", exp.to_string()));
    }
    facts.push(("Status", est.status.label().to_string()));

    let lines = sale_print_lines(c, &est.lines, currency);
    let mut totals = Vec::new();
    if let Some(detail) = sale.vat {
        let net_sub = sale.net_subtotal().ok_or_else(too_large)?;
        push_vat_totals(c, detail, net_sub, currency, &mut totals);
    }
    if let Some(tax) = sale.tax {
        totals.push(TotalLine {
            label: "Subtotal".into(),
            amount: money(sale.subtotal().ok_or_else(too_large)?),
            strong: false,
        });
        for l in &tax.lines {
            totals.push(TotalLine {
                label: format!("{} ({})", l.name, l.rate),
                amount: money(l.amount),
                strong: false,
            });
        }
    }
    totals.push(TotalLine {
        label: if vat {
            format!("Total (incl. {})", c.vat_label())
        } else {
            "Total".into()
        },
        amount: money(total),
        strong: true,
    });

    let ship_to = est
        .ship_to
        .as_ref()
        .filter(|a| !a.is_empty())
        .map(|a| {
            let mut lines = bill_to.first().cloned().into_iter().collect::<Vec<_>>();
            lines.extend(a.lines());
            lines
        })
        .unwrap_or_default();

    Ok(Sheet {
        look: Look::of(c.info.print.template),
        logo: logo(c),
        heading: "ESTIMATE",
        kind: "Estimate",
        to_label: "PREPARED FOR",
        company: c.info.name.trim().to_string(),
        company_lines: company_lines(c),
        number,
        void: false,
        paid: false,
        facts,
        bill_to,
        ship_to,
        lines,
        totals,
        memo: est.memo.trim().to_string(),
    })
}

fn po_print_lines(c: &Company, po_lines: &[PoLine], currency: &str) -> Vec<PrintLine> {
    let money = |m: Money| m.format_with(currency);
    po_lines
        .iter()
        .map(|l| {
            let head = l
                .item
                .and_then(|id| c.item(id))
                .map(|i| i.spec.name.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    c.account(l.account)
                        .map(|a| a.name.clone())
                        .unwrap_or_default()
                });
            let mut description = l.description.trim().to_string();
            if description == head {
                description.clear();
            }
            let amount = l.amount();
            PrintLine {
                head,
                description,
                qty: l.qty.to_string(),
                rate: money(l.rate),
                amount: amount.map(money).unwrap_or_default(),
            }
        })
        .collect()
}

fn gather_po(c: &Company, po: &PurchaseOrder, currency: &str) -> Result<Sheet, String> {
    let money = |m: Money| m.format_with(currency);
    let too_large = || "The Purchase Order total is too large to print.".to_string();
    let total = po.total().ok_or_else(too_large)?;
    let bill_to = vendor_to(c, po.vendor);
    let number = po.number.trim().to_string();
    let vat = po.vat.is_some();

    let mut facts = Vec::new();
    if !number.is_empty() {
        facts.push(("P.O. #", number.clone()));
    }
    if let Some(n) = c
        .vat
        .as_ref()
        .filter(|v| vat && !v.number.is_empty())
        .map(|v| v.number.clone())
    {
        facts.push(("VAT no.", n));
    }
    facts.push(("Date", po.date.to_string()));
    if let Some(exp) = po.expected_date {
        facts.push(("Expected", exp.to_string()));
    }
    facts.push(("Status", po.status.label().to_string()));

    let lines = po_print_lines(c, &po.lines, currency);
    let mut totals = Vec::new();
    if let Some(detail) = &po.vat {
        let net_sub = po.net_subtotal().ok_or_else(too_large)?;
        push_vat_totals(c, detail, net_sub, currency, &mut totals);
    }
    totals.push(TotalLine {
        label: if vat {
            format!("Total (incl. {})", c.vat_label())
        } else {
            "Total".into()
        },
        amount: money(total),
        strong: true,
    });

    let ship_to = match &po.ship_to {
        Some(a) if !a.is_empty() => {
            let mut lines = vec![c.info.name.trim().to_string()];
            lines.extend(a.lines());
            lines
        }
        _ if !c.info.address.is_empty() => {
            let mut lines = vec![c.info.name.trim().to_string()];
            lines.extend(c.info.address.lines());
            lines
        }
        _ => Vec::new(),
    };

    Ok(Sheet {
        look: Look::of(c.info.print.template),
        logo: logo(c),
        heading: "PURCHASE ORDER",
        kind: "Purchase Order",
        to_label: "VENDOR",
        company: c.info.name.trim().to_string(),
        company_lines: company_lines(c),
        number,
        void: false,
        paid: false,
        facts,
        bill_to,
        ship_to,
        lines,
        totals,
        memo: po.memo.trim().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ledgercraft_core::{Date, Qty};
    use ledgercraft_ledger::{
        Address, Contact, EstimateSpec, ItemKind, ItemSpec, PdfTemplate, PoLine, PurchaseOrderSpec,
        SalesLine,
    };

    fn text_of(pdf: &[u8]) -> String {
        String::from_utf8_lossy(pdf).into_owned()
    }

    #[test]
    fn estimate_and_po_pdfs_render_with_company_templates() {
        let mut c = Company::with_default_accounts("Pine Ridge Woodworks");
        c.info.address = Address {
            line1: "100 Example Way".into(),
            city: "Springville".into(),
            region: "UT".into(),
            ..Address::default()
        };
        let sales = c.account_by_name("Sales").unwrap().id;
        let supplies = c.account_by_name("Office Supplies").unwrap().id;
        let cust = c
            .add_customer(Contact {
                name: "Dana Ortiz".into(),
                company: "Maple Street Cafe".into(),
                ..Contact::default()
            })
            .unwrap();
        let vend = c
            .add_vendor(Contact {
                name: "Canyon Lumber Supply".into(),
                email: "orders@canyon.example".into(),
                ..Contact::default()
            })
            .unwrap();
        let table = c
            .add_item(ItemSpec {
                name: "Dining Table".into(),
                description: "Solid hardwood".into(),
                kind: ItemKind::NonInventory,
                rate: Money::from_dollars(2400),
                income_account: sales,
                taxable: true,
                vat_default: ledgercraft_ledger::VatDefault::Company,
            })
            .unwrap();

        let d = |s: &str| Date::parse(s).unwrap();
        let state = c
            .add_tax_component(
                "Utah State",
                "State Tax",
                "",
                d("2025-01-01"),
                ledgercraft_ledger::TaxRate::parse("5").unwrap(),
            )
            .unwrap();
        let group = c.add_tax_group("UT", vec![state]).unwrap();
        let tax = c
            .invoice_tax(group, d("2026-06-01"), Money::from_dollars(2400))
            .unwrap();

        let est_id = c
            .add_estimate(EstimateSpec {
                date: d("2026-06-01"),
                expiration_date: Some(d("2026-07-01")),
                number: "1001".into(),
                customer: cust,
                ship_to: None,
                lines: vec![SalesLine {
                    item: Some(table),
                    description: "Solid hardwood, made to order".into(),
                    qty: Qty::ONE,
                    rate: Money::from_dollars(2400),
                    account: sales,
                    taxable: true,
                }],
                tax: Some(tax),
                vat: None,
                memo: "Valid for 30 days".into(),
                class: None,
            })
            .unwrap();

        let est_text = text_of(&estimate_pdf(&c, est_id, "$").unwrap());
        assert!(est_text.starts_with("%PDF-1.4"));
        for shown in [
            "(ESTIMATE) Tj",
            "(PREPARED FOR) Tj",
            "(Maple Street Cafe) Tj",
            "(Valid until) Tj",
            "(2026-07-01) Tj",
            "(Subtotal) Tj",
            "(Utah State \\(5%\\)) Tj",
            "($2,520.00) Tj",
            "(Valid for 30 days) Tj",
        ] {
            assert!(est_text.contains(shown), "missing {shown} in estimate PDF");
        }
        assert_eq!(estimate_pdf_name(&c, est_id), "Estimate 1001.pdf");

        c.info.print.template = PdfTemplate::Modern;
        let po_id = c
            .add_purchase_order(PurchaseOrderSpec {
                date: d("2026-06-02"),
                expected_date: Some(d("2026-06-15")),
                number: "2001".into(),
                vendor: vend,
                ship_to: None,
                lines: vec![PoLine {
                    item: None,
                    account: supplies,
                    description: "Finishing oil, 5 gal".into(),
                    qty: Qty::from_whole(3),
                    rate: Money::from_dollars(85),
                }],
                vat: None,
                memo: "Deliver to shop bay 2".into(),
                class: None,
            })
            .unwrap();

        let po_text = text_of(&po_pdf(&c, po_id, "$").unwrap());
        assert!(po_text.starts_with("%PDF-1.4"));
        for shown in [
            "(PURCHASE ORDER) Tj",
            "(VENDOR) Tj",
            "(Canyon Lumber Supply) Tj",
            "(SHIP TO) Tj",
            "(100 Example Way) Tj",
            "(Expected) Tj",
            "(2026-06-15) Tj",
            "(Finishing oil, 5 gal) Tj",
            "($255.00) Tj",
            "(Deliver to shop bay 2) Tj",
        ] {
            assert!(po_text.contains(shown), "missing {shown} in PO PDF");
        }
        assert_eq!(po_pdf_name(&c, po_id), "Purchase Order 2001.pdf");
    }
}
