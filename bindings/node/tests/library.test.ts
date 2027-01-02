/** What a program relies on when it reads models it did not write. */

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import * as qed from "qedra";
import { Model, encode } from "qedra/qed-types";

const SHOP = `Model Shop, version 1, uses Catalog.

An Order has:
  - product: reference to Product
  - quantity: integer from 1 to 99, initially 1
`;
const CATALOG = `Model Catalog, version 1.

A Product has:
  - code: text of at most 9 characters
`;
const TEXTS = { "shop.tuml": SHOP, "catalog.tuml": CATALOG };

function slowGate(): string {
  const gate = join(mkdtempSync(join(tmpdir(), "qed-gate-")), "qed-check");
  const script = '#!/bin/sh\n[ "$1" = --version ] && exit 2\nexec sleep 600\n';
  writeFileSync(gate, script, { mode: 0o755 });
  return gate;
}

test("named texts resolve each other", async () => {
  const checked = await new qed.Workspace(TEXTS).check("shop.tuml");
  assert.equal(checked.verdict, qed.Verdict.Passes);
  assert.match(checked.gate ?? "", /^qed-check /);
  const alone = await new qed.Workspace({ "shop.tuml": SHOP }).check(
    "shop.tuml",
  );
  assert.equal(alone.verdict, "Fails");
});

test("facts are judged, the unknown ones too", async () => {
  const model = `Model Stairs, version 1.

A Step has:
  - tread: optional measure in millimetres from 0 to 2000
  - riser: measure in millimetres from 0 to 2000

Rule "deep enough" for a Step:
  the tread is at least 280 millimetres.

Rule "low enough" for a Step:
  the riser is at most 190 millimetres.
`;
  const step = (tread: qed.FactValue, riser: qed.FactValue): qed.Fact => ({
    class: "Step",
    values: { tread, riser },
  });
  const { judgements } = await new qed.Workspace({
    "stairs.tuml": model,
  }).evaluate("stairs.tuml", [
    { ...step(265, 180n), name: "first" },
    { ...step(new qed.Unknown("not drawn"), 200), name: "second" },
    {
      ...step(
        new qed.Within(282, { limit: 5 }, "a tape"),
        new qed.Within(180, { percent: 1 }),
      ),
      name: "third",
    },
  ]);
  const said = judgements.map((j) => [j.object, j.outcome]);
  assert.deepEqual(said, [
    ["first", qed.Outcome.Fails],
    ["first", qed.Outcome.Holds],
    ["second", qed.Outcome.Undecided],
    ["second", qed.Outcome.Fails],
    ["third", qed.Outcome.Undecided],
    ["third", qed.Outcome.Holds],
  ]);
  assert.match(JSON.stringify(judgements[4]), /give or take 5, a tape/);
  assert.match(JSON.stringify(judgements[2]), /not drawn/);
});

test("a person is asked and answers", async () => {
  const model = `Model Shelves, version 1.

A Board has:
  - span: measure in metres with 2 decimals from 0 to 4

Rule "short enough" for a Board:
  the span is at most 1.2.
`;
  const workspace = new qed.Workspace({ "shelves.tuml": model });
  const { inquiries } = await workspace.inquire("shelves.tuml", [
    { class: "Board", name: "b", values: {} },
  ]);
  assert.deepEqual(
    inquiries.map((i) => i.question),
    ["What is the span of Board b, in metres, from 0 to 4?"],
  );
  const read = await workspace.answer(
    "shelves.tuml",
    "Board",
    "span",
    "about 110 centimetres",
  );
  assert.equal(read.said, "from 1 to 1.2 metres");
  const refused = await workspace.answer("shelves.tuml", "Board", "span", "?");
  assert.match(refused.refusal ?? "", /write a number/);
});

test("problems are values", async () => {
  const texts = {
    ...TEXTS,
    "shop.tuml": SHOP.replace("Product\n", "Prodct\n"),
  };
  const { problems } = await new qed.Workspace(texts).check("shop.tuml");
  const [problem] = problems;
  assert(problem && problems.length === 1);
  assert.equal(problem.severity, qed.Severity.Error);
  assert.deepEqual(problem.location, {
    file: "shop.tuml",
    line: 4,
    column: 27,
  });
  assert.equal(problem.fixes[0]?.edit.text, "Product");
  assert(Object.isFrozen(problem) && Object.isFrozen(problems));
});

