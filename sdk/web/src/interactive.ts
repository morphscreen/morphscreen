// The interactive pack on the web (roadmap Q7): the core's HTML already
// works with no script (radio buttons, an answer behind a disclosure, cards
// that open, checkboxes, starting results). This marks answers, flips cards,
// counts progress and works results out live, and reports what the reader
// did: a quiz's score and a vote ask for the model's next turn; ticks and
// known cards are state the app keeps.

import type { Action } from "./actions";

type Report = (a: Action) => void;

const text = (el: Element | null | undefined) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();

/** A What-if formula's value (the core's postfix tokens, crate::formula). */
export function evaluate(rpn: string[], value: (name: string) => number | undefined): number | undefined {
  const st: number[] = [];
  for (const t of rpn) {
    if (["+", "-", "*", "/", "^", "%", "min", "max"].includes(t)) {
      const b = st.pop(), a = st.pop();
      if (a === undefined || b === undefined) return undefined;
      if ((t === "/" || t === "%") && b === 0) return undefined;
      st.push(t === "+" ? a + b : t === "-" ? a - b : t === "*" ? a * b : t === "/" ? a / b : t === "%" ? a % b : t === "^" ? a ** b : t === "min" ? Math.min(a, b) : Math.max(a, b));
    } else if (["neg", "round", "floor", "ceil", "abs", "sqrt"].includes(t)) {
      const a = st.pop();
      if (a === undefined) return undefined;
      st.push(t === "neg" ? -a : t === "round" ? Math.round(a) : t === "floor" ? Math.floor(a) : t === "ceil" ? Math.ceil(a) : t === "abs" ? Math.abs(a) : Math.sqrt(a));
    } else {
      const n = Number(t);
      const v = Number.isFinite(n) && t.trim() !== "" ? n : value(t);
      if (v === undefined) return undefined;
      st.push(v);
    }
  }
  const v = st.pop();
  return st.length === 0 && v !== undefined && Number.isFinite(v) ? v : undefined;
}

/** A Result's number as the core writes it (html/packs.rs, result_text). */
export function resultText(v: number | undefined, unit: string, decimals?: number): string {
  if (v === undefined) return "—";
  const d = Math.min(decimals ?? (Math.floor(v) === v ? 0 : 2), 6);
  const [int, frac] = Math.abs(v).toFixed(d).split(".");
  const num = int.replace(/\B(?=(\d{3})+(?!\d))/g, ",") + (frac ? `.${frac}` : "");
  const sign = v < 0 ? "−" : "";
  const u = unit.trim();
  if (!u) return sign + num;
  if (["$", "€", "£", "₹", "¥"].includes(u)) return sign + u + num;
  return u === "%" ? `${sign}${num}%` : `${sign}${num} ${u}`;
}

function quiz(el: HTMLElement, report: Report) {
  const qs = Array.from(el.querySelectorAll<HTMLElement>("li.question"));
  const score = el.querySelector<HTMLElement>(".score");
  const answers: { question: string; choice: string; right: boolean | null }[] = [];
  const offs: (() => void)[] = [];
  qs.forEach((q, k) => {
    const set = q.querySelector("fieldset");
    const onChange = (ev: Event) => {
      const input = ev.target as HTMLInputElement;
      if (input.type !== "radio" || q.dataset.answered) return;
      q.dataset.answered = "1";
      const right = q.dataset.answer;
      const chosen = input.value;
      const ok = right === undefined ? null : chosen === right;
      q.querySelectorAll<HTMLInputElement>("input").forEach((i) => {
        i.disabled = true;
        const label = i.closest("label");
        if (right !== undefined && i.value === right) label?.classList.add("right");
        else if (i === input) label?.classList.add("wrong");
      });
      q.classList.add(ok === null ? "answered" : ok ? "is-right" : "is-wrong");
      const why = q.querySelector<HTMLDetailsElement>("details.explain");
      if (why) why.open = true;
      answers[k] = { question: text(q.querySelector("legend")), choice: text(input.closest("label")), right: ok };
      if (answers.filter(Boolean).length === qs.length) {
        const n = answers.filter((a) => a.right).length;
        if (score) {
          score.textContent = `${n} of ${qs.length} right`;
          score.hidden = false;
        }
        report({ type: "quiz", node: el.dataset.huiId ?? "", score: n, total: qs.length, answers });
      }
    };
    set?.addEventListener("change", onChange);
    offs.push(() => set?.removeEventListener("change", onChange));
  });
  return () => offs.forEach((f) => f());
}

