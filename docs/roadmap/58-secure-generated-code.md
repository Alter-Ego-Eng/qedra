# Static quality and security checks on generated code (step 58)

Asked by the maintainer on 2026-12-25. The code qed generates must hold no
security issue: it types and checks every input, keeps sensitive data
(passwords, tokens, personal data) out of its outputs, and leaves no room
for injections. Static checks of each target language, run in CI on the
generated code, are to show it on every change.

A defect in a cartridge is a defect in every system generated from it. The
reverse holds too: a fix made once, in the cartridge, reaches all of them.

## Where it stands (2026-12-25)

| Target | Runs in CI today | Missing |
| --- | --- | --- |
| Rust services | compile, clippy with warnings denied | security lints, dependency audit, hostile inputs |
| Rust `no_std`, WebAssembly | rustfmt, clippy `pedantic`, behaviour tests | dependency audit |
| C | strict gcc warnings, cppcheck with MISRA C:2012, Frama-C proofs | `-fanalyzer`, CERT C rules, sanitizers in the tests |
| SystemVerilog | Verilator `-Wall`, Yosys synthesis, formal proofs | a style and safety linter, checks of hardware weaknesses |
| Python, Firestore | behaviour tests on the emulator | **ruff is skipped: no runner has it**; types; security rules; dependency audit |
| Python, MCP | generation tests | **`scripts/check-mcp.sh` is in no workflow**; the same as above |
| SQL | the schema is created and queried end to end | a linter |
| Compose, Kubernetes | Compose is run end to end | a configuration scanner |

Observations from that day:

- `scripts/check-firestore.sh` and the layout test pass without checking
  anything when ruff is absent, and it is absent from CI. A layout defect
  reached a downstream project that way. **A check that is skipped must not
  look like one that passed.** Two scripts have a switch for this
  (`QED_REQUIRE_EMULATOR`, `QED_REQUIRE_MCP`); only the first is used.
- ruff's security rules (`S`) report nothing on the three committed Python
  packages, and `gcc -fanalyzer` nothing on the three committed C models.
  So these checks can be required from the start.
- A downstream project that runs ruff, mypy (strict), bandit, semgrep,
  pip-audit and gitleaks over its generated Firestore store has no open
  finding on it. The only one so far was a style rule (`SIM102`), fixed in
  the cartridge.
- Several protections are generated already: parameters of SQL statements
  are bound, never written into the text; unknown JSON fields are refused;
  the token is compared in constant time; an internal error is logged but
  not sent to the client; containers run without root or extra
  capabilities; a secret's value is refused in a platform model.

## What linters cannot see

A linter knows the language, not the domain: that `email` is personal data,
or that a query has no upper bound, is known only to the model. These are
the main gaps:

- **The language cannot say that a value is sensitive.** So no generator
  can leave it out of logs, errors or answers, and the gate cannot ask.
- **Inputs without a bound.** A list of all the objects of a class is
  returned whole; the generated service sets no time limit, and no limit of
  its own on a request's size (axum's default applies). The language
  accepts a `text` with no maximum; lists of values in services already
  need one.
- **Values repeated in messages.** The Firestore store writes a refused
  document id into its error, which may hold what a user typed; the MCP
  server's refusals repeat the argument (pydantic's `input_value=…`). The database's
  own errors, logged in full, may hold values of a row.

- **Defaults of the libraries.** Found by reading on 2026-12-25, in the
  services of the `cloud` profile, and fixed: the database library prefers
  TLS but goes on without it when the answer is no, so anyone between could
  have the connection in clear; the token library checks an issuer or an
  audience only when the token has one, so a token of the same issuer made
  for no audience was accepted; the keys were fetched without a time limit,
  and over plain `http` if the setting said so. No linter reports any of
  these. Each library a cartridge writes calls to deserves this reading:
  what it does when the thing it checks is absent.

## Steps

