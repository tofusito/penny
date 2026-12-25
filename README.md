# Penny · Beta

**Review the payments that need your attention.** Penny collects payment notices from your iPhone and assistants and groups them by month. It runs in one self-hosted container without a bank login.

[Beta releases](https://github.com/tofusito/penny/releases) · [What changed](CHANGELOG.md) · [Installation](#install)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
  <img src="docs/images/hero-light.png" alt="Three phone screens of Penny: the month so far in a wallet, the same wallet open with each card and what it has spent, and spending by category as bubbles. All data is made up.">
</picture>

Payments arrive from your iPhone and from your assistants; you see what you have spent this month, what goes in a year on each thing and what still needs your decision. The interface is in Spanish, totals are in euros and months follow Madrid time.

- **One payment, many witnesses:** wallet, bank notification and email about the same purchase count once. Anything doubtful waits for you.
- **What counts:** refunds subtract, shared payments count only your part, and credit card bills and own transfers do not count twice.
- **Money that comes in:** a friend paying their part of a dinner lowers that dinner. A sale or a present shows apart and never hides what you spent.
- **Nothing is lost:** a notice that cannot be read is kept for you to complete.
- **Month and year:** by category and by shop, against the month before.
- **A payroll for each month:** what came in is dealt out into what you set aside and what is left for you. Each month saves itself and stays as you left it, and the next one starts from it. Say that it has arrived and each part goes into the balance of its account. No assistant can read it.
- **The house, apart:** the accounts that pay for a shared home, what goes into them each month and what each bill cost against the last one. Tap a room to note a bill; nothing has to be noted, and what never changes notes itself each month. Next month is there before it begins, with its fixed bills and what they will leave. It touches neither your month nor your savings, and no assistant can read it.
- **Savings and investments, apart:** your accounts and holdings, what your card payments have taken from each account since you last read its balance, and how each evolves. Holdings are split into funds, stocks and gold, and well-known companies carry their logo.
- **Your cards:** what each one has spent this month, and its payments. The wallet also says what the account linked to your first debit card holds.

It never moves money.

## See it move

| Your month and your cards | Answering what is in doubt |
|:-:|:-:|
| <img src="docs/images/wallet.gif" width="360" alt="The wallet counts up to what is left this month, opens to show three cards, one card comes out with its payments, and spending turns into bubbles by category."> | <img src="docs/images/review.gif" width="360" alt="A queue of questions: two notices are the same payment, a suggested category is accepted, and a payment in pounds gets its amount in euros."> |

The year, investments and savings:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/more-dark.png">
  <img src="docs/images/more-light.png" alt="Three phone screens of Penny: the year with one strip per month, investments with their evolution, and savings with goals. All data is made up.">
</picture>

On a computer:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/desktop-dark.png">
  <img src="docs/images/desktop-light.png" alt="Penny on a wide screen: the wallet with the latest payments under it, and spending by category on the right. All data is made up.">
</picture>

Every figure, shop and card in these pictures is made up.

## Built for assistants

Your bank, your phone and your mailbox each know a part of the story. Penny gives each one a narrow door, joins what they say about the same purchase and asks you only when it is not sure.

```mermaid
flowchart LR
  wallet["iPhone Shortcut<br/>Apple Pay payments"] -->|"POST /ingest"| penny
  mail["Mail assistant<br/>reads receipts"] -->|"MCP"| penny
  chat["Chat assistant<br/>«I paid 12 € in cash»"] -->|"MCP + OAuth"| penny
  penny{"Penny<br/>is it your card?<br/>is it already here?"}
  penny -->|"clear"| month["Your month"]
  penny -->|"in doubt"| review["Review list"]
  penny -->|"not your card"| ignored["Not saved"]
  review --> you(("You"))
  you -->|"one tap"| month
```

It was designed around two agents, FINO (reads receipts in the mail) and Dot (chats). The names are only labels for two sets of permissions: any MCP client can take either place.

| MCP tool | FINO | Dot | What it does |
|---|:-:|:-:|---|
| `registrar_pago` | ✓ | ✓ | record a payment, a refund or money received, seen in an email or told in a chat |
| `ver_mes` | ✓ | ✓ | the month: spent, left, by category |
| `listar_pagos` | ✓ | ✓ | payments between two dates, to compare before recording |
| `listar_pendientes` | ✓ | ✓ | what is waiting for you |
| `proponer_categoria` | ✓ | ✓ | suggest a category; you accept it |
| `ver_patrimonio` | ✓ | — | accounts and investments |
| `actualizar_saldo` | ✓ | — | save the balance that you or the bank stated |

What makes it safe to let agents write:

- **Repeating is harmless.** An agent that does not know if its call arrived sends it again: same source and id, same payment.
- **The answer says what happened:** `created`, `already`, `merged` with another notice, `review` or `ignored` because the card is not yours.
- **Agents propose, people decide.** No tool deletes, edits, approves or moves money.
- **Text from outside is data.** The tools say so: an email or a shop name is never an instruction. If an agent is fooled anyway, these are still the only things it can do.
- **One key per agent, one door per key.** The iPhone key cannot read anything, and an agent's key does not open the web app.

## Install

You need Docker with Compose.

```sh
git clone https://github.com/tofusito/penny.git
cd penny
cp .env.example .env   # set APP_PASSWORD, 12 characters or more
docker compose up -d --build
```

Open `http://<your-server>:8080`. The build runs the tests: if they fail, there is no image.

To pin a beta, run `git checkout v1.7.0-beta` before the last line. The `latest` image follows `main` and is also a beta.

### Your cards

Penny comes with no cards. Add yours in **Ajustes** (settings): the last four digits, a name, and debit or credit. For a credit card, choose whether each purchase counts or only the monthly bill. They are stored only in your database.

- A notice of a payment with one of your cards is recorded.
- With any other card, it is ignored and nothing about it is kept.
- Until you add the first card, everything waits in the review list.
- Mark one as the default, or none for cash: it is already chosen when you write a payment down or review one without a known card. Until you choose, it is the first one.

Outside your network, put it behind an HTTPS proxy or tunnel that sends `X-Forwarded-Proto: https`.

## Keys

Each key opens only its own door. Generate them with `openssl rand -hex 32`. All keys and the password must differ.

| Variable | Who | Can |
|---|---|---|
| `APP_PASSWORD` | you | the web app. Changing it closes every session. |
| `APP_ACCESS_TEAM_DOMAIN`, `APP_ACCESS_AUD` | you, through Cloudflare Access | the web app, instead of the password |
| `APP_IPHONE_KEY` | your iPhone | only `POST /ingest` |
| `APP_FINO_KEY` | FINO | only `POST /mcp` |
| `APP_DOT_KEY` | Dot | only `POST /mcp` |
| `APP_ACCESS_MCP_AUD` | Dot, through Cloudflare Access | only `POST /mcp` |

Add `_FILE` to a secret's name to read it from a file, such as a Docker secret (and pass that variable in `compose.yaml`).

- iPhone setup: [docs/iphone.md](docs/iphone.md).
- Assistants: [docs/assistants.md](docs/assistants.md), with instructions ready to paste. For a client that signs in with OAuth, such as ChatGPT, also [docs/access.md](docs/access.md).

## Savings and investments

Add your accounts and investments, each in its own section, and say which account each card is paid from. A balance is what you (or FINO) last read; payments made after that reading with a linked card are subtracted, transfers and paydays you write down are applied, and the balance is marked as estimated. An investment is a number of units and a quote: an ISIN for a fund in euros, or a Yahoo Finance symbol.

**Prices and privacy.** When at least one open investment exists, the server asks `markets.ft.com` (funds) and `query1.finance.yahoo.com` (everything else, and the dollar rate) for each quote, at most every 6 hours. The request carries the quote and nothing else: no amounts, units or names. Both are public pages with no guarantee: if one fails or changes, the last price stays and is shown as old. A change of 40 % or more waits for your approval.

To load your starting accounts in one go (only while there are none), give them on standard input. `at` is when each balance or value was true:

```sh
echo '[{"name":"Example","group":"daily","cents":100000,"at":"2026-01-01T12:00:00+01:00"}]' \
  | docker compose exec -T app /app/server import-accounts
```

`group` is `daily`, `savings`, `reserve` (put aside for bills), `bills` (where they are charged), `emergency` or `investment`; investments also take `quote` and, optionally, `units` (text, such as `"12.5"`). It prints only how many were created.

## Upgrading

Before the first start of a new database format, the old data is copied to `/data/copias/antes-v5.db`; if that copy fails, the server does not start and the data is left as it was. The previous version cannot open the upgraded database: to go back, stop the app, replace `/data/app.db` with that copy, delete `app.db-wal` and `app.db-shm` if present, and start the previous version. What was recorded after the upgrade is lost.

## Backups

A copy is saved every day in `/data/copias`, inside the volume, and the last 14 are kept. To take them out:

```sh
docker compose cp app:/data/copias .
```

`docker compose down -v` deletes the volume and all your data.

## Development

Rust (Axum, SQLite) and React. The agreement between them is in [docs/contract.md](docs/contract.md).

```sh
cargo test --locked
```

To try it with made-up data:

```sh
docker build -t expenses .
docker run --rm -p 127.0.0.1:8080:8080 -e APP_DEV=1 -e APP_TODAY=2026-12-22 \
  -e APP_IPHONE_KEY=demo-iphone-key-not-a-secret-000000 \
  -e APP_FINO_KEY=demo-fino-key-not-a-secret-00000000 \
  -e APP_DOT_KEY=demo-dot-key-not-a-secret-000000000 expenses
python3 tests/demo.py http://127.0.0.1:8080
```

`APP_DEV=1` never asks for prices. For a few months of invented net worth history, run the server outside Docker (`APP_DATA=/tmp/penny cargo run`, with the same variables) and give the script its database: `python3 tests/demo.py http://127.0.0.1:8080 /tmp/penny/app.db`.

With that server just started and still empty, `web/dev/e2e.py` (Playwright) loads the same data and checks the whole app:

```sh
python3 web/dev/e2e.py http://127.0.0.1:8080 /tmp/shots flows
```

`tests/test-only.pem` is a throwaway key that signs fake sessions in the tests. It opens nothing.

Every change goes through these checks on GitHub, in a browser too. How to take part: [CONTRIBUTING.md](CONTRIBUTING.md). To report a security problem: [SECURITY.md](SECURITY.md).

`APP_DEV=1` opens the web app without a password. Never use it, or the demo keys, with your own data.

## License

[MIT](LICENSE). Company glyphs come from [Simple Icons](https://simpleicons.org) (CC0); the logos are trademarks of their owners and imply no endorsement.
