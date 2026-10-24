// OpenRouter's format both ways (roadmap P7): apps written for OpenRouter
// with OpenAI's SDK and with OpenRouter's own, each switched to our API by
// its base URL and one header for our key, the rest of the code unchanged.
// msapi runs in front of a stand-in for OpenRouter (nothing is spent), and
// each app must get its answer, its streaming, its usage and cost, the model
// a fallback chose, and OpenRouter's errors as its SDK's own error classes.
//   cargo build --release -p morphscreen-api && node test/api-sdks.mjs
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const OpenAI = (await import(pathToFileURL(require.resolve("openai")).href)).default;
const { OpenRouter } = await import(pathToFileURL(require.resolve("@openrouter/sdk")).href);
const { HTTPClient } = await import(pathToFileURL(join(dirname(require.resolve("@openrouter/sdk")), "lib/http.js")).href);
const orErrors = await import(pathToFileURL(join(dirname(require.resolve("@openrouter/sdk")), "models/errors/index.js")).href);
const msapi = process.env.MSAPI ?? join(repo, "rust/target.nosync/release/msapi");
if (!existsSync(msapi)) throw new Error(`no ${msapi}: cargo build --release -p morphscreen-api`);

const answer = readFileSync(join(repo, "bench/raw/nemotron-v03/ours__b1-uptime__r1.txt"), "utf8");
const KEY = "sk-or-v1-good000000000000000000";
const keys = { [KEY]: 200, "sk-or-v1-broke00000000000000000": 402, "sk-or-v1-busy000000000000000000": 429 };
const usage = { prompt_tokens: 1180, completion_tokens: 240, total_tokens: 1420, cost: 0.0012, is_byok: false, prompt_tokens_details: { cached_tokens: 0 }, completion_tokens_details: { reasoning_tokens: 12 } };

// The stand-in: OpenRouter's SSE, its usage and its error statuses. With a
// `models` list it answers from the second, as a fallback would.
const seen = [];
const openrouter = createServer(async (req, res) => {
  let body = "";
  for await (const c of req) body += c;
  const run = JSON.parse(body);
  seen.push({ headers: req.headers, run });
  const key = (req.headers.authorization ?? "").replace(/^Bearer /, "");
  const status = keys[key] ?? 401;
  if (status !== 200) {
    const message = { 401: `No user found for key ${key}`, 402: "Insufficient credits", 429: "Rate limit exceeded" }[status];
    res.writeHead(status, { "content-type": "application/json", ...(status === 429 ? { "retry-after": "0" } : {}) });
    return res.end(JSON.stringify({ error: { code: status, message } }));
  }
  const model = run.models?.[1] ?? run.model;
  const chunk = (delta, finish = null, extra = {}) => `data: ${JSON.stringify({ id: "gen-1", provider: "Nvidia", model, object: "chat.completion.chunk", created: 1, choices: [{ index: 0, delta, finish_reason: finish }], ...extra })}\n\n`;
  res.writeHead(200, { "content-type": "text/event-stream" });
  res.write(": OPENROUTER PROCESSING\n\n");
  // A provider that fails part way: a few words, then OpenRouter's error chunk.
  if (run.model === "fail/mid") {
    res.write(chunk({ content: answer.slice(0, 40) }));
    return res.end(chunk({ content: "" }, "error", { error: { code: 502, message: `Provider disconnected (${key})` } }));
  }
  for (let i = 0; i < answer.length; i += 24) res.write(chunk({ content: answer.slice(i, i + 24) }));
  res.write(chunk({ content: "" }, "stop"));
  res.write(`data: ${JSON.stringify({ id: "gen-1", provider: "Nvidia", model, object: "chat.completion.chunk", created: 1, choices: [], usage })}\n\n`);
  res.end("data: [DONE]\n\n");
});
await new Promise((r) => openrouter.listen(0, "127.0.0.1", r));

const free = await new Promise((r) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => r(port));
  });
});
const api = `http://127.0.0.1:${free}/v1`;
const child = spawn(msapi, ["serve", "--addr", `127.0.0.1:${free}`, "--no-media"], {
  env: { ...process.env, MORPHSCREEN_OPENROUTER_URL: `http://127.0.0.1:${openrouter.address().port}/api/v1` },
  stdio: ["ignore", "ignore", "pipe"],
});
// A failed check mustn't leave the server running.
process.on("exit", () => child.kill("SIGKILL"));
let log = "";
child.stderr.on("data", (d) => (log += d));
for (let k = 0; ; k++) {
  if ((await fetch(`${api}/health`).then((r) => r.text()).catch(() => "")) === "ok") break;
  if (k > 100) throw new Error(`msapi didn't start:\n${log}`);
  await new Promise((r) => setTimeout(r, 50));
}

const failures = [];
const check = (ok, what) => {
  if (!ok) failures.push(what);
  console.log(`${ok ? "ok  " : "FAIL"} ${what}`);
};
const messages = [{ role: "user", content: "How's uptime this month?" }];
const fallback = { models: ["a/one", "b/two"], provider: { order: ["x"] } };

