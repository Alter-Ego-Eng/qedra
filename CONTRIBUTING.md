# Contributing to qed

Thank you for helping. qed aims to be a trustworthy, well-documented community
project: every change comes with tests and documentation.

## Before you start

- Read [CLAUDE.md](CLAUDE.md) for the architecture rules, which apply to people
  and agents alike, and the [user guide](docs/SUMMARY.md).
- For anything larger than a fix, open an issue first and describe the change in
  terms of the qed layer it touches: model language, IR/metamodel, Lean gate,
  MDA, cartridge, or harness.

## Rules that keep qed trustworthy

- Never hand-edit `generated/`. Change the model, the metamodel
  (`model/self/qed.tuml`), the Lean rules or a generator.
- Determinism: same inputs, same bytes. No clocks, randomness or unordered maps
  in anything that produces output.
- Every language feature updates, together:
  - the grammar modules (`model/grammar/qed/*.ebnf`)
  - the parser and printer
  - tests
  - the language guide, with a ```` ```tuml ```` example that the docs test checks
- Lean: no `sorry`; every check has a specification and a soundness theorem.
- Do not commit downloaded papers or third-party documents (`downloads/` and
  `*.pdf` are ignored). Commit your own notes, with links to open-access sources
  in `docs/research/`.

## Checks to run

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd lean && lake build)
scripts/check-ir-agreement.sh
target/debug/qed fmt --check model/domain/*.tuml model/self/*.tuml
```

## Commits and pull requests

- Small, focused commits whose messages say what changed and why.
- Pull requests describe the behavior change and link the issue. CI must be green.
- By contributing you agree that your contribution is licensed under Apache-2.0.

## Conduct

Be kind and constructive: see [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
