/**
 * The example followed in a real browser, as somebody would: every flow of
 * its model, what the service refuses, what somebody else does meanwhile, and
 * axe on every screen and state, light and dark, wide and narrow.
 */

import { readFileSync } from "node:fs";
import { readFile } from "node:fs/promises";
import AxeBuilder from "@axe-core/playwright";
import { type Page, test as base, expect } from "@playwright/test";
import { HOSTILE, House, serve } from "./server.ts";

const headers = JSON.parse(readFileSync("app/headers.json", "utf8")) as {
  [name: string]: string;
};

interface Fixtures {
  readonly house: House;
  readonly url: string;
  /** What the page said is wrong, which every test expects to be nothing. */
  readonly complaints: string[];
}

const test = base.extend<Fixtures>({
  house: async ({}, use) => {
    await use(new House());
  },
  url: async ({ house }, use, info) => {
    const { dist = "app/dist" } = info.project.metadata as { dist?: string };
    const served = await serve(house, dist, headers);
    await use(served.url);
    served.close();
  },
  complaints: [
    async ({ page, url }, use) => {
      const found: string[] = [];
      page.on("pageerror", (e) => found.push(String(e)));
      page.on("console", (m) => {
        const expected = /Failed to load resource/.test(m.text());
        if (m.type() === "error" && !expected) found.push(m.text());
      });
      page.on("request", (r) => {
        if (!r.url().startsWith(url)) found.push(`asks ${r.url()}`);
      });
      page.on("dialog", (d) => {
        found.push(`dialog ${d.message()}`);
        void d.dismiss();
      });
      await use(found);
    },
    { auto: true },
  ],
});

test.afterEach(({ complaints }, info) => {
  if (!info.tags.includes("@complains")) expect(complaints).toEqual([]);
});

/** No fault of WCAG 2.2 A or AA that axe can find; a picture for people. */
async function fine(page: Page, name: string): Promise<void> {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    const { violations } = await new AxeBuilder({ page })
      .withTags([
        "wcag2a",
        "wcag2aa",
        "wcag21a",
        "wcag21aa",
        "wcag22aa",
        "best-practice",
      ])
      .analyze();
    expect(violations, `${name}, ${colorScheme}`).toEqual([]);
    const { project } = test.info();
    await page.screenshot({
      path: `screenshots/${project.name}/${name}-${colorScheme}.png`,
      fullPage: true,
    });
  }
  await page.emulateMedia({ colorScheme: "light" });
  const wide = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );
  expect(wide, `${name} is wider than the window`).toBeLessThanOrEqual(0);
}

async function signIn(
  page: Page,
  house: House,
  url: string,
  who = "ada",
): Promise<void> {
  await page.goto(url);
  await page.getByLabel("Address").fill(`${who}@example.org`);
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByText("Look at your mail").first()).toBeVisible();
  await page.goto(
    `${url}/sign-in/${house.links.get(`${who}@example.org`) ?? ""}`,
  );
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Your plans",
  );
}

