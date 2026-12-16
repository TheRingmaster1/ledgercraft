# Accounting model

LedgerCraft keeps standard double-entry books. Each transaction produces
postings; a positive amount is a debit, a negative amount a credit, and the
postings of every transaction sum to zero.

| Form | Debit | Credit |
|------|-------|--------|
| Invoice | Accounts Receivable (total), name = customer | each line's income account |
| Sales Receipt | Deposit-to account (bank or Undeposited Funds), total | each line's income account; Sales Tax Payable |
| Receive Payment | Deposit-to account (bank or Undeposited Funds) | Accounts Receivable |
| Credit Memo | each line's income account; Sales Tax Payable | Accounts Receivable (total), name = customer |
| Refund | Accounts Receivable, name = customer | Bank or credit card |
| Make Deposit | Bank (total) | each line's account (often Undeposited Funds) |
| Enter Bill | each line's expense/asset account | Accounts Payable (total), name = vendor |
| Pay Bills | Accounts Payable | Bank or credit card |
| Vendor Credit | Accounts Payable (total), name = vendor | each line's expense/asset account (input VAT if VAT) |
| Write Check / Expense | each line's account | Bank or credit card (total) |
| Journal Entry | as entered | as entered (must balance; AR/AP lines need a name) |

## Balances

Assets and expenses are debit-normal; liabilities, equity and income are
credit-normal. Balances are shown in the account's normal sign, so a positive
bank balance is money you have and a positive Accounts Payable is money you owe.

## Open balances and payments

An invoice's open balance is its total less amounts applied to it by
non-voided payments and credit memos dated on or before the report date. A
payment cannot apply more than is open, and cannot apply more than its own
amount; any unapplied remainder stays on the customer's A/R as a credit.

A credit memo's credit left is its total less what it applies to invoices and
what refunds pay out of it. Applying a credit memo to an invoice moves no
money (both are already on Accounts Receivable); it only says which invoice
the credit settles. A refund must be applied in full to credit memos, and a
credit memo with a refund against it cannot be voided, or edited below what it
has applied and refunded, until the refund is voided.

Sales receipts and credit memos carry sales tax the same way invoices do:
receipts collect it, credit memos give it back, and both count on the Sales
Tax Liability report and in what Pay Sales Tax says is owed.

## Closing the books

A closing date locks the books through that date: no transaction dated on or
before it can be posted, edited (from or to a closed date) or voided, and no
bank line dated then can be added. With a closing date password, entering it
unlocks closed transactions until the company is closed; without one, the
closing date has to move. Changing the closing date of books with a password
needs the password too. Every change, undo and redo is kept in the audit
trail, which undo never removes.

## Voiding

Voiding keeps the transaction on file for the audit trail and removes all of
its postings. An invoice or bill with payments applied cannot be voided until
those payments are voided.

## Editing

A recorded transaction can be edited (`txn.update`; in the app, open it from
the Transactions page, a register or the Transaction List). The edit replaces
the transaction's date, number, memo and form contents in place and keeps its
id, so payments applied to an invoice or bill stay applied; every report reads
the new postings straight away. An edit is validated exactly like a new
transaction, with these extra rules:

* It stays the same type of transaction (an invoice stays an invoice).
* A void transaction cannot be edited.
* An invoice or bill cannot drop below the total that live payments apply to
  it, and cannot change customer or vendor while any payment is applied.
* When a payment is edited, its own earlier applications are left out of the
  open balances it is checked against, so it can apply the same amounts again.

Undo restores the transaction as it was. There is no change history in the
file yet; an audit trail report is planned (ROADMAP M2.7).

## Sales tax

An invoice that charges sales tax debits Accounts Receivable for the lines
plus tax, credits each line's income account, and credits the Sales Tax
Payable liability account once per tax component (state, county, city,
district), so the account holds what is owed to the agencies. Paying the
tax is a check (or bill) to the agency posted to Sales Tax Payable.

Each component's rate history is dated; an invoice uses the rates in force
on its date. The tax is worked out per component on the invoice's taxable
total (its taxable lines added up) and rounded to the cent once, half a cent
away from zero. What was charged is stored on the invoice (component, rate,
taxable amount and tax), and the ledger checks it adds up, so a later rate
change never alters a recorded invoice or the tax already owed.

## Bank feed import

Downloaded amounts are signed from the account holder's side: money into the
account is positive, money out negative. For a credit card that means a
charge is negative and a payment or refund positive; compared with the card
account's own sign (charges raise what is owed), the sign is flipped.

