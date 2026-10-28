// What a sign-up sends to show it's a person (signup.rs): Cloudflare
// Turnstile's token, FingerprintJS's visitor id for the device check (the
// privacy notice names it), and where the visit came from.

import { useCallback, useEffect, useRef, useState } from "react";
import FingerprintJS from "@fingerprintjs/fingerprintjs";

/** Turnstile's site key: public, the secret is msapi's. */
export const TURNSTILE_SITE_KEY = "0x4AAAAAAFmmVSV3nhSaTYSx";
/** The terms and privacy notice agreed to, as their version (morphscreen.com/terms and /privacy, in site/pages). */
export const CONSENT = "2026-10-28";

interface Turnstile {
  render(el: HTMLElement, opts: Record<string, unknown>): string;
  reset(id: string): void;
  remove(id: string): void;
}
declare global {
  interface Window {
    turnstile?: Turnstile;
  }
}

let loading: Promise<Turnstile> | null = null;
function loadTurnstile(): Promise<Turnstile> {
  loading ??= new Promise((resolve, reject) => {
    const s = document.createElement("script");
    s.src = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
    s.async = true;
    s.onload = () => (window.turnstile ? resolve(window.turnstile) : reject(new Error("no turnstile")));
    s.onerror = () => {
      loading = null;
      reject(new Error("Turnstile didn't load"));
    };
    document.head.appendChild(s);
  });
  return loading;
}

/** Turnstile's widget in `ref`: its newest token (each works once), and a reset for the next. */
export function useTurnstile() {
  const ref = useRef<HTMLDivElement>(null);
  const id = useRef<string | null>(null);
  const [token, setToken] = useState("");
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let gone = false;
    loadTurnstile().then(
      (t) => {
        if (gone || !ref.current) return;
        id.current = t.render(ref.current, {
          sitekey: TURNSTILE_SITE_KEY,
          theme: "auto",
          appearance: "interaction-only",
          callback: (v: string) => setToken(v),
          "expired-callback": () => setToken(""),
          "error-callback": () => setFailed(true),
        });
      },
      () => setFailed(true),
    );
    return () => {
      gone = true;
      if (id.current) window.turnstile?.remove(id.current);
    };
  }, []);
  const reset = useCallback(() => {
    setToken("");
    if (id.current) window.turnstile?.reset(id.current);
  }, []);
  return { ref, token, failed, reset };
}

let visitor: Promise<string | undefined> | null = null;
/** FingerprintJS's visitor id, or nothing when it can't run (the sign-up goes on without it). */
export function device(): Promise<string | undefined> {
  visitor ??= FingerprintJS.load()
    .then((fp) => fp.get())
    .then((r) => r.visitorId)
    .catch(() => undefined);
  return visitor;
}

const FROM = "ms-from";
/** Where this visit came from: ref and utm_* from the first page's address, kept for the visit. */
export function from(): Record<string, string> {
  try {
    const kept = sessionStorage.getItem(FROM);
    if (kept) return JSON.parse(kept);
    const q = new URLSearchParams(location.search);
    const f: Record<string, string> = {};
    for (const [k, v] of q) if (k === "ref" || k.startsWith("utm_")) f[k] = v.slice(0, 200);
    sessionStorage.setItem(FROM, JSON.stringify(f));
    return f;
  } catch {
    return {};
  }
}