async function open(
  page: Page,
  house: House,
  url: string,
  who?: string,
): Promise<void> {
  await signIn(page, house, url, who);
  await page.getByRole("button", { name: "House by the lake" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "House by the lake",
  );
  await unfoldAll(page);
}

const part = (page: Page, name: string) =>
  page.getByRole("region", { name, exact: true }).first();
/** Opens a panel that is folded to its title. */
async function unfold(page: Page, name: string): Promise<void> {
  const turn = part(page, name).getByRole("button", { name, exact: true });
  const open = await turn.first().getAttribute("aria-expanded");
  if (open === "false") await turn.first().click();
}
/** Everything a test needs is open, on a narrow window too. */
async function unfoldAll(page: Page): Promise<void> {
  const folded = page.locator('.panel > h2 > [aria-expanded="false"]');
  while ((await folded.count()) > 0) await folded.first().click();
}
/** Selects one more. */
const MORE = { modifiers: ["Shift" as const] };
const outline = (page: Page, name: string) =>
  part(page, "Floors")
    .locator(".pick")
    .and(page.getByText(name, { exact: true }));

test("somebody signs in with a link, and out", async ({ page, house, url }) => {
  await page.goto(url);
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  await fine(page, "sign-in");
  await page.getByRole("button", { name: "Send" }).click();
  await expect(page.getByLabel("Address")).toBeFocused();
  await expect(page.getByLabel("Address")).toHaveAttribute(
    "aria-invalid",
    "true",
  );
  await fine(page, "sign-in-wrong");
  await signIn(page, house, url);
  await fine(page, "plans");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
  expect(house.sessions.size).toBe(0);
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
});

test("one selection, whoever makes it", async ({ page, house, url }) => {
  await open(page, house, url);
  await fine(page, "plan");
  const kitchen = part(page, "Rooms").getByLabel("Select Kitchen");
  const details = part(page, "Selected");
  await expect(details).toContainText("Nothing is selected.");
  // In the drawing.
  await page.locator('[data-room="r1"]').click();
  await expect(kitchen).toBeChecked();
  await expect(outline(page, "Kitchen")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await expect(details).toContainText("400 cm");
  await expect(details).toContainText("Ground floor");
  // In the table and the outline.
  await part(page, "Rooms").getByLabel("Select Living room").check();
  await outline(page, "Kitchen").click(MORE);
  await expect(kitchen).not.toBeChecked();
  const accent = 'rect[fill="var(--color-accent)"]';
  await expect(page.locator(accent)).toHaveAttribute("data-room", "r2");
  await fine(page, "plan-selected");
  // A group hidden is hidden in all three.
  await part(page, "Floors").getByLabel("Show First floor").uncheck();
  await expect(page.locator('[data-room="r3"]')).toHaveCount(0);
  await expect(part(page, "Rooms").getByLabel("Select Bedroom")).toHaveCount(0);
  for (const all of await page
    .getByRole("button", { name: "Show everything" })
    .all()) {
    await all.click();
  }
});

test("a search leaves out what lacks a word, wherever it is shown", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  const find = part(page, "Find a room").getByLabel("Find a room");
  const table = part(page, "Rooms");
  const status = part(page, "Find a room").getByRole("status");
  await expect(table.getByLabel(/^Select /)).toHaveCount(4);
  // A word of the name, whatever its capitals and accents.
  await find.fill("KITCHÉN");
  await expect(table.getByLabel(/^Select /)).toHaveCount(1);
  await expect(table.getByLabel("Select Kitchen")).toBeVisible();
  await expect(status).toHaveText("1 of 4 found");
  // The outline leaves out what the table does.
  await expect(outline(page, "Kitchen")).toBeVisible();
  await expect(outline(page, "Bedroom")).toHaveCount(0);
  // Every word counts, and values besides the name: the use, in its words,
  // and the floor, by the name of the group.
  await find.fill("wc first");
  await expect(table.getByLabel(/^Select /)).toHaveCount(1);
  await expect(status).toHaveText("1 of 4 found");
  await find.fill("first");
  await expect(table.getByLabel(/^Select /)).toHaveCount(2);
  // Nobody has them all.
  await find.fill("kitchen first");
  await expect(table.getByLabel(/^Select /)).toHaveCount(0);
  await expect(status).toHaveText("No element has all these words.");
  await fine(page, "search");
  // Empty, everything is back.
  await find.fill("");
  await expect(table.getByLabel(/^Select /)).toHaveCount(4);
  await expect(status).toHaveText("");
});

test("what a search leaves out is left out of the drawing in three dimensions", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  const canvas = part(page, "House").locator("canvas");
  await expect(part(page, "House").locator("[aria-busy=false]")).toBeVisible();
  const picture = async (): Promise<string> =>
    (await canvas.screenshot()).toString("base64");
  const before = await picture();
  await part(page, "Find a room").getByLabel("Find a room").fill("kitchen");
  await expect.poll(picture).not.toBe(before);
});

test("a command, its reason, what it touched and the history", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  const form = part(page, "Widen the room");
  await expect(form).toHaveCount(0);
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name", { exact: true }).fill("Den");
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(rename.locator(".whole")).toHaveText(
    "Select one element first.",
  );
  await outline(page, "Bedroom").click();
  await unfold(page, "Widen the room");
  await form.getByLabel("By", { exact: true }).fill("400");
  await form.getByRole("button", { name: "Widen", exact: true }).click();
  await expect(form.getByText("At most 300 cm.")).toBeVisible();
  await expect(form.getByLabel("By", { exact: true })).toBeFocused();
  await expect(form.getByText("This is needed.")).toBeVisible();
  await fine(page, "command-wrong");
  expect(house.asked.filter((r) => r.path.endsWith("/changes"))).toHaveLength(
    0,
  );
  // The service refuses, at the value it names.
  await form.getByLabel("By", { exact: true }).fill("30");
  await form.getByLabel("Reason").fill("A larger bed");
  await form.getByRole("button", { name: "Widen", exact: true }).click();
  await expect(
    form.locator(".field", { hasText: "By" }).locator(".wrong"),
  ).toHaveText(`${HOSTILE} is in the way.`);
  await fine(page, "command-refused");
  await outline(page, "Living room").click();
  await form.getByRole("button", { name: "Widen", exact: true }).click();
  await expect(page.locator(".bar").getByText("Version 2 ·")).toBeVisible();
  await expect(page.locator(".heard")).toHaveText(
    "Version 2 is saved. Widened Living room by 30 cm Changed: Living room",
  );
  await expect(part(page, "Floors")).toContainText("just changed");
  const history = part(page, "History");
  await expect(page.locator(".did")).toHaveText("Widened Living room by 30 cm");
  await expect(history.getByRole("listitem").first()).toContainText(
    "A larger bed",
  );
  await fine(page, "command-done");
  await history.getByLabel("Reason").fill("Too large after all");
  await history.getByRole("button", { name: "Undo the last change" }).click();
  await expect(page.locator(".bar").getByText("Version 3 ·")).toBeVisible();
  await expect(history.getByRole("listitem").first()).toContainText(
    "Undid version 2",
  );
});

