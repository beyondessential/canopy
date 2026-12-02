// Renders a 2x crop of a mockup for close inspection.
//   node .workhorse/plans/p6/design/build/crop.mjs <file.html> <out.png> <x> <y> <w> <h>
import { createRequire } from "node:module";
import path from "node:path";
const require = createRequire(path.resolve("private-web/package.json"));
const { chromium } = require("playwright");
const [file, out, x, y, w, h] = process.argv.slice(2);
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 1000 }, deviceScaleFactor: 2 });
await page.goto("file://" + path.resolve(file));
await page.screenshot({
  path: out,
  fullPage: true,
  clip: { x: +x, y: +y, width: +w, height: +h },
});
await browser.close();
console.log("cropped", out);
