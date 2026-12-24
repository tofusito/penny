# Changelog

Versions follow [Semantic Versioning](https://semver.org). A new major version means that upgrading needs something from you.

## 1.1.0 - 2026-12-25

- Payroll calculator in Settings: what came in, what you set aside for each thing and what is left for your own spending, worked out as you type. It saves itself, starts empty and only adds up: it writes down no payment, moves no balance and no assistant can read it.
- The month no longer asks for a salary. The form for a salary budget now shows only where one was already saved, and keeps working there; caps can be set without a salary.

Database format: 5, with one new table that 1.0.0 ignores.

## 1.0.0 - 2026-12-24

The first numbered version.

- Payments from the iPhone, a mail assistant and a chat assistant. The same purchase told by several counts once, and what is in doubt waits in a review list.
- Refunds, shared payments, money received, credit cards by purchase or by monthly bill.
- Month and year by category and by shop, with an optional salary, split and caps.
- Accounts, investments with daily prices, savings and goals.
- Sign-in with a password or Cloudflare Access, and one key per assistant.
- Daily backups, and a copy before any change of database format.
- A wallet with layers and motion, on the phone and on a computer, light and dark.

Database format: 5.