test("a command for several, and another for a name", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  await outline(page, "Kitchen").click();
  await outline(page, "Living room").click(MORE);
  const use = part(page, "Change what rooms are for");
  await use.getByLabel("Use").selectOption({ label: "Hall" });
  await use.getByLabel("Reason").fill("One open space");
  await use.getByRole("button", { name: "Change", exact: true }).click();
  await expect(page.locator(".bar").getByText("Version 2 ·")).toBeVisible();
  await outline(page, "Living room").click();
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name").fill("Bedroom");
  await rename.getByLabel("Reason").fill("It is the same");
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(rename.locator(".field .wrong")).toHaveText(
    "Another room is called Bedroom.",
  );
  await expect(rename.getByLabel("Name")).toHaveValue("Bedroom");
});

test("a command in words is confirmed before it is done", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  await outline(page, "Living room").click();
  const words = part(page, "Say it in words");
  await words.getByLabel("Words").fill("paint it red");
  await words.getByRole("button", { name: "Read", exact: true }).click();
  await expect(words.locator(".field .wrong")).toHaveText(
    "I know only: widen it by … cm.",
  );
  await words.getByLabel("Words").fill("widen it by 30 cm");
  await words.getByRole("button", { name: "Read", exact: true }).click();
  await expect(words.getByText("Widen the room by 30 cm")).toBeVisible();
  expect(house.plan("p1").versions).toHaveLength(1);
  await fine(page, "words-confirm");
  await words.getByLabel("Reason").fill("Room for a sofa");
  await words.getByRole("button", { name: "Do it" }).click();
  await expect(page.locator(".bar").getByText("Version 2 ·")).toBeVisible();
});

test("somebody else's version is noticed and never overwritten", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  await outline(page, "Kitchen").click();
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name").fill("Pantry");
  await rename.getByLabel("Reason").fill("Smaller now");
  house.undo.bind(house);
  house.plan("p1").versions.push({
    ...house.plan("p1").versions[0]!,
    by: "Ben",
    what: "Looked again",
    reason: "By somebody else",
  });
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(rename.locator(".whole")).toContainText("nothing was changed");
  await expect(rename.getByLabel("Name")).toHaveValue("Pantry");
  await fine(page, "outdated");
  expect(house.plan("p1").versions).toHaveLength(2);
  await page.getByRole("button", { name: "Show the latest version" }).click();
  await expect(page.locator(".bar").getByText("Version 2 ·")).toBeVisible();
  await expect(rename.getByLabel("Name")).toHaveValue("Pantry");
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(page.locator(".bar").getByText("Version 3 ·")).toBeVisible();
  // Noticed without sending anything, when the window is looked at again.
  house.plan("p1").versions.push(house.plan("p1").versions[2]!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.locator(".notice")).toContainText(
    "Somebody saved a later version; you are looking at version 3.",
  );
  await fine(page, "newer");
});