test("documents are data", async () => {
  const { content } = await new qed.Workspace(TEXTS).parse("shop.tuml");
  assert(content);
  const model: Model = qed.load(content);
  assert.deepEqual(model.uses, ["Catalog"]);
  assert.equal(model.classes[0]?.attrs[1]?.range?.max, 99n);
  // The types keep qed's own JSON, byte for byte.
  assert.equal(encode(Model, model), content.json);
});

test("without a gate nothing passes", async () => {
  const workspace = new qed.Workspace(TEXTS, { gateless: true });
  const checked = await workspace.check("shop.tuml");
  assert.equal(checked.verdict, "NotChecked");
  assert.equal(checked.gate, null);
});

test("misuse is an error", async () => {
  const workspace = new qed.Workspace(TEXTS);
  const misuse = (message: RegExp) => ({ name: "MisuseError", message });
  await assert.rejects(workspace.check("no.tuml"), misuse(/no text named no/));
  await assert.rejects(
    workspace.context("shop.tuml", "Everything" as never),
    misuse(/no value it may have/),
  );
  await assert.rejects(workspace.check(3 as never), misuse(/String/));
  for (const milliseconds of [0, 1.5, NaN, -1]) {
    assert.throws(
      () => new qed.Workspace(TEXTS, { milliseconds }),
      qed.MisuseError,
    );
  }
  assert.throws(
    () => new qed.Workspace(TEXTS, { gate: "/no", gateless: true }),
    misuse(/gateless/),
  );
  const nowhere = new qed.Workspace(TEXTS, { gate: "/no/such/gate" });
  await assert.rejects(nowhere.check("shop.tuml"), qed.GateFailedError);
  for (const error of [qed.MisuseError, qed.TimeLimitError, qed.FaultError]) {
    assert(new error("x") instanceof qed.QedError);
  }
});

const posix = { skip: process.platform === "win32" && "a shell script" };

test(
  "a call ends at its time limit, and the program goes on",
  posix,
  async () => {
    const settings = { gate: slowGate(), milliseconds: 500 };
    const workspace = new qed.Workspace(TEXTS, settings);
    let ticks = 0;
    const clock = setInterval(() => (ticks += 1), 20);
    const start = performance.now();
    await assert.rejects(workspace.check("shop.tuml"), {
      name: "TimeLimitError",
      message: /500 milliseconds/,
    });
    clearInterval(clock);
    assert(performance.now() - start < 30_000);
    assert(ticks > 3, `${ticks}`);
  },
);

test("a signal stops a call", posix, async () => {
  const settings = { gate: slowGate(), milliseconds: 600_000 };
  const workspace = new qed.Workspace(TEXTS, settings);
  const signal = AbortSignal.timeout(300);
  const stopped = workspace.check("shop.tuml", [], { signal });
  await assert.rejects(stopped, { name: "TimeoutError" });
  // One that is over already stops it before it begins.
  const again = workspace.check("shop.tuml", [], { signal });
  await assert.rejects(again, { name: "TimeoutError" });
});

test("hostile texts do not end the program", async () => {
  const deep = `${SHOP}\nRule "r" for an Order:\n  ${"(".repeat(100_000)}the quantity.\n`;
  const names = Array.from({ length: 40 }, (_, n) =>
    n === 0 ? "quantity" : `q${"a".repeat(n)}`,
  );
  const doubling =
    SHOP +
    names
      .map(
        (q, n) =>
          `\nThe q${"a".repeat(n + 1)} of an Order is the ${q} times the ${q}.\n`,
      )
      .join("");
  for (const text of [
    deep,
    doubling,
    "\0",
    "(".repeat(1000),
    "Model",
    "\ud800",
  ]) {
    const workspace = new qed.Workspace({ ...TEXTS, "shop.tuml": text });
    assert.equal((await workspace.check("shop.tuml")).verdict, "Fails");
    assert.equal((await workspace.apply("shop.tuml", text, true)).text, null);
    await workspace.fmt("shop.tuml");
    await workspace.irLower("shop.tuml");
  }
  const small = new qed.Workspace(TEXTS, { textBytes: 10 });
  assert.equal((await small.check("shop.tuml")).verdict, "Fails");
});

