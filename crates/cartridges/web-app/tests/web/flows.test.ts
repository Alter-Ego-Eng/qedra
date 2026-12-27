/**
 * The example followed in a real browser, as somebody would: every flow of
 * its model, what the service refuses, what somebody else does meanwhile, and
 * axe on every screen and state, light and dark, wide and narrow.
 */

import { readFileSync } from "node:fs";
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
}

const part = (page: Page, name: string) =>
  page.getByRole("region", { name, exact: true }).first();
const outline = (page: Page, name: string) =>
  part(page, "Floors").getByRole("button", { name, exact: true });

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
  await expect(details).toContainText("400 centimetres");
  // In the table and the outline.
  await part(page, "Rooms").getByLabel("Select Living room").check();
  await outline(page, "Kitchen").click();
  await expect(kitchen).not.toBeChecked();
  const accent = 'rect[fill="var(--color-accent)"]';
  await expect(page.locator(accent)).toHaveAttribute("data-room", "r2");
  await fine(page, "plan-selected");
  // A group hidden is hidden in all three.
  await part(page, "Floors").getByLabel("Show First").uncheck();
  await expect(page.locator('[data-room="r3"]')).toHaveCount(0);
  await expect(part(page, "Rooms").getByLabel("Select Bedroom")).toHaveCount(0);
  await page.getByRole("button", { name: "Show everything" }).click();
});

test("a command, its reason, what it touched and the history", async ({
  page,
  house,
  url,
}) => {
  await open(page, house, url);
  const form = part(page, "Widen the room");
  await form.getByRole("button", { name: "Widen" }).click();
  await expect(form.locator(".whole")).toHaveText("Select one element first.");
  await outline(page, "Bedroom").click();
  await form.getByLabel("By", { exact: true }).fill("400");
  await form.getByRole("button", { name: "Widen" }).click();
  await expect(form.getByText("At most 300 centimetres.")).toBeVisible();
  await expect(form.getByLabel("By", { exact: true })).toBeFocused();
  await expect(form.getByText("This is needed.")).toBeVisible();
  await fine(page, "command-wrong");
  expect(house.asked.filter((r) => r.path === "/plans/change")).toHaveLength(0);
  // The service refuses, at the value it names.
  await form.getByLabel("By", { exact: true }).fill("30");
  await form.getByLabel("Reason").fill("A larger bed");
  await form.getByRole("button", { name: "Widen" }).click();
  await expect(
    form.locator(".field", { hasText: "By" }).locator(".wrong"),
  ).toHaveText(`${HOSTILE} is in the way.`);
  await fine(page, "command-refused");
  await part(page, "Floors").getByRole("button", { name: "Bedroom" }).click();
  await outline(page, "Living room").click();
  await form.getByRole("button", { name: "Widen" }).click();
  await expect(page.getByText("Version 2 ·")).toBeVisible();
  await expect(page.locator(".heard")).toHaveText(
    "Version 2 is saved. Changed: Living room",
  );
  await expect(part(page, "Floors")).toContainText("just changed");
  const history = part(page, "History");
  await expect(history.getByRole("row").nth(1)).toContainText("A larger bed");
  await fine(page, "command-done");
  await history.getByLabel("Reason").fill("Too large after all");
  await history.getByRole("button", { name: "Undo the last change" }).click();
  await expect(page.getByText("Version 3 ·")).toBeVisible();
  await expect(history.getByRole("row").nth(1)).toContainText(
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
  await outline(page, "Living room").click();
  const use = part(page, "Change what rooms are for");
  await use.getByLabel("Use").selectOption({ label: "Hall" });
  await use.getByLabel("Reason").fill("One open space");
  await use.getByRole("button", { name: "Change" }).click();
  await expect(page.getByText("Version 2 ·")).toBeVisible();
  await outline(page, "Living room").click();
  const rename = part(page, "Rename the room");
  await rename.getByLabel("Name").fill("Bedroom");
  await rename.getByLabel("Reason").fill("It is the same");
  await rename.getByRole("button", { name: "Rename" }).click();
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
  await words.getByRole("button", { name: "Read" }).click();
  await expect(words.locator(".field .wrong")).toHaveText(
    "I know only: widen it by … cm.",
  );
  await words.getByLabel("Words").fill("widen it by 30 cm");
  await words.getByRole("button", { name: "Read" }).click();
  await expect(words.getByText("Widen the room by 30 cm")).toBeVisible();
  expect(house.plan("p1").versions).toHaveLength(1);
  await fine(page, "words-confirm");
  await words.getByLabel("Reason").fill("Room for a sofa");
  await words.getByRole("button", { name: "Do it" }).click();
  await expect(page.getByText("Version 2 ·")).toBeVisible();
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
  await rename.getByRole("button", { name: "Rename" }).click();
  await expect(rename.locator(".whole")).toContainText("nothing was changed");
  await expect(rename.getByLabel("Name")).toHaveValue("Pantry");
  await fine(page, "outdated");
  expect(house.plan("p1").versions).toHaveLength(2);
  await page.getByRole("button", { name: "Show the latest version" }).click();
  await expect(page.getByText("Version 2 ·")).toBeVisible();
  await expect(rename.getByLabel("Name")).toHaveValue("Pantry");
  await rename.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByText("Version 3 ·")).toBeVisible();
  // Noticed without sending anything, when the window is looked at again.
  house.plan("p1").versions.push(house.plan("p1").versions[2]!);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(page.locator(".notice")).toContainText(
    "Somebody saved version 4; you are looking at version 3.",
  );
  await fine(page, "newer");
});

test("who may only read sees no command", async ({ page, house, url }) => {
  await open(page, house, url, "vera");
  await expect(part(page, "Rooms")).toBeVisible();
  await expect(
    page.getByRole("heading", { name: "Widen the room" }),
  ).toHaveCount(0);
  await fine(page, "plan-viewer");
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
  await rename.getByRole("button", { name: "Rename" }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign in");
});

test(
  "an answer out of the contract is never shown",
  { tag: "@complains" },
  async ({ page, house, url, complaints }) => {
    await signIn(page, house, url);
    house.instead.set("/plans/open", {
      status: 200,
      body: '{"plan":"p1","evil":1}',
    });
    await page.getByRole("button", { name: "House by the lake" }).click();
    await expect(page.getByRole("alert")).toContainText("not in its contract");
    await fine(page, "unexpected");
    house.instead.set("/plans/open", { status: 500, body: "<b>stack</b>" });
    await page.getByRole("button", { name: "Try again" }).click();
    await expect(page.getByRole("alert")).toContainText(
      "did not answer as it should",
    );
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
  await to("Living room");
  await page.keyboard.press("Space");
  await to("By");
  await page.keyboard.type("20");
  await page.keyboard.press("Tab");
  await page.keyboard.type("A wider sofa");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Version 2 ·")).toBeVisible();
});

test("the skip link leads to the content", async ({ page, house, url }) => {
  await signIn(page, house, url);
  await page.getByText("Skip to the content").focus();
  await page.keyboard.press("Enter");
  await expect(page.locator("main")).toBeFocused();
  expect(page.url()).toContain("#/Choosing");
});