- **58a. Every check runs, or fails.** Pinned versions of the tools in CI
  (`scripts/install-tools.sh`), and one variable CI sets
  (`QED_REQUIRE_TOOLS=1`, in place of a switch per script) with which a
  missing tool is a failure instead of a skip, in every
  `scripts/check-*.sh` and in the tests that call tools. ruff and
  `check-mcp.sh` first: they close the gaps above. **Done (2026-12-25)** for
  the scripts and CI: `scripts/lib-tools.sh` holds the switch, set for the
  whole workflow; `scripts/check-tools.sh` stops the job before the Rust
  tests when a tool they call is missing (they skip on a developer's
  machine); `scripts/python-tools.txt` pins ruff, mypy and bandit. The first
  run of the MCP checks found a type error in the generated server and an import
  test that no longer matched the fixture.
- **58b. Static checks per language**, on the committed outputs and on every
  fixture. **Python done (2026-12-25)** but for semgrep and pip-audit
  (`scripts/check-python-package.sh`), on the committed outputs of both
  cartridges. **C and `no_std` Rust done (2026-12-25)** but for the CERT C
  rules (`scripts/check-embedded.sh`): `gcc -fanalyzer`, the address and
  undefined-behaviour sanitizers in the behaviour tests, and clippy lints
  that leave no way to panic. Their one finding, arithmetic that could
  overflow, is accepted because the gate proves it cannot (R.Overflow): the
  first line, with MISRA's 8.7, of the register below
  (`scripts/accepted-findings.tsv`). **Rust services**: the same lints and no
  `unsafe`, on every model and profile
  (`scripts/check-generated-services.sh`); their libraries have
  one list of exact versions, written into every service as `versions.lock`
  and used by its container's build, and audited in CI with qed's own
  (`scripts/service-versions.sh`, cargo-deny). The first audit
  (2026-12-25) found no vulnerability, and that `chrono` is no longer
  maintained: `jiff` took its place the same day. Alone, it would have
  loosened what a service accepts, since it reads `2026-12-24T23:30-05:00` as a
  day and drops the time; a service with dates now has a type for them that
  reads a day in one way.
  **Kubernetes manifests and container files done (2026-12-25)**
  (`scripts/check-deployments.sh`, Checkov, offline): secrets are now files
  instead of environment variables, and the user of the container is fixed;
  four rules are accepted with their reasons. The scanner knows no Compose
  file and no version: the local database was ten maintenance releases
  behind. *To do*: images checked for newer releases. **SQL done
  (2026-12-25)** by a test instead of a linter, whose rules judge migrations:
  in every generated service, each statement is a text fixed when it is
  compiled, so values can only be its parameters. The register showed its use at once: the reason
  that holds for embedded code (no arithmetic overflows, proved by the gate)
  is false for a service, whose integers may have no range, and a release
  build stored a total that had wrapped around. Services now check for
  overflow as they run. Free tools that run without sending the code anywhere; rules
  pinned with the tool's version.

  | Language | First | To evaluate |
  | --- | --- | --- |
  | Python | ruff (security rules `S` and `RUF` included), `mypy --strict`, bandit, semgrep (`p/python`, metrics off), pip-audit | |
  | Rust | clippy with chosen `restriction` lints (`unwrap_used`, `panic`, `indexing_slicing`, `arithmetic_side_effects`), `unsafe_code` forbidden, cargo-deny (advisories, licences, sources) | CodeQL for Rust, cargo-geiger |
  | C | `gcc -fanalyzer`, address and undefined-behaviour sanitizers in the conformance tests | clang-tidy with its `cert-*` checks, cppcheck's CERT addon |
  | SystemVerilog | the present checks | Verible's linter, assertions written from CWE's hardware weaknesses |
  | SQL | squawk | a check that every statement binds its values |
  | Compose, Kubernetes, containers | one of Trivy, Checkov or kube-linter | hadolint for container files |
  | Every output, and qed's repository | gitleaks (secrets, in the files and the history) | zizmor for the workflows |

  Each finding ends in one of two ways: the cartridge is fixed, or the rule
  is turned off for a written reason, kept as the MISRA deviations are: a
  register of accepted findings (tool, rule, path, reason), and a finding
  that is not in it fails the check. A practice taken from the downstream
  project, with its rule for audits: a vulnerable dependency fails the
  build when a fixed version exists.
  No suppression comments in generated code without such a reason. The
  same configuration is generated with the package, so a project that runs
  these tools sees no finding either.
