/** Pages of the example in a browser, under the strictest policy. */

import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { extname, join, normalize } from "node:path";
import { type Browser, type Page, chromium } from "playwright";

const BUILT = join(import.meta.dirname, "../../example/built");
const TYPES: { readonly [extension: string]: string } = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
};
const POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "connect-src 'self'",
  "worker-src 'self'",
  "img-src data:",
  "require-trusted-types-for 'script'",
  "trusted-types 'none'",
].join("; ");

export interface Site {
  /** Opens a page; what goes wrong there is in `problems`. */
  open(
    path: string,
    options?: {
      readonly noWorker?: boolean;
      readonly noGraphics?: boolean;
      readonly still?: boolean;
      readonly touch?: boolean;
    },
  ): Promise<{ readonly page: Page; readonly problems: string[] }>;
  close(): Promise<void>;
}

export async function site(): Promise<Site> {
  const server = createServer((request, response) => {
    const { pathname } = new URL(request.url!, "http://localhost");
    const path = normalize(join(BUILT, pathname));
    const send = async (): Promise<void> => {
      const body = path.startsWith(BUILT) ? await readFile(path) : null;
      if (!body) throw new Error("not here");
      const policy = request.url!.includes("no-worker")
        ? POLICY.replace("worker-src 'self'", "worker-src 'none'")
        : POLICY;
      response.writeHead(200, {
        "content-type": TYPES[extname(path)] ?? "application/octet-stream",
        "content-security-policy": policy,
      });
      response.end(body);
    };
    send().catch(() => {
      response.writeHead(404).end();
    });
  });
  await new Promise<void>((done) => {
    server.listen(0, "127.0.0.1", done);
  });
  const { port } = server.address() as AddressInfo;
  // Drawn by the processor, so that every machine draws alike.
  const browser: Browser = await chromium.launch({
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"],
  });
  return {
    open: async (path, options = {}) => {
      const context = await browser.newContext({
        viewport: { width: 1000, height: 700 },
        reducedMotion: options.still === false ? "no-preference" : "reduce",
        hasTouch: options.touch === true,
      });
      const page = await context.newPage();
      const problems: string[] = [];
      page.on("pageerror", (e) => problems.push(`error: ${e.message}`));
      page.on("console", (said) => {
        if (["error", "warning"].includes(said.type())) problems.push(said.text());
      });
      // Nothing is asked of another host.
      page.on("request", (request) => {
        const url = request.url();
        if (!/^(http:\/\/127\.0\.0\.1:|data:)/.test(url)) problems.push(`asked ${url}`);
      });
      if (options.noGraphics) {
        await page.addInitScript(() => {
          HTMLCanvasElement.prototype.getContext = () => null;
        });
      }
      const query = options.noWorker ? "?no-worker" : "";
      await page.goto(`http://127.0.0.1:${port}/${path}${query}`);
      return { page, problems };
    },
    close: async () => {
      await browser.close();
      server.close();
    },
  };
}
