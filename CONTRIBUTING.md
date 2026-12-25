# Contributing

Issues and pull requests are welcome. For something large, open an issue first: Penny stays small on purpose.

- Write code comments, commits and issues in English. The interface is in Spanish.
- Use only made-up data, also in screenshots. Test cards end in 1111, 2222, 3333 or 9999.
- Never commit a `.env`, a key or a database.

## Before a pull request

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cd web && npm ci && npm run lint && npm run format:check && npm run build
```

GitHub runs the same checks, plus every screen test in a browser. To run those yourself, from the root of the repository:

```sh
pip install -r web/dev/requirements.txt && playwright install chromium
node web/dev/server.mjs --port 4300 &
python3 -I web/dev/flows.py http://127.0.0.1:4300
```

## What must stay true

- What was received and what the person decided is stored; whether a payment counts is worked out in `src/domain.rs`.
- Money is whole cents. Months follow Madrid time.
- An assistant proposes and never decides, deletes or moves money.
- Changing the server and the web app together starts in [docs/contract.md](docs/contract.md).
- A new database format needs a copy of the old data first and a test in `tests/upgrade.rs`.

## Releasing

Penny is in beta. Match the version in `Cargo.toml`, `Cargo.lock` and `CHANGELOG.md`. After checks pass on `main`, tag that commit with the same version prefixed by `v`, such as `v1.6.0-beta`. GitHub publishes the image and marks the release as a prerelease.