* Match: the line is an existing transaction whose amount in the account is
  the same, dated within 10 days; an equal check number is preferred, then
  the nearest date. Nothing is posted; the line is only remembered.
* Add: money out becomes a check (from the bank or card) to the category;
  money in becomes a deposit to a bank, or, for a card, a journal entry
  debiting the card and crediting the category. The category may be any
  account except Accounts Receivable or Payable.
* Every matched or added line's bank id (OFX FITID; for CSV without one, an id
  built from date, amount, payee and number) is kept, so the same line is
  never imported twice.

## Reconciliation

A reconciliation compares a bank or credit card account with its statement.
Amounts use the account's own sign: for a bank, money in is positive and
money out negative; for a credit card, charges are positive and payments
negative, so the ending balance is what the statement says you owe.

* The beginning balance is the previous reconciliation's ending balance
  (zero for the first).
* Cleared balance = beginning balance + the ticked items. A reconciliation is
  recorded only when it equals the statement's ending balance exactly.
* Ticked items must be live, touch the account, not be reconciled already, and
  be dated on or before the statement date, which cannot be earlier than the
  last reconciliation's.
* Reconciled transactions are protected: they cannot be voided, and an edit
  cannot change what they move the reconciled account by (other details,
  such as the memo, can change). Undo Last Reconciliation removes the most
  recent reconciliation of an account and frees its items.

## Balance Sheet equity

Income and expense from before the start of the current fiscal year are rolled
into Retained Earnings; activity since then is shown as Net Income.

## Cash vs. Accrual reporting

Transactions are always stored on the accrual basis, and statements default to
Accrual. When a report is run on Cash basis (`Basis: Cash` or `--basis cash`),
LedgerCraft builds a balanced cash-basis posting stream from the same recorded
transactions without altering the books:

* Unpaid invoices, bills, credit memos and vendor credits emit no postings on their
  document dates.
* Payments (`ReceivePayment`), bill payments (`PayBill`) and refunds (`Refund`)
  recognize income, expenses and taxes on the payment or refund date, allocated
  proportionally across the paid document's non-A/R, non-A/P lines using exact
  cumulative integer largest-remainder rounding (with applied vendor credits
  netting down a bill's recognized expense on payment).
* Any unapplied customer or vendor payment remains on Accounts Receivable or
  Accounts Payable until applied, and non-invoice/bill transactions (checks,
  sales receipts, deposits, journal entries) post normally.

## Statement of Cash Flows

The Statement of Cash Flows uses the indirect method on Accrual books to reconcile
Net Income to the net change in `Bank` cash accounts over the selected period:

* **Operating Activities**: starts from Net Income and adds back or subtracts net
  changes in Accounts Receivable, Other Current Assets (including Undeposited Funds),
  Accounts Payable, Credit Cards and Other Current Liabilities.
* **Investing Activities**: net cash impact of Fixed Assets and Other Assets.
* **Financing Activities**: net cash impact of Long Term Liabilities and Equity accounts.
* **Ending Cash**: equals `Cash at beginning of period + Net cash increase for period`
  and matches the sum of all `Bank` balances as of the period end date.

## Vendor credits

A vendor credit (`VendorCredit`) is the Accounts Payable counterpart of a customer
credit memo: it debits Accounts Payable (with the vendor name), credits each line's
expense or asset account (net of VAT), and reverses input VAT if the company uses
VAT. Credits can be applied to the vendor's open bills on entry (`applied`), which
lowers those bills' open balances and A/P Aging immediately; any unapplied
credit stays on the vendor's Accounts Payable balance and is listed on A/P Aging.
A vendor credit cannot apply more than a bill's remaining open balance or more
than its own total.

## Estimates and purchase orders

Customer **Estimates** and vendor **Purchase Orders** are non-posting planning
documents: saving, editing or changing their status (`Open`, `Accepted`, `Declined`,
`Closed`) creates zero journal postings and has no effect on financial reports,
open balances or VAT returns.

When ready, converting an estimate (`estimate.convertToInvoice`) or purchase order
(`po.convertToBill`) creates a posted Invoice or Bill dated on the conversion
date (subject to closing-date protection), links the source order via
`converted_to`, and advances its status to `Invoiced` or `Billed`. Voiding the
resulting invoice or bill allows the order to be reopened or converted again.

