# Penny

Private personal expenses on your own server. Payments arrive from your iPhone and from your assistants; you see what you spent this month, what is left and what still needs your decision. The interface is in Spanish, totals are in euros and months follow Madrid time.

- **One payment, many witnesses:** wallet, bank notification and email about the same purchase count once. Anything doubtful waits for you.
- **What counts:** refunds subtract, shared payments count only your part, and credit card bills and own transfers do not count twice.
- **Nothing is lost:** a notice that cannot be read is kept for you to complete.

It never moves money.

## Install

You need Docker with Compose. In the project folder:

```sh
cp .env.example .env   # set APP_PASSWORD, 12 characters or more
docker compose up -d --build
```

Open `http://<your-server>:8080`. The build runs the tests: if they fail, there is no image. Then add your cards (last four digits) in the settings; payments from other cards are shown but not counted.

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
- Assistants: MCP over `http://<your-server>:8080/mcp` with `Authorization: Bearer <key>`. They record payments, read them and suggest categories. They cannot edit, delete or decide anything.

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

With that server just started and still empty, `web/dev/e2e.py` (Playwright) loads the same data and checks the whole app:

```sh
python3 web/dev/e2e.py http://127.0.0.1:8080 /tmp/shots flows
```

`APP_DEV=1` opens the web app without a password. Never use it, or the demo keys, with your own data.

## License

[MIT](LICENSE).
