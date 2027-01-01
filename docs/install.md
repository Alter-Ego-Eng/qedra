# Installation

## From source (today)

Requirements:
- **Rust** 1.88 or newer (`rustup`)
- **Lean 4** through `elan`; the toolchain version is pinned in `lean/lean-toolchain`

```sh
git clone <repository-url> qed && cd qed
cargo build --release            # builds the `qed` command
(cd lean && lake build)           # builds the Lean gate `qed-check`
target/release/qed --help
```

## For Python and Node.js

qed as a library, with the gate inside ([guide](guide/library.md)):
`pip install qedra`, `npm install qedra`.

## Release archives

Each release has an archive per platform with `qed` and the Lean gate
`qed-check` side by side: unpack it and put the directory on `PATH`. Check
it with the `.sha256` file next to the archive.

```sh
tar -xzf qedra-0.4.0-x86_64-unknown-linux-gnu.tar.gz
qedra-0.4.0-x86_64-unknown-linux-gnu/qed language --check
```

## Container image

```sh
docker run --rm -v "$PWD:/work" ghcr.io/alter-ego-eng/qedra check model/domain/pump.tuml
```

See [Packaging and releases](packaging.md) for how releases are made.