- **58c. Sensitive data in the language.** **First slice done
  (2026-12-25)**: the maintainer chose two endings of an attribute's line,
  `, personal data` and `, secret`. The gate checks them (S.Sensitive,
  R.Secret: nothing in the model names a secret, by a walk of its canonical
  form); a cartridge declares the marks it protects and is refused the model
  otherwise (`Cartridge::protects`); the Rust services and the Firestore stores protect personal data;
  removing a mark is a hazard; the documentation page lists the marked values.
  **Secrets in Rust services done (2026-12-25)**: a table of its own for each,
  with an Argon2id hash and the wrong guesses, an operation of the platform
  model that checks a guess, five wrong ones before a wait
  (`scripts/e2e-secrets.sh`, twenty guesses at once included). *To do*: a limit
  across objects and callers (58d), secrets in Firestore, personal data in MCP, and in `no_std` Rust, whose
  objects print whole. As first planned: an attribute says what it holds;
  the words are to be designed (for example `- email: personal text of at
  most 254 characters`, `- access code: secret text of …`), as the
  classification step 33 plans. Then, from the model alone:
  - the *gate* refuses a secret in a query's answer, in a tool's result or
    in an order of sorting, and asks for a reason where personal data
    leaves the system;
  - the *cartridges* leave both out of logs, traces and errors, with a type
    whose printed form is `[redacted]`, so that a mistake prints nothing;
  - a *password* is never stored: only its hash (Argon2id), or better none,
    with an identity provider (step 39);
  - what "anonymised" means is stated each time, since the words differ in
    law and effect: left out, masked (`j…@example.org`), replaced by a
    keyed pseudonym (still personal data), or aggregated.
  For MCP servers, found on 2026-12-26: a tool takes its values as the
  parameters of an operation, and only the attributes of a class can be marked. So
  the mark is needed on parameters too (`with email (text of at most 254
  characters, personal data)`, or by the kind of the value, step 59), of queries
  and events as well. Then the server's own refusals must not repeat them:
  pydantic's messages quote the argument (`input_value=…`), unless its
  model is told to hide it (`hide_input_in_errors`).
- **58d. Inputs and injections, by construction.** For each target, every
  way in is listed (body, path, query string, tool argument, document read
  back, environment) with the check it passes. Rules of the platform gate:
  - every text and list that comes from outside has a maximum, and every
    integer a range, so that the gate proves the arithmetic of services as
    it does that of embedded code, and an overflow is a refusal with a
    reason instead of a failed request;
  - every request has a size and a time limit, every list a page. **Size and
    time done for Rust services (2026-12-25)**: 1 MiB, 30 seconds, and 25 for a
    statement of the database, tried with a held lock and with a body that
    never ends (`scripts/e2e-secrets.sh`). **Lists of a class in pages of 100**,
    asked by the maintainer the same day: `{"items", "next"}`, a shape that
    breaks a client of the former array rather than show it a part unsaid. **A
    text without a maximum is a warning** where a target takes texts from
    outside (`Gen.TextMaximum`), and qed's own models have them. *To do*:
    queries in pages, calls per caller,
    the same for MCP servers, and limits set in the profile;
  - values reach an interpreter only through its own binding: SQL
    parameters, checked document paths, no shell, no `eval`; log fields are
    structured, so a line break in a value cannot forge a line;
  - identifiers written into SQL, YAML or code come from the model and pass
    the target model's quoting. Descriptions of the model are data as well:
    a hostile one must not end a comment or a string (models may come from
    others, and be written by an LLM). **Found and fixed on 2026-12-25** in
    both Python generators: a description holding `"""` ended its docstring
    and the rest ran as code when the package was imported. The other
    targets held against the same text. Each Python cartridge now has a test
    with hostile descriptions (`tests/hostile.rs`), and one test runs every
    other generator on a harmless and a hostile version of the same models
    (`crates/harness/tests/hostile.rs`): without comments and strings, the
    code must be the same. It covers descriptions, initial values, rules,
    conditions of queries and text formats. Writing it found a second hole:
    a text with `"#` in a query's condition ended the Rust raw string around
    the SQL, and what followed was compiled. Names cannot carry such text
    (letters and digits only, S.Identifier); profile settings are open;
  - for MCP, a tool's description and its result are read by an LLM: text
    that came from users is marked as data.
