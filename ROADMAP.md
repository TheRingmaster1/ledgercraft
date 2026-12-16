# LedgerCraft roadmap

Stage: **pre-alpha 0.4** (version 0.4.0, released 2026-12-16; releases go
0.1 → 0.2 → 0.3 → 0.4 …, see docs/releasing.md) — the double-entry core, the
everyday customer, vendor and banking forms, the core reports, encrypted company
files and a first-run experience; 0.4 adds multi-country VAT/GST returns and
defaults, IIF/CSV transaction import, P&L by month/customer and budgets, cash
vs. accrual reporting, Statement of Cash Flows, period comparisons, Estimates →
Invoices, Purchase Orders → Bills, and Vendor Credits. Last updated 2026-12-16.

Platforms: **Windows 10/11 x64 and Linux x86_64** are tested and supported
(Linux first tested on Arch, XFCE/X11, in a virtual machine). **macOS** is in
testing.

Estimates are for what a typical small business uses QuickBooks Desktop for
day to day; weighted by depth, LedgerCraft 0.2 covers roughly 25% of it.

## Done

### M0–M1 (0.1)

* M0 Foundation: workspace, layering, lints, xtask gates, CI, licences, clean-room rules
* M0 Core types: exact money and quantities, calendar dates
* M1 Ledger: 15 account types, chart of accounts, customers, vendors, items,
  invoices, payments, bills, bill payments, checks, credit card charges,
  deposits, journal entries, void, validation, open balances
* M1 Reports: P&L, Balance Sheet, Trial Balance, A/R and A/P Aging, Transaction
  List, registers, CSV export (UTF-8 with BOM for Excel), Export to Excel (.xlsx)
* M1 Engine: commands, undo/redo, atomic `.lcbooks` files, sample company
* M1 Apps: desktop app (egui, wgpu renderer), CLI
* Hover help on fields and buttons, hideable side bar (Ctrl+B), Help > Licenses

### M1.5 so far (0.2)

* Start page when no company is open: Create a New Company, Open a Company
  File, Explore the Sample Company, and a tutorial link
* Create a Company window (name, legal name, fiscal year start, contact
  details, standard or empty chart of accounts) and File > Close Company
* Import lists from IIF and CSV when creating a company (accounts, customers,
  vendors, products and services) with an Import Results window
* Password-protected, encrypted company files (Argon2id + XChaCha20-Poly1305,
  file format version 2); unlock prompt; File > Password…; older files
  upgrade in place; `ledgercraft-cli protect`
* Currency symbol on every amount, Currency section in Preferences, symbols in
  Excel exports
* Thirteen-lesson in-app tutorial with "Try it" buttons
* Help > Preferences: Row Shading, Open Menus On Hover, Currency
* App icon (title bar, taskbar, .exe)
* Windows fixes: wgpu/DX12 renderer, mixed-DPI resizing, OneDrive save retry,
  Home layout, Clear on Create Invoice

### After 0.2 (unreleased)

* Linux tested and supported: CI runs on Linux, releases include a Linux
  package with a desktop entry and icon
* Recent companies (start page and File > Open Previous Company), reopen the
  last company at startup, remembered window size and side bar
* Password strength meter (zxcvbn) and a 12-character minimum
* Double-click a `.lcbooks` file to open it (Windows: Preferences > Files;
  Linux: install.sh)
* Edit recorded transactions in their forms (M2.1)
* Bank and credit card reconciliation with reports (M2.2)
* Bank feed import from OFX, QFX, QBO and CSV downloads, with matching and rules (M2.3)
* PDF invoices, from the invoice form, Transactions or the command line (M2.5)
* PDF customer statements with a running balance and aging (M2.5)
* PDF templates (Classic, Modern, Simple) and a company logo (M2.5)
* Closing date with an optional password, and an audit trail report (M2.7)
* Ship-to addresses on customers and invoices; Sales by State report
* File dialogs that remember their folders; daily backups with Open a Backup (M2.9)
* Sales receipts, credit memos (applied to invoices or kept as credit) and
  refunds, with sales tax and PDFs (M2.6)

## Now (M1.5: solid on Windows, Linux and macOS)

