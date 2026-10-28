// The admin's API (rust/api/src/admin.rs), on the same address as this page.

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
  const res = await fetch(`/admin/api/${path}`, {
    method,
    credentials: "same-origin",
    headers: body === undefined ? undefined : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new ApiError(res.status, data?.error?.type ?? "error", data?.error?.message ?? `The server answered ${res.status}.`);
  return data as T;
}

export interface AccountRow {
  id: number;
  email: string;
  created_at: string;
  plan: string;
  yearly: boolean;
  suspended: boolean;
  verified: boolean;
  consent: string | null;
  shared_device: boolean;
  admin: boolean;
  bonus_calls: number;
  country: string | null;
  source: Record<string, string>;
  first_key: string | null;
  first_call: string | null;
  month_calls: number;
}

export interface AccountList {
  accounts: AccountRow[];
  total: number;
  page: number;
  per_page: number;
}

export interface Key {
  prefix: string;
  created_at: string;
  last_used: string | null;
  revoked_at: string | null;
}

export interface Holdings {
  account: {
    id: number;
    email: string;
    created_at: string;
    plan: string;
    yearly: boolean;
    suspended: boolean;
    verified_at: string | null;
    consent: string | null;
    consented_at: string | null;
    shared_device: boolean;
    admin: boolean;
    bonus_calls: number;
    device_known: boolean;
    same_device_accounts: number;
    /** Who set the plan: billing (a subscription), admin (given, not billed) or signup (free). */
    plan_by: string;
  };
  this_month: { calls: number; today: number; renders: number; on_our_key: number };
  /** The newest Dodo subscription, whatever its state. */
  subscription: { id: string; plan: string; yearly: boolean; status: string; current_end: string | null; currency: string; ends_at: string | null; next_plan: string | null } | null;
  /** Its payments, newest first, with what's been refunded of each (smallest unit). */
  payments: { id: string; amount: number; currency: string; refunded: number; at: string; subscription: string | null }[];
  projects: { id: number; name: string; debug_logs: boolean; created_at: string; keys: Key[] }[];
  usage: { day: string; calls: number; renders: number; included: number }[];
  calls: { at: string; endpoint: string; model: string; outcome: string; counted: boolean; ms: number; first_ms: number | null; valid: boolean | null; repaired: boolean | null; answered_by: string | null; ours: boolean; cost: number | null }[];
  events: { at: string; name: string; country: string | null; props: Record<string, unknown> }[];
  notes: { at: string; by: string; text: string }[];
}

export interface AuditList {
  audit: { at: string; admin: string; action: string; account: number | null; detail: Record<string, unknown> }[];
  total: number;
  page: number;
  per_page: number;
}

/** "2026-10-26 09:14:03.123+00" as "26 Oct 2026, 09:14". */
export function when(ts: string | null): string {
  if (!ts) return "";
  const d = new Date(ts.replace(" ", "T").replace(/\+00$/, "Z"));
  if (Number.isNaN(d.getTime())) return ts;
  return d.toLocaleString("en-GB", { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit" });
}

export const count = (n: number) => n.toLocaleString("en-US");
