// The interactive pack on the web (roadmap Q7): the core's HTML already
// works with no script (radio buttons, an answer behind a disclosure, cards
// that open, checkboxes, starting results). This marks answers, flips cards,
// counts progress and works results out live, and reports what the reader
// did: a quiz's score and a vote ask for the model's next turn; ticks and
// known cards are state the app keeps.
//
// Each component's state also goes out as plain JSON and can be set from
// outside (an agent's shared state, roadmap Q9), the same shape on every
// platform: Quiz {answers: [choice index or null]}, Flashcards {known:
// [card index]}, Poll {vote: option or null}, Checklist {done: [item
// index]}, WhatIf {values: {slider name: number}}. Setting it reports no
// action: the reader didn't act.

import type { Action } from "./actions";

type Report = (a: Action) => void;
/** A component's state, as it changes. */
export type StateOut = (value: Record<string, unknown>) => void;
/** A live component: undo it, or set its state. */
export interface Live {
  off: () => void;
  set?: (value: any) => void;
}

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

function quiz(el: HTMLElement, report: Report, out: StateOut): Live {
  const qs = Array.from(el.querySelectorAll<HTMLElement>("li.question"));
  const score = el.querySelector<HTMLElement>(".score");
  const answers: ({ question: string; choice: string; right: boolean | null } | undefined)[] = [];
  const picked: (number | null)[] = qs.map(() => null);
  const offs: (() => void)[] = [];
  const mark = (q: HTMLElement, k: number, input: HTMLInputElement) => {
    q.dataset.answered = "1";
    input.checked = true;
    const right = q.dataset.answer;
    const ok = right === undefined ? null : input.value === right;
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
    picked[k] = Number(input.value);
  };
  const unmark = (q: HTMLElement, k: number) => {
    delete q.dataset.answered;
    q.classList.remove("answered", "is-right", "is-wrong");
    q.querySelectorAll<HTMLInputElement>("input").forEach((i) => {
      i.disabled = false;
      i.checked = false;
      i.closest("label")?.classList.remove("right", "wrong");
    });
    const why = q.querySelector<HTMLDetailsElement>("details.explain");
    if (why) why.open = false;
    answers[k] = undefined;
    picked[k] = null;
  };
  /** The score once every question is answered; true when that just happened. */
  const tally = () => {
    const all = answers.filter(Boolean).length === qs.length;
    if (score) {
      score.textContent = all ? `${answers.filter((a) => a?.right).length} of ${qs.length} right` : "";
      score.hidden = !all;
    }
    return all;
  };
  qs.forEach((q, k) => {
    const set = q.querySelector("fieldset");
    const onChange = (ev: Event) => {
      const input = ev.target as HTMLInputElement;
      if (input.type !== "radio" || q.dataset.answered) return;
      mark(q, k, input);
      out({ answers: [...picked] });
      if (tally()) report({ type: "quiz", node: el.dataset.msId ?? "", score: answers.filter((a) => a?.right).length, total: qs.length, answers: answers as { question: string; choice: string; right: boolean | null }[] });
    };
    set?.addEventListener("change", onChange);
    offs.push(() => set?.removeEventListener("change", onChange));
  });
  return {
    off: () => offs.forEach((f) => f()),
    set: (v: { answers?: (number | null)[] }) => {
      qs.forEach((q, k) => {
        const want = v?.answers?.[k];
        if (typeof want !== "number") {
          if (picked[k] !== null) unmark(q, k);
          return;
        }
        if (picked[k] === want) return;
        if (picked[k] !== null) unmark(q, k);
        const input = q.querySelector<HTMLInputElement>(`input[value="${want}"]`);
        if (input) mark(q, k, input);
      });
      tally();
    },
  };
}

function flashcards(el: HTMLElement, report: Report, out: StateOut): Live {
  const cards = Array.from(el.querySelectorAll<HTMLDetailsElement>("details.card"));
  const known = new Set<number>();
  const line = document.createElement("p");
  line.className = "progress-line";
  line.dataset.msAdded = "1";
  const bar = document.createElement("progress");
  bar.max = cards.length;
  const words = document.createElement("span");
  line.append(bar, words);
  el.querySelector("ol")?.before(line);
  const show = () => {
    bar.value = known.size;
    words.textContent = `${known.size} of ${cards.length} known`;
    cards.forEach((c, k) => c.classList.toggle("known", known.has(k)));
  };
  show();
  const offs: (() => void)[] = [];
  cards.forEach((card, k) => {
    // Once turned over, the card asks whether the reader knew it.
    const row = document.createElement("div");
    row.className = "card-actions";
    row.dataset.msAdded = "1";
    for (const [label, knew] of [["Got it", true], ["Again", false]] as const) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `btn ${knew ? "secondary" : "tertiary"} small`;
      b.textContent = label;
      const on = () => {
        if (knew) known.add(k);
        else known.delete(k);
        card.open = false;
        show();
        const list = [...known].sort((a, b) => a - b);
        out({ known: list });
        report({ type: "state", node: el.dataset.msId ?? "", name: "known", value: list.map((i) => text(cards[i].querySelector("summary"))) });
      };
      b.addEventListener("click", on);
      offs.push(() => b.removeEventListener("click", on));
      row.appendChild(b);
    }
    card.appendChild(row);
  });
  return {
    off: () => {
      offs.forEach((f) => f());
      el.querySelectorAll("[data-ms-added]").forEach((x) => x.remove());
    },
    set: (v: { known?: number[] }) => {
      known.clear();
      for (const k of v?.known ?? []) if (Number.isInteger(k) && k >= 0 && k < cards.length) known.add(k);
      show();
    },
  };
}