test("who may only read sees no command", async ({ page, house, url }) => {
  await open(page, house, url, "vera");
  await expect(part(page, "Rooms")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Rename the room" }),
  ).toHaveCount(0);
  await expect(
    page.getByRole("button", { name: "Undo the last change" }),
  ).toHaveCount(0);
  await expect(
    page.getByText("You may look at this, but not change it."),
  ).toBeVisible();
  await fine(page, "plan-viewer");
  // Of another team, where the same person draws.
  await page.getByRole("button", { name: "All plans" }).click();
  await page.getByRole("button", { name: "Cabin" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Cabin");
  await expect(part(page, "Rename the room")).toBeVisible();
  // Rooms with one name are told apart by what differs, wherever named.
  await unfoldAll(page);
  for (const name of ["Bunk, 200 cm (1)", "Bunk, 200 cm (2)", "Bunk, 260 cm"]) {
    await expect(outline(page, name)).toBeVisible();
    await expect(part(page, "Rooms").getByLabel(`Select ${name}`)).toHaveCount(
      1,
    );
  }
  // On one floor, floors group nothing: the uses are the groups, listed once.
  await expect(part(page, "Floors").getByLabel("Show Bedroom")).toBeChecked();
  await expect(part(page, "Uses")).toHaveCount(0);
  expect(house.asked.at(-1)?.url).toContain("/plans/p%2F2%20%3F%26%23");
});

test("a view that needs a worker starts it by the policy of the page", async ({
  page,
  house,
  url,
}) => {
  house.tower();
  const workers: string[] = [];
  page.on("worker", (one) => workers.push(new URL(one.url()).pathname));
  await signIn(page, house, url);
  await page.getByRole("button", { name: "Tower" }).click();
  const view = part(page, "House").locator(".outside");
  await expect(view).toHaveAttribute("aria-busy", "false");
  // The browser may tell of it a moment later.
  await expect
    .poll(() => workers)
    .toEqual([expect.stringMatching(/^\/assets\/tree-worker-[\w-]+\.js$/)]);
  const canvas = view.locator("canvas");
  const box = (await canvas.boundingBox())!;
  await canvas.click({ position: { x: box.width / 2, y: box.height / 2 } });
  await expect(part(page, "Selected").getByRole("heading")).toContainText([
    "Selected",
    /^Room \d+$/,
  ]);
});

test.describe("a reader of another language", () => {
  test.use({ locale: "it-IT" });
  test("has dates as theirs, on a page in English", async ({
    page,
    house,
    url,
  }) => {
    await signIn(page, house, url);
    await expect(
      part(page, "Plans")
        .getByText(/5 gen 2026/)
        .first(),
    ).toBeVisible();
  });
});

test("why nobody can change it stands where the commands would", async ({
  page,
  house,
  url,
}) => {
  house.locked = "This plan is with the builder.";
  await open(page, house, url);
  await expect(page.locator(".why-not")).toHaveText(house.locked);
  await expect(part(page, "Rename the room")).toHaveCount(0);
  await expect(part(page, "Say it in words")).toHaveCount(0);
  await fine(page, "locked");
});

test("a picture that is still being made is asked for again", async ({
  page,
  house,
  url,
}) => {
  house.stage = "Drawing";
  await open(page, house, url);
  const note = page.getByText("is still being drawn");
  await expect(note).toBeVisible();
  await outline(page, "Kitchen").click();
  await fine(page, "being-drawn");
  const asked = (): number =>
    house.asked.filter((r) => r.url.includes("version=1")).length;
  await expect.poll(asked).toBeGreaterThan(0);
  house.stage = "Drawn";
  await expect(note).toHaveCount(0);
  const before = asked();
  await expect(outline(page, "Kitchen")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await page.waitForTimeout(4000);
  expect(asked()).toBe(before);
  house.stage = "NotDrawn";
  await page.reload();
  await expect(page.getByText("could not be drawn")).toBeVisible();
});

test("figures come after the version, and say what a change did", async ({
  page,
  house,
  url,
}) => {
  house.reckoning = "Reckoning";
  await open(page, house, url);
  const figures = part(page, "Heating");
  await expect(figures).toContainText("still being reckoned");
  await expect(figures.getByRole("table")).toHaveCount(0);
  house.reckoning = "Reckoned";
  const rooms = figures.getByRole("region", { name: "Heating by room" });
  await expect(rooms.getByRole("row", { name: /Kitchen/ })).toContainText(
    "120",
  );
  await expect(figures).not.toContainText("still being reckoned");
  // Not heated: no figure, and not a zero.
  await expect(rooms.getByRole("row").last().getByRole("cell")).toHaveText([
    "",
    "",
  ]);
  // A column without any value is not there, and one row alone has no name.
  await expect(rooms.getByRole("columnheader")).toHaveCount(3);
  await expect(
    figures
      .getByRole("region", { name: "The whole house" })
      .getByRole("rowheader"),
  ).toHaveCount(0);
  await expect(
    figures.getByRole("region", { name: "What the last change did" }),
  ).toHaveCount(0);
  // A row is its room, wherever it is selected.
  const kitchen = rooms.getByRole("button", { name: "Kitchen" });
  await kitchen.click();
  await expect(outline(page, "Kitchen")).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  await fine(page, "figures");
  // Coloured by a value, with what the colours mean in words.
  const inDrawing = page.locator('[data-room="r3"]');
  const fill = () => inDrawing.getAttribute("fill");
  const plain = await fill();
  await figures.getByLabel("Colour by").selectOption("Heating");
  const legend = figures.getByRole("list", { name: "Heating", exact: true });
  await expect(legend.getByRole("listitem")).toHaveCount(6);
  await expect(legend).toContainText("90 – 122 kWh");
  await expect(legend).toContainText("No value");
  await expect.poll(fill).toBe("#feea71");
  // The room without a value is left as it was, not coloured as the least.
  await expect(page.locator('[data-room="r4"]')).toHaveAttribute(
    "fill",
    plain!,
  );
  await fine(page, "coloured");
  // Divided by the area it is the same for all: one step.
  await figures.getByLabel("Colour by").selectOption("Heating by floor area");
  await expect(
    figures
      .getByRole("list", { name: "Heating by floor area" })
      .getByRole("listitem"),
  ).toHaveText(["10 kWh/m²", "No value"]);
  await figures.getByLabel("Colour by").selectOption("Nothing");
  await expect.poll(fill).toBe(plain);
  house.comparing = true;
  await rooms.getByRole("button", { name: "Living room" }).click();
  await unfold(page, "Widen the room");
  const widen = part(page, "Widen the room");
  await widen.getByLabel("By", { exact: true }).fill("20");
  await widen.getByLabel("Reason").fill("More light");
  await widen.getByRole("button", { name: "Widen", exact: true }).click();
  const change = figures.getByRole("region", {
    name: "What the last change did",
  });
  // The figures are there before the comparison, which follows by itself.
  await expect(figures).toContainText(
    "What the last change did is still being reckoned.",
  );
  await expect(rooms).toContainText("260");
  await expect(figures.getByLabel("Colour by")).toBeVisible();
  await expect(change).toHaveCount(0);
  house.comparing = false;
  await expect(
    change.getByRole("row", { name: /Living room/ }).getByRole("cell"),
  ).toHaveText(["250", "260", "10.0"]);
  await fine(page, "figures-changed");
  // A room that is not kept warm has a zero that says nothing: words, no colour.
  house.cold = "r3";
  await page.reload();
  await expect(
    rooms.getByRole("row").nth(3).getByRole("cell").first(),
  ).toHaveText("Not heated");
  await figures.getByLabel("Colour by").selectOption("Heating");
  await expect(legend.getByRole("listitem").first()).toHaveText(
    "120 – 148 kWh",
  );
  await expect.poll(fill).toBe(plain);
  // So in what changed, where the row says it for all its numbers.
  await expect(
    change.getByRole("row", { name: /Living room/ }).getByRole("cell"),
  ).toHaveText(["250", "260", "10.0"]);
  house.cold = "r2";
  await page.reload();
  await expect(
    change.getByRole("row", { name: /Living room/ }).getByRole("cell"),
  ).toHaveText(["Not heated", "10.0"]);
  // What is there for whoever looks closer is folded, at the end.
  const closer = figures.getByText("The walls are of brick.");
  await expect(closer).toBeHidden();
  await figures.locator("summary").click();
  await expect(closer).toBeVisible();
  await fine(page, "figures-cold");
  // Where no room is heated there is nothing to colour by, and no table of names.
  house.heated = false;
  await page.reload();
  await expect(
    figures.getByRole("region", { name: "The whole house" }),
  ).toBeVisible();
  await expect(figures.getByLabel("Colour by")).toHaveCount(0);
  await expect(rooms).toHaveCount(0);
  house.reckoning = "NotReckoned";
  await page.reload();
  await unfoldAll(page);
  await expect(figures).toContainText("could not be reckoned");
  await expect(figures).toContainText("No weather is known.");
});

test("a version is taken as a file, once it was looked at", async ({
  page,
  house,
  url,
}) => {
  const drawn = (): number =>
    house.asked.filter((one) => one.path.endsWith("/sheet")).length;
  await open(page, house, url);
  const sheet = part(page, "The plan as a file");
  const link = sheet.getByRole("link", { name: "Download the file" });
  const draw = sheet.getByRole("button", { name: "Draw it" });
  await expect(draw).toBeVisible();
  expect(drawn()).toBe(0);
  await draw.click();
  await expect(sheet).toContainText("Nothing in it needs a look.");
  const taken = page.waitForEvent("download");
  await link.click();
  const file = await taken;
  expect(file.suggestedFilename()).toBe("plan.txt");
  expect(await readFile(await file.path(), "utf8")).toBe("p1 1");
  expect(drawn()).toBe(1);

  // Of another version, it is asked for again; the refusal is at its value.
  await outline(page, "Kitchen").click();
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name").fill("Galley");
  await rename.getByLabel("Reason").fill("As on a boat");
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(link).toHaveCount(0);
  await draw.click();
  await expect(sheet).toContainText("Choose the paper: the plan has grown.");
  await expect(sheet.getByLabel("Paper")).toBeFocused();
  await sheet.getByLabel("Paper").selectOption("Small");
  await draw.click();
  await expect(sheet).toContainText("Its name does not fit.");
  await expect(link).toHaveAttribute("href", "/api/plans/p1/file?version=2");
  await fine(page, "plan-file");
});

test("what is kept for all versions is given one by one", async ({
  page,
  house,
  url,
}) => {
  const sent = (): object[] =>
    house.asked
      .filter(
        (one) => one.method === "POST" && one.path.endsWith("/assumptions"),
      )
      .map((one) => JSON.parse(one.body) as object);
  const reckoned = (): number =>
    house.asked.filter((one) => one.path.endsWith("/figures")).length;
  await open(page, house, url);
  const form = part(page, "What the heating is reckoned with");
  const inside = form.getByLabel("Inside");
  const weather = form.getByLabel("Weather");
  const cooled = form.getByLabel("Cooled");
  const keep = form.getByRole("button", { name: "Keep" });
  await expect(inside).toHaveValue("20");
  // Not said is not no.
  await expect(cooled).toHaveValue("");
  await keep.click();
  await expect(form).toContainText("Nothing is different from what is kept.");
  expect(sent()).toEqual([]);

  // Only what is different is sent, and the figures are asked for again.
  await expect(part(page, "Heating")).toContainText("By the floor area");
  const before = reckoned();
  await inside.fill("21.5");
  await cooled.selectOption("No");
  await keep.click();
  await expect(page.getByText("Kept: inside, cooled.")).toBeAttached();
  await expect(inside).toHaveValue("21.5");
  expect(sent()).toEqual([
    { base: "s0", assumptions: { inside: "21.5", cooled: false } },
  ]);
  await expect.poll(reckoned).toBe(before + 1);

  // What is emptied is taken back.
  await inside.fill("");
  await keep.click();
  await expect(page.getByText("Kept: inside.")).toBeAttached();
  await expect(inside).toHaveValue("");
  expect(sent().at(-1)).toEqual({ base: "s1", assumptions: { inside: null } });

  // The limits are the model's, and a refusal is at its value.
  await inside.fill("31");
  await keep.click();
  await expect(form).toContainText("At most 30.");
  await inside.fill("");
  await weather.fill("Atlantis");
  await keep.click();
  await expect(form).toContainText("No weather is known there.");
  await expect(weather).toBeFocused();
  await fine(page, "settings-refused");

  // Somebody else was first: theirs is shown, and what was written stays.
  house.assumed = { ...house.assumed, inside: "18" };
  house.settled += 1;
  await weather.fill("Zurich");
  await keep.click();
  await expect(form).toContainText("Somebody changed these values first");
  await expect(inside).toHaveValue("18");
  await expect(weather).toHaveValue("Zurich");
  await keep.click();
  await expect(page.getByText("Kept: weather.")).toBeAttached();
  expect(house.assumed).toMatchObject({
    inside: "18",
    weather: "Zurich",
    remarks: ["As measured."],
  });
});

test("the rooms a value is for are ticked", async ({ page, house, url }) => {
  house.assumed = { warm_rooms: ["r2", "r9"] };
  await open(page, house, url);
  const form = part(page, "What the heating is reckoned with");
  const rooms = form.getByRole("group", { name: "Warm rooms" });
  const box = (name: string) => rooms.getByRole("checkbox", { name });
  const keep = form.getByRole("button", { name: "Keep" });
  const last = (): object =>
    JSON.parse(
      house.asked
        .filter(
          (one) => one.method === "POST" && one.path.endsWith("/assumptions"),
        )
        .at(-1)?.body ?? "{}",
    ) as object;
  // One that is kept and not in this version can be seen, and left out.
  await expect(rooms.getByRole("checkbox")).toHaveCount(5);
  await expect(box("Living room")).toBeChecked();
  await expect(box("r9, which is not in this version")).toBeChecked();
  await expect(rooms).toContainText("Those kept warm at night too.");

  // What is ticked and put back is no change.
  await box("Kitchen").check();
  await box("Kitchen").uncheck();
  await keep.click();
  await expect(form).toContainText("Nothing is different from what is kept.");

  await box("Kitchen").check();
  await keep.click();
  await expect(rooms).toContainText("Tick from 0 to 2.");
  await expect(rooms).toBeFocused();
  await fine(page, "settings-ticked");
  await box("r9, which is not in this version").uncheck();
  await keep.click();
  await expect(page.getByText("Kept: warm_rooms.")).toBeAttached();
  expect(last()).toEqual({
    base: "s0",
    assumptions: { warm_rooms: ["r1", "r2"] },
  });
  await expect(rooms.getByRole("checkbox")).toHaveCount(4);

  // With none, the value is taken back.
  await box("Kitchen").uncheck();
  await box("Living room").uncheck();
  await keep.click();
  await expect.poll(last).toEqual({
    base: "s1",
    assumptions: { warm_rooms: null },
  });

  // Who may only look reads the names.
  house.assumed = { warm_rooms: ["r1", "r9"] };
  await page.context().clearCookies();
  await page.goto("about:blank");
  await open(page, house, url, "vera");
  await expect(form.locator("dd").first()).toHaveText(
    "Kitchen, r9, which is not in this version",
  );
});

test("the numbers of a material are kept by its name", async ({
  page,
  house,
  url,
}) => {
  const odd = '<img src=x onerror="alert(1)">';
  house.needed = ["Brick", odd];
  await open(page, house, url);
  const form = part(page, "What the walls are made of");
  const name = form.getByLabel("Material");
  const conductivity = form.getByLabel("Conductivity");
  const density = form.getByLabel("Density");
  const keep = form.getByRole("button", { name: "Keep the material" });
  const entries = form.getByRole("listitem");
  const sent = (): object[] =>
    house.asked
      .filter((one) => one.path.endsWith("/material"))
      .map((one) => JSON.parse(one.body) as object);

  // What the figures ask for is offered, and they are not asked for twice.
  await expect(entries).toHaveText([
    "Brick, which is asked for",
    `${odd}, which is asked for`,
  ]);
  expect(
    house.asked.filter((one) => one.path.endsWith("/figures")),
  ).toHaveLength(1);
  await expect(keep).toHaveCount(0);
  await entries.first().getByRole("button").click();
  await expect(name).toHaveValue("Brick");
  await keep.click();
  await expect(form).toContainText("Nothing is different from what is kept.");

  // The limits are the model's, and a refusal is at its value.
  await conductivity.fill("0");
  await keep.click();
  await expect(form).toContainText("More than 0.");
  await conductivity.fill("0.8");
  await density.fill("13");
  await keep.click();
  await expect(form).toContainText("Nothing weighs that.");
  await expect(density).toBeFocused();
  await fine(page, "entries-refused");
  await density.fill("1800");
  await keep.click();
  await expect(page.getByText("Brick: kept.")).toBeAttached();
  expect(sent().at(-1)).toMatchObject({
    base: "s0",
    material: "Brick",
    density: 1800,
  });
  await expect(entries).toHaveText([`${odd}, which is asked for`, "Brick"]);

  // All the numbers of an entry are sent, whichever is changed.
  await density.fill("1700");
  await keep.click();
  await expect.poll(() => sent().length).toBe(3);
  expect(sent().at(-1)).toMatchObject({ conductivity: "0.8", density: 1700 });

  // The other form of the same values goes on from there.
  const other = part(page, "What the heating is reckoned with");
  await other.getByLabel("Inside").fill("19");
  await other.getByRole("button", { name: "Keep" }).click();
  await expect(page.getByText("Kept: inside.")).toBeAttached();

  // One that nobody asked for, and one that is taken back.
  await name.fill("Straw");
  await expect(density).toHaveValue("");
  await density.fill("100");
  await keep.click();
  await expect(page.getByText("Straw: kept.")).toBeAttached();
  await density.fill("");
  await keep.click();
  await expect(page.getByText("Straw: taken back.")).toBeAttached();
  await expect(entries).toHaveText([`${odd}, which is asked for`, "Brick"]);

  // Who may only look reads them.
  await page.context().clearCookies();
  await page.goto("about:blank");
  await open(page, house, url, "vera");
  const brick = form.getByRole("region", { name: "Brick" });
  await expect(brick.locator("dd")).toHaveText(["0.8", "1700"]);
  await expect(name).toHaveCount(0);
  await fine(page, "entries-read");
});

test("the layers of a wall are kept one by one, in their order", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  const form = part(page, "The layers of the walls");
  const layers = form
    .getByRole("list", { name: "Outer" })
    .getByRole("listitem");
  const does = (name: string) =>
    form.getByRole("button", { name, exact: true });
  const last = (): object => {
    const one = house.asked.filter((a) => a.path.includes("/layers/")).at(-1);
    return {
      to: one?.path.split("/").at(-1),
      ...(JSON.parse(one?.body ?? "{}") as object),
    };
  };
  await form.getByLabel("Wall").selectOption("Outer");
  await expect(form).toContainText("none");
  const add = async (name: string, thickness: string): Promise<void> => {
    await form.getByLabel("Name").fill(name);
    await form.getByLabel("Thickness").fill(thickness);
    await does("Add the layer").click();
  };
  await does("Add the layer").click();
  await expect(form).toContainText("This is needed.");
  await add("Plaster", "15");
  await expect(layers).toHaveCount(1);
  // The controls are empty for the next.
  await expect(form.getByLabel("Name")).toHaveValue("");
  await add("Brick", "300");
  await expect(layers).toHaveCount(2);
  await add("Wool", "120");
  await expect(layers).toHaveText([/^Plaster/, /^Brick/, /^Wool/]);
  expect(last()).toMatchObject({ to: "add", base: "s2", place: null });

  // Moved; the first goes no further up.
  await does("Move 3. Wool up").click();
  await expect(layers).toHaveText([/^Plaster/, /^Wool/, /^Brick/]);
  expect(last()).toMatchObject({ to: "move", place: 3, target: 2 });
  const asked = house.asked.length;
  await does("Move 1. Plaster up").click({ force: true });
  expect(house.asked).toHaveLength(asked);

  // Changed: a refusal is at its value, and what is kept stays.
  await does("Change 2. Wool").click();
  await expect(form.getByLabel("Thickness")).toHaveValue("120");
  await form.getByLabel("Thickness").fill("13");
  await does("Keep the layer").click();
  await expect(form).toContainText("No layer is as thick.");
  await expect(form.getByLabel("Thickness")).toBeFocused();
  await fine(page, "stack-refused");
  await form.getByLabel("Thickness").fill("140");
  await does("Keep the layer").click();
  await expect(layers.nth(1)).toContainText("140");
  expect(last()).toMatchObject({ to: "set", place: 2, thickness: 140 });
  await expect(does("Add the layer")).toBeVisible();

  // Somebody else was first: nothing is done, and theirs is shown.
  house.assumed = {
    walls: [{ wall: "Outer", layers: [{ name: "Stone", thickness: 400 }] }],
  };
  house.settled += 1;
  await does("Remove 1. Plaster").click();
  await expect(form).toContainText("Somebody changed these values first");
  await expect(layers).toHaveText([/^Stone/]);
  await does("Remove 1. Stone").click();
  await expect(form).toContainText("none");

  // Who may only look reads them.
  house.assumed = {
    walls: [{ wall: "Inner", layers: [{ name: "Board", thickness: 12 }] }],
  };
  await page.context().clearCookies();
  await page.goto("about:blank");
  await open(page, house, url, "vera");
  const inner = form.getByRole("region", { name: "Inner" });
  await expect(inner.getByRole("listitem")).toHaveText([
    /^Board · Thickness 12/,
  ]);
  await expect(form.getByRole("button", { name: /Move|Remove/ })).toHaveCount(
    0,
  );
});

test("who may only look reads what is kept", async ({ page, house, url }) => {
  await open(page, house, url, "vera");
  const form = part(page, "What the heating is reckoned with");
  // With the unit, which the description says.
  await expect(form.locator("dd")).toHaveText(["20", "Degrees Celsius."]);
  await expect(form.getByRole("button", { name: "Keep" })).toHaveCount(0);
  house.assumed = { remarks: [] };
  await page.reload();
  await expect(form).toContainText("none");
});

test("a file is taken from the service alone", async ({ page, house, url }) => {
  await open(page, house, url);
  const sheet = part(page, "The plan as a file");
  for (const address of [
    "https://example.org/api/plan",
    "//example.org/api/plan",
    "javascript:alert(1)",
    "/api/../elsewhere",
    "/apiary",
  ]) {
    house.elsewhere = address;
    await page.reload();
    await unfold(page, "The plan as a file");
    await sheet.getByRole("button", { name: "Draw it" }).click();
    await expect(sheet.locator(".wrong")).toBeVisible();
    await expect(sheet.getByRole("link")).toHaveCount(0);
  }
});

test("the house in three dimensions shares the selection", async ({
  page,
  house,
  url,
}) => {
  const workers: string[] = [];
  page.on("worker", (one) => workers.push(one.url()));
  await open(page, house, url);
  const view = part(page, "House");
  const canvas = view.locator("canvas");
  const chosen = page.locator('.pick[aria-pressed="true"]');
  await expect(view.locator("[aria-busy=false]")).toBeVisible();
  const box = (await canvas.boundingBox())!;
  await canvas.click({ position: { x: box.width / 2, y: box.height / 2 } });
  await expect(chosen).toHaveCount(1);
  const picture = async (): Promise<string> =>
    (await canvas.screenshot()).toString("base64");
  const one = await chosen.textContent();
  const before = await picture();
  // Selected in the outline, it is another picture; hidden, another again.
  await outline(page, one === "Kitchen" ? "Living room" : "Kitchen").click();
  await expect.poll(picture).not.toBe(before);
  const selected = await picture();
  await part(page, "Floors").getByLabel("Show First floor").uncheck();
  await expect.poll(picture).not.toBe(selected);
  // On a narrow window what is selected comes right below the view.
  if (test.info().project.name === "narrow") {
    const [above, details, list] = await Promise.all(
      [canvas, part(page, "Selected"), part(page, "Floors")].map((one) =>
        one.boundingBox(),
      ),
    );
    expect(details!.y).toBeGreaterThan(above!.y);
    expect(list!.y).toBeGreaterThan(details!.y);
  }
  // By keyboard too.
  await canvas.focus();
  await page.keyboard.press("Escape");
  await expect(chosen).toHaveCount(0);
  await fine(page, "house");
  // A house so small is prepared without a worker.
  expect(workers).toEqual([]);
});

test("the address keeps the place, and nothing of the session", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  expect(page.url()).toBe(`${url}/#/Editing/p1`);
  await page.reload();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "House by the lake",
  );
  await page.goBack();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "Your plans",
  );
  await page.goForward();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "House by the lake",
  );
  const kept = await page.evaluate(() => ({
    cookie: document.cookie,
    local: { ...localStorage },
    session: { ...sessionStorage },
  }));
  expect(kept).toEqual({ cookie: "", local: {}, session: {} });
  const [{ token } = { token: "?" }] = [...house.sessions.values()];
  expect(
    house.asked.some((r) => r.url.includes(token) || r.body.includes(token)),
  ).toBe(false);
});

