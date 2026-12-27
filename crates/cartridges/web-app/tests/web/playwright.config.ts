import { defineConfig, devices } from "@playwright/test";

const chrome = devices["Desktop Chrome"];

export default defineConfig({
  testDir: ".",
  testMatch: "*.test.ts",
  forbidOnly: true,
  retries: 0,
  timeout: 60_000,
  reporter: [["list"]],
  use: { trace: "retain-on-failure" },
  projects: [
    { name: "wide", use: { ...chrome } },
    {
      name: "narrow",
      use: { ...chrome, viewport: { width: 360, height: 740 } },
    },
  ],
});