// An app on OpenAI's SDK, as OpenRouter's docs show it: base URL, key, and here our header.
const openai = (key) => new OpenAI({ baseURL: api, apiKey: key, defaultHeaders: { "X-MorphScreen-Key": "ms_test_1" }, maxRetries: 0 });
{
  const r = await openai(KEY).chat.completions.create({ model: "nvidia/nemotron", messages, ...fallback });
  check(r.choices[0].message.content === answer, "OpenAI SDK: the answer, whole");
  check(r.model === "b/two" && r.id === "gen-1" && r.usage.cost === 0.0012, "OpenAI SDK: the fallback's model, OpenRouter's id and cost");
  check(r.morphscreen?.valid === true, "OpenAI SDK: the core's verdict alongside");
  const s = await openai(KEY).chat.completions.create({ model: "nvidia/nemotron", messages, stream: true, stream_options: { include_usage: true } });
  let text = "", last;
  for await (const c of s) {
    text += c.choices[0]?.delta?.content ?? "";
    last = c;
  }
  check(text === answer && last.usage?.completion_tokens === 240, "OpenAI SDK: the answer streamed, usage last");
  const broken = await (async () => {
    for await (const c of await openai(KEY).chat.completions.create({ model: "fail/mid", messages, stream: true })) void c;
  })().catch((e) => e);
  check(broken instanceof OpenAI.APIError && /Provider disconnected/.test(broken.message) && !broken.message.includes(KEY), "OpenAI SDK: a failure part way throws, without the key");
  for (const [key, cls, status] of [["sk-or-v1-wrong00000000000000000", OpenAI.AuthenticationError, 401], ["sk-or-v1-broke00000000000000000", OpenAI.APIError, 402], ["sk-or-v1-busy000000000000000000", OpenAI.RateLimitError, 429]]) {
    const e = await openai(key).chat.completions.create({ model: "nvidia/nemotron", messages }).catch((e) => e);
    check(e instanceof cls && e.status === status && !String(e.message).includes(key), `OpenAI SDK: ${status} as ${cls.name}, without the key`);
  }
}

// An app on OpenRouter's own SDK: its server URL, and our header through its HTTP client.
const openrouterApp = (key) => {
  const httpClient = new HTTPClient();
  httpClient.addHook("beforeRequest", (req) => {
    const r = new Request(req);
    r.headers.set("X-MorphScreen-Key", "ms_test_1");
    return r;
  });
  return new OpenRouter({ apiKey: key, serverURL: api, httpClient, httpReferer: "https://shop.test", appTitle: "Shop" });
};
{
  const r = await openrouterApp(KEY).chat.send({ chatRequest: { model: "nvidia/nemotron", messages, ...fallback } });
  check(r.choices[0].message.content === answer, "OpenRouter SDK: the answer, whole");
  check(r.model === "b/two" && r.id === "gen-1" && r.usage?.cost === 0.0012, "OpenRouter SDK: the fallback's model, OpenRouter's id and cost");
  const s = await openrouterApp(KEY).chat.send({ chatRequest: { model: "nvidia/nemotron", messages, stream: true } });
  let text = "";
  for await (const c of s) text += c.choices[0]?.delta?.content ?? "";
  check(text === answer, "OpenRouter SDK: the answer streamed");
  let failed;
  for await (const c of await openrouterApp(KEY).chat.send({ chatRequest: { model: "fail/mid", messages, stream: true } })) if (c.error) failed = c.error;
  check(failed?.code === 502 && failed?.metadata?.errorType === "provider_unavailable" && !failed.message.includes(KEY), "OpenRouter SDK: a failure part way arrives as its error chunk, without the key");
  for (const [key, cls, status] of [["sk-or-v1-wrong00000000000000000", orErrors.UnauthorizedResponseError, 401], ["sk-or-v1-broke00000000000000000", orErrors.PaymentRequiredResponseError, 402], ["sk-or-v1-busy000000000000000000", orErrors.TooManyRequestsResponseError, 429]]) {
    const e = await openrouterApp(key).chat.send({ chatRequest: { model: "nvidia/nemotron", messages } }).catch((e) => e);
    check(e instanceof cls && e.statusCode === status && e.error?.metadata?.reason && !String(e.message).includes(key), `OpenRouter SDK: ${status} as ${cls?.name} with our reason (${e.error?.metadata?.reason}), without the key`);
  }
}

const credited = seen.find((s) => s.headers["x-openrouter-title"] === "Shop");
check(credited?.headers["http-referer"] === "https://shop.test", "the app keeps its credit on OpenRouter");
check(seen.length > 0 && seen.every((s) => !("x-morphscreen-key" in s.headers)), "our key never goes to OpenRouter");
check(seen.every((s) => s.run.messages[0].role === "system" && s.run.stream === true), "our prompt first, always streamed from the model");
check(seen.filter((s) => s.run.models).every((s) => JSON.stringify(s.run.models) === JSON.stringify(fallback.models) && s.run.provider?.order?.[0] === "x"), "fallbacks and provider preferences go through as written");

const exited = new Promise((r) => child.on("close", r));
child.kill("SIGTERM");
await exited;
openrouter.close();
check(!Object.keys(keys).concat("sk-or-v1-wrong00000000000000000").some((k) => log.includes(k)), "no key in msapi's log");
if (failures.length) {
  console.error(`\n${failures.length} failures`);
  process.exit(1);
}
console.log("\nOpenAI's SDK and OpenRouter's, switched by base URL and one header, work unchanged.");