- **58e. Hostile tests, generated from the model.** Out-of-range, oversized
  and mistyped values, unknown fields, SQL and path fragments, line breaks,
  and a *canary*: a distinct value placed in every sensitive attribute, then
  searched for in all logs, errors and answers. Property tests from the
  schema (Schemathesis for HTTP) and fuzzing of the parsers after that.
- **58f. The checks are checked.** For each rule, a deliberately broken
  cartridge output (a value pasted into SQL, a secret logged, a limit
  removed) that CI must catch, as the formal proofs do with their mutant.
  The list of calls no output may hold (`eval`, `exec`, `pickle`, a shell,
  an XML parser that resolves entities) is tested the same way.
  Without it, a silent tool looks like clean code.
- **58g. In the user's pipeline.** `qed check PROFILE` runs the profile's
  tools when present and says which are missing; the CI definitions that
  step 30 generates include them, with results as SARIF where the forge
  shows them on a pull request.

## Order

58a and the first column of 58b come first: small, and useful alone. 58c is
the one that changes the language, and what linters cannot replace. 58d and
58e follow target by target, services and Python stores first, since they
face untrusted users; 58f goes with each rule as it is added.

## Related steps

- Step 33 (quality attributes): finds the security problems of a *model*;
  this step checks the *code* made from it. They share the classification.
- Steps 36 and 39: who may do what, and authentication.
- Step 41: the stereotypes a classification may use.
- Step 46: vulnerable *dependencies*; 58b only runs the audits.
- Step 30: the pipelines.

## What it does not promise

Static tools find known patterns; they prove little. `gcc -fanalyzer`, by
its own manual, is neither sound nor complete. "No findings" is
evidence, not proof. The strong claims stay with what is proved (the gate,
Frama-C, the formal hardware checks) and with what cannot be written because
the generator has no form for it. A person still reviews the design:
threat models are not generated.

## Checks

- CI fails when a tool is missing, and lists the tools that ran with their
  versions.
- No finding on any committed output or fixture, beyond the listed
  deviations.
- Each broken output of 58f is caught by the rule meant for it.
- The canary never appears.
- A report per release: findings by tool and target, deviations with their
  reasons.

## Sources

- GCC manual, [static analyzer options](https://gcc.gnu.org/onlinedocs/gcc/Static-Analyzer-Options.html).
- [Ruff's rules](https://docs.astral.sh/ruff/rules/) (the `S` group is a
  port of flake8-bandit); how to
  [enable them](https://pydevtools.com/handbook/how-to/how-to-enable-ruff-security-rules/).
- GitHub, [CodeQL for Rust in public preview](https://github.blog/changelog/2025-07-01-codeql-support-for-rust-now-in-public-preview)
  (July 2025; its present state is to be checked) and its
  [queries](https://docs.github.com/en/code-security/reference/code-scanning/codeql/codeql-queries/rust-built-in-queries).
- [Squawk](https://github.com/sbdchd/squawk), a linter for PostgreSQL
  migrations.
- [Don't CWEAT It](https://arxiv.org/abs/2209.01291): static scanners for
  hardware weaknesses (CWE) on Verilog sources.

The other tools named here are candidates known by reputation; their fit is
to be measured in 58b.
