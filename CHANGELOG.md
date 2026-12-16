# Changelog

All notable changes to LedgerCraft are listed here. Versions follow
`0.MINOR.PATCH` until 1.0: each release the maintainer calls is the next
minor version (0.1, 0.2, 0.3, …); point releases (0.2.1) ship finished work
or urgent fixes in between, when the maintainer calls one. See
docs/releasing.md.

## [Unreleased]

## [0.4.0] - 2026-12-16

### Added (Estimates, Purchase Orders & Vendor Credits)
- **Estimates -> Invoices**: non-posting customer quotes (`estimate.create`,
  `estimate.update`, `estimate.setStatus`, `estimate.delete`,
  `estimate.convertToInvoice`) with `Open`/`Accepted`/`Declined`/`Invoiced`/`Closed`
  workflow, sales tax and VAT support, PDF export (`PDF` button and
  `ledgercraft-cli estimate-pdf`), one-click conversion into a live Invoice,
  and sample company estimates (`1001`, `1002`).
- **Purchase Orders -> Bills**: non-posting vendor orders (`po.create`,
  `po.update`, `po.setStatus`, `po.delete`, `po.convertToBill`) with
  `Open`/`Billed`/`Closed` lifecycle, VAT support, PDF export (`PDF` button and
  `ledgercraft-cli po-pdf`), one-click conversion into a posted Bill, and sample
  purchase orders (`1001`, `1002`).
- **Vendor Credits** (`TxnBody::VendorCredit`, `Enter Vendor Credit` form): debits
  Accounts Payable and credits expense/asset accounts net of input VAT, applies
  to open vendor bills, updates A/P Aging, VAT returns and Cash-basis reporting,
  and integrates into vendor quick actions, Home flowcards, list merging, and
  the in-app tutorial.

### Added (VAT and GST)
- Default VAT/GST code per customer, vendor and product/service item (including
  an explicit **No VAT** default for unregistered suppliers or disbursements),
  editable inline in the Customers, Vendors and Products & Services lists and
  in their edit forms. Sales lines follow customer → item → company default;
  bills and checks follow payee → company default, while preserving manual
  overrides on individual lines. Commands `customer.setVatDefault`,
  `vendor.setVatDefault` and `item.setVatDefault`.
- Country VAT/GST return layouts: **United Kingdom (VAT100)**, **Australia
  (BAS)** and **New Zealand (GST101A)** alongside South Africa's VAT201 and the
  plain Summary, wired to their country presets and the Return picker on the
  VAT page.
- **Return adjustments** on the VAT page (`vat.addAdjustment`,
  `vat.removeAdjustment`, protected by closing date and recorded in the audit
  trail) and complete **VAT201 boxes 5–12 and 16–18** (with automatic box 6
  60% calculation, box 8 total, and boxes 9 & 11 output tax at the active
  standard rate), plus adjustments for UK VAT100, AU BAS and NZ GST101A.
- **Pay VAT / Record refund** section on the VAT page showing the VAT control
  balance and last period's net, with quick-fill buttons to record a check to
  or refund deposit from the VAT control account.

### Added (Importing & UI)
- **File > Import Transactions…** and `ledgercraft-cli import-txns` (`import.transactions`
  command) for bringing past transactions in from **IIF** (`!TRNS`/`!SPL`/`!ENDTRNS`)
  and **CSV** files (multi-line journal exports with `Date, Account, Debit, Credit`
  or signed `Amount`, and two-account CSVs with `Date, Account, Category/Offset
  Account, Amount`). Maps `INVOICE`, `BILL`, `CHECK`/`CREDIT CARD` and `DEPOSIT`
  to native forms and complex/general entries to balanced journal entries,
  matches colon-delimited sub-account paths, skips duplicates against existing
  transactions, respects the closing date, and supports full single-step Undo.
- Redesigned **Preferences > Appearance** theme picker with a balanced,
  edge-aligned grid (3 × 2 in standard mode, 2 × 2 Light over 2 × 1 Dark when
  matching the system), unified clickable preview cards, palette swatches and
  selection checkmarks.

### Added (Reports & Budgets)
- **Profit & Loss by Month** (`pl-by-month`) and **Profit & Loss by Customer**
  (`pl-by-customer`) multi-column reports in the UI, CLI, CSV export and
  formatted Excel workbooks (showing each customer with P&L activity, `"No
  Customer"`, and `"Total"` matching plain Profit & Loss).
- Monthly **Budgets** editor (**Lists > Budgets** and commands `budget.set`,
  `budget.setAccount`, `budget.clear`), with fiscal-year periods, copy-across
  rows, fill from prior year's actuals or saved budget, account merge support,
  audit trail entries and full Undo/Redo.
- **Budget vs. Actual** (`budget-vs-actual`) report comparing Actual, Budget,
  Over Budget variance and exact `% of Budget` across all P&L accounts and
  sub-account rollups, with Excel percentage formatting.
