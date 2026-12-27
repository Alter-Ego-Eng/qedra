/**
 * What fifty thousand elements cost, in counts that are the same on every
 * machine: draw calls, triangles, bytes, tries of a search, pictures.
 */

import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { type Site, site } from "./browser.ts";

let pages: Site;
before(async () => {
  pages = await site();
});
after(async () => {
  await pages.close();
});

for (const own of [false, true]) {
  test(`fifty thousand boxes, ${own ? "each with its triangles" : "of one shape"}`, async () => {
    const { page, problems } = await pages.open("large.html");
    const cost = await page.evaluate(async (apart) => {
      const { view, start } = window.large;
      const picture = (): Promise<void> =>
        new Promise((done) => {
          requestAnimationFrame(() => {
            requestAnimationFrame(() => {
              setTimeout(done);
            });
          });
        });
      await start(apart);
      await picture();
      const plain = view.statistics;
      // A hundred rays over the middle of the view.
      const tries: number[] = [];
      const { clientWidth, clientHeight } = document.querySelector("canvas")!;
      for (let i = 0; i < 100; i += 1) {
        const x = (0.25 + 0.05 * (i % 10)) * clientWidth;
        const y = (0.25 + 0.05 * Math.floor(i / 10)) * clientHeight;
        if (view.pick(x, y)) tries.push(view.statistics.primitivesTried);
      }
      const selected = Array.from(
        { length: 1000 },
        (_, i) => `box:1-${1 + (i % 50)}-${1 + (i % 20)}`,
      );
      view.update({ selected });
      await picture();
      const chosen = view.statistics;
      view.update({ isolated: { elements: selected } });
      await picture();
      const ghosts = view.statistics;
      const at = view.viewpoint.target;
      view.update({
        planes: [
          {
            key: "c",
            point: at,
            normal: { x: 0, y: 1, z: 0 },
            enabled: true,
            filled: true,
          },
        ],
      });
      await picture();
      const cut = view.statistics;
      tries.sort((a, b) => a - b);
      return {
        plain,
        chosen,
        ghosts,
        cut,
        hits: tries.length,
        median: tries[Math.floor(tries.length / 2)]!,
        most: tries.at(-1)!,
      };
    }, own);
    const { plain, chosen, ghosts, cut, hits, median, most } = cost;
    console.log(
      JSON.stringify({
        own,
        elements: plain.elements,
        drawCalls: [plain, chosen, ghosts, cut].map((s) => s.drawCalls),
        triangles: [plain, chosen, ghosts, cut].map((s) => s.triangles),
        megabytes: Math.round(plain.bytes / 1e5) / 10,
        tried: { median, most, hits },
      }),
    );
    assert.ok(plain.elements > 50_000);
    assert.ok(plain.drawCalls <= 20, `${plain.drawCalls} draw calls`);
    assert.equal(chosen.drawCalls, plain.drawCalls, "selecting adds none");
    assert.ok(ghosts.drawCalls <= 2 * plain.drawCalls);
    assert.ok(cut.drawCalls <= 3 * plain.drawCalls + 1);
    assert.ok(median < 200 && most < 2000, `${median}, at most ${most} tried`);
    assert.ok(hits > 60);
    // The trees were built beside the page.
    assert.equal(page.workers().length, 1);
    assert.deepEqual(problems, []);
  });
}