test("a panic is an error and says nothing else", () => {
  // In a process of its own, whose standard error is read.
  const runtime = new URL("./runtime.js", import.meta.resolve("qedra"));
  const program = `
    import { panic } from ${JSON.stringify(runtime.href)};
    import { Workspace } from "qedra";
    await panic().catch((e) => console.log(e.name, e.message));
    const ws = new Workspace({ "m.tuml": "Model M, version 1.\\n" });
    console.log((await ws.parse("m.tuml")).reads);`;
  const done = spawnSync(
    process.execPath,
    ["--input-type=module", "--eval", program],
    { encoding: "utf8" },
  );
  assert.match(done.stdout, /^FaultError .*as asked/);
  assert(done.stdout.endsWith("true\n"), done.stdout);
  assert.equal(done.stderr, "");
});

test("many calls share a workspace", async () => {
  const workspace = new qed.Workspace(TEXTS);
  const expected = await workspace.check("shop.tuml");
  const calls = Array.from({ length: 100 }, () => workspace.check("shop.tuml"));
  for (const checked of await Promise.all(calls)) {
    assert.deepEqual(checked, expected);
  }
});

test("a patch gives the new text and its review", async () => {
  const patch = `Patch for Shop, version 1.

Add:
  An Order has:
    - note: text of at most 9 characters
`;
  const workspace = new qed.Workspace(TEXTS);
  const applied = await workspace.apply("shop.tuml", patch);
  assert.equal(applied.verdict, qed.Verdict.Passes);
  assert.match(applied.text ?? "", /note/);
  assert.deepEqual(
    applied.texts.map((t) => t.path),
    ["shop.tuml"],
  );
  const reviewed = await workspace.review("shop.tuml", patch);
  assert.match(reviewed.page ?? "", /note/);
});

test("a change is data, enough for one sentence", async () => {
  const workspace = new qed.Workspace(TEXTS);
  const text = SHOP.replace("from 1 to 99", "from 1 to 50");
  const { changes, reads } = await workspace.diff("shop.tuml", text);
  assert(reads);
  const [change] = changes;
  assert.equal(changes.length, 1);
  assert.equal(change?.alteration, qed.Alteration.Changed);
  assert.equal(change.kind, qed.ElementKind.Attribute);
  assert.equal(change.new?.name, "quantity");
  assert.equal(change.hazards[0]?.stake, qed.Stake.Data);
  const [bound] = change.differences;
  assert.equal(bound?.property, "range");
  assert.equal(bound.effect, qed.Strictness.Stricter);
  assert.deepEqual(
    [bound.old?.relation, bound.old?.value, bound.new?.value],
    [qed.Relation.AtMost, "99", "50"],
  );
});

test("a question, and patches written for another day", async () => {
  const workspace = new qed.Workspace(TEXTS);
  const asked = await workspace.ask("shop.tuml", "Where is Product used?");
  assert(asked.answered);
  assert.match(asked.text ?? "", /product: reference to Product/);
  const adding = (line: string): string =>
    `Patch for Shop, version 1.\n\nAdd:\n  An Order has:\n    - ${line}\n`;
  const note = adding("note: text of at most 9 characters");
  const wrong = adding("weight: integer from 1 to 9, initially 0");
  const all = await workspace.applyAll("shop.tuml", [note, wrong]);
  assert.deepEqual([...all.applied], [0]);
  assert.equal(all.held[0]?.problems[0]?.rule, "R.InitialRange");
  const rebased = await workspace.rebase("shop.tuml", note, SHOP);
  assert(rebased.kept);
  assert.match(rebased.patch ?? "", /Written against:/);
});

test("a data file, read and edited by the grammar that prints it", async () => {
  const project = join(process.env["QED_ROOT"] ?? "", "examples/exchange");
  const names = [
    "data/stock.cat",
    "grammars/catalogue.print.ebnf",
    "metamodels/catalogue.tuml",
  ] as const;
  const text = (name: string): string =>
    readFileSync(join(project, name), "utf8");
  const workspace = new qed.Workspace(
    Object.fromEntries(names.map((name) => [name, text(name)])),
  );
  const read = await workspace.readData(...names);
  assert.equal(read.json, text("data/stock.json"));
  const edited = await workspace.editData(...names, text("data/edits.json"));
  assert.equal(edited.text, text("data/edited.cat"));
  assert.equal(edited.json, text("data/report.json"));
  const refused = await workspace.editData(...names, '{"remove": ["#10"]}');
  assert.match(refused.problems[0]?.message ?? "", /still referred to by/);
});
