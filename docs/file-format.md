# The `.lcbooks` company file

A company file is UTF-8 JSON:

```json
{
  "format": "ledgercraft",
  "version": 1,
  "company": {
    "info": { "name": "Pine Ridge Woodworks", "fiscal_year_start_month": 1, "currency": "USD" },
    "accounts": [ { "id": 1, "number": "1000", "name": "Checking", "kind": "bank", "active": true } ],
    "customers": [ { "id": 34, "contact": { "name": "Dana Lin", "terms_days": 0 }, "active": true } ],
    "vendors": [],
    "items": [],
    "transactions": [
      {
        "id": 50, "date": "2026-01-12", "number": "1001", "memo": "", "voided": false,
        "body": {
          "type": "invoice", "customer": 34, "due_date": "2026-02-11", "ar_account": 3,
          "lines": [ { "item": null, "description": "Table", "qty": 1000, "rate": 240000, "account": 16 } ]
        }
      }
    ],
    "reconciliations": [
      { "account": 1, "statement_date": "2026-01-31", "beginning_balance": 0,
        "ending_balance": 240000, "cleared": [50] }
    ],
    "next_id": 60
  }
}
```

* Amounts (`rate`, `amount`, `debit`, `credit`) are integers in **cents**.
* Quantities (`qty`) are integers in **thousandths** (`1000` = 1).
* Dates are `YYYY-MM-DD`.
* Daily backups are byte-for-byte copies of the file, in a `LedgerCraft
  Backups` folder beside it, named `<company file name> YYYY-MM-DD.lcbooks`.
* An account's `parent` is the account it is a sub-account of (same type);
  left out for a top-level account.
* `recurring` lists recurring transactions: id, `name`, `frequency`
  (`daily`, `weekly`, `monthly`, `quarterly` or `yearly`), `every` (every N
  of those), `start` (the first occurrence), `done` (occurrences entered or
  skipped; the next is counted from `start`), `end` (optional), `mode`
  (`remind` or `automatic`), `active`, and `template`: the transaction's
  `date`, `memo`, `body` and `class`. Left out when there are none.
* `vat`, when the company charges VAT or GST instead of sales tax: `label`
  ("VAT" or "GST"), `number`, `account` (the VAT control account),
  `inclusive` (new forms' default), `period_months`, `period_end_month` and
  `return_form` (`vat201`, `uk_vat100`, `au_bas`, `nz_gst101` or `summary`).
  `vat_codes`: id, `name`, `kind` (`standard`, `zero_rated`,
  `zero_rated_export`, `exempt`, `no_vat`), `rates` (each `{from, rate}`) and
  `active`. `vat_adjustments` (left out when empty): manual return-box
  adjustments `{id, date, box_id, amount, memo}`.
* An invoice, sales receipt, credit memo, bill or check's `vat` is the VAT
  worked out when it was recorded: `account`, `inclusive` (the line amounts
  include VAT) and `lines`, one per document line in order, each `{code,
  name, kind, rate, vat}`. A line's amount without VAT is its amount less
  its `vat` when inclusive. A contact's `vat_number` is printed on tax
  invoices; a contact or item's `vat_default` (`company`, `no_vat`, or
  `{code: id}`, left out when `company`) sets the default VAT code on new
  document lines. `info.own_currency` shows the company in `info.currency`.
* `classes` are the transaction classes (departments, locations, lines of
  business): id, `name` and `active`. A transaction's `class` is the id of
  the class it belongs to. Both are left out when there are none, so older
  files open unchanged.
* `budgets` holds monthly account targets, keyed by calendar `year`, with
  `lines` of `{account, months}` (twelve amounts in cents in the account's
  natural sign, January first). Left out when empty, so older files open
  unchanged.
* `closing`, when the books are closed: `date` (transactions dated then or
  before are locked) and, if set, `password`: a one-way Argon2id check value
  (`argon2id$memory$passes$lanes$salt$hash`), never the password itself.
* `audit` is the audit trail, oldest first: `at` (`YYYY-MM-DD HH:MM UTC`),
  `action` and `detail` for every change, undo and redo.
* A customer's `contact.ship_to` and an invoice's `ship_to` are an address
  goods go to when not the customer's own; both are left out when empty.
* `info.print` is how printed documents look: `template` (`classic`,
  `modern` or `simple`) and, if one was chosen, `logo`: the PNG or JPEG file
  as base64 text (1 MB at most). Older files without it print the classic
  look with no logo.
