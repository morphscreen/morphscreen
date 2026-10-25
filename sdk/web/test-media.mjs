// Images load only from where the app allows (roadmap Q6): the API's media
// origin and the app's own hosts. An image the model wrote with any other
// address must never be requested, while streaming or after; it shows its
// description, and an avatar its initials. A photo's credit shows under it.
//   node sdk/web/build.mjs && node sdk/web/test-media.mjs
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const puppeteer = require("puppeteer-core");
const served = [];
const png = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAQAAAADCAIAAAA7ljmRAAAADklEQVR4nGNoQAIMODkAXzYSAY5zHKsAAAAASUVORK5CYII=", "base64");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
const server = createServer((req, res) => {
  if (req.url.startsWith("/v1/media/images/") || req.url.startsWith("/v1/media/tiles/")) {
    served.push(req.url.split("?")[0].split("/").slice(0, 4).join("/"));
    return res.writeHead(200, { "content-type": "image/png" }).end(png);
  }
  const p = join(repo, decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (!p.startsWith(repo) || !existsSync(p)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[extname(p)] ?? "application/octet-stream" }).end(readFileSync(p));
});
// Somewhere else: any request reaching it is a leak.
const leaks = [];
const other = createServer((req, res) => {
  leaks.push(req.url);
  res.writeHead(200, { "content-type": "image/png" }).end(png);
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
await new Promise((r) => other.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;
const elsewhere = `http://127.0.0.1:${other.address().port}`;
const answer = `![Tram 28](${base}/v1/media/images/ok "[Ann](https://www.flickr.com/photos/ann/1), CC BY 2.0, via Flickr")

Our numbers ![chart](${elsewhere}/track.png?q=revenue-412k) are in.

<Gallery>
![Lisbon](https://images.unsplash.com/photo-1)
![Pastel de nata](find)
</Gallery>

<Avatar name="Emily Chen" src="${elsewhere}/face.jpg" />

<Stat label="Flight" value="2h 40m" icon="plane" />

<Map title="Belém">
| Place | Lat | Lng |
|---|---|---|
| Tower | 38.6916 | -9.2160 |
| MAAT | 38.6957 | -9.1942 |
</Map>
`;

const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
const failures = [];
const page = await browser.newPage();
page.on("pageerror", (e) => failures.push(e.message));
const outside = [];
await page.setRequestInterception(true);
page.on("request", (r) => {
  const u = r.url();
  if (u.startsWith(base) || u.startsWith(elsewhere) || u.startsWith("data:")) return r.continue();
  outside.push(u);
  r.abort();
});
await page.goto(`${base}/bench/web/ours.html`);
await page.waitForFunction("window.ready === true");
// Small chunks: the streaming spans are guarded as well as the final HTML.
await page.evaluate((t, media) => window.run(t, { chunk: 7, media, packs: ["device"] }), answer, base);
await new Promise((r) => setTimeout(r, 800));
const seen = await page.evaluate(() => ({
  loaded: [...document.images].filter((i) => i.naturalWidth > 0).map((i) => i.alt),
  debug: [...document.images].map((i) => [i.complete, i.naturalWidth, i.currentSrc, i.loading]),
  imgs: [...document.images].map((i) => i.getAttribute("src")),
  tiles: [...document.querySelectorAll(".ms-img-missing")].map((t) => t.getAttribute("aria-label")),
  credit: document.querySelector(".ms-pic .ms-credit")?.textContent,
  creditLink: document.querySelector(".ms-pic .ms-credit a")?.getAttribute("href"),
  avatar: document.querySelector(".ms-avatar > span")?.textContent,
  icon: !!document.querySelector(".ms-stat .ms-label > svg.ms-icon path[d^='M']"),
  mapTiles: [...document.querySelectorAll(".ms-map .ms-tiles image")].map((i) => i.getAttribute("href")),
  mapCredit: document.querySelector(".ms-map .ms-credit")?.textContent,
}));
const want = (ok, what) => ok || failures.push(what);
want(leaks.length === 0, `requests to another host: ${leaks.join(", ")}`);
want(outside.length === 0, `requests outside the page: ${outside.join(", ")}`);
want(seen.loaded.join() === "Tram 28", `loaded ${seen.loaded.join()} ${JSON.stringify(seen.debug)}`);
want(seen.imgs.length === 1, `img elements: ${seen.imgs.join(", ")}`);
want(["chart", "Lisbon", "Pastel de nata"].every((t) => seen.tiles.includes(t)), `tiles ${seen.tiles.join(", ")}`);
want(seen.credit === "Ann, CC BY 2.0, via Flickr" && seen.creditLink === "https://www.flickr.com/photos/ann/1", `credit ${seen.credit} ${seen.creditLink}`);
want(seen.avatar === "EC", `avatar ${seen.avatar}`);
want(seen.icon, "the Stat's icon");
want(seen.mapTiles.length >= 2 && seen.mapTiles.every((u) => u.startsWith(`${base}/v1/media/tiles/15/`)), `map tiles ${seen.mapTiles.join(", ")}`);
want(served.includes("/v1/media/tiles"), "tiles requested from the media origin");
want(/OpenStreetMap/.test(seen.mapCredit ?? ""), "the map's credit");
await browser.close();
server.close();
other.close();
if (failures.length) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("media: ok (only the media origin loads; model URLs never requested; credits shown; map tiles and icons)");
