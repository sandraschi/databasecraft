# Cross-craft publishing and CTO Watchdog

## Turnkey Domain Constructor (`F9`)

Instantiate ready-made schemas with realistic foreign keys in one click for `small_business`, `billing` (Stripe mirror), `club`, `surgery`, `creative_agency`, Northwind, Ecommerce, Film Production and Executive KPIs.

## Cross-Craft Dynamic Publishing (`F10`)

DatabaseCraft never mutates another craft's files directly; it exports verified hierarchical payloads and JSON that sibling apps render:
- **DesignCraft**: catalog spreads (`databasecraft-cli export-merge --query "..." --target designcraft`)
- **DeckCraft**: live board slides from perspective queries
- **WordCraft**: mail-merge contracts from customer/order rows
- **GridCraft**: flat query sheets
- **PdfCraft**: print-ready snapshots

## CTO Resident Watchdog & Alerts (`F11`)

The built-in watchdog monitors disk starvation and unexpected mutations on quiescent/low-churn tables (such as `employees` and `roles`), publishing structured severity events (`info`, `warning`, `critical`, `disaster`) to the Craft Notification Bus (`databasecraft-cli watchdog`, `databasecraft-cli notifications`).
