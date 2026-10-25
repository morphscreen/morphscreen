// The API under load (roadmap G8): VUS readers, each streaming one answer
// after another from a recorded model (msapi --replay, at its recorded pace)
// through Caddy and msapi with accounts and metering on. Reports the time to
// the first byte, whether each stream ended, and how much longer than recorded
// each answer took (`slowdown`). No model is called and nothing is searched.
//   k6 run -e KEYS=keys.txt -e VUS=100 -e DURATION=2m bench/load/load.js
// KEYS is a file of API keys, one a line (Scale keys: 50 streams at once each).
import http from "k6/http";
import { check } from "k6";
import { Trend, Rate } from "k6/metrics";

const FOLDER = __ENV.FOLDER || "deepseek-v4-flash-noreason";
const keys = open(__ENV.KEYS).split("\n").filter(Boolean);
const models = open(`../raw/${FOLDER}/meta.jsonl`)
  .split("\n")
  .filter(Boolean)
  .map((l) => JSON.parse(l))
  .filter((r) => r.id.startsWith("ours__") && r.ms)
  .map((r) => ({ name: r.id.slice("ours__".length), ms: r.ms }));
const URL = __ENV.URL || "https://api.morphscreen.com/v1/chat/completions";

export const options = {
  scenarios: { load: { executor: "constant-vus", vus: Number(__ENV.VUS || 10), duration: __ENV.DURATION || "2m", gracefulStop: "60s" } },
  summaryTrendStats: ["avg", "med", "p(90)", "p(95)", "p(99)", "max"],
};

const slowdown = new Trend("slowdown");
const complete = new Rate("complete");

export default function () {
  const m = models[Math.floor(Math.random() * models.length)];
  const key = keys[(__VU - 1) % keys.length];
  const body = JSON.stringify({ model: `replay/${FOLDER}/${m.name}`, stream: true, messages: [{ role: "user", content: "x" }], morphscreen: { photos: false } });
  const res = http.post(URL, body, { headers: { "content-type": "application/json", "X-MorphScreen-Key": key }, timeout: "120s" });
  const done = res.status === 200 && typeof res.body === "string" && res.body.trimEnd().endsWith("data: [DONE]");
  complete.add(done);
  check(res, { "status 200": (r) => r.status === 200, "stream complete": () => done });
  if (done) slowdown.add(res.timings.duration / m.ms);
}