- **Cash vs. Accrual reporting** (`Basis: Accrual | Cash` on Reports and
  `--basis accrual|cash` in `ledgercraft-cli`) for Profit & Loss (all variants),
  Budget vs. Actual, Balance Sheet and Trial Balance, deferring invoices, bills
  and credit memos until settled by payments or refunds with exact cumulative
  largest-remainder allocation.
- **Statement of Cash Flows** (`Reports > Statement of Cash Flows`, CLI
  `cash-flow`) using the indirect method across Operating, Investing and
  Financing activities, reconciling Net Income to ending Bank balances.
- **Previous Period & Previous Year comparisons** (`Compare` picker on Profit &
  Loss, Balance Sheet and Statement of Cash Flows; `--compare prev-period|prev-year`
  in `ledgercraft-cli`) with calendar-month alignment, dollar `Change`, exact
  `% Change`, negative percentage coloring in UI and red formatting in `.xlsx`.

## [0.3.0] - 2026-12-07

### Added (VAT and GST)
- A company outside the United States can charge VAT or GST instead of US
  sales tax. It is offered only there: at the top of Lists > Sales Tax when
  the company's address is abroad (Create a Company now asks for the
  country), at the foot when only some customers or vendors are, and never
  to a US company dealing only with the US. "Charge VAT or GST instead" sets
  it up for South Africa (VAT 15%,
  VAT201), the United Kingdom, Australia, New Zealand or another country.
  It creates a VAT Control account and VAT codes (standard, zero-rated,
  zero-rated export, exempt), and can show the company's amounts in its
  own currency (rand, pounds…) whatever Preferences says.
- Invoices, sales receipts, credit memos, bills and checks get a VAT column:
  each line chooses a code (or No VAT). "Amounts include VAT" works the VAT
  out of amounts typed in full; otherwise it is added on top. Output VAT is
  credited and input VAT debited to the control account. Documents keep the
  VAT they were recorded with; codes take dated rate changes. Recurring
  transactions work their VAT out again at the new date's rates.
- Reports > VAT Return for any period: South Africa's VAT201 boxes 1–4A, 13,
  14, 15, 19 and 20, or a summary for anywhere. The VAT page opens this or
  last period's return.
- VAT invoices print as "Tax Invoice" (and "Credit Note"), with the
  company's VAT number, the customer's VAT number, the subtotal excluding
  VAT and the VAT at each rate. Customers and vendors have a VAT/GST number
  (also read from imported lists).
- Commands `vat.enable`, `vat.disable`, `vat.update`, `vat.createCode`,
  `vat.renameCode`, `vat.addRate`, `vat.setCodeActive`,
  `company.setCurrency`; `txn.post` takes `vat` on those documents. CLI
  report `vat-return`.

### Added (themes)
- Colour themes, chosen in Help > Preferences > Appearance (a new page)
  from a gallery of live previews: Harbor (the classic look, still the
  default), Sandstone, Meadow and High Contrast (light), Night and Midnight
  (dark). "Match the system's light or dark mode" picks one theme for each
  and switches as Windows or Linux does. Every theme is tested to keep text,
  hints, amounts, links and the side bar at WCAG contrast (4.5:1, 3:1 for
  headings). Printed documents are unchanged.
- Row Shading moved from General to Appearance, and follows the theme (on
  dark themes, shaded rows are lifted from the page). Text's Darkness is now
  Contrast, and works on dark themes too.

### Added (moving your books over)
- File > Import Lists… adds accounts, customers, vendors and products and
  services from IIF or CSV files to an open company, as one change Edit >
  Undo takes back. Names already in the company are skipped and listed in
  Import Results. Command `import.lists`.
- File > Opening Balances… records where the books stood on a date: bank,
  card, loan and other balance sheet accounts in one journal entry, an
  opening invoice for each customer and an opening bill for each vendor (so
  Receive Payments and Pay Bills settle them), all balanced against a new
  Opening Balance Equity account. Typed in, or filled from a CSV file with
  Name and Balance columns. Follows the closing date. Command
  `company.openingBalances`.

### Security
- Stronger password protection: new and re-saved company files derive their
  key with Argon2id at 64 MiB and 3 passes (was 19 MiB and 2). Older files
  still open and take the new settings the next time they are saved; closing
  date passwords set from now on use them too.
- A password-protected company locks after a while without use: the books
  are hidden until its password is typed again, and unsaved changes are
  kept. 15 minutes by default; Preferences > Security (new) sets 5 minutes to
  an hour, or never. File > Lock Now locks it straight away.
- File names are not encrypted, and the app now says so: Create a Company
  can save as `Books.lcbooks` instead of the company's name, Save As
  suggests the current file name rather than the company name, and
  docs/file-format.md lists what a password does not hide.

### Added
- Merging duplicates (M2.8): customers, vendors, items and accounts have
  Merge into in their Edit panels. Everything of the one merged moves to the
  one kept (transactions, lines, payments; for accounts also items, bank
  rules and downloads), then it is removed; Edit > Undo puts it back.
  Accounts merge only into the same type, and a reconciled account cannot be
  merged away. Merges that would change closed transactions follow the
  closing date. Commands `customer.merge`, `vendor.merge`, `item.merge`,
  `account.merge`.