function poll(el: HTMLElement, report: Report, out: StateOut): Live {
  const name = el.dataset.name ?? "";
  const status = document.createElement("p");
  status.className = "poll-status";
  status.dataset.msAdded = "1";
  status.hidden = true;
  el.appendChild(status);
  const change = document.createElement("button");
  change.type = "button";
  change.className = "btn tertiary small";
  change.textContent = "Change vote";
  const inputs = () => Array.from(el.querySelectorAll<HTMLInputElement>("input[type=radio]"));
  const voted = (i: HTMLInputElement) => {
    i.checked = true;
    inputs().forEach((x) => (x.disabled = true));
    status.replaceChildren(`You voted for ${text(i.closest("label"))}. `, change);
    status.hidden = false;
  };
  const open = () => {
    inputs().forEach((x) => {
      x.disabled = false;
      x.checked = false;
    });
    status.hidden = true;
  };
  const onChange = (ev: Event) => {
    const i = ev.target as HTMLInputElement;
    if (i.type !== "radio") return;
    voted(i);
    out({ vote: i.value });
    report({ type: "vote", node: el.dataset.msId ?? "", name, choice: i.value });
  };
  const onAgain = () => {
    open();
    out({ vote: null });
  };
  el.addEventListener("change", onChange);
  change.addEventListener("click", onAgain);
  return {
    off: () => {
      el.removeEventListener("change", onChange);
      status.remove();
    },
    set: (v: { vote?: string | null }) => {
      const i = typeof v?.vote === "string" ? inputs().find((x) => x.value === v.vote) : undefined;
      if (i) voted(i);
      else open();
    },
  };
}

function checklist(el: HTMLElement, report: Report, out: StateOut): Live {
  const name = el.dataset.name ?? "";
  const boxes = () => Array.from(el.querySelectorAll<HTMLInputElement>("input[type=checkbox]"));
  const bar = el.querySelector("progress");
  const words = el.querySelector(".progress-line span");
  const show = () => {
    const all = boxes();
    const done = all.filter((b) => b.checked);
    if (bar) bar.value = done.length;
    if (words) words.textContent = `${done.length} of ${all.length} done`;
    return all;
  };
  const onChange = () => {
    const all = show();
    out({ done: all.flatMap((b, k) => (b.checked ? [k] : [])) });
    report({ type: "state", node: el.dataset.msId ?? "", name, value: all.filter((b) => b.checked).map((b) => text(b.closest("label"))) });
  };
  el.addEventListener("change", onChange);
  return {
    off: () => el.removeEventListener("change", onChange),
    set: (v: { done?: number[] }) => {
      const done = new Set(v?.done ?? []);
      boxes().forEach((b, k) => (b.checked = done.has(k)));
      show();
    },
  };
}

function whatIf(el: HTMLElement, out: StateOut): Live {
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
  const onInput = () => {
    run();
    out({ values: Object.fromEntries(vars.map((v, k) => [v, Number(sliders[k]?.value)])) });
  };
  el.addEventListener("input", onInput);
  return {
    off: () => el.removeEventListener("input", onInput),
    set: (v: { values?: Record<string, number> }) => {
      vars.forEach((name, k) => {
        const n = v?.values?.[name];
        const s = sliders[k];
        if (!s || typeof n !== "number" || !Number.isFinite(n)) return;
        s.value = String(n);
        const shown = s.parentElement?.querySelector(".range output");
        if (shown) shown.textContent = s.value;
      });
      run();
    },
  };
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

/** Makes an interactive component respond; returns it live, or nothing for other types. */
export function enhanceInteractive(el: HTMLElement, type: string, report: Report, out: StateOut = () => {}): Live | void {
  switch (type) {
    case "Quiz":
      return quiz(el, report, out);
    case "Flashcards":
      return flashcards(el, report, out);
    case "Poll":
      return poll(el, report, out);
    case "Checklist":
      return checklist(el, report, out);
    case "WhatIf": {
      const a = whatIf(el, out),
        b = liveSliders(el);
      return {
        off: () => {
          a.off();
          b();
        },
        set: a.set,
      };
    }
    case "Slider":
      return { off: liveSliders(el) };
  }
}