test("a session that ends leads to the sign-in", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  house.sessions.clear();
  await outline(page, "Kitchen").click();
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name").fill("Pantry");
  await rename.getByLabel("Reason").fill("Smaller now");
  await rename.getByRole("button", { name: "Rename", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
});

test(
  "an answer out of the contract is never shown",
  { tag: "@complains" },
  async ({ page, house, url, complaints }) => {
    await signIn(page, house, url);
    house.instead.set("/plans/p1", {
      status: 200,
      body: '{"plan":"p1","evil":1}',
    });
    await page.getByRole("button", { name: "House by the lake" }).click();
    await expect(page.getByRole("alert")).toContainText("not in its contract");
    // The operation and the place, to pass on; nothing of the answer.
    const line = page.getByRole("alert").locator("code");
    await expect(line).toHaveText(
      /^OpenPlan answered out of its contract: PlanVersion: /,
    );
    await expect(line).not.toContainText("evil");
    await fine(page, "unexpected");
    house.instead.set("/plans/p1", { status: 500, body: "<b>stack</b>" });
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByRole("alert")).toContainText(
      "did not answer as it should",
    );
    await expect(line).toHaveCount(0);
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(
      "House by the lake",
    );
    expect(complaints.join("\n")).toContain(
      "OpenPlan answered out of its contract",
    );
  },
);

