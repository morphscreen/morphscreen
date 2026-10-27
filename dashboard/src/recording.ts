// Microsoft Clarity on the sign-in page only (roadmap V5), as on
// morphscreen.com: nothing loads until the visitor says yes, the choice goes
// to Clarity's consent API (v2) first, and the email field is masked. An
// answer given on morphscreen.com comes along on its sign-up links (rec=yes
// or rec=no), so nobody is asked twice. Clarity never records the dashboard:
// leaving the sign-in page after it loaded reloads the page without it.

import { useCallback, useEffect, useState } from "react";

const CLARITY = "z48i0099gs";
const CHOICE = "ms-recording";

type Clarity = ((...a: unknown[]) => void) & { q?: unknown[][] };
declare global {
  interface Window {
    clarity?: Clarity;
  }
}

function read(): string | null {
  try {
    return localStorage.getItem(CHOICE);
  } catch {
    return null;
  }
}

function write(v: "yes" | "no") {
  try {
    localStorage.setItem(CHOICE, v);
  } catch {}
}

function clarity(...a: unknown[]) {
  if (!window.clarity) {
    const q: Clarity = (...args: unknown[]) => void (q.q ??= []).push(args);
    window.clarity = q;
  }
  window.clarity(...a);
}

let loaded = false;

/** Whether Clarity was loaded on this page (then the dashboard must not run in it). */
export const recording = () => loaded;

function load() {
  if (loaded) return;
  loaded = true;
  clarity("consentv2", { ad_Storage: "denied", analytics_Storage: "granted" });
  clarity("set", "step", "signin");
  const s = document.createElement("script");
  s.async = true;
  s.src = `https://www.clarity.ms/tag/${CLARITY}`;
  document.head.append(s);
}

const idle = (f: () => void) => ("requestIdleCallback" in window ? requestIdleCallback(f, { timeout: 4000 }) : setTimeout(f, 2000));

/** The question for the sign-in page: whether to ask it, and how to answer it. */
export function useRecording() {
  const [ask, setAsk] = useState(false);
  useEffect(() => {
    const given = new URLSearchParams(location.search).get("rec");
    if (given === "yes" || given === "no") write(given);
    const choice = read();
    if (choice === "yes") idle(load);
    else if (choice !== "no") setAsk(true);
  }, []);
  const answer = useCallback((yes: boolean) => {
    write(yes ? "yes" : "no");
    setAsk(false);
    if (yes) idle(load);
  }, []);
  return { ask, answer };
}