- Sub-accounts (M2.8): accounts can be a sub-account of another of the same
  type (Subaccount of, when adding or editing). The chart lists them
  indented, pickers show `Utilities:Electric`, the Profit & Loss and Balance
  Sheet show each parent with its sub-accounts and a total, and the Trial
  Balance uses full names. `account.create` and `account.update` take
  `parent`.
- Recurring transactions: Make Recurring… on an invoice, sales receipt,
  bill, check, deposit or journal entry saves it with a schedule (every N days,
  weeks, months, quarters or years, from a next date to an optional end
  date). Reminders are listed on Home and in Recurring Transactions (Lists
  menu, the top of the Transactions page, or the Banking card on Home),
  where Enter… opens the next one in its form to check and save, and Skip
  moves past it; automatic ones are entered when the company is opened on or
  after their date, catching up any missed (one Undo takes them back).
  Due dates keep their terms and sales tax is worked out at the new date's
  rates; monthly ones on the 31st land on the last day of shorter months.
  Nothing is entered into closed books. Merges move recurring transactions
  too. Commands `recurring.create`, `recurring.update`, `recurring.delete`,
  `recurring.setActive`, `recurring.skip`, `recurring.enter`,
  `recurring.enterDue`.
- The sample company has recurring transactions: shop rent (automatic), the
  loan payment (a reminder, October's due) and quarterly depreciation.
- Classes (M2.8): Lists > Classes adds departments, locations or lines of
  business (rename, make inactive). Every transaction form shows a Class box
  once a class exists, and Reports > Profit & Loss by Class (CLI
  `pl-by-class`) shows a column per class used in the period, then
  Unclassified and Total. Commands `class.create`, `class.update`,
  `class.setActive`; `txn.post` and `txn.update` take `class`.
- Merging accounts whose balances run opposite ways (an account and its
  contra account, such as Equipment and Accumulated Depreciation) shows a
  warning and needs "I understand, merge anyway" ticked before Merge is
  enabled.
- The sample company has classes: Shop, Craft fairs and an inactive Online.
- Accounts can be edited: Edit in the Chart of Accounts changes the number,
  name, description and parent, and merges.
- The sample company has a duplicate customer, Maple St. Cafe, to practise
  merging, and Accumulated Depreciation as a sub-account of Equipment.
- Daily backups (M2.9). Before the first save of each day, the company file
  as it was is copied into a `LedgerCraft Backups` folder beside it (still
  encrypted if protected); the last 10 are kept, set in Preferences > Files
  (1 to 60 days, or off). File > Open a Backup… opens one as an unsaved copy,
  to look through or Save As over the company file; the backup itself is
  never changed. A backup that cannot be made is reported and never stops
  the save.
- File dialogs remember their folders (M2.9): opening and saving company
  files, exports, PDFs, bank downloads, list imports, tax files, logos and
  backups each start where that kind of file was last chosen (kept in
  state.json). Save As starts in the open company's folder.
- On Linux, when no file dialog can be shown (no xdg-desktop-portal with a
  file chooser), the status bar says what to install instead of nothing
  happening.
- Installers (M1.5.5): releases now include a Windows installer
  (`LedgerCraft-<version>-x64.msi`: Program Files, Start menu, `.lcbooks`
  file type, `ledgercraft-cli` on the PATH, upgrades in place, uninstalls
  from Settings > Apps) and a Linux AppImage (one file that runs on most
  distributions; `cli` runs the command line tool), beside the zip and
  tarball. The Release workflow can be run by hand (Actions > Release > Run
  workflow) to build the packages without releasing, to try them first.

### Fixed
- Resizing the app window no longer resizes the Tutorial's window too
  (issue #9). The Tutorial opens at a share of the app window's size, then
  the two are resized separately.

## [0.2.1] - 2026-10-23

### Added
- Closing the books and an audit trail (M2.7). File > Closing Date… locks
  the books through a date: nothing dated then or before can be added,
  changed or voided (nor a bank line dated then imported). An optional
  closing date password (stored as an Argon2id check, never the password)
  unlocks closed transactions for the session when entered; without one, the
  date has to move. Every change, undo and redo goes into the company file's
  audit trail, with when and what (date, number, name, amount; edits say
  what they were), and Reports > Audit Trail lists it for a period. New
  `company.setClosing` command; `ledgercraft-cli report FILE audit`.
- Ship-to addresses. A customer can have a Ship to address (under their
  address); their new invoices start with it, the invoice form shows it
  (with a button to ship to the bill-to address instead), and it prints as
  SHIP TO beside BILL TO.
- Sales by State report: sales, taxable sales and tax by the state sold
  into (where it shipped, else the customer's address; walk-in sales count
  where the company is). `ledgercraft-cli report FILE sales-by-state`.
- The sample company is closed through February, ships Summit Ridge
  Academy's furniture to its west campus and Harbor Design Studio's to its
  showroom in Boise, Idaho.
- PDF templates and a logo (finishing M2.5). File > Company Information…
  has a Printed documents section: choose Classic (coloured headings and
  column bands, as before), Modern (lighter: coloured headings over thin
  rules) or Simple (black and white, for printing), and a PNG or JPEG logo
  printed at the top left. Both apply to invoices, sales receipts, credit
  memos and statements, and are kept in the company file (the logo as
  base64; see docs/file-format.md). The PDF writer now places images: JPEGs
  go in as they are, PNGs (any colour type, transparency kept) are decoded
  with `miniz_oxide`, already part of the build. The sample company has a
  logo. The `company.setInfo` command takes an optional `print` object.
- Company Information shows a preview of the chosen logo on a small white
  card, as it sits on paper (scaled to fit, never enlarged). It is decoded
  with the `image` crate, already in the build through eframe, with JPEG
  support added.
- Sales receipts, credit memos and refunds (M2.6). Customers > Enter Sales
  Receipt records a sale paid on the spot (customer optional, deposited to a
  bank or Undeposited Funds). Create Credit Memo credits a customer for a
  return or allowance, taking back the sale and its sales tax; the credit can
  pay down their open invoices or be kept. Refund a Credit pays credit back
  from a bank or credit card account. All three are on the Customers menu, the
  side bar and Home, edit like other transactions, and receipts and credit
  memos save as PDFs (SALES RECEIPT / CREDIT MEMO). Credit left shows on
  statements and as a negative in A/R Aging; the Sales Tax Liability report
  and Pay Sales Tax count receipts and subtract credits. A tutorial lesson
  covers them, and the sample company has a craft fair's sales, a credit
  applied to an invoice, a refunded return and an unused credit.
- The sample company now runs January to October 2026 and uses every
  feature: full contact details, sales tax in three cities with a dated rate
  change, an exempt reseller, a quarterly tax payment with the next one still
  owed, invoices open in every aging column (and part-paid ones), bills paid
  in parts and one overdue, a financed machine with loan payments,
  depreciation, an owner's draw, savings with interest, a payment waiting in
  Undeposited Funds, reconciled card and savings accounts (Checking is left
  for the Reconcile lesson), bank rules, a voided check and invoice, and
  inactive customers, vendors and items. The first quarter is unchanged, so
  the bank download in docs/samples still matches. A test checks that every
  feature stays in it.
- Customer statements as PDFs: Statement beside each customer, or Customers >
  Create Statement…, picks a period and saves what they owed at its start,
  every invoice and payment with a running balance, the amount due and an
  aging summary (current, 1-30, 31-60, 61-90, over 90 days). Also
  `ledgercraft-cli statement-pdf FILE CUSTOMER [--from] [--to] [--out]`.
- The tutorial opens in a window of its own, so it can sit beside the app or
  on a second screen while the lessons are followed in the sample company.
  It stays on top while open, so Try it (which hands the app the keyboard)
  never hides the lesson.
- Edit customers, vendors and items: Edit beside each one opens its fields
  (now with address line 2, country and notes) with Save Changes, Cancel and
  Make inactive / Make active. Inactive ones are left off the forms but keep
  their history; Show inactive lists them. New engine commands
  `item.update`, `item.setActive`, `customer.setActive` and
  `vendor.setActive`.
- docs/sales-tax.md: which states rate import supports (the 24 Streamlined
  Sales Tax states, until a comparable free source for the others is
  published), getting and unzipping the files, sourcing, the quarterly
  reminder, and responsibility. README, ROADMAP, the tutorial and the import
  window say the same.
- Find a customer's tax group from their address: Customers > Sales tax >
  Find from address (ZIP+4)… looks up the customer's location in the
  Streamlined Sales Tax files last imported for their state (remembered on
  this computer, by state), and imports and assigns its group in one step
  (`tax.import` takes an optional `customer`). With no files for the state,
  or only a 5-digit ZIP, the import window opens filled in as far as it can.
- Sales tax, part 3: the Sales Tax Liability report (Reports, and
  `ledgercraft-cli report FILE sales-tax`): total, non-taxable and taxable
  sales; tax charged by location (tax group) with its combined rate, and by
  agency with each tax's rate; and Sales Tax Payable: charged and paid in the
  period and owed at its end. Pay sales tax on Lists > Sales Tax shows what
  each agency is owed (tax charged, less payments recorded there) and
  records a payment: a check to Sales Tax Payable naming the agency. Taxes
  can be renamed (Edit), and the empty line at the end of an invoice no
  longer shows a Tax box.
- Sales tax, part 1 (the books): sales tax components with dated rate
  histories and tax groups; customers' tax group and exemption; taxable
  items and invoice lines; invoices store the tax they charge (rate, taxable
  amount and tax per component) and post it to Sales Tax Payable, which is
  made when the first tax is added. Engine commands `tax.create`,
  `tax.update`, `tax.setRate`, `tax.removeRate`, `tax.setActive`,
  `taxGroup.create`, `taxGroup.update`, `taxGroup.setActive`,
  `customer.setTax` and `item.setTaxable`. The screens, the invoice form, PDF
  and liability report follow.
- Rate review reminder (the rule; the popup comes with the screens): states
  in the Streamlined Sales Tax agreement change rates only at the start of a
  calendar quarter and publish them by the first of the month before, so once
  March, June, September or December 1 has passed since the rates were last
  checked, a review is due. Adding a tax or a rate counts as checking;
  `tax.markChecked` records a check.
- Sales tax rates from the Streamlined Sales Tax files (the free quarterly
  rate and boundary files the 24 SST states publish): a ZIP+4 gives its
  state, county, city and district taxes with their full dated rate history
  (a gap in a history is a 0% rate); a bare ZIP lists the locations within
  it. Importing adds the taxes and a group, or brings existing ones up to
  date (matched by jurisdiction code), and counts as checking the rates.
  `ledgercraft-cli tax-import FILE --rates CSV --boundary CSV --zip ZIP+4`
  and the `tax.import` command.
- Sales tax, part 2 (the screens): Lists > Sales Tax lists the taxes (with
  each one's dated rates to change) and the tax groups, and imports rates
  from state files in a window that reads the large boundary file in the
  background and, for a bare ZIP, offers each location in it. Customers have
  a Sales tax column (a group, or Exempt with a certificate number);
  Products and Services a Taxable column. Invoices choose a tax group
  (starting with the customer's), mark each line taxed or not, and show the
  subtotal, each tax and the total; the PDF prints them, and "Sales tax
  exempt" for exempt customers. When the rates for an edited invoice's date
  have changed since it was recorded, the form says so. The quarterly
  reminder pops up when a company is opened: Review Rates, Rates Are Up to
  Date, or Remind Me Later. A new tutorial lesson, "Charging sales tax".
  Checked against Utah's October 2026 files: for all 350 Utah locations the
  imported rates add up to the combined rate in Utah's published list.
- PDF invoices. Save as PDF… on the invoice form records the invoice (or the
  changes to it) and saves it as a PDF to email or print; recorded invoices
  also have a PDF button in Transactions, and `ledgercraft-cli invoice-pdf
  FILE NUMBER [--out PDF]` does the same from the command line. The page
  shows the company's name and contact details, Bill To, each line (item
  name above its description), payments applied and the balance due, the
  memo as a note, VOID on voided invoices and "Paid in full" on paid ones;
  long invoices continue onto numbered pages. Written by LedgerCraft's own
  small PDF writer (no new dependency), using the standard Helvetica fonts
  every PDF reader has.
- File > Company Information… changes the company's name, legal name,
  address, phone and email after the company is created (new engine command
  `company.setInfo`, undoable like any change).
- Bank feed import (Banking > Import Bank Transactions). Read a download from
  the bank or card website: OFX (SGML and XML), QFX, QBO or CSV (columns found
  by name: Date, Description/Payee, Amount or Debit/Credit, Check number).
  Each line is matched to a transaction already recorded (same amount within
  10 days, an equal check number first), added as a new transaction in a
  chosen category (a deposit, a check or card charge, or a card payment), or
  skipped. One Import brings everything in and one Undo takes it out. Lines
  imported before (by the bank's id) are never imported twice. Remember
  creates a rule (payee text to category), listed with Delete. Afterwards,
  Reconcile with This Statement opens Reconcile with the download's date and
  ending balance. New engine commands `bank.import` and `bank.removeRule`; a
  sample download is in docs/samples; a new tutorial lesson explains it.
  Undoing (or redoing) an import puts the page back in step: the download's
  lines show again, ready to import.
- Bank and credit card reconciliation (Banking > Reconcile, the side bar, or
  the Reconcile link on a bank or credit card register). Enter the statement
  date and ending balance, tick the items on the statement in two lists
  (money in, money out; Mark All / Unmark All), and Reconcile Now becomes
  available when the Difference is $0.00. A reconciliation report (beginning
  balance, cleared items, cleared balance, items still uncleared) opens in
  its own window afterwards, with Export to Excel and Export CSV; earlier ones
  reopen in the same window from Previous reconciliations. A line under the
  summary says what to do next at each step (enter the statement's ending
  balance, tick the items on the statement, then Reconcile Now).
  Registers show R beside reconciled items. A reconciled transaction cannot be
  voided or have its amount in that account changed until Undo Last
  Reconciliation. New engine commands `account.reconcile` and
  `account.undoReconciliation`; company files keep their reconciliations
  (older files open with none). A new tutorial lesson explains it.
- Help > Preferences > Text > Hinting: sharpen letters (on, the default) or
  turn it off for smoother, more print-like text.
- Edit recorded transactions. Open an invoice, payment, bill, bill payment,
  check, deposit or journal entry from the Transactions page (Edit, or
  double-click the row), an account register or the Transaction List report
  (click the date, or double-click the row). It opens in its form titled
  "Edit …"; Save Changes replaces it in place and returns to where it was
  opened from, Cancel leaves it unchanged, and Edit > Undo puts the original
  back. The transaction keeps its id, so payments stay applied. Edits are
  checked like new entries, an invoice or bill cannot drop below what has
  been paid on it or change customer or vendor while payments are applied,
  the type cannot change, and void transactions cannot be edited. The CLI and
  agents get the same as the `txn.update` command.
- Recent companies: the start page lists the company files opened last
  (click to open, right-click to remove one), and File > Open Previous
  Company lists them too. A file that has been moved or deleted is reported
  and dropped from the list.
- LedgerCraft reopens the company that was open last when it starts (asking
  for its password if it has one). Help > Preferences > Open The Last Company
  At Startup turns this off.
- The window size, maximized state and side bar are remembered between
  launches.
- Show / Hide button beside the password boxes (Create a Company, File >
  Password… and the password prompt when opening a protected company), to
  check what was typed. Every window opens with passwords hidden.
- The Confirm password box says "Doesn't match" (red) or "Matches" (green)
  to its right as you type, in Create a Company and File > Password….
- Password strength meter on every new password (Create a Company and File >
  Password…), using zxcvbn. Passwords that are easy to guess (common
  passwords, names, dates, keyboard runs, repeated characters, or the
  company's own name) are refused, with a passphrase tip.
- Double-clicking a .lcbooks file opens it in LedgerCraft. Windows: Help >
  Preferences > Files registers the file type for your account (no
  administrator rights needed). Linux: install.sh registers it, with the
  LedgerCraft icon on company files.
- Linux is tested and supported (x86_64; first run on Arch Linux with XFCE).
  CI now runs every gate on Linux as well as Windows, and releases include
  `ledgercraft-<version>-x86_64-unknown-linux-gnu.tar.gz` with an `install.sh`
  that adds LedgerCraft to the Applications menu with its icon for the
  current user.
- The window identifies itself as `ledgercraft` to Linux desktops, so the
  taskbar and dock match it to the menu entry and icon (including Wayland).

### Changed
- The side bar's hide and show buttons are a drawn icon (a little window
  with its side bar filled in, and a chevron pointing the way it will go)
  instead of plain < and > characters: larger in the side bar, smaller at
  the left end of the menu bar. Drawn, so it stays sharp at any scale.
- Home's workflow is tidier: big buttons only for the everyday steps, lined
  up in the same three columns in every section (Vendors, Customers,
  Banking), and the rest as small More: links (Sales Receipts, Credit Memos,
  Refunds, Statements; Chart of Accounts, Products & Services, Sales Tax,
  Journal Entry, Reports). Banking gains Import Transactions and Reconcile.
- Less duplicated navigation: each way in has one job. The menu bar lists
  everything (Make Deposit now only under Banking). The side bar lists places
  (Sales Tax added; Journal Entry moved out, as it is a form) and a short
  Create list of the everyday forms. Home shows the workflow, with Journal
  Entry as a link under Banking; its Company links, which repeated the side
  bar, are gone. Home's big buttons are all one width, so the columns line up.
- Flowcards: Home is now a card each for Customers, Vendors and Banking, each with a title, a line on what it is for and a small chart of
  the work, drawn with arrows (Create Invoices → Receive Payments → Record
  Deposits, with Sales Receipts feeding straight into the deposit; Credit
  Memos → Refunds; Enter Bills → Pay Bills; Import Transactions →
  Reconcile). Less common steps are smaller boxes; the Customers* and
  Vendors* titles open their lists (the asterisk points to a note saying so
  at the bottom of the card), and Banking links to Transactions. At A
  Glance is a card beside them, or below in a narrow window. Create
  Statement… is in the side bar's Create list.
- Home no longer opens with the workflow squeezed into half the page (its
  buttons wrapping until the window was resized): the workflow column is
  sized for its widest row from the first frame.
- Reports (Profit & Loss, Balance Sheet, Trial Balance and the rest, and
  account registers) center their table under the heading, and the scroll
  area fills the page, so the scroll bars run along its edges instead of
  beside a table squeezed to the left.
- Form lines fit the window: the Description box (Memo on journal entries)
  takes the room the other columns leave, so at the smallest window size
  the whole line, Amount included, is on screen, and in a large window the
  box is wider. The Item and line account boxes are a little narrower.
- Form headings (customer or vendor, date, number, due date, accounts) put
  their label-and-field pairs one to a row in a narrow window instead of
  running off the side, labels still lined up; two to a row as before when
  there is room.
- Scroll bars sit beside what they scroll instead of floating over it, so
  they no longer cover the right-hand column (such as Make inactive in the
  Chart of Accounts). The Chart of Accounts, Customers, Vendors and
  Transactions lists span the page, with the bar at its right edge.
- In Transactions, PDF comes after Void, so Edit and Void line up on every row.
- Nothing is left off screen in a small window. Every page scrolls sideways
  as well as down when it has to; toolbars, button rows and memo and total
  lines wrap onto the next line; Reconcile stacks its two lists when the
  window is narrow; and Import Bank Transactions keeps each line on one row,
  with narrower Action and Category boxes, moving the category under Add
  only when the window is too narrow for it.
- The user interface library is upgraded from egui/eframe 0.29 to 0.37. Text
  is now drawn with font hinting (letters fitted to the screen's pixels), so
  it is noticeably sharper in every font, and many egui fixes come with it.
  Building now needs Rust 1.95 or newer (was 1.88). Menus close when an item
  is chosen; Open Menus On Hover opens the hovered menu and closes it like
  any menu, by choosing an item or clicking elsewhere. The side bar can also
  be dragged open or shut.
- Help > Preferences is a fixed-size window with its pages listed on the left
  (General, Currency, Text, Files, styled like the side bar) and the chosen
  page's settings on the right, instead of one column that grew with every
  new setting. "Global" is now called General. Its contents fit the window
  exactly, so the title bar spans the whole window.
- Help > Preferences > Text: choose the font and the size (Standard, Larger,
  Largest) for the whole app, with a preview. Included with LedgerCraft:
  Classic (the egui font 0.2 used), Inter and Inter Light, the new default.
  Also offered when installed on the computer, read from where the system
  keeps them and never bundled: Segoe UI, Segoe UI Semilight, Segoe UI Light,
  Calibri, Calibri Light, Verdana, Tahoma and Arial on Windows; DejaVu Sans,
  Noto Sans, Liberation Sans, Ubuntu and Cantarell on Linux. A font that
  cannot be found or read falls back to Classic instead of stopping the app.
  Fonts with embedded bitmap or colour glyphs (such as Windows' Calibri) have
  those glyphs removed when loaded, so egui draws their outlines in the text
  colour: egui 0.37 drew the embedded glyphs in their own colour, so letters
  came out white or missing.
  Each font's name in the list is shown in that font. A Darkness slider
  (Darker to Softer, with Default) softens ordinary text from black towards
  dark grey, which makes heavy fonts such as Verdana, Tahoma and Arial look
  lighter; egui draws text without hinting, so this is the adjustment it
  offers. The default stays black. Inter is bundled under
  the SIL Open Font License; Help > Licenses has a new Inter Font tab with its
  licence.
- Tutorial brought up to date: opening and changing recorded transactions
  (Fixing mistakes, Working with accounts, Reports), status bar messages that
  clear themselves and the file name on the right (Getting around), and the
  Show / Hide and Matches / Doesn't match password helpers (Company files).
  docs/accounting.md explains editing and its rules.
- New passwords need at least 12 characters (was 8). Files protected with an
  older, shorter password still open; only new passwords are checked.
- README: requirements for Linux (Arch, Debian/Ubuntu and Fedora packages)
  and macOS (in testing), how to install a release, and an updated "What works
  today" table. ROADMAP updated for 0.2 and the new platforms, with a
  security hardening list.

### Fixed
- The app no longer stops at start-up on Windows with "wgpu-hal WGL Instance
  Thread has overflowed its stack": wgpu's OpenGL fallback is not started;
  LedgerCraft draws with DirectX 12, Vulkan or Metal (WGPU_BACKEND=gl still
  selects OpenGL where needed).
- Entry boxes are easy to see: white with a thin grey outline (the accent
  outline when focused), instead of near-white boxes with no edge that all
  but vanished on unshaded rows. Buttons and drop-downs get the same outline.
- Form lines grow as you type: Create Invoice, Enter Bill, Write Check,
  Make Deposit and Journal Entry start with one empty line (two for a journal
  entry) and add the next as soon as you type in the last, always keeping one
  empty line ready. The "+ Add line" buttons are gone.
- Create Invoice: each line's Amount (Qty x Rate) shows from the start
  ($0.00 on a blank line) instead of staying empty until a rate was typed,
  which made the column look missing. Text that is not a number shows
  "check qty / rate".
- Form lines you type into (invoice, bill, check, deposit and journal entry
  lines) are no longer shaded in alternating grey bars; Row Shading still
  applies to lists, registers and reports, where it helps reading.
- The status bar no longer overlaps itself in a narrow window. Messages on
  the left clear themselves after a few seconds (errors after 20), the right
  side shows the company's file name rather than its whole path (hover for
  the full path), and both shorten with "…" instead of running into each
  other.
- The password meter applies the 12-character minimum first: a short
  password shows "Too short: 9 of 12 characters" instead of "Good" (it
  showed "Good" for "beautiful", which Create then refused).
- Create a Company no longer runs off the bottom of a small LedgerCraft
  window. The company details are on the left and the password and imports on
  the right; if the window is still too short, the fields scroll while the
  Create Company and Cancel buttons stay in view. (A window too narrow for two
  columns gets one scrolling column.)

## [0.2.0] - 2026-10-21

Highlights: password-protected, encrypted company files (with an upgrade path
for older files); a start page and Create a Company window with list import
from IIF and CSV; Close Company; a full in-app tutorial; currency symbols and
a Currency preference; Export to Excel; the app icon; Preferences; and many
Windows fixes. Building now needs Rust 1.88.

### Changed
- Building LedgerCraft now needs Rust 1.88 or newer (was 1.82). README lists
  the Windows requirements.

### Fixed
- Tutorial: the window no longer runs off the bottom of the screen and hides
  its Back and Next buttons. It is now 70% of the app window's width and 75%
  of its height (within sensible limits) and follows the window when resized.
- The register's "back to Chart of Accounts" link showed an empty box instead
  of an arrow (egui's font has no arrow glyph).
- Clear on the Create Invoice form no longer closes the app.
- The window can be resized on setups that mix Retina and standard-resolution
  monitors; it no longer opens larger than the screen.
- Home: At A Glance shows its amounts, and no longer overlaps the workflow
  buttons in a narrow window (it moves below them).
- The desktop app builds on Linux (a source file name differed only in case).
- Preferences: Reset To Default resets only the Global settings (row shading
  and Open Menus On Hover); it no longer turns the tutorial back on.

### Added
- Password protection and encryption: every new company file is encrypted
  with a password chosen in Create a Company (Argon2id key derivation and
  XChaCha20-Poly1305 authenticated encryption, file format version 2). The
  file is never written unencrypted, including temporary files during a save.
  Opening a protected file asks for its password; File > Password… sets,
  changes or removes it for the open company. A wrong password or a tampered
  file is detected. Plain (version 1) files still open. The CLI reads the
  password from LEDGERCRAFT_PASSWORD.
- Upgrading older files: opening a company file made before encryption (or
  with its password removed) offers to protect it; File > Password… does the
  same any time. The file is rewritten encrypted in place with its books
  unchanged. `ledgercraft-cli protect FILE` does it from the command line.
- Amounts are shown with a currency symbol everywhere in the app ($1,234.56),
  and Excel exports format them the same way. Help > Preferences has a new
  Currency section (US, Canadian, Australian, New Zealand and Mexican dollars,
  euro, pound, Swiss franc, rand, krona) with a preview. It changes display
  only; nothing is converted. Amount fields also accept a typed symbol or
  code, such as €12.50 or CHF 12.
- Start page: with no company open, LedgerCraft shows its icon and three
  choices (Create a New Company, Open a Company File, Explore the Sample
  Company) plus a link to the tutorial. The app now starts here instead of
  creating an unnamed "My Company".
- Create a Company window: company name (required), legal name, fiscal year
  start month, email, phone and address, and a standard or empty chart of
  accounts; then asks where to save the file. File > New Company opens it.
- Import existing lists when creating a company: IIF list exports (for
  example from QuickBooks Desktop) and CSV files with a header row, for the
  chart of accounts, customers, vendors and products and services. Records
  that cannot be added are skipped and listed in an Import Results window.
  Opening balances and transactions are not imported yet.
- File > Close Company returns to the start page, asking first if there are
  unsaved changes. Menus and shortcuts that need a company are greyed out
  until one is open.
- App icon: an open ledger book on navy, shown in the title bar and taskbar,
  and embedded in ledgercraft.exe for Explorer, the Start menu and shortcuts.
- Tutorial: thirteen lessons covering the whole app as it stands (getting
  around, company files, the chart of accounts, customers, vendors and items,
  invoicing, payments and deposits, bills, checks and card purchases, journal
  entries, fixing mistakes, reports and preferences). A lesson list, Back and
  Next, and "Try it" buttons that open the form or page being taught, or the
  sample company. A test fails if a form has no lesson.
- Help > Preferences: choose the grey used to shade At A Glance rows. Saved
  per user and kept between launches.
- Preferences are grouped under a selectable Global section (styled like the
  selected side bar item) that shows or hides Row Shading; the shading preview
  is boxed.
- Row Shading applies to every striped list in the app (Chart of Accounts,
  customers, vendors, transactions, form lines, registers and reports), not only
  At A Glance.
- All text uses one dark colour across the app (text with its own colour, such
  as the side bar, links, hints and negative amounts, keeps it).
- Preferences: the Row Shading bar no longer shows a number, and its default
  is the middle of the bar (grey 205).
- A Tutorial window (blank for now) opens at launch until "Never show again"
  is ticked; the choice is saved with the preferences. Help > Tutorial opens it
  on demand (Show Tutorial) or turns it back on for the next launch (Show at
  Next Launch).
- Preferences: Open Menus On Hover (off by default) opens File, Edit, View and
  the other top menus when the pointer rests on them instead of on a click.

### Changed
- Home: "At A Glance" heading, with a divider in the side bar colour between
  the workflow and At A Glance.
- Home: every other At A Glance row is shaded grey, and the Workflow and
  At A Glance headings are underlined.
- Home: all At A Glance labels and amounts use the same dark text colour.

## [0.1.0] - unreleased

First public pre-alpha.

### Added
- Exact money (integer cents), quantities and dates.
- Company file model: chart of accounts with 15 account types, customers,
  vendors, products and services.
- Transactions: invoices, receive payments, Undeposited Funds and deposits,
  bills, pay bills, checks and card expenses, journal entries, void.
- Reports: Profit & Loss, Balance Sheet, Trial Balance, A/R and A/P Aging,
  Transaction List, account registers, CSV export.
- Open `.lcbooks` file format with atomic saves; sample company.
- Engine with commands, undo/redo and all-or-nothing execution.
- Desktop app (egui) and `ledgercraft-cli`.
