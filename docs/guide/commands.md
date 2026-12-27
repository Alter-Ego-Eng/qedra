# Command cartridges

A cartridge built into qed is Rust code compiled into `qed`. A **command
cartridge** is a program outside qed, in any language, that a profile names:
qed gives it the model, it answers with files. Its code stays where it is
written, and qed treats its output as it treats any cartridge's: written
under the output directory, compared by `qed gen --check`, and refused when
two runs on the same model differ (step 49).

A generator that only turns what the model says into texts needs no program: it can be
[written in qed](own-cartridge.md) and kept outside it too, checked by qed's
own gates. A command cartridge is for what must be computed, run or written as
bytes.

## The profile

```toml
name = "plates"
cartridges = ["plates"]

[commands.plates]
program = ["python3", "tools/plates.py"]
timeout_seconds = 600        # optional: no limit when left out
rerun = "on-check"           # optional: "always" (the default) or "on-check"
```

- Each `[commands.NAME]` is named in `cartridges`, in the order it runs
  among the others; a name of a cartridge built into qed is refused.
- `program` is the program and its arguments, run from the current
  directory. `{profile_dir}` in any of them stands for the directory of the
  profile's file ([profiles that travel](#profiles-that-travel)). Pin it
  (`sha256`): a profile that runs a program that changes generates
  something else.
- `timeout_seconds` stops a run that takes longer.
- `rerun`: qed runs the program twice and compares the files byte for byte.
  A program whose runs take minutes can set `"on-check"`: the second run
  then happens only with `qed gen --check`, as in CI.

`qed gen plates --model home.tuml` checks the model with the gate, then
writes the files under `generated/plates/home/plates/` (or `--out DIR`).

## What the program reads

One JSON object on its standard input, in canonical form (sorted keys):

```json
{
  "format": "qed.command.v1",
  "cartridge": "plates",
  "model": { "name": "Home", "classes": [], "instances": [] },
  "profile": { "name": "plates", "commands": [] }
}
```

- `model` is the IR of the model ([IR schema](../reference/ir.v1.schema.json)),
  with the classes, enumerations, associations and instances of the models it
  uses, so a model of [instances](instances.md) arrives with its classes.
- `profile` is the profile as a model
  ([profile schema](../reference/profile.v1.schema.json)).

## What the program writes

One JSON object on its standard output, then exit code 0:

```json
{
  "format": "qed.command.v1",
  "files": [
    { "path": "index.svg", "text": "<svg …>" },
    { "path": "plates/cover.png", "base64": "iVBORw0KGgo…" }
  ],
  "refusals": []
}
```

- Each file has a relative `path` inside the output (no `..`, no leading
  `/`), written once, and either `text` or `base64` (raster images and other
  bytes).
- `refusals` (`{"element": "Courtyard", "reason": "…"}`) say what the
  program cannot generate; any refusal fails the generation with them, and
  nothing is written.
- A program that exits with another code fails the generation, with what it
  wrote on standard error.

Every choice the program makes must come from its input: a random drawing
takes its seed from the model or the profile, never from the clock or the
system, or the second run gives other bytes and qed refuses it.

## The protocol and its schemas

`qed.command.v1` has a JSON Schema for each direction, published with the
other schemas in `docs/reference` (`qed schema --dir docs/reference`
writes them, CI checks them):

- [command-input.v1.schema.json](../reference/command-input.v1.schema.json):
  what the program reads; its `model` and `profile` refer to the
  [IR schema](../reference/ir.v1.schema.json) and the
  [profile schema](../reference/profile.v1.schema.json).
- [command-output.v1.schema.json](../reference/command-output.v1.schema.json):
  what the program writes; a file's `path` must match the schema's
  `pattern` (relative, `/` between its parts, none empty, `.` or `..`, no
  backslash), and a file has `text` or `base64`, not both.

**Compatibility.** Within `qed.command.v1`, fields are only added, never
removed, renamed or given another meaning. A program ignores the input
fields it does not know, so a newer qed can run it; qed ignores output
fields it does not know (`qed command-test` warns of them, in case of a
typo). A change that is not an addition is a new format,
`qed.command.v2`, and qed will keep running v1 programs.

