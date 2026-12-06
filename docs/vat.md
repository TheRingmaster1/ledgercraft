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
| United Kingdom | Standard 20%, Reduced 5%, Zero-rated, Exempt | 3 months | Summary |
| Australia | GST 10%, GST-free, Input taxed | 3 months | Summary |
| New Zealand | GST 15%, Zero-rated, Exempt | 2 months | Summary |
| Other | Standard (your rate), Zero-rated, Exempt | 3 months | Summary |

Switching creates a *VAT Control* (or *GST Control*) liability account. It
is refused once any transaction has charged sales tax; switching back is
possible until a document has VAT on it. The period, return form, VAT
number and default can be changed on the VAT page afterwards.

## How amounts work

Each line of an invoice, sales receipt, credit memo, bill or check chooses
a VAT code. When the form's amounts **include VAT**, the VAT is the part of
the line the rate implies (R 1,150 at 15% holds R 150); otherwise it is
added on top. Both are rounded half away from zero to the cent, per line.

The VAT worked out is stored on the document with the rate used, so a later
rate change never alters it. Postings:

* sales: income gets each line without VAT; the control account is
  credited with the output VAT (a credit note debits it back);
* purchases: the expense or asset gets each line without VAT; the control
  account is debited with the input VAT.

The control account's balance is therefore output less input VAT: what is
owed for the period (negative: a refund due). Pay it with a check to the
control account; record a refund as a deposit from it.

## The VAT201 return

| Box | What LedgerCraft puts in it |
|---|---|
| 1 | Standard-rated sales, including VAT, to accounts other than fixed assets |
| 1A | Standard-rated sales to fixed asset accounts (capital goods) |
| 2 | Zero-rated sales (not exports) |
| 2A | Zero-rated exports |
| 3 | Exempt sales and lines with no VAT |
| 4, 4A | The output VAT on boxes 1 and 1A |
| 13 | Total output tax |
| 14 | Input VAT on purchases to fixed asset accounts |
| 15 | Input VAT on other purchases |
| 19 | Total input tax |
| 20 | VAT payable (refundable if negative) |

Boxes 5 to 12 and 16 to 18 (adjustments, change in use, bad debts and
others) are not worked out; add them when filing. Check the figures against
SARS's current form before filing. Return layouts are tables in
`crates/reports/src/vat.rs`; another country's return is a new table.