1. ~~M1.5.1 Debug and release builds start cleanly on Windows (wgpu/DX12 renderer)~~ (done)
2. M1.5.2 Walk every page and form with the sample company; fix crashes and layout problems
   (most done in 0.2; keep going for each new form)
3. M1.5.3 ~~`cargo xtask ci` green on Windows and Linux runners~~ (done); macOS runner after testing
4. M1.5.4 Desktop niceties
   - ~~App icon~~ (done: open-ledger icon in the title bar, taskbar and .exe; Linux desktop entry)
   - ~~High-DPI check~~ (done: window fits and resizes on mixed-DPI monitors)
   - ~~Start page, Create a Company window and Close Company~~ (done)
   - ~~Import lists (IIF, CSV) when creating a company~~ (done); ~~File > Import
     Lists… for an open company, File > Import Transactions… (IIF `TRNS`/`SPL`
     and CSV), File > Opening Balances…~~ (done)
   - ~~Password protection and encryption at rest~~ (done, with upgrade of older files)
   - ~~File association for `.lcbooks`~~ (done: Windows from Preferences, Linux from install.sh)
   - ~~Remembered window size, side bar and last company~~ (done)
   - ~~Recent companies on the start page~~ (done, also File > Open Previous Company)
   - ~~A clear message when the system file dialog cannot open (Linux without an
     xdg-desktop-portal backend)~~ (done)
5. M1.5.5 Packaging: ~~Windows installer (MSI) and portable zip; Linux AppImage~~
   (done: built by the Release workflow, which can also be run by hand to try
   them); next: an AUR PKGBUILD (deb/rpm later); code signing later
6. M1.5.6 macOS: test results from a Mac, then CI, a universal `LedgerCraft.app`
   in a `.dmg`, and Cmd shortcuts; notarization later

## Security hardening (from the 0.2 review)

1. ~~Password strength meter on every password field; refuse common and easily
   guessed passwords, not only short ones (`zxcvbn`, MIT)~~ (done)
2. ~~Raise the minimum password length from 8 to 12 and suggest passphrases in the hints~~ (done)
3. ~~Stronger Argon2id settings for new and re-saved files (64 MiB, 3 passes);
   existing files keep the settings stored in their header and still open~~ (done)
4. ~~Lock the open company after a period of inactivity (re-enter the password)~~
   (done: Preferences > Security, default 15 minutes; File > Lock Now)
5. ~~File names are not encrypted: say so in the docs and Create a Company, and
   offer a neutral file name when the company name is sensitive~~ (done)

## Next (M2: usable for a real sole proprietor)

1. ~~M2.1 Edit a posted transaction; open a transaction from any list or report~~ (done: Transactions page, registers and the Transaction List report; `txn.update`)
2. ~~M2.2 Bank reconciliation with cleared status and reconciliation reports~~ (done: Banking > Reconcile, `account.reconcile`)
3. ~~M2.3 Bank feed import: OFX/QFX/QBO and CSV, with matching and rules~~ (done: Banking > Import Bank Transactions, `bank.import`)
   - M2.3b Live bank connections (after M2.3, which they build on): download
     transactions straight from the bank instead of a file.
     - Sign in through the web browser (OAuth with a local callback), so
       LedgerCraft never sees the bank password; connection tokens encrypted
       in the company file (or the system keychain).
     - Providers that suit an open-source desktop app: SimpleFIN Bridge (the
       user pays and pastes a setup token; no shared secret in LedgerCraft),
       GoCardless Bank Account Data (EU/UK open banking), and "bring your own
       key" for Plaid, MX, Finicity or similar aggregators, which need a
       business agreement and API keys that cannot be shipped in public code.
     - Downloaded transactions go through the same matching and rules as
       file import, then reconcile as usual.
4. M2.4 Sales tax: tax items, rates, groups, Sales Tax Payable and liability report
   - ~~Taxes with dated rates, groups, taxable items, exempt customers, tax on
     invoices and their PDFs, Streamlined Sales Tax rate import, quarterly
     reminder~~ (done)
   - ~~Sales Tax Liability report; Pay Sales Tax form~~ (done)
   - Rate import supports only the 24 Streamlined Sales Tax states (see
     docs/sales-tax.md). Other states get it when a dependable, free,
     machine-readable rate source for them is listed alongside the SST files;
     until then their rates are entered by hand. Vermont's street-address
     boundary file is not read yet.