* Ids are unique across the whole file.
* `tax_components` are the sales taxes: id, `name`, `agency`, `code` (a
  state rate file's jurisdiction code, when imported), `rates` (each
  `{from, rate}`, oldest first; a rate is a percentage string such as
  `"7.125"`) and `active`. `tax_groups` are the taxes charged together at a
  location: id, `name`, `components` (ids) and `active`. A customer's `tax`
  holds their `group`, `exempt` and `exemption` note; an item spec's
  `taxable` and an invoice line's `taxable` default to true. An invoice's
  `tax`, when it charges tax, stores what was charged: `group`, the
  liability `account`, and `lines` of `{component, name, rate, taxable,
  amount}`. `tax_rates_checked` is the date the rates were last checked or
  changed (for the quarterly reminder). All are absent in older files.
* `feed_links` records downloaded bank lines already imported (account, the
  bank's id, and the transaction it became or matched); `bank_rules` holds the
  import rules (payee text and category). Both are absent in older files.
* `reconciliations` lists completed bank and credit card reconciliations,
  oldest first, with the transactions each one cleared. Files written before
  reconciliation existed have no such field and open with none; adding it did
  not change the version.
* A `vendor_credit` transaction body stores `vendor`, `ap_account`, account
  `lines`, bill `applied` entries (`{txn, amount}`), and optional `vat`.
* `estimates` and `purchase_orders` (left out when empty, so older files open
  unchanged) store non-posting customer quotes and vendor purchase orders with
  `id` (`EstimateId` / `PurchaseOrderId`), `date`, `expiration_date` /
  `expected_date`, `number`, `customer` / `vendor`, optional `ship_to`, `lines`
  (`SalesLine` or `PoLine` `{item, account, description, qty, rate}`), optional
  `tax` / `vat`, `memo`, `class`, `status`, and `converted_to` (`TxnId` once
  converted).
* `version` increases only on incompatible changes; LedgerCraft refuses files
  from a newer version rather than misreading them.
* Saves are atomic: the file is written to `NAME.lcbooks.tmp`, flushed, then
  renamed over the original.

## Password-protected files (version 2)

A company with a password is saved as:

```json
{
  "format": "ledgercraft",
  "version": 2,
  "encryption": {
    "cipher": "xchacha20poly1305",
    "kdf": "argon2id",
    "params": { "memory_kib": 65536, "iterations": 3, "parallelism": 1 },
    "salt": "<16 bytes, base64>",
    "nonce": "<24 bytes, base64>"
  },
  "ciphertext": "<base64>"
}
```

* The key is 32 bytes from **Argon2id** (version 0x13) of the UTF-8 password
  with the salt and the stored parameters.
* The ciphertext is **XChaCha20-Poly1305** of the complete version 1 file
  text (the plain JSON above), with this associated data binding the header:
  `ledgercraft:2:<cipher>:<kdf>:<memory_kib>:<iterations>:<parallelism>:<salt>`.
* New files use 64 MiB, 3 passes and 1 lane (RFC 9106's second recommended
  setting). Files saved before 0.2.2 used 19 MiB and 2 passes; they still
  open, and are saved with the current settings (and a new salt) from then
  on.
* A fresh random nonce is used for every save; the salt changes when the
  password or the settings do.
* Readers must refuse parameters outside memory 8 KiB to 1 GiB, iterations
  1 to 16 and parallelism 1 to 16, so a damaged or hostile file cannot make
  them hang.
* Only the encrypted form is ever written to disk, including the temporary
  file used for atomic saves. There is no password recovery.

### What a password does not hide

* **The file name.** "Smith Divorce Settlement.lcbooks" tells anyone who
  can see the folder something, encrypted or not. Create a Company offers a
  neutral name (`Books.lcbooks`), and Save As suggests the current file name
  rather than the company name.
* **The backup folder and its file names**, which follow the file name.
* **That it is a LedgerCraft file**, its size, and when it was saved.
* **The recent companies list** (`state.json` in the per-user settings
  folder) holds the paths of recently opened files, in plain text.
* **The open books in memory.** While a company is open, and while it is
  locked after inactivity (Preferences > Security), its books are decrypted
  in the app's memory. Close the company to clear them; the key is wiped
  when it closes.

### Upgrading a version 1 file

Version 1 files keep opening. Setting a password (File > Password…, the offer
shown when an unprotected file is opened, or `ledgercraft-cli protect`)
rewrites the same file as version 2 straight away. The books inside are
unchanged: the encrypted payload is the version 1 JSON.

Note that on most drives, especially SSDs, the old unencrypted bytes may
remain in free space until overwritten. For data that must not be recovered,
also delete older plain copies and backups, and rely on full-disk encryption
(BitLocker on Windows) for the free space.
