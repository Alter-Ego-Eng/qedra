# Packaging and releases

Goal: one command to install, on Linux, macOS and Windows.

| Channel | Content | Status |
| --- | --- | --- |
| GitHub Releases | `qed` and the compiled Lean gate `qed-check`, side by side, per platform (Linux x86-64, macOS arm64, Windows x86-64), with SHA-256 checksums | workflow ready (`.github/workflows/release.yml`) |
| Container image | `qed` with `qed-check`, for CI: `ghcr.io/alter-ego-eng/qedra` | workflow ready (`Dockerfile`) |
| `cargo install qedra` | the `qed` command; the gate from a release archive or built with `lake` | after the first release to crates.io |
| `pip install qedra`, `npm install qedra` | qed as a library ([guide](guide/library.md)), the gate inside: Linux x86-64 and arm64, macOS arm64 and x86-64, Windows x86-64 | workflow ready (`.github/workflows/packages.yml`) |
| Homebrew, winget | thin wrappers around the release archives | after the first release |

## How a release is made

1. Join the changelog fragments into `CHANGELOG.md` under the new version
   (`scripts/changelog.py --release X.Y.Z`, which also moves the written
   `[Unreleased]` entries) and write the version everywhere
   (`scripts/set-version.py X.Y.Z`; `--check` finds a place that differs).
2. Push a tag `vX.Y.Z`. The crates workflow publishes the crates, the
   packages workflow the libraries for Python and Node.js (both below).
   The release workflow builds the archives on the three
   platforms, checks that each packaged `qed` finds its packaged gate and
   that the gate passes (`qed language --check`), builds the image and checks
   a model with it, pushes the image to ghcr.io, and creates a **draft**
   release with the archives and their checksums.
3. A maintainer reads the draft and publishes it.

Running the workflow by hand (Actions → release → Run workflow) builds and
tests everything and publishes nothing: the archives are workflow artifacts.

`qed` looks for the gate in this order: `$QED_CHECK`;
`lean/.lake/build/bin/qed-check` under the current directory (a qed
checkout); next to the `qed` executable (a release archive); `qed-check` on
`PATH` (the image).

Releases are reproducible from the tag: `Cargo.lock` and
`lean/lean-toolchain` pin the Rust dependencies and the Lean toolchain, and
the generated code is committed and checked as a fixed point.

## The VS Code extension

CI builds the installable package on every push (artifact `qedra-vscode`).
It needs `qed` on `PATH` (or the `qed.path` setting); the gate is found as
`qed` finds it.

Install it locally from a checkout:

```sh
cargo build --release -p qedra && export PATH="$PWD/target/release:$PATH"
(cd lean && lake build qed-check)
cd editors/vscode && npm ci && npx @vscode/vsce package
code --install-extension qedra-0.0.1.vsix
```

Publishing is done by a maintainer, once:

1. Create a publisher at <https://marketplace.visualstudio.com/manage>
   (sign in with a Microsoft account); its ID is permanent.
