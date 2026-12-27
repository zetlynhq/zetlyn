# Contributing to Zetlyn

Thank you for helping. Bug reports, documentation fixes and pull requests are all welcome.

## Before you start

- **Bugs:** open an issue with the Zetlyn version (Settings → About, or `zetlyn --version`), your
  system, what you did, what you expected and what happened. Never paste real mail, documents or
  keys: made-up data shows the bug just as well.
- **Security issues:** never in a public issue. See [SECURITY.md](SECURITY.md).
- **Larger changes** (a new feature, a new connection, anything that changes what Zetlyn reads,
  sends or asks): open an issue first, so we can agree on the design before you write the code.
  [PRODUCT.md](../PRODUCT.md) has the rules every change keeps, above all what Zetlyn never does.

## Build and test

[docs/building.md](../docs/building.md) lists the requirements. In short:

```sh
cargo build --release && ./get-kernable.sh
cargo test --release
sh tests/ui-check.sh
python3 tests/connections-e2e.py && python3 tests/oauth-e2e.py && python3 tests/relay-e2e.py
sh tests/a2a-e2e.sh && sh tests/cards-e2e.sh
```

CI runs the same on Linux, macOS and Windows for every pull request.

## Pull requests

- One topic per pull request, with tests for what it changes. A fix comes with a test that fails
  without it.
- Tests use made-up data only, and every test instance runs with `ZETLYN_NO_NOTIFY=1`.
- Keep the layout flat: one file per domain in `src/`, no new folder levels without a reason.
- Code, comments and docs are in English. Comments say why, not what.
- A change users notice updates the docs (`README.md`, `docs/`, `PRODUCT.md`) in the same pull
  request.
- The commit message says what changed and why, in one short line and, if needed, a paragraph.

## License of contributions

Zetlyn is under the [MIT license](../LICENSE). By contributing, you agree that your contribution is
licensed under it too.
