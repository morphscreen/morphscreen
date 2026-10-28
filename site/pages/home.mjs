// The landing page (roadmap N1), in the order agreed on 2026-10-27: the
// promise with a real answer beside it, the measured proof, three steps,
// the component families, pricing, questions.

import { answerHtml, answerMeta } from "../data.mjs";
import { API, APP, DEMO, MAIL, count, esc, pricing } from "./shared.mjs";

// The answer beside the promise: DeepSeek V4 Flash's, to the everyday brief
// "Make me a sales dashboard for my shop for this year", unedited.
const ANSWER = "bench/raw/deepseek-everyday-final/ours__ev10-sales__r2.txt";
const ASKED = "Make me a sales dashboard for my shop for this year.";

// The families in the board's colour order; core is white.
const FAMILY = [
  ["core", "Core", "text"],
  ["data", "Data", "sky"],
  ["commerce", "Commerce", "peach"],
  ["device", "Device", "aqua"],
  ["docs", "Docs", "butter"],
  ["media", "Media", "rose"],
  ["inputs", "Inputs", "lime"],
  ["interactive", "Interactive", "lilac"],
  ["scheduling", "Scheduling", "mint"],
];

// The four measurements under the promise, by their scoreboard axis.
const PROOF = [
  ["Valid answers, small model (Nemotron 3 Nano 30B-A3B), 46 x 2", "Valid answers from a small model", "Nemotron 3 Nano 30B, our 46 briefs twice each"],
  ["Layout shift while streaming", "Layout shift while streaming", "Cumulative, 20 answers streamed in Chrome"],
  ["CPU to stream and render in the browser", "CPU time to stream and draw", "20 answers in Chrome, layout after every chunk"],
  ["Download for streaming in the browser (brotli)", "Download to stream in a browser", "JavaScript, WASM and CSS, brotli"],
];

