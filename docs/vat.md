# VAT and GST

LedgerCraft companies charge either US-style sales tax (see
[sales-tax.md](sales-tax.md)) or VAT/GST. This page explains the VAT side.

## Who sees it

LedgerCraft is made for US businesses first. The VAT setup is offered only:

* at the top of Lists > Sales Tax, open, when the company's address is
  outside the United States (an empty country counts as the US);
* collapsed at the foot of that page when the company is in the US but some
  customers or vendors are abroad;
* always, once the company has switched.

## Switching a company to VAT

Lists > Sales Tax > *Charge VAT or GST instead*. Presets:

| Country | Codes | Period | Return |
|---|---|---|---|
| South Africa | Standard 15%, Zero-rated, Zero-rated export, Exempt | 2 months, ending in even months (category B) | VAT201 |
| United Kingdom | Standard 20%, Reduced 5%, Zero-rated, Exempt | 3 months | VAT100 |
| Australia | GST 10%, GST-free, Export (GST-free), Input taxed | 3 months | BAS |
| New Zealand | GST 15%, Zero-rated, Exempt | 2 months | GST101 |
| Other | Standard (your rate), Zero-rated, Exempt | 3 months | Summary |

Switching creates a *VAT Control* (or *GST Control*) liability account. It
is refused once any transaction has charged sales tax; switching back is
possible until a document or return adjustment has VAT on it. The period,
return form, VAT number and default can be changed on the VAT page
afterwards.

## How amounts work

Each line of an invoice, sales receipt, credit memo, bill or check chooses
a VAT code. New lines follow the default code in this order: on sales, the
customer's default (if set), else the item's default (if set), else the
company's standard code; on purchases, the vendor's default (if set), else
the company's standard code. Any customer, vendor or item can also default
to **No VAT** (for unregistered suppliers or out-of-scope disbursements),
and any line can be overridden by hand.

When the form's amounts **include VAT**, the VAT is the part of
the line the rate implies (R 1,150 at 15% holds R 150); otherwise it is
added on top. Both are rounded half away from zero to the cent, per line.

The VAT worked out is stored on the document with the rate used, so a later
rate change never alters it. Postings:

* sales: income gets each line without VAT; the control account is
  credited with the output VAT (a credit note debits it back);
* purchases: the expense or asset gets each line without VAT; the control
  account is debited with the input VAT.

The control account's balance is therefore output less input VAT: what is
owed for the period (negative: a refund due). Settle it from the VAT page's
**Pay VAT / Record refund** section, which records a check to the control
account (with no VAT on the payment itself) or a deposit from it for a
refund.

## VAT and GST returns

Return layouts are tables in `crates/reports/src/vat.rs`:

* **South Africa — VAT201 (SARS)**: boxes 1, 1A, 2, 2A, 3, 4, 4A, 5–12,
  13, 14, 15, 16–18, 19 and 20.
* **United Kingdom — VAT100 (HMRC)**: boxes 1 to 9 (output/input VAT, net
  sales and purchases excluding VAT, and Northern Ireland / EU boxes).
* **Australia — BAS (ATO)**: labels G1, G2, G3, G10, G11, 1A, 1B and net
  GST payable / (refundable).
* **New Zealand — GST101A (IRD)**: boxes 5 to 15 (total sales, zero-rated
  supplies, net GST sales, output tax, debit/credit adjustments, purchases,
  input tax and net GST to pay or refund).
* **Summary**: total taxable/exempt sales, output tax, purchases, input tax
  and net tax payable or refundable for any other country.

Manual adjustments (such as VAT201 accommodation boxes 5 and 7, change in
use boxes 10 and 16, bad debts box 17, imported services/other boxes 12
and 18, NZ boxes 9 and 13, UK boxes 2, 8 and 9, or BAS 1A/1B) are entered
under **Return adjustments** on the VAT page and included in the return for
the period their date falls in. For VAT201, box 6 (60% of box 5), box 8
(6 + 7), box 9 (output tax on box 8) and box 11 (output tax on box 10) are
calculated automatically from the standard rate in force at period end.
Check the figures against your tax authority's current form before filing.

### VAT201 boxes

| Box | What LedgerCraft puts in it |
|---|---|
| 1 | Standard-rated sales, including VAT, to accounts other than fixed assets |
| 1A | Standard-rated sales to fixed asset accounts (capital goods) |
| 2 | Zero-rated sales (not exports) |
| 2A | Zero-rated exports |
| 3 | Exempt sales and lines with no VAT |
| 4, 4A | The output VAT on boxes 1 and 1A |
| 5, 6, 7, 8, 9 | Commercial accommodation adjustments (box 6 = 60% of box 5; box 8 = 6 + 7; box 9 = output VAT on box 8) |
| 10, 11 | Change in use and export of second-hand goods (incl. VAT), and output VAT in box 11 |
| 12 | Other and imported services (output VAT adjustment) |
| 13 | Total output tax (4 + 4A + 9 + 11 + 12) |
| 14 | Input VAT on purchases to fixed asset accounts |
| 15 | Input VAT on other purchases |
| 16, 17, 18 | Input VAT adjustments: change in use (16), bad debts (17), other (18) |
| 19 | Total input tax (14 + 15 + 16 + 17 + 18) |
| 20 | VAT payable (refundable if negative) |