5. M2.5 Printable and PDF invoices and statements (original templates)
   - ~~PDF invoices~~ (done: Save as PDF… on the invoice form, PDF in
     Transactions, `ledgercraft-cli invoice-pdf`)
   - ~~Customer statements~~ (done: Statement on the Customers page,
     Customers > Create Statement…, `ledgercraft-cli statement-pdf`)
   - ~~A choice of templates and a logo~~ (done: Classic, Modern and Simple;
     a PNG or JPEG logo, in File > Company Information…)
6. ~~M2.6 Credit memos, refunds, customer credits; sales receipts~~ (done)
7. ~~M2.7 Closing date and password; audit trail report~~ (done)
8. ~~M2.8 Edit and merge list entries; sub-accounts; classes~~ (done)
9. ~~M2.9 Native file dialogs that remember locations, recent files, auto-backup~~ (done)

## International: VAT and GST (requested on GitHub)

A South African business moving from QuickBooks Desktop asked for VAT
support and offered to test it. See docs/vat.md.

1. ~~Per-company settings: VAT or sales tax, currency, VAT number~~ (done)
2. ~~VAT codes with dated rates (standard, zero-rated, export, exempt), chosen
   per line, with a default code per item, customer and vendor~~ (done)
3. ~~Output VAT on invoices, sales receipts and credit memos; input VAT on bills
   and checks, posted to a VAT control account~~ (done)
4. ~~VAT-inclusive amounts, per form with a company default~~ (done)
5. ~~A VAT return for a period, with the layout kept as data: South Africa
   VAT201 (including adjustment boxes 5–12 and 16–18), UK VAT100, Australian
   BAS, NZ GST101 and a summary; Pay VAT / Record refund on the VAT page~~ (done)
6. ~~Tax invoices and credit notes with both parties' VAT numbers~~ (done)
7. Testing with South African users before release (in progress); then
   Canada (GST/HST/PST) on the same foundations

## Later (M3: small business)

* Inventory (average cost)
* ~~Estimates → invoices, purchase orders → bills, and vendor credits~~ (done:
  Estimates and Purchase Orders pages with PDFs and single-step conversion,
  Enter Vendor Credit form, CLI `estimate-pdf` and `po-pdf`)
* ~~Recurring transactions and reminders~~ (done)
* ~~Budgets; P&L by customer, by month~~ (done: P&L by class in M2.8; P&L by Month, P&L by Customer, Lists > Budgets and Budget vs. Actual)
* ~~Cash vs. Accrual reporting, Statement of Cash Flows, and Previous Period / Previous Year comparisons~~ (done: UI, CLI and `.xlsx`/CSV)
* IIF export; QuickBooks Online CSV export import (IIF/CSV list import done in 0.2)
* Multi-currency transactions and exchange rates (display currency done in 0.2;
  the currency moves into each company file with the VAT work above)
* Agent interfaces: JSON control channel and MCP server over the command catalog
* ~~Encryption at rest~~ (done in 0.2); next: multi-user access through a local server
* Performance: copy-on-write company state, cached balances
* ~~Themes, including dark ones, with a Follow the system choice~~ (done:
  Preferences > Appearance, six themes)
* Choose the flowcards on Home: show or hide each one (Customers, Vendors,
  Banking, At A Glance, and any added later) in Preferences, remembered with
  the other preferences, so Home shows only the work you do
* Live counts on flowcards: small badges on the boxes showing what is
  waiting there (3 bills to pay, 2 invoices overdue, 5 bank lines to match,
  1 recurring transaction due), so Home works as a to-do list as well as a map

## Out of scope for now

* Payroll and tax filing (jurisdiction-specific and regulated; may become a
  separate plug-in project)
* Reading `.QBW` files (proprietary format; see docs/clean-room.md). Migration
  will go through IIF, CSV and report exports.