function flashcards(el: HTMLElement, report: Report) {
  const cards = Array.from(el.querySelectorAll<HTMLDetailsElement>("details.card"));
  const known = new Set<number>();
  const line = document.createElement("p");
  line.className = "progress-line";
  line.dataset.huiAdded = "1";
  const bar = document.createElement("progress");
  bar.max = cards.length;
  const words = document.createElement("span");
  line.append(bar, words);
  el.querySelector("ol")?.before(line);
  const show = () => {
    bar.value = known.size;
    words.textContent = `${known.size} of ${cards.length} known`;
  };
  show();
  const offs: (() => void)[] = [];
  cards.forEach((card, k) => {
    // Once turned over, the card asks whether the reader knew it.
    const row = document.createElement("div");
    row.className = "card-actions";
    row.dataset.huiAdded = "1";
    for (const [label, knew] of [["Got it", true], ["Again", false]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `btn ${knew ? "secondary" : "tertiary"} small`;
      b.textContent = label;
      const on = () => {
        if (knew) known.add(k);
        else known.delete(k);
        card.classList.toggle("known", knew);
        card.open = false;
        show();
        report({ type: "state", node: el.dataset.huiId ?? "", name: "known", value: [...known].sort((a, b) => a - b).map((i) => text(cards[i].querySelector("summary"))) });
      };
      b.addEventListener("click", on);
      offs.push(() => b.removeEventListener("click", on));
      row.appendChild(b);
    }
    card.appendChild(row);
  });
  return () => {
    offs.forEach((f) => f());
    el.querySelectorAll("[data-hui-added]").forEach((x) => x.remove());
  };
}

function poll(el: HTMLElement, report: Report) {
  const name = el.dataset.name ?? "";
  const status = document.createElement("p");
  status.className = "poll-status";
  status.dataset.huiAdded = "1";
  status.hidden = true;
  el.appendChild(status);
  const change = document.createElement("button");
  change.type = "button";
  change.className = "btn tertiary small";
  change.textContent = "Change vote";
  const inputs = () => Array.from(el.querySelectorAll<HTMLInputElement>("input[type=radio]"));
  const onChange = (ev: Event) => {
    const i = ev.target as HTMLInputElement;
    if (i.type !== "radio") return;
    inputs().forEach((x) => (x.disabled = true));
    status.replaceChildren(`You voted for ${text(i.closest("label"))}. `, change);
    status.hidden = false;
    report({ type: "vote", node: el.dataset.huiId ?? "", name, choice: i.value });
  };
  const onAgain = () => {
    inputs().forEach((x) => (x.disabled = false));
    status.hidden = true;
  };
  el.addEventListener("change", onChange);
  change.addEventListener("click", onAgain);
  return () => {
    el.removeEventListener("change", onChange);
    status.remove();
  };
}

function checklist(el: HTMLElement, report: Report) {
  const name = el.dataset.name ?? "";
  const boxes = () => Array.from(el.querySelectorAll<HTMLInputElement>("input[type=checkbox]"));
  const bar = el.querySelector("progress");
  const words = el.querySelector(".progress-line span");
  const onChange = () => {
    const all = boxes();
    const done = all.filter((b) => b.checked);
    if (bar) bar.value = done.length;
    if (words) words.textContent = `${done.length} of ${all.length} done`;
    report({ type: "state", node: el.dataset.huiId ?? "", name, value: done.map((b) => text(b.closest("label"))) });
  };
  el.addEventListener("change", onChange);
  return () => el.removeEventListener("change", onChange);
}

function whatIf(el: HTMLElement) {
  let vars: string[] = [];
  try {
    vars = JSON.parse(el.dataset.vars ?? "[]");
  } catch {}
  const sliders = Array.from(el.querySelectorAll<HTMLInputElement>("input[type=range]"));
  const results = Array.from(el.querySelectorAll<HTMLElement>(".result")).map((r) => {
    let rpn: string[] = [];
    try {
      rpn = JSON.parse(r.dataset.formula ?? "[]");
    } catch {}
    return { r, rpn, out: r.querySelector("output"), unit: r.dataset.unit ?? "", decimals: r.dataset.decimals ? Number(r.dataset.decimals) : undefined };
  });
  const run = () => {
    const value = (name: string) => {
      const k = vars.findIndex((v) => v.toLowerCase() === name.toLowerCase());
      const n = k >= 0 ? Number(sliders[k]?.value) : NaN;
      return Number.isFinite(n) ? n : undefined;
    };
    for (const x of results) if (x.out) x.out.textContent = resultText(evaluate(x.rpn, value), x.unit, x.decimals);
  };
  el.addEventListener("input", run);
  return () => el.removeEventListener("input", run);
}

/** Every slider under `root` shows its value as it moves. */
export function liveSliders(root: HTMLElement) {
  const on = (ev: Event) => {
    const i = ev.target as HTMLInputElement;
    if (i.type !== "range") return;
    const out = i.parentElement?.querySelector(".range output");
    if (out) out.textContent = i.value;
  };
  root.addEventListener("input", on);
  return () => root.removeEventListener("input", on);
}

/** Makes an interactive component respond; returns a function that undoes it. */
export function enhanceInteractive(el: HTMLElement, type: string, report: Report): (() => void) | void {
  switch (type) {
    case "Quiz":
      return quiz(el, report);
    case "Flashcards":
      return flashcards(el, report);
    case "Poll":
      return poll(el, report);
    case "Checklist":
      return checklist(el, report);
    case "WhatIf": {
      const a = whatIf(el), b = liveSliders(el);
      return () => {
        a();
        b();
      };
    }
    case "Slider":
      return liveSliders(el);
  }
}
