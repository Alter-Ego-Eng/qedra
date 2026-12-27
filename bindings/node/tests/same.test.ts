/**
 * The library gives what the command prints, byte for byte. The cases are
 * those of `bindings/cases.json`, which every binding runs. QED names the
 * command.
 */

import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, relative, sep } from "node:path";
import { test } from "node:test";

import { Workspace } from "qedra";

const ROOT = process.env["QED_ROOT"] ?? join(import.meta.dirname, "../../..");
const QED = process.env["QED"] ?? join(ROOT, "target/debug/qed");
const GATE = process.env["QED_GATE"] ?? "";

type Texts = Record<string, string>;
type Made = string | Texts;

interface Call {
  readonly operation: string;
  readonly arguments: Readonly<Record<string, unknown>>;
  readonly command: readonly string[];
  readonly gives: string;
  readonly written?: string;
  readonly once?: boolean;
  readonly leading?: string;
}

interface Group {
  readonly sessions?: readonly string[];
  readonly directory?: string;
  readonly files?: string;
  readonly with?: string;
  readonly profiles?: boolean;
  readonly texts?: readonly string[];
  readonly facts?: boolean;
  readonly calls: readonly Call[];
}

interface Given {
  readonly texts: Texts;
  readonly file: string;
  readonly patch: string | null;
}

function texts(directory: string, ends: string): Texts {
  const names = readdirSync(join(ROOT, directory)).sort();
  return Object.fromEntries(
    names
      .filter((name) => name.endsWith(ends))
      .map((name) => [name, readFileSync(join(ROOT, directory, name), "utf8")]),
  );
}

function* cases(group: Group): Generator<Given> {
  for (const session of group.sessions ?? []) {
    const directory = `model/sessions/${session}`;
    const model = readFileSync(join(ROOT, directory, "model"), "utf8").trim();
    for (const patch of Object.values(texts(directory, ".tpatch"))) {
      const all = texts(dirname(model), ".tuml");
      yield { texts: all, file: basename(model), patch };
    }
  }
  if (group.directory === undefined) return;
  const files = texts(group.directory, group.files ?? "");
  const every = { ...files, ...(group.with ? texts(group.with, ".tuml") : {}) };
  for (const name of group.texts ?? []) {
    every[name] = readFileSync(join(ROOT, group.directory, name), "utf8");
  }
  if (group.profiles) {
    for (const [name, text] of Object.entries(texts("profiles", ".toml"))) {
      every[`profiles/${name}`] = text;
    }
  }
  for (const file of Object.keys(files)) {
    if (group.facts) {
      // The facts of a model are beside it.
      const beside = file.replace(/\.tuml$/, ".json");
      const facts = readFileSync(join(ROOT, group.directory, beside), "utf8");
      yield { texts: { ...every, "facts.json": facts }, file, patch: null };
      continue;
    }
    yield { texts: every, file, patch: null };
  }
}

function under(directory: string): Texts {
  if (!existsSync(directory)) return {};
  return Object.fromEntries(
    readdirSync(directory, { recursive: true, withFileTypes: true })
      .filter((entry) => entry.isFile())
      .map((entry) => join(entry.parentPath, entry.name))
      .map((path) => [
        relative(directory, path).replaceAll(sep, "/"),
        readFileSync(path, "utf8"),
      ]),
  );
}

/** What the command prints or writes for the same call. */
async function command(given: Given, call: Call): Promise<Made> {
  const directory = mkdtempSync(join(tmpdir(), "qed-same-"));
  try {
    for (const [name, text] of Object.entries(given.texts)) {
      mkdirSync(dirname(join(directory, name)), { recursive: true });
      writeFileSync(join(directory, name), text);
    }
    if (given.patch !== null) {
      writeFileSync(join(directory, "patch"), given.patch);
    }
    const put = (word: string): string => word.replace("{file}", given.file);
    const [refused, printed] = await new Promise<[boolean, string]>((done) => {
      execFile(
        QED,
        call.command.map(put),
        {
          cwd: directory,
          env: { ...process.env, QED_CHECK: GATE },
          maxBuffer: 2 ** 30,
        },
        (error, stdout) => done([error !== null, stdout]),
      );
    });
    // A command that refuses writes nothing, or not all.
    if (call.gives === "files") {
      return refused ? {} : under(join(directory, "out"));
    }
    if (call.written !== undefined) {
      const path = join(directory, put(call.written));
      return refused ? "" : readFileSync(path, "utf8");
    }
    return printed;
  } finally {
    rmSync(directory, { recursive: true });
  }
}

/** The parameters of each operation, in their order. */
const PARAMETERS = [
  "file",
  "text",
  "question",
  "limit",
  "patch",
  "patches",
  "base",
  "fix",
  "canonical",
  "profile",
  "profiles",
  "detail",
  "facts",
  "closed",
  "personal",
];

async function library(
  workspace: Workspace,
  given: Given,
  call: Call,
): Promise<Made> {
  const words = new Map<unknown, unknown>([
    ["{file}", given.file],
    ["{patch}", given.patch],
    ["{facts}", JSON.parse(given.texts["facts.json"] ?? "null")],
  ]);
  const asGiven = (value: unknown): unknown => {
    if (Array.isArray(value)) return value.map(asGiven);
    // `text:NAME` is the text of that name.
    if (typeof value === "string" && value.startsWith("text:")) {
      return given.texts[value.slice("text:".length)];
    }
    return words.get(value) ?? value;
  };
  const values = PARAMETERS.filter((name) => name in call.arguments).map(
    (name) => asGiven(call.arguments[name]),
  );
  const name = call.operation.replace(/_(.)/g, (_, c: string) =>
    c.toUpperCase(),
  );
  const methods = workspace as unknown as Record<
    string,
    (...values: unknown[]) => Promise<Record<string, unknown>>
  >;
  const result = await methods[name]?.(...values);
  assert(result, name);
  const made = result[call.gives];
  if (call.gives === "files") {
    const files = made as readonly { path: string; text: string }[];
    return Object.fromEntries(files.map((f) => [f.path, f.text]));
  }
  if (typeof made === "object" && made !== null && "json" in made) {
    return made.json as string;
  }
  return (made as string | null) ?? "";
}

const groups = JSON.parse(
  readFileSync(join(ROOT, "bindings/cases.json"), "utf8"),
) as Group[];
for (const group of groups) {
  test(`as the command: ${group.directory ?? "sessions"}`, async () => {
    let count = 0;
    let number = 0;
    for (const given of cases(group)) {
      const workspace = new Workspace(given.texts, { milliseconds: 600_000 });
      const calls = group.calls.filter((call) => number === 0 || !call.once);
      number += 1;
      count += calls.length;
      await Promise.all(
        calls.map(async (call) => {
          let [made, printed] = await Promise.all([
            library(workspace, given, call),
            command(given, call),
          ]);
          if (
            call.leading !== undefined &&
            typeof made === "string" &&
            typeof printed === "string"
          ) {
            // `qed check .` names a file with the directory it was given.
            made = made.replaceAll(call.leading, "");
            printed = printed.replaceAll(call.leading, "");
          }
          assert.deepEqual(made, printed, `${given.file} ${call.command}`);
        }),
      );
    }
    assert(count > 0);
  });
}
