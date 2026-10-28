// The API (rust/api: signup.rs, github.rs, dashboard.rs, billing.rs), at
// /v1 on this page's own host, so the session cookie is this page's.

export class ApiError extends Error {
  constructor(
    public status: number,
    public reason: string,
    message: string,
  ) {
    super(message);
  }
}

export async function api<T>(method: string, path: string, body?: unknown): Promise<T> {
  const res = await fetch(`/v1/${path}`, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? undefined : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(res.status, data?.error?.type ?? "error", data?.error?.message ?? `The server answered ${res.status}.`);
  return data as T;
}

/** What went wrong, in words for the page. */
export const said = (e: unknown) => (e instanceof ApiError ? e.message : "The server can't be reached. Check your connection and try again.");

export interface Key {
  prefix: string;
  created_at: string;
  last_used: string | null;
}

export interface Account {
  email: string;
  plan: "free" | "build" | "scale";
  yearly: boolean;
  created_at: string;
  github: boolean;
  /** extra: calls run on past the month, billed (a paid plan a subscription pays for). */
  limits: { monthly: number; daily: number | null; renders: number; included: number | null; extra: boolean; per_minute: number; streams: number };
  /** plan_calls: this month's calls since the account moved to its plan (plan_since), what its month counts. */
  usage: { month_calls: number; plan_calls: number; plan_since: string | null; today_calls: number; month_renders: number; month_included: number };
  days: { day: string; calls: number; renders: number; included: number }[];
  projects: { name: string; debug_logs: boolean; keys: Key[] }[];
}

export interface Call {
  id: number;
  at: string;
  project: string;
  endpoint: string;
  model: string;
  answered_by: string | null;
  outcome: string;
  counted: boolean;
  ms: number;
  first_ms: number | null;
  valid: boolean | null;
  repaired: boolean | null;
  model_valid: boolean | null;
  model_errors: { component?: string; class?: string }[] | null;
  repair_rounds: number | null;
  ours: boolean;
}

export interface Subscription {
  id: string;
  plan: string;
  yearly: boolean;
  currency: "USD" | "INR";
  /** Dodo's: pending, active, past_due, on_hold, paused, cancelled, failed, expired. */
  status: string;
  /** The next billing date. */
  current_end: string | null;
  /** Set when it's cancelled to end with what's paid. */
  ends_at: string | null;
  /** A change set for the next billing date. */
  next: { plan: string; yearly: boolean; starts_at: string | null } | null;
}

export interface Price {
  /** Cents or paise, tax included. */
  month: number;
  year: number;
  /** An extra call past the month, in dollars or rupees. */
  extra: number | null;
}

export interface Billing {
  plan: string;
  yearly: boolean;
  /** The plan was given by us, not paid for. */
  given: boolean;
  /** The subscription paying now, or the newest when none does. */
  subscription: Subscription | null;
  prices: { plan: string; calls: number; USD: Price; INR: Price }[];
  tax_included: boolean;
  /** Something's been paid, so Dodo's portal has invoices and the card. */
  portal: boolean;
  /** Billing runs on Dodo's test mode: no money moves. */
  test_mode: boolean;
}

/** What a change of plan did: at once, waiting on its charge, from the next billing date, or a change to come taken back. */
export interface Change {
  at: "now" | "charging" | "next_billing_date" | "kept";
  plan: string;
  yearly: boolean;
  starts_at: string | null;
}

export interface NewKey {
  key: string;
  prefix: string;
  project: string;
}

/** A time (ISO, or Postgres's "2026-10-26 09:14:03+00") as "26 Oct 2026, 09:14", in the reader's own zone. */
export function when(ts: string | null): string {
  if (!ts) return "";
  const d = new Date(ts.replace(" ", "T").replace(/\+00$/, "Z"));
  if (Number.isNaN(d.getTime())) return ts;
  return d.toLocaleString("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
}

/** The same, short: "26 Oct, 09:14" this year. */
export function whenShort(ts: string): string {
  const d = new Date(ts.replace(" ", "T").replace(/\+00$/, "Z"));
  if (Number.isNaN(d.getTime())) return ts;
  const thisYear = d.getFullYear() === new Date().getFullYear();
  return d.toLocaleString("en-GB", { day: "numeric", month: "short", year: thisYear ? undefined : "numeric", hour: "2-digit", minute: "2-digit" });
}

export const count = (n: number) => n.toLocaleString("en-US");

/** Paise as rupees: 499900 as "₹4,999". */
export const rupees = (paise: number) => `₹${(paise / 100).toLocaleString("en-IN", { maximumFractionDigits: 2 })}`;

/** Cents or paise in their currency: 4900 USD as "$49", 3917 as "$39.17". */
export const money = (minor: number, currency: string) => (currency === "INR" ? rupees(minor) : `$${(minor / 100).toLocaleString("en-US", { maximumFractionDigits: 2 })}`);

export const planName = (p: string) => p.charAt(0).toUpperCase() + p.slice(1);