test("everything is done with the keyboard", async ({ page, house, url }) => {
  await signIn(page, house, url);
  const to = async (name: string, role = "button"): Promise<void> => {
    for (let i = 0; i < 80; i += 1) {
      await page.keyboard.press("Tab");
      const here = await page.evaluate(() => {
        const e = document.activeElement as HTMLInputElement | null;
        return `${e?.labels?.[0]?.textContent ?? e?.textContent ?? ""}`.trim();
      });
      if (here === name) return;
    }
    throw new Error(`the keyboard does not reach the ${role} ${name}`);
  };
  await to("House by the lake");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(
    "House by the lake",
  );
  const narrow = test.info().project.name === "narrow";
  if (narrow) {
    await to("Floors");
    await page.keyboard.press("Enter");
  }
  await to("Living room");
  await page.keyboard.press("Space");
  if (narrow) {
    await to("Widen the room");
    await page.keyboard.press("Enter");
  }
  await to("By");
  await page.keyboard.type("20");
  await page.keyboard.press("Tab");
  await page.keyboard.type("A wider sofa");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.locator(".bar").getByText("Version 2 ·")).toBeVisible();
});

test("the skip link leads to the content", async ({ page, house, url }) => {
  await signIn(page, house, url);
  await page.getByText("Skip to the content").focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("main")).toBeFocused();
  expect(page.url()).toContain("#/Choosing");
});
