/**
 * A view component that fails, mounted in the same page: the page goes on.
 * Built with `faulty.ts` instead of the team's file.
 */

import { readFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { House, serve } from "./server.ts";

test("a component that fails is taken away, and the page goes on", async ({
  page,
}) => {
  const house = new House();
  house.sessions.set("s", { person: "ada", token: "t" });
  const headers = JSON.parse(readFileSync("app/headers.json", "utf8")) as {
    [n: string]: string;
  };
  const { url, close } = await serve(house, "app/dist-faulty", headers);
  await page.context().addCookies([{ name: "session", value: "s", url }]);
  await page.goto(`${url}/#/Editing/p1`);
  await expect(page.getByRole("button", { name: "Wrong event" })).toBeVisible();
  await page.getByRole("button", { name: "Wrong event" }).click();
  await expect(page.getByText("not in its contract; ignored")).toBeVisible();
  // It throws when it is given a selection.
  await page.getByLabel("Select Kitchen").check();
  await expect(page.getByRole("alert")).toContainText(
    "This view stopped working",
  );
  await expect(page.getByRole("button", { name: "Wrong event" })).toHaveCount(
    0,
  );
  await page.getByLabel("Select Kitchen").uncheck();
  await page.getByRole("button", { name: "Start it again" }).click();
  await expect(page.getByRole("button", { name: "Fails later" })).toBeVisible();
  await page.getByRole("button", { name: "Fails later" }).click();
  await expect(page.getByRole("alert")).toContainText(
    "This view stopped working",
  );
  await expect(
    page.getByRole("region", { name: "Rooms" }).getByText("Living room"),
  ).toBeVisible();
  close();
});