/** "66.3% (61/92)" as its figure and what's in brackets. */
function figure(s) {
  const m = s.match(/^([^(]+?)\s*\(([^)]+)\)$/);
  return m ? [m[1], m[2]] : [s.split(",")[0].replace(/ \(.*$/, ""), ""];
}

const CURL = `curl ${API}/v1/chat/completions \\
  -H "X-MorphScreen-Key: $MORPHSCREEN_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"model": "deepseek/deepseek-v4.1-flash", "stream": true,
       "messages": [{"role": "user",
                     "content": "Plan a weekend in Lisbon"}]}'`;

export function home({ plans, board, families }) {
  const meta = answerMeta(ANSWER);
  const free = plans.find((p) => p.name === "free");
  const total = families.reduce((n, f) => n + f.components.length, 0);
  const measured = board.tally.ours + board.tally.openui + board.tally.tie;
  const byName = new Map(families.map((f) => [f.name, f]));
  if (FAMILY.length !== families.length || families.some((f) => !FAMILY.find(([n]) => n === f.name))) throw new Error("a pack without its place on the page: update FAMILY");

  const proof = PROOF.map(([axis, label, how]) => {
    const r = board.row(axis);
    if (r.winner !== "ours") throw new Error(`"${axis}" no longer has us ahead: pick another`);
    const [ours, oursNote] = figure(r.ours);
    const [theirs] = figure(r.openui);
    return `<li class="proof__item">
      <span class="proof__label">${label}</span>
      <span class="proof__figure msui-num">${esc(ours)}</span>
      <span class="proof__them">OpenUI: <span class="msui-num">${esc(theirs)}</span></span>
      <span class="proof__how">${how}${oursNote ? `; ours ${esc(oursNote)}` : ""}</span>
    </li>`;
  }).join("");

  const rows = FAMILY.map(([name, label, colour]) => {
    const f = byName.get(name);
    return `<li class="family">
      <span class="family__dot" data-colour="${colour}" aria-hidden="true"></span>
      <span class="family__name">${label} <span class="family__n msui-num">${f.components.length}</span></span>
      <span class="family__about">${esc(f.about.replace(/\.$/, ""))}.</span>
      <span class="family__parts">${f.components.map((c) => `<code>${c}</code>`).join(" ")}</span>
    </li>`;
  }).join("");

  const body = `
<section class="hero" aria-labelledby="hero-title">
  <div class="hero__copy">
    <h1 id="hero-title" class="display">Let your model answer with real UI.</h1>
    <p class="lead">MorphScreen turns a model's reply into cards, charts, tables, forms and quizzes while it streams. Every line is checked against the components your app allows, and lines that break a rule go back to the same model to be fixed.</p>
    <div class="ctas">
      <a class="btn btn--primary" href="${APP}/signin">Get a free key</a>
      <a class="btn" href="${DEMO}">Book a 30-minute demo</a>
    </div>
    <p class="small doubts">Free: ${count(free.included)} calls on our model with no model key needed, then up to ${count(free.monthly)} a month on your own OpenRouter key. No card.</p>
  </div>
  <figure class="hero__answer">
    <p class="ask"><span class="ask__who">Asked</span> ${esc(ASKED)}</p>
    <div class="answer-frame" tabindex="0" role="region" aria-label="The answer, as the core drew it">
      <div class="ms-answer">${answerHtml(ANSWER)}</div>
    </div>
    <figcaption class="caption">DeepSeek V4 Flash wrote this in ${(meta.ms / 1000).toFixed(1)} s (${count(meta.outputTokens)} tokens, $${meta.cost.toFixed(4)}). The core checked it, no errors, and drew it as HTML with no JavaScript. Not edited.</figcaption>
  </figure>
</section>

<section class="section proof" id="proof" aria-labelledby="proof-title">
  <div class="section__head">
    <h2 id="proof-title" class="title">Measured against OpenUI</h2>
    <p class="section__note">The same ${46} briefs and models for both, judged by the same rules. Of ${measured} things measured, MorphScreen is ahead on ${board.tally.ours}, behind on ${board.tally.openui} and even on ${board.tally.tie}.</p>
  </div>
  <ul class="proof__list">${proof}</ul>
  <p class="more"><a href="/benchmark">How it was measured, every raw answer, and the ${board.tally.openui} rows where OpenUI is ahead</a></p>
  <p class="more"><a href="/demo">Watch both draw the same answer, live</a></p>
</section>

<section class="section how" id="how" aria-labelledby="how-title">
  <div class="section__head">
    <h2 id="how-title" class="title">Three steps to a first answer</h2>
  </div>
  <ol class="steps">
    <li class="step">
      <h3 class="step__title">Get a key</h3>
      <p>Sign up with your email or GitHub. The account comes with a project and its first key, and the dashboard shows every call it makes.</p>
    </li>
    <li class="step">
      <h3 class="step__title">Send the chat call you already make</h3>
      <p>The API speaks OpenAI's chat completions, so change the address and add one header. Keep the key on your server.</p>
      <pre class="code" tabindex="0" aria-label="A call with curl"><code>${esc(CURL)}</code></pre>
    </li>
    <li class="step">
      <h3 class="step__title">Draw what comes back</h3>
      <p><code>/v1/render</code> turns an answer into HTML that needs no JavaScript and passes a strict content security policy, like the one above. The web SDK, which draws the answer while it streams, is next on npm.</p>
    </li>
  </ol>
</section>

<section class="section families" id="components" aria-labelledby="components-title">
  <div class="section__head">
    <h2 id="components-title" class="title">${total} components in ${families.length} families</h2>
    <p class="section__note">Core comes with every answer. An app names the packs it wants, or takes them all, and the model is told about only those.</p>
  </div>
  <ul class="family__list">${rows}</ul>
</section>

${pricing(plans)}

<section class="section faq" id="questions" aria-labelledby="questions-title">
  <div class="section__head">
    <h2 id="questions-title" class="title">Questions</h2>
  </div>
  <div class="faq__list">
    <details><summary>Which models can I use?</summary><p>DeepSeek V4.1 Flash is included on every plan and runs on our key; V4 Flash steps in when V4.1 can't serve a call. Any other model on OpenRouter works with your own OpenRouter key, sent with the call and never kept.</p></details>
    <details><summary>Do you keep my users' prompts and answers?</summary><p>No. We keep a line for each call: when, with which key, how long it took and whether the answer was valid. Never what was said, unless you turn on debug logs for a project, which keeps its prompts and answers for 7 days.</p></details>
    <details><summary>What happens at my plan's limit?</summary><p>The free plan stops until its day or month starts again, and the API answers with 402 or 429 and when to try again. Paid plans carry on: calls past the month are extra, billed with the month, up to as many again as the plan includes.</p></details>
    <details><summary>Does it work with my stack?</summary><p>With anything that can make an HTTP request. The API speaks OpenAI's chat completions and AG-UI, and <code>/v1/render</code> returns plain HTML, so a Node, Python or Go backend can serve answers without any SDK of ours.</p></details>
    <details><summary>Can I cancel?</summary><p>Any time, from the dashboard. The plan runs to the end of the period you paid for, then the account moves to the free plan. Payments aren't refunded, except a charge we made by mistake (<a href="/refunds">cancellation and refunds</a>).</p></details>
    <details><summary>Who's behind it?</summary><p>Nandishwar Singh, building it from Hiranagar in Jammu and Kashmir, India. Write to <a href="mailto:${MAIL}">${MAIL}</a>, or <a href="${DEMO}">book a call</a>.</p></details>
  </div>
</section>`;

  return {
    path: "/",
    title: "MorphScreen: let your model answer with real UI",
    description: `Turn a model's reply into cards, charts, forms and quizzes while it streams, checked line by line against your app's components. ${total} components; free plan, no card.`,
    step: "landing",
    answer: true,
    body,
  };
}