## Profiles that travel

A project that keeps its models outside qed keeps its profile and its
programs with them, in its own repository, and names the profile by its
path:

```text
aerial/                     the project's repository
  models/plant.tuml
  qed/plates.toml           the profile
  cartridges/plates.py      the command cartridge
```

```toml
name = "plates"
cartridges = ["plates"]

[commands.plates]
program = ["python3", "{profile_dir}/../cartridges/plates.py"]
pinned = "{profile_dir}/../cartridges/plates.py"
sha256 = "9f2c…"             # 64 hexadecimal digits, as sha256sum prints them
```

```sh
qed gen --profile-file qed/plates.toml --model models/plant.tuml --out generated
qed gen --profile-file qed/plates.toml --model models/plant.tuml --out generated --check
```

- `{profile_dir}` in `program` (and in `pinned`) is replaced by the
  absolute directory of the profile's file, so the profile runs from
  wherever qed is run. Paths without it are left as written: they are
  found from the current directory, or on `PATH`, as before. qed chose
  the placeholder over resolving every relative path, so `python3` and
  existing profiles keep their meaning. The program still runs in the
  current directory, and its input shows `program` as written, with the
  placeholder, so the input is the same on every machine.
- Without `--out`, files go to `generated/NAME/<model>/<cartridge>/`
  under the current directory, `NAME` being the profile's `name`.
- `sha256` pins the program: before each run, qed hashes the pinned file
  and refuses to run it when the hash differs, with both hashes:

  ```text
  command `plates`: /…/cartridges/plates.py is not the pinned program: its sha256 is 4be1…, the profile pins 9f2c…; review the change, then pin it with `sha256 = "4be1…"`
  ```

  The pinned file is `pinned`, or the program itself (`program[0]`) when
  `pinned` is left out, which must then be a path: a hash of `python3`'s
  name pins nothing, and qed says so. The input, the pinned file and the
  two-run comparison together make a run repeatable; pin what the program
  imports as well by making it one file, or by pinning a lock file it
  checks itself.

## The conformance test

`qed command-test` runs a program as `qed gen` would, on a model of yours,
and reports every rule of the protocol it breaks, not only the first:

```sh
qed command-test --profile-file qed/plates.toml --model models/plant.tuml
qed command-test plates --model home.tuml --cartridge plates --format json
```

It runs each command of the profile (or `--cartridge NAME`) twice,
whatever `rerun` says, and checks the output against the output schema.
Each problem names its rule and where it is in the output:

```text
plates: error[command.path] files[2].path: the path "../outside.txt" is not a relative path inside the output
plates: warning[command.unknown-field] notes: "notes" is not a field of qed.command.v1; qed ignores it
```

| Rule | Broken when |
| --- | --- |
| `command.program` | `{profile_dir}` is used by a profile that was not read from a file |
| `command.pinned` | the pinned file cannot be read, or its SHA-256 is not `sha256` |
| `command.run` | the program cannot be started |
| `command.timeout` | a run takes longer than `timeout_seconds` |
| `command.exit` | the program exits with another code than 0 (its standard error is shown) |
| `command.json` | the output is not one JSON object |
| `command.format` | `format` is not `qed.command.v1` |
| `command.files` | there is no `files` list, or a file has no `path` |
| `command.path` | a path is not a relative path inside the output |
| `command.content` | a file has neither or both of `text` and `base64`, or bad base64 |
| `command.duplicate` | a path is written twice |
| `command.refusals` | `refusals` is not a list of objects with an `element` and a `reason` |
| `command.refusal` | the program refuses the model (the generation would fail) |
| `command.refusal-element` | a refusal names no name or id of the input model, so it cannot be shown where it is |
| `command.deterministic` | two runs give different files (each is named) |
| `command.unknown-field` | a warning: a field the format does not have |

The command exits with 1 when any error is found; `--format json` prints
`{"format": "qed.command-test.v1", "passed": …, "commands": [{"cartridge",
"files", "problems": [{"rule", "at", "message", "severity"}]}]}` for CI.
Run it in the program's own CI, on a small model of the project, with
`qed` and its Lean gate (`qed-check`, or `QED_CHECK`) installed.