2. Create a personal access token in Azure DevOps
   (<https://dev.azure.com>, *User settings → Personal access tokens*):
   organisation *All accessible organizations*, scope *Marketplace →
   Manage*. Keep it out of the repository.
3. The publisher is `alter-ego-eng` (`"publisher"` in
   `editors/vscode/package.json`; the icon is `images/icon.png`). Raise
   `"version"` for every publication (the Marketplace refuses a version
   twice).
4. From `editors/vscode`: `npx @vscode/vsce login PUBLISHER` (paste the
   token), then `npx @vscode/vsce publish` (add `--pre-release` while qed is
   pre-alpha). `vsce publish --packagePath qedra-X.Y.Z.vsix` publishes the
   package CI built.
5. For VSCodium, Cursor and other editors that use Open VSX: create a
   namespace and a token at <https://open-vsx.org>, then
   `npx ovsx create-namespace PUBLISHER -p TOKEN` once and
   `npx ovsx publish qedra-X.Y.Z.vsix -p TOKEN`.

Decision (2026-12-12): the extension is published once there is a `qed`
release and visual model modification (roadmap step 25) is in it. Without
the `qed` command it shows syntax colouring only.

## Determinism and supply chain

What qed produces can be reproduced, and what it depends on is small and
pinned:

| Property | How it is kept |
| --- | --- |
| Same model, profile and generator version give the same bytes | cartridges are pure functions into an in-memory emitter (no clock, file or network access); CI regenerates every example model on every profile and compares with the committed files (`qed gen PROFILE --check`) |
| qed reproduces itself | `qed gen self --check`: the IR and metamodels regenerate byte for byte (fixed point) |
| Rust and Lean read the IR alike | every fixture decodes and re-encodes to identical bytes on both sides (`scripts/check-ir-agreement.sh`) |
| LLM sessions are reproducible | recorded sessions replay byte for byte in CI, without calling an LLM (`scripts/check-sessions.sh`); benchmark results are diffed against the committed ones |
| Toolchains are pinned | `Cargo.lock` for Rust, `lean/lean-toolchain` for Lean; the gate has no dependency beyond Lean's core library |
| Releases are checked and signed off | archives with SHA-256 checksums; each packaged `qed` is run against its packaged gate; the release is a draft until a maintainer publishes it |
| Generated code depends on little | embedded C: `<stdint.h>`, `<stdbool.h>`, `<stddef.h>`, no dynamic memory; the `no_std` Rust crate: no dependencies; the WebAssembly component imports nothing; services: their `Cargo.toml` lists every dependency, and none is qed |
| Third-party code is never run outside a sandbox | the translation benchmark runs downloaded code only on a disposable runner, as an unprivileged user with no network or secrets ([translation](benchmarks/translate.md#sandbox)) |
| No LLM is called unless asked | only `qed change --claude` or `--command` calls one; tests and CI never do |

## Names on crates.io

`qed` is taken: it is a compile-time assertion crate, last updated in 2023.
Crates useful outside Qedra have names of their own (roadmap step 52); the
toolchain's are `qedra-*`:

| Package | Holds |
| --- | --- |
| `tuml` | the controlled language: parser, canonical printer, patches, the canonical IR (`tuml::parse`, `tuml::print`, `tuml::apply`) |
| `tuml-ocl`, `tuml-review` | OCL export and import; diagrams and review pages of any `.tuml` model |
| `qedra` | the `qed` command (`cargo install qedra`) |
| `qedra-*` | the toolchain: lowering, transformations, simulator, translation, the generators and their API |

`qedra-bench` is not published. All are released together, with one
version.

## Publishing the crates

The workflow `.github/workflows/crates.yml` does it:

- **On every push to main:** `scripts/vendor-crates.py` copies the files a
  crate includes from elsewhere in the repository (models such as
  `model/self/*.tuml`, the generated IR in `generated/self/rust/`) into
  `<crate>/vendor/` and points the includes at the copies; then `cargo
  package --workspace` packages every crate and builds each from its own
  tarball, as crates.io will. The workspace is also checked with its
  minimum Rust (`rust-version`, 1.88). Nothing is published, and the
  repository keeps one copy of every file.
- **On a tag `vX.Y.Z`:** the same, then a check that the tag is the
  workspace's version, then `cargo publish --workspace` in dependency
  order, from the environment `crates` (allowed for `v*` tags only), with
  crates.io's trusted publishing: no stored secret. Publishing goes crate by crate
  (`scripts/publish-crates.py`): crates already on crates.io are skipped,
  and its limit on new crates (a few at once, then about one every ten
  minutes) is waited out, so a first release takes a few hours.
- **To finish a release whose publishing stopped:** push a tag
  `vX.Y.Z-crates.N` on a commit of the same version; only the crates
  workflow runs for it.

Trusted publishing: each crate on crates.io trusts the repository
`Alter-Ego-Eng/qedra`, the workflow `crates.yml` and the environment
`crates`. The publish job has `id-token: write`; `scripts/publish-crates.py`
exchanges the job's identity for a crates.io token that lives about 30
minutes, asks for a fresh one when the one it holds is 20 minutes old (a
release may wait out rate limits for longer), and revokes each token it no
longer needs. Trusted publishing only publishes crates that exist: a new
crate's first version is published once with a token (`publish-new` scope
only, with an expiry; `CARGO_REGISTRY_TOKEN` in the environment, which the
script uses instead), then the crate is set to trust the workflow. A
published version is permanent: it can be yanked, never replaced.

For a release with new crates, a maintainer therefore puts a token
(`publish-new` and `publish-update`, for `qedra*` and `tuml*`, short-lived) as the
secret `CARGO_REGISTRY_TOKEN` of the environment `crates`, which only `v*` tags
can use; the workflow then publishes with it. After the release: delete the
secret, revoke the token, and set the new crates to trust the workflow.

Dependencies between the workspace's crates carry a version beside their
path (`Cargo.toml`); dev-dependencies on them carry only a path, so cargo
leaves them out of the published crates (some are circular, for tests).

## Publishing the libraries for Python and Node.js

Both are called `qedra`, as the crate is. On npm the name has no scope: a
scope needs an organisation there and says nothing more. A library for Java
does not exist yet; its group would be `io.github.alter-ego-eng`, which
Maven Central gives to whoever owns the GitHub organisation.

`.github/workflows/packages.yml` builds a wheel for each platform and one npm
package for all, tests each on its platform against the `qed` command, and
publishes them on a tag, when all of them passed. Run by hand it publishes
nothing. Each package carries the notices of what it holds compiled
(`scripts/notices.py`). There is no source distribution on PyPI: it could not
be built without Lean.

Each registry is told once, by a maintainer, to trust
the repository `Alter-Ego-Eng/qedra` and the workflow `packages.yml`:

- **PyPI**, before the first release: <https://pypi.org/manage/account/publishing/>,
  *Add a new pending publisher*: project `qedra`, owner `Alter-Ego-Eng`,
  repository `qedra`, workflow `packages.yml`, environment `pypi`. This does
  not reserve the name; the first upload does.
- **npm** trusts a workflow only for a package that exists. For the first
  version a maintainer creates the environment `npm` of the repository
  (deployments from `v*` tags only) and in it the secret `NPM_TOKEN`: a granular
  access token that may publish without a second factor, short-lived. npm
  then holds the version back (*staged*, with a placeholder `0.0.0-stage` in
  its place) until a maintainer approves it with the second factor, on npmjs.com
  or with `npm stage approve`; 0.2.0 went this way, and 0.2.1, with the
  package there, appeared by itself after a while. Do not run the job again
  meanwhile: the number is taken. After the release: delete the secret and the token, and in the settings of the
  package add the *Trusted publisher*: GitHub Actions, the same owner and
  repository, `packages.yml`, environment `npm`.

The same workflow publishes two packages that qed does not depend on: `qedra-ifc` on PyPI
([edits of a building in its IFC file](guide/ifc.md); the crate goes with the others) and `qedra-scene` on npm ([the
view in 3D](guide/scene.md); its version is its own, in `components/scene/package.json`: raise it for every
build that somebody gets). PyPI needs a pending publisher for `qedra-ifc` too, with the same owner, repository, workflow and
environment.

A published version is permanent in both: a number is never used twice.

Publishing to Homebrew, winget, the VS Code Marketplace, and the
agent plugin directories needs the maintainers' accounts and is done by them.

## Documentation site

The documentation is an mdBook (`docs/book.toml`); CI builds it and renders
every diagram on each push. `mdbook serve docs` previews it locally. The
`pages` workflow publishes it to GitHub Pages
(`https://alter-ego-eng.github.io/qedra/`) once a maintainer sets Settings →
Pages → Source to GitHub Actions and the repository variable `QED_PAGES` to
`true`.
