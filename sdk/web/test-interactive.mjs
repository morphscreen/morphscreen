// The interactive pack on the web (roadmap Q7): test/fixtures/interactive.md
// rendered, then used the way a reader would. A quiz marks each answer and
// reports the score; a card flips and counts as known; a vote and a tick
// report; a slider moves the results. axe must find nothing.
//   node sdk/web/build.mjs && node sdk/web/test-interactive.mjs
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const puppeteer = require("puppeteer-core");
const axeSource = readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm" };
const server = createServer((req, res) => {
  const p = join(repo, decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (!p.startsWith(repo) || !existsSync(p)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[extname(p)] ?? "application/octet-stream" }).end(readFileSync(p));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
const failures = [];
const want = (ok, what) => ok || failures.push(what);
const page = await browser.newPage();
page.on("pageerror", (e) => failures.push(e.message));
await page.setViewport({ width: 760, height: 900 });
await page.goto(`http://127.0.0.1:${server.address().port}/bench/web/ours.html`);
await page.waitForFunction("window.ready === true");
// The bench page reports actions on window.actions.
await page.evaluate(() => (window.actions = []));
// A plain Card after the pack, to check the pack's styles stay inside it.
const plain = '\n\n<Card title="Plain card">\nA paragraph in an ordinary Card.\n</Card>\n';
await page.evaluate((t) => window.run(t, { chunk: 48, packs: ["interactive"] }), readFileSync(join(repo, "test/fixtures/interactive.md"), "utf8") + plain);
const actions = () => page.evaluate(() => window.actions);

// Quiz: the wrong choice on the first, the right one on the second.
await page.click(".question:nth-child(1) label:nth-of-type(1) input");
await page.click(".question:nth-child(2) label:nth-of-type(2) input");
const quiz = await page.evaluate(() => ({
  first: [...document.querySelectorAll(".question:nth-child(1) label")].map((l) => l.className),
  open: [...document.querySelectorAll(".question details.explain")].map((d) => d.open),
  score: document.querySelector(".quiz .score")?.textContent,
  disabled: [...document.querySelectorAll(".question input")].every((i) => i.disabled),
}));
want(quiz.first.join() === "wrong,right,", `quiz marks ${quiz.first.join()}`);
want(quiz.open.every(Boolean), "explanations open once answered");
want(quiz.score === "1 of 2 right", `score ${quiz.score}`);
want(quiz.disabled, "answers can't change");
const qa = (await actions()).find((a) => a.type === "quiz");
want(qa?.score === 1 && qa.total === 2 && qa.answers[0].right === false && qa.answers[1].choice === "Carbon dioxide", `quiz action ${JSON.stringify(qa)}`);

// Flashcards: turn the first over, mark it known.
await page.click(".card summary");
await page.click(".card .card-actions .btn");
const cards = await page.evaluate(() => ({ line: document.querySelector(".flashcards .progress-line span")?.textContent, known: document.querySelector(".card")?.classList.contains("known") }));
want(cards.line === "1 of 3 known" && cards.known, `cards ${JSON.stringify(cards)}`);
want((await actions()).some((a) => a.type === "state" && a.name === "known" && a.value[0] === "Chlorophyll"), "known cards reported");

// Poll and checklist.
await page.click(".poll label:nth-of-type(2) input");
want((await actions()).some((a) => a.type === "vote" && a.name === "next" && a.choice === "Transpiration"), "vote reported");
await page.click(".checklist li:nth-child(2) input");
const check = await page.evaluate(() => document.querySelector(".checklist .progress-line span")?.textContent);
want(check === "2 of 3 done", `checklist ${check}`);
want((await actions()).some((a) => a.type === "state" && a.name === "revision" && a.value.length === 2), "ticks reported");

// What-if: quantity 3 to 5 gives 20 * 5 * 0.9 = 90.
await page.evaluate(() => {
  const s = document.querySelectorAll(".whatif input[type=range]")[1];
  s.value = "5";
  s.dispatchEvent(new Event("input", { bubbles: true }));
});
const totals = await page.evaluate(() => [...document.querySelectorAll(".whatif .result output")].map((o) => o.textContent));
want(totals.join() === "$90.00,$10.00", `results ${totals.join()}`);
const shown = await page.evaluate(() => document.querySelectorAll(".whatif .range output")[1]?.textContent);
want(shown === "5", `slider shows ${shown}`);

// Flashcards center their backs; an ordinary Card's paragraphs stay as they are.
const para = await page.evaluate(() => {
  const p = [...document.querySelectorAll("section.card p")].find((x) => x.textContent.includes("ordinary Card"));
  const s = p && getComputedStyle(p);
  return s ? `${s.textAlign} ${s.paddingLeft}` : "missing";
});
want(para === "start 0px", `plain Card paragraph is ${para}`);

await page.addScriptTag({ content: axeSource });
const axe = await page.evaluate(async () => (await window.axe.run(document.querySelector("#answer"))).violations.map((v) => `${v.id}: ${v.nodes.length}`));
want(axe.length === 0, `axe: ${axe.join(", ")}`);

await browser.close();
server.close();
if (failures.length) {
  console.error(failures.join("\n"));
  process.exit(1);
}
console.log("interactive: ok (quiz, flashcards, poll, checklist, what-if; actions; axe)");
