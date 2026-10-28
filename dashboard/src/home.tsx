// The signed-in dashboard (roadmap H3, drawn in MorphScreenUI by Z3): usage,
// keys, calls, billing and the account, each a tab (#keys, #calls, #billing,
// #account) in a glass capsule that floats over the page.

import { useCallback, useEffect, useRef, useState } from "react";
import {
  Alert,
  Badge,
  Button,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  Switch,
  Tab,
  TabList,
  TabPanel,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeaderCell,
  TableRow,
  Tabs,
  useToast,
} from "hosanna-ui";
import { lens } from "../../ui/glass";
import { api, ApiError, count, money, planName, said, when, whenShort, type Account, type Billing, type Call, type Change, type NewKey } from "./api";
import { checkout } from "./checkout";
import { useTurnstile } from "./human";
import { KeyOnce } from "./signin";
import { DailyCalls, Meters, nextMonth } from "./usage";

const TABS = ["overview", "keys", "calls", "billing", "account"] as const;
type TabName = (typeof TABS)[number];

// Dodo's checkout page comes back to /billing.
const fromHash = (): TabName => (location.pathname === "/billing" ? "billing" : (TABS as readonly string[]).includes(location.hash.slice(1)) ? (location.hash.slice(1) as TabName) : "overview");

/** How long a revoked key keeps working, so the revoke can be undone (UNDO_SECONDS in dashboard.rs). */
const UNDO_SECONDS = 8;

const FIRST_CALL = `curl https://api.morphscreen.com/v1/chat/completions \\
  -H "X-MorphScreen-Key: $MORPHSCREEN_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"model": "deepseek/deepseek-v4.1-flash", "messages": [{"role": "user", "content": "Plan a weekend in Lisbon"}]}'`;

/** The docs a builder reaches for first, on morphscreen.com. */
const DOCS = [
  ["Quickstart", "https://morphscreen.com/docs/quickstart"],
  ["API reference", "https://morphscreen.com/docs/reference/api"],
  ["Web SDK", "https://morphscreen.com/docs/reference/web"],
  ["Components", "https://morphscreen.com/docs/components"],
  ["All the docs", "https://morphscreen.com/docs"],
];
const INSTALL = "npm install @morphscreen/web";

/** Where to start: the web SDK's install line to copy, and the docs. */
function StartBuilding() {
  const [copied, setCopied] = useState("");
  const copy = () =>
    navigator.clipboard?.writeText(INSTALL).then(
      () => setCopied("Copied"),
      () => setCopied("Select it to copy"),
    ) ?? setCopied("Select it to copy");
  useEffect(() => {
    if (!copied) return;
    const t = setTimeout(() => setCopied(""), 1600);
    return () => clearTimeout(t);
  }, [copied]);
  return (
    <section className="msui-panel ms-start" aria-labelledby="start-head">
      <div className="ms-start__text">
        <h2 id="start-head" className="msui-headline">
          Start building
        </h2>
        <p className="msui-small">The web SDK draws answers as they stream. It's on npm with the public launch; until then, the quickstart's one call to the API does the same job.</p>
      </div>
      <div className="ms-install">
        <code className="ms-install__cmd">
          <span className="ms-install__sign" aria-hidden="true">
            ${" "}
          </span>
          {INSTALL}
        </code>
        <Button size="sm" onClick={copy} aria-label="Copy the install command">
          {copied || "Copy"}
        </Button>
      </div>
      <nav className="ms-start__docs" aria-label="Docs">
        {DOCS.map(([label, href]) => (
          <a key={href} href={href} target="_blank" rel="noopener">
            {label}
          </a>
        ))}
      </nav>
    </section>
  );
}

/** The countdown a toast carries while something can still be undone. */
function Ring() {
  return (
    <svg className="msui-ring" viewBox="0 0 22 22" aria-hidden="true" style={{ ["--msui-ring-for" as string]: `${UNDO_SECONDS}s` }}>
      <circle cx="11" cy="11" r="9" />
      <circle cx="11" cy="11" r="9" />
    </svg>
  );
}

export function Home({ account, reload, signOut }: { account: Account; reload: () => void; signOut: () => void }) {
  const [tab, setTab] = useState<TabName>(fromHash);
  const nav = useRef<HTMLDivElement>(null);
  const failed = useFailed();
  useEffect(() => {
    const on = () => setTab(fromHash());
    addEventListener("hashchange", on);
    return () => removeEventListener("hashchange", on);
  }, []);
  useEffect(() => (nav.current ? lens(nav.current) : undefined), []);
  const pick = (v: string) => {
    setTab(v as TabName);
    history.replaceState(null, "", v === "overview" ? "/" : `/#${v}`);
    scrollTo({ top: 0 });
  };
  const keys = useKeys(reload);
  return (
    <Tabs value={tab} onValueChange={pick}>
      <TabList ref={nav} aria-label="Dashboard" className="msui-glass msui-glass-tabs ms-nav">
        <Tab value="overview">Overview</Tab>
        <Tab value="keys">Keys</Tab>
        <Tab value="calls" badge={failed.calls && failed.calls.length > 0 ? <span className="ms-nav__count msui-num">{failed.calls.length}</span> : undefined}>
          Calls
        </Tab>
        <Tab value="billing">Billing</Tab>
        <Tab value="account">Account</Tab>
      </TabList>
      <TabPanel value="overview">
        <Overview a={account} keys={keys} failed={failed} go={pick} />
      </TabPanel>
      <TabPanel value="keys">
        <Keys a={account} keys={keys} />
      </TabPanel>
      <TabPanel value="calls">
        <Calls go={pick} />
      </TabPanel>
      <TabPanel value="billing">
        <BillingTab a={account} reload={reload} />
      </TabPanel>
      <TabPanel value="account">
        <AccountTab a={account} signOut={signOut} />
      </TabPanel>
      {keys.dialog}
    </Tabs>
  );
}

/** The calls that failed in the last 7 days, newest first, for "Needs a look" and the Calls tab's count. */
function useFailed() {
  const [calls, setCalls] = useState<Call[] | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => {
    const since = Date.now() - 7 * 86400_000;
    api<{ calls: Call[] }>("GET", "account/calls?failed=true").then(
      (v) => (setCalls(v.calls.filter((c) => new Date(c.at.replace(" ", "T").replace(/\+00$/, "Z")).getTime() >= since)), setError("")),
      (e) => setError(said(e)),
    );
  }, []);
  useEffect(load, [load]);
  return { calls, error, load };
}

/** Making keys, revoking them with 8 s to undo, and a project's debug logs, with undo too. */
function useKeys(reload: () => void) {
  const { toast } = useToast();
  const [made, setMade] = useState<NewKey | null>(null);
  const [busy, setBusy] = useState("");
  const make = async (project: string) => {
    setBusy(project);
    try {
      setMade(await api<NewKey>("POST", "account/keys", { project }));
      reload();
    } catch (e) {
      toast({ title: "No key was made", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };
  const restore = async (prefix: string) => {
    try {
      await api("POST", "account/keys/restore", { prefix });
      toast({ id: `revoke-${prefix}`, title: `${prefix}... works as before`, duration: 4000 });
      reload();
    } catch (e) {
      toast({ id: `revoke-${prefix}`, title: "Too late to undo", description: e instanceof ApiError && e.reason === "too_late" ? "The key had already stopped. Make a new one." : said(e), tone: "danger" });
    }
  };
  const revoke = async (prefix: string) => {
    try {
      await api("POST", "account/keys/revoke", { prefix });
      toast({
        id: `revoke-${prefix}`,
        title: (
          <span className="ms-toast-title">
            <Ring />
            {prefix}... revoked
          </span>
        ),
        description: `Apps using it stop in ${UNDO_SECONDS} s.`,
        duration: UNDO_SECONDS * 1000,
        action: { label: "Undo", onClick: () => restore(prefix) },
      });
      reload();
    } catch (e) {
      toast({ title: "The key wasn't revoked", description: said(e), tone: "danger" });
    }
  };
  const debug = async (project: string, on: boolean, undo = true) => {
    try {
      await api("POST", "account/debug", { project, on });
      reload();
      if (undo)
        toast({
          id: `debug-${project}`,
          title: on ? `Keeping prompts and answers for ${project}` : `Debug logs off for ${project}`,
          description: on ? "From the next call, for 7 days each." : "Nothing new is kept; what's kept ages out within 7 days.",
          duration: 6000,
          action: { label: "Undo", onClick: () => debug(project, !on, false) },
        });
    } catch (e) {
      toast({ title: "That didn't change", description: said(e), tone: "danger" });
    }
  };
  const dialog = (
    <Dialog open={made !== null} onOpenChange={(o) => !o && setMade(null)} title="Your new key" description={made ? `For the project called ${made.project}.` : undefined}>
      {made && <KeyOnce k={made} />}
    </Dialog>
  );
  return { make, revoke, debug, busy, dialog };
}

type KeyActions = ReturnType<typeof useKeys>;

/** What the calls so far say about the rest of the month. */
function pace(a: Account): string | null {
  const now = new Date();
  const day = now.getUTCDate();
  const days = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 0)).getUTCDate();
  const used = a.usage.plan_calls;
  if (day < 3 || used === 0) return null;
  const perDay = used / day;
  const projected = Math.round(perDay * days);
  const limit = a.limits.monthly;
  if (projected > limit && used < limit) {
    const at = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), Math.ceil(limit / perDay)));
    return `At this pace you pass ${count(limit)} around ${at.toLocaleDateString("en-GB", { day: "numeric", month: "long", timeZone: "UTC" })}`;
  }
  const round = projected >= 1000 ? Math.round(projected / 100) * 100 : projected;
  return `At this pace you'll use about ${count(round)} by the ${days}${days === 31 ? "st" : "th"}`;
}

function Overview({ a, keys, failed, go }: { a: Account; keys: KeyActions; failed: ReturnType<typeof useFailed>; go: (t: string) => void }) {
  const used = a.usage.plan_calls;
  const next = pace(a);
  const project = a.projects[0];
  return (
    <div className="ms-page">
      <div className="ms-hero">
        <div className="ms-hero__text">
          <h1 className="msui-title1 msui-num">
            {count(used)} {used === 1 ? "call" : "calls"} this month
          </h1>
          <p className="msui-body">
            of {count(a.limits.monthly)} on the {planName(a.plan)} plan. The count starts again on {nextMonth()}.
          </p>
        </div>
        <div className="ms-hero__act">
          {next && <span className="msui-small ms-hero__pace">{next}</span>}
          {a.plan === "free" && (
            <Button variant="primary" size="lg" onClick={() => go("billing")}>
              Move to Build
            </Button>
          )}
        </div>
      </div>

      <StartBuilding />

      <div className="ms-grid">
        <Meters a={a} />
        <DailyCalls days={a.days} />
      </div>

      <div className="ms-grid">
        <section className="msui-panel ms-list-panel" aria-labelledby="keys-head">
          <div className="ms-panel-head">
            <h2 id="keys-head" className="msui-headline">Keys</h2>
            <span className="ms-spacer" />
            {project && (
              <Button size="sm" onClick={() => keys.make(project.name)} loading={keys.busy === project.name}>
                New key
              </Button>
            )}
          </div>
          {a.projects.flatMap((p) => p.keys.map((k) => ({ p, k }))).length === 0 ? (
            <p className="msui-small ms-row">No keys yet. Make one, then send your first call from a server.</p>
          ) : (
            a.projects
              .flatMap((p) => p.keys.map((k) => ({ p, k })))
              .slice(0, 4)
              .map(({ p, k }) => (
                <div className="ms-row" key={k.prefix}>
                  <span className="ms-row__main">
                    <code className="ms-row__key">{k.prefix}...</code>
                    <span className="msui-caption">
                      {p.name} · {k.last_used ? `used ${whenShort(k.last_used)}` : `never used, made ${whenShort(k.created_at)}`}
                    </span>
                  </span>
                  <Button variant="ghost" size="sm" onClick={() => keys.revoke(k.prefix)}>
                    Revoke
                  </Button>
                </div>
              ))
          )}
        </section>

        <section className="msui-panel ms-list-panel" aria-labelledby="look-head">
          <div className="ms-panel-head">
            <h2 id="look-head" className="msui-headline">Needs a look</h2>
            <span className="ms-spacer" />
            {failed.calls && <span className="msui-caption">{failed.calls.length === 0 ? "the last 7 days" : `${failed.calls.length} failed in the last 7 days`}</span>}
          </div>
          {failed.error && <p className="msui-small ms-row">These didn't load: {failed.error}</p>}
          {failed.calls?.length === 0 && <p className="msui-small ms-row">No call failed in the last 7 days.</p>}
          {failed.calls?.slice(0, 3).map((c) => {
            const [label, tone] = outcome(c);
            return (
              <div className="ms-row" key={c.id}>
                <Badge tone={tone}>{label}</Badge>
                <span className="ms-row__main msui-small">
                  <span className="ms-row__strong">{c.model || c.endpoint}</span> {whenShort(c.at)}. {explain(c)}
                </span>
                <a href="#calls" onClick={(e) => (e.preventDefault(), go("calls"))} className="ms-row__link">
                  Open
                </a>
              </div>
            );
          })}
        </section>
      </div>
    </div>
  );
}

/** One sentence on what happened to a call that needs a look. */
function explain(c: Call): string {
  const errors = (c.model_errors ?? []).map((e) => [e.component, e.class].filter(Boolean).join(": "));
  const counted = c.counted ? "" : " Not counted against your plan.";
  if (c.outcome === "done" && c.repaired) return `${errors.length || "Some"} ${errors.length === 1 ? "error" : "errors"} fixed in ${c.repair_rounds ?? 1} ${c.repair_rounds === 1 ? "round" : "rounds"}; your users saw a valid answer.${counted}`;
  if (c.outcome === "cut") return `The answer hit the length limit.${counted}`;
  if (c.outcome === "failed") return `The model didn't answer.${counted}`;
  return `${errors.slice(0, 2).join(", ") || outcome(c)[0]}.${counted}`;
}

function Keys({ a, keys }: { a: Account; keys: KeyActions }) {
  return (
    <div className="ms-page">
      <div className="ms-hero__text">
        <h1 className="msui-title2">Keys</h1>
        <p className="msui-body">A key goes in the X-MorphScreen-Key header. Each is shown once when it's made; we keep only its hash. A revoked key keeps working for {UNDO_SECONDS} seconds, so you can undo it.</p>
      </div>
      {a.projects.map((p) => (
        <section className="msui-panel ms-list-panel" key={p.name} aria-label={`Project ${p.name}`}>
          <div className="ms-panel-head">
            <h2 className="msui-headline">Project {p.name}</h2>
            <span className="msui-caption">
              {p.keys.length} of 20 keys
            </span>
            <span className="ms-spacer" />
            <Button size="sm" onClick={() => keys.make(p.name)} loading={keys.busy === p.name}>
              New key
            </Button>
          </div>
          {p.keys.length === 0 ? (
            <p className="msui-small ms-row">No keys yet. Make one to start calling the API.</p>
          ) : (
            p.keys.map((k) => (
              <div className="ms-row" key={k.prefix}>
                <span className="ms-row__main">
                  <code className="ms-row__key">{k.prefix}...</code>
                  <span className="msui-caption">
                    made {when(k.created_at)} · {k.last_used ? `last used ${when(k.last_used)}` : "never used"}
                  </span>
                </span>
                <Button variant="ghost" size="sm" onClick={() => keys.revoke(k.prefix)}>
                  Revoke
                </Button>
              </div>
            ))
          )}
          <div className="ms-row">
            <Switch
              checked={p.debug_logs}
              onChange={(e) => keys.debug(p.name, e.currentTarget.checked)}
              label="Keep prompts and answers for 7 days"
              description="To debug this project. We keep nothing a reader or a model wrote unless this is on, and delete it after 7 days."
            />
          </div>
        </section>
      ))}
    </div>
  );
}

/** The codes a call that never reached an answer is recorded with (chat.rs, pipeline.rs), in words. */
const REFUSED: Record<string, string> = {
  model_error: "Model error",
  model_timeout: "Model timed out",
  model_unavailable: "Model unavailable",
  model_stream_ended: "Model stopped early",
  model_stream_failed: "Model's stream broke",
};

/** A call's outcome in words, with the tone that goes with it. */
function outcome(c: Call): [string, "success" | "warning" | "danger" | "neutral"] {
  if (c.outcome === "done") return c.valid === false ? ["Not valid", "danger"] : c.repaired ? ["Repaired", "warning"] : ["Answered", "success"];
  if (c.outcome === "cut") return ["Cut at the length limit", "warning"];
  if (c.outcome === "gone") return ["Reader left", "neutral"];
  if (c.outcome === "failed") return ["Model failed", "danger"];
  const words = REFUSED[c.outcome] ?? c.outcome.replace(/_/g, " ");
  return [words.charAt(0).toUpperCase() + words.slice(1), "danger"];
}

function Calls({ go }: { go: (t: string) => void }) {
  const [failed, setFailed] = useState(false);
  const [calls, setCalls] = useState<Call[] | null>(null);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  const load = useCallback(() => {
    setError("");
    api<{ calls: Call[] }>("GET", `account/calls${failed ? "?failed=true" : ""}`).then(
      (v) => setCalls(v.calls),
      (e) => setError(said(e)),
    );
  }, [failed]);
  useEffect(load, [load]);
  const copy = () => navigator.clipboard?.writeText(FIRST_CALL).then(() => setCopied(true), () => {});
  return (
    <div className="ms-page">
      <div className="ms-hero">
        <div className="ms-hero__text">
          <h1 className="msui-title2">Calls</h1>
          <p className="msui-body">The newest 100, with what each answer was like and what repair did. Never a prompt or an answer.</p>
        </div>
        <div className="ms-hero__act">
          <Switch checked={failed} onChange={(e) => setFailed(e.currentTarget.checked)} label="Only failed" />
          <Button variant="secondary" size="sm" onClick={load}>
            Refresh
          </Button>
        </div>
      </div>
      {error && <ErrorState title="The calls didn't load" description={error} onRetry={load} />}
      {calls && calls.length === 0 && failed && <EmptyState title="No failed calls" description="Every call so far brought a valid answer back." />}
      {calls && calls.length === 0 && !failed && (
        <section className="msui-panel ms-empty">
          <h2 className="msui-title3">No calls yet</h2>
          <p className="msui-small">Make a key, then send this from your server. Your first answer shows up here when you refresh.</p>
          <pre className="ms-code" tabIndex={0} aria-label="The first call">
            {FIRST_CALL}
          </pre>
          <div className="ms-actions">
            <Button variant="primary" onClick={() => go("keys")}>
              Make a key
            </Button>
            <Button variant="secondary" onClick={copy}>
              {copied ? "Copied" : "Copy the call"}
            </Button>
          </div>
        </section>
      )}
      {calls && calls.length > 0 && (
        <div className="msui-panel ms-table-panel">
          <Table density="compact" aria-label="Calls">
            <TableHead>
              <TableRow>
                <TableHeaderCell>When</TableHeaderCell>
                <TableHeaderCell>Model</TableHeaderCell>
                <TableHeaderCell>Outcome</TableHeaderCell>
                <TableHeaderCell>Errors the model made</TableHeaderCell>
                <TableHeaderCell numeric>First part</TableHeaderCell>
                <TableHeaderCell numeric>Whole answer</TableHeaderCell>
                <TableHeaderCell>Model paid by</TableHeaderCell>
              </TableRow>
            </TableHead>
            <TableBody>
              {calls.map((c) => {
                const [label, tone] = outcome(c);
                const errors = (c.model_errors ?? []).map((e) => [e.component, e.class].filter(Boolean).join(": "));
                return (
                  <TableRow key={c.id}>
                    <TableCell className="ms-nowrap">{whenShort(c.at)}</TableCell>
                    <TableCell>
                      {c.model || c.endpoint}
                      {c.answered_by && c.answered_by !== c.model && <span className="msui-caption"> answered by {c.answered_by}</span>}
                    </TableCell>
                    <TableCell>
                      <Badge tone={tone} className="ms-nowrap">
                        {label}
                      </Badge>
                    </TableCell>
                    <TableCell>
                      {errors.length > 0 && (
                        <span className="msui-small">
                          {errors.slice(0, 3).join(", ")}
                          {errors.length > 3 && ` and ${errors.length - 3} more`}
                          {c.repair_rounds ? `; ${c.repair_rounds} repair ${c.repair_rounds === 1 ? "round" : "rounds"}` : ""}
                        </span>
                      )}
                    </TableCell>
                    <TableCell numeric>{c.first_ms === null ? "" : `${count(c.first_ms)} ms`}</TableCell>
                    <TableCell numeric>{count(c.ms)} ms</TableCell>
                    <TableCell>{c.ours ? "Us" : "You"}</TableCell>
                  </TableRow>
                );
              })}
            </TableBody>
          </Table>
        </div>
      )}
    </div>
  );
}

/** Paying now: Dodo charges it and the plan follows it. */
const PAYING = ["active", "past_due"];

/** A day as "27 November 2026". */
const day = (ts: string | null | undefined) => (ts ? new Date(ts).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" }) : "");

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** The currency picked last on this device; dollars until rupees are. */
function useCurrency(): ["USD" | "INR", (c: "USD" | "INR") => void] {
  const [c, setC] = useState<"USD" | "INR">(() => {
    try {
      return localStorage.getItem("ms-currency") === "INR" ? "INR" : "USD";
    } catch {
      return "USD";
    }
  });
  const pick = (v: "USD" | "INR") => {
    setC(v);
    try {
      localStorage.setItem("ms-currency", v);
    } catch {
      // A private window: the pick lasts the visit.
    }
  };
  return [c, pick];
}

/** One of a few choices, side by side: a radio group the arrow keys move through. */
function Segmented<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: { value: T; label: string; disabled?: boolean }[]; onChange: (v: T) => void }) {
  const on = options.filter((o) => !o.disabled);
  const key = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    const next = on[(on.findIndex((o) => o.value === value) + step + on.length) % on.length];
    onChange(next.value);
    (e.currentTarget.querySelector(`[data-value="${next.value}"]`) as HTMLElement | null)?.focus();
  };
  return (
    <div role="radiogroup" aria-label={label} className="ms-seg" onKeyDown={key}>
      {options.map((o) => (
        <button key={o.value} type="button" role="radio" data-value={o.value} aria-checked={o.value === value} tabIndex={o.value === value ? 0 : -1} disabled={o.disabled} className="ms-seg__opt" onClick={() => onChange(o.value)}>
          {o.label}
        </button>
      ))}
    </div>
  );
}

/** A change to confirm before it's made: what happens, in plain words. */
interface Ask {
  plan: string;
  yearly: boolean;
  title: string;
  description: string;
  label: string;
}

function BillingTab({ a, reload }: { a: Account; reload: () => void }) {
  const { toast } = useToast();
  const [b, setB] = useState<Billing | null>(null);
  const [error, setError] = useState("");
  const [picked, setPicked] = useState<"month" | "year">("month");
  const [chosenCurrency, setCurrency] = useCurrency();
  const [busy, setBusy] = useState("");
  const [cancelling, setCancelling] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  const load = useCallback(() => {
    api<Billing>("GET", "billing").then(setB, (e) => setError(e instanceof ApiError && e.status === 503 ? "Paying for a plan opens soon. Until then, the free plan is yours." : said(e)));
  }, []);
  useEffect(load, [load]);

  const sub = b?.subscription ?? null;
  const live = sub && PAYING.includes(sub.status) ? sub : null;
  const ending = live?.ends_at ?? null;
  const next = live?.next ?? null;
  // Once paying, the currency is the subscription's and a yearly plan stays yearly.
  const currency = live?.currency ?? chosenCurrency;
  const yearly = live?.yearly ? true : picked === "year";
  useEffect(() => {
    if (live?.yearly) setPicked("year");
  }, [live?.yearly]);
  const calls = (plan: string) => b?.prices.find((p) => p.plan === plan)?.calls ?? 0;

  /** Asks the server where the plan stands after a checkout, a few times while Dodo confirms it. */
  const settle = async (body: object) => {
    for (let i = 0; i < 10; i++) {
      const r = await api<{ status: string; plan: string }>("POST", "billing/confirm", body);
      if (r.status === "active") {
        toast({ title: `You're on ${planName(r.plan)}`, description: `${count(calls(r.plan))} calls a month from now. Thanks for paying.`, tone: "success" });
        load();
        reload();
        return;
      }
      await sleep(3000);
    }
    toast({ title: "Payment received", description: "Your plan starts when Dodo confirms the payment, usually within a minute. This page shows it then.", tone: "success", duration: 10000 });
    load();
  };

  // Back from Dodo's own checkout page (when the overlay couldn't open): its subscription, checked once.
  const returned = useRef(false);
  useEffect(() => {
    if (!b || returned.current || location.pathname !== "/billing") return;
    returned.current = true;
    const q = new URLSearchParams(location.search);
    const id = q.get("subscription_id");
    history.replaceState(null, "", "/#billing");
    if (id && q.get("status") !== "failed") settle({ subscription: id }).catch((e) => toast({ title: "We couldn't check that payment", description: said(e), tone: "danger" }));
    else if (id) toast({ title: "The payment didn't go through", description: "Nothing was charged. Try again, or with another card.", tone: "danger" });
  });

  const subscribe = async (plan: string) => {
    if (!b) return;
    setBusy(plan);
    try {
      const { url } = await api<{ url: string }>("POST", "billing/subscribe", { plan, yearly, currency });
      let outcome;
      try {
        outcome = await checkout(url, b.test_mode);
      } catch {
        // The overlay couldn't open here (a blocker, say): Dodo's own page, which comes back to /billing.
        location.assign(url);
        return;
      }
      if (outcome === "paid") await settle({});
      else if (outcome === "failed") toast({ title: "The payment didn't go through", description: "Nothing was charged. Try again, or with another card.", tone: "danger" });
      else toast({ title: "Checkout closed", description: "Nothing was charged. Choose a plan again when you're ready." });
    } catch (e) {
      toast({ title: "That didn't go through", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };

  const change = async (plan: string, toYearly: boolean) => {
    setBusy(plan);
    try {
      const r = await api<Change>("POST", "billing/change", { plan, yearly: toYearly });
      const cycle = toYearly ? "yearly" : "monthly";
      if (r.at === "now") toast({ title: `You're on ${planName(plan)}, ${cycle}`, description: `${count(calls(plan))} calls a month from today. Dodo charged the time left of this period.`, tone: "success" });
      else if (r.at === "charging") {
        toast({ title: `${planName(plan)} is on its way`, description: "Dodo is taking the payment for the time left of this period. Your plan changes as soon as it's through, usually within a minute.", tone: "success", duration: 10000 });
        // Dodo asked again every 3 s for a minute and a half, until the plan has moved.
        for (let i = 0; i < 30; i++) {
          await sleep(3000);
          if (live) await api("POST", "billing/confirm", { subscription: live.id });
          const v = await api<Billing>("GET", "billing");
          if (v.subscription?.plan === plan && v.subscription.yearly === toYearly) {
            toast({ title: `You're on ${planName(plan)}, ${cycle}`, description: `${count(calls(plan))} calls a month from now.`, tone: "success" });
            break;
          }
        }
      }
      else if (r.at === "kept") toast({ title: `${planName(plan)} goes on`, description: "The change you'd set for your next billing date is off.", tone: "success" });
      else toast({ title: `${planName(plan)} from ${day(r.starts_at)}`, description: `Your plan stays as it is until then. Nothing is charged now.`, tone: "success" });
      load();
      reload();
    } catch (e) {
      toast({ title: "That didn't go through", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };

  const cancel = async () => {
    try {
      const r = await api<{ until: string | null }>("POST", "billing/cancel");
      toast({ title: "Cancelled", description: `Your plan runs to ${day(r.until) || "the end of what's paid"}, then you're on the free plan. Changed your mind? Keep it from this page until then.`, tone: "success" });
      load();
    } catch (e) {
      toast({ title: "It wasn't cancelled", description: said(e), tone: "danger" });
    }
  };

  const keep = async () => {
    if (!live) return;
    setBusy("keep");
    try {
      await api("POST", "billing/keep");
      toast({ title: `${planName(live.plan)} goes on`, description: `It renews on ${day(live.current_end)} as before.`, tone: "success" });
      load();
    } catch (e) {
      toast({ title: "That didn't go through", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };

  // Dodo's page for invoices and the card, in a tab of its own so the dashboard stays.
  const portal = async () => {
    const w = window.open("about:blank", "_blank");
    setBusy("portal");
    try {
      const { url } = await api<{ url: string }>("POST", "billing/portal");
      if (w) {
        w.opener = null;
        w.location.href = url;
      } else location.assign(url);
    } catch (e) {
      w?.close();
      toast({ title: "Invoices didn't open", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };

  if (error)
    return (
      <div className="ms-page">
        <Alert tone="info">{error}</Alert>
      </div>
    );
  if (!b) return null;

  const price = (p: Billing["prices"][number], y: boolean) => p[currency][y ? "year" : "month"];
  const current = live ? b.prices.find((p) => p.plan === live.plan) : undefined;
  const where = live
    ? `${planName(live.plan)}, paid ${live.yearly ? "yearly" : "monthly"} in ${live.currency === "INR" ? "rupees" : "dollars"}. ${
        ending ? `It ends on ${day(ending)}; then the free plan. Keep it to change it.` : next ? `Moves to ${planName(next.plan)} on ${day(next.starts_at)}.` : `Renews on ${day(live.current_end)}.`
      }`
    : b.given
      ? `You're on the ${planName(a.plan)} plan, given by MorphScreen: not billed, and its calls stop at its month.`
      : `You're on the ${planName(a.plan)} plan.`;

  /** The button on a plan's card: what choosing it does from where the account is. */
  const action = (p: Billing["prices"][number]) => {
    const name = planName(p.plan);
    if (!live) return { label: `Choose ${name}`, primary: true, go: () => subscribe(p.plan) };
    const same = live.plan === p.plan;
    if (ending) return same && live.yearly === yearly ? { label: `Keep ${name}`, primary: true, go: keep } : { label: `Choose ${name}`, disabled: true };
    if (same && live.yearly === yearly) return { label: "Your plan", disabled: true };
    if (next && next.plan === p.plan && next.yearly === yearly) return { label: `From ${day(next.starts_at)}`, disabled: true };
    const now = price(p, yearly);
    const higher = p.calls > (current?.calls ?? 0);
    if (higher || (same && yearly && !live.yearly))
      return {
        label: same ? "Switch to yearly" : `Upgrade to ${name}`,
        primary: true,
        go: () =>
          setAsk({
            plan: p.plan,
            yearly,
            title: same ? `${name} by the year, from today?` : `${name} from today?`,
            description: yearly && !live.yearly
              ? `A year of ${name} at ${money(now, currency)} starts today, less what's left of this month. It renews each year after.`
              : `${count(p.calls)} calls a month from today. You pay now for the time left until ${day(live.current_end)}, then ${money(now, currency)} a ${yearly ? "year" : "month"}.`,
            label: same ? "Switch to yearly" : `Upgrade to ${name}`,
          }),
      };
    return {
      label: `Move to ${name}`,
      go: () =>
        setAsk({
          plan: p.plan,
          yearly,
          title: `${name} from ${day(live.current_end)}?`,
          description: `You keep ${planName(live.plan)} until then. From ${day(live.current_end)} it's ${name}, ${money(now, currency)} a ${yearly ? "year" : "month"}. Nothing is charged now, and you can stay on ${planName(live.plan)} from this page until then.`,
          label: `Move to ${name}`,
        }),
    };
  };

  return (
    <div className="ms-page">
      <div className="ms-hero">
        <div className="ms-hero__text">
          <h1 className="msui-title2">Billing</h1>
          <p className="msui-body">{where}</p>
        </div>
        <div className="ms-hero__act">
          {b.portal && (
            <Button variant="secondary" size="sm" loading={busy === "portal"} onClick={portal}>
              Invoices and card
            </Button>
          )}
          {live && !ending && (
            <Button variant="ghost" size="sm" onClick={() => setCancelling(true)}>
              Cancel plan
            </Button>
          )}
        </div>
      </div>
      {b.test_mode && (
        <Alert tone="info" title="Test mode">
          Billing runs on Dodo's test mode for now: no money moves. Dodo's test card 4242 4242 4242 4242, with any future date and any CVC, pays.
        </Alert>
      )}
      {sub?.status === "past_due" && (
        <Alert tone="warning" title="Your last payment didn't go through">
          Your plan goes on while Dodo tries again over the next few days. Check your card under Invoices and card.
        </Alert>
      )}
      {sub && ["on_hold", "paused"].includes(sub.status) && (
        <Alert tone="danger" title={`${planName(sub.plan)} is on hold`}>
          Dodo couldn't take the renewal, so you're on the free plan. Update your card under Invoices and card and it starts again.
        </Alert>
      )}
      {sub?.status === "pending" && <Alert tone="info">Your payment is on its way. The plan starts when Dodo confirms it, usually within a minute.</Alert>}
      {live && next && (
        <Alert tone="info" title={`${planName(next.plan)}, ${next.yearly ? "yearly" : "monthly"}, from ${day(next.starts_at)}`}>
          <span>Until then you keep {planName(live.plan)}, and nothing more is charged. </span>
          <Button variant="secondary" size="sm" loading={busy === live.plan} onClick={() => change(live.plan, live.yearly)}>
            Stay on {planName(live.plan)}
          </Button>
        </Alert>
      )}
      <div className="ms-billing-pick">
        <Segmented
          label="Billed"
          value={yearly ? "year" : "month"}
          onChange={setPicked}
          options={[
            { value: "month", label: "Monthly", disabled: !!live?.yearly },
            { value: "year", label: "Yearly, 20% off" },
          ]}
        />
        {!live && (
          <Segmented
            label="Currency"
            value={currency}
            onChange={setCurrency}
            options={[
              { value: "USD", label: "US dollars" },
              { value: "INR", label: "Indian rupees" },
            ]}
          />
        )}
        {live?.yearly && <span className="msui-caption">A yearly plan stays yearly.</span>}
      </div>
      <div className="ms-plans">
        {b.prices.map((p) => {
          const act = action(p);
          const mine = live?.plan === p.plan && live.yearly === yearly;
          const perMonth = Math.round(p[currency].year / 12);
          const saved = p[currency].month * 12 - p[currency].year;
          const extra = p[currency].extra;
          return (
            <section className="msui-panel ms-plan" key={p.plan} aria-label={`${planName(p.plan)} plan`}>
              <div className="ms-panel-head">
                <h2 className="msui-headline">{planName(p.plan)}</h2>
                {mine && <span className="msui-tag msui-mint">Your plan</span>}
                {next?.plan === p.plan && next.yearly === yearly && <span className="msui-tag msui-sky">From {day(next.starts_at)}</span>}
              </div>
              <p className="ms-plan__price">
                <span className="msui-figure">{money(price(p, yearly), currency)}</span>
                <span className="msui-small"> a {yearly ? "year" : "month"}</span>
              </p>
              <p className="msui-caption">
                {yearly ? `${money(perMonth, currency)} a month, ${money(saved, currency)} less than monthly. ` : ""}Tax included.
              </p>
              <p className="msui-small">
                {count(p.calls)} calls a month, every one able to run on our model{extra ? `; past that, ${currency === "INR" ? `₹${extra.toFixed(2)}` : `$${extra}`} a call` : ""}.
              </p>
              <Button variant={act.primary ? "primary" : "secondary"} disabled={act.disabled} loading={busy === p.plan || (act.label.startsWith("Keep") && busy === "keep")} onClick={act.go}>
                {act.label}
              </Button>
            </section>
          );
        })}
      </div>
      <p className="msui-caption">
        Every price includes its tax. Dodo Payments sells our plans as the merchant of record, so the charge and the invoice come from Dodo.{" "}
        {live
          ? "A higher plan, or a move to yearly, starts at once, and you pay for the time left of this period; a lower plan starts on your next billing date."
          : "Checkout opens over this page."}{" "}
        A plan's month of calls counts from the day you move to it.
      </p>
      <ConfirmDialog
        open={cancelling}
        onOpenChange={setCancelling}
        title="Cancel your plan?"
        description={`It runs to ${day(live?.current_end) || "the end of what's paid"}, then the account moves to the free plan. Your keys keep working, and you can keep the plan from this page until then.`}
        confirmLabel="Cancel plan"
        cancelLabel="Keep it"
        destructive
        onConfirm={cancel}
      />
      <ConfirmDialog
        open={ask !== null}
        onOpenChange={(o) => !o && setAsk(null)}
        title={ask?.title ?? ""}
        description={ask?.description}
        confirmLabel={ask?.label ?? ""}
        cancelLabel="Not now"
        onConfirm={() => (ask ? change(ask.plan, ask.yearly) : undefined)}
      />
    </div>
  );
}

function AccountTab({ a, signOut }: { a: Account; signOut: () => void }) {
  const [deleting, setDeleting] = useState(false);
  return (
    <div className="ms-page">
      <div className="ms-hero">
        <div className="ms-hero__text">
          <h1 className="msui-title2">Account</h1>
        </div>
        <div className="ms-hero__act">
          <Button variant="secondary" size="sm" onClick={signOut}>
            Sign out
          </Button>
        </div>
      </div>
      <dl className="msui-panel ms-facts">
        <div className="ms-row">
          <dt className="msui-small">Email</dt>
          <dd>{a.email}</dd>
        </div>
        <div className="ms-row">
          <dt className="msui-small">GitHub</dt>
          <dd>{a.github ? "Linked: you can sign in with it" : "Not linked: signing in with GitHub at this address links it"}</dd>
        </div>
        <div className="ms-row">
          <dt className="msui-small">Signed up</dt>
          <dd>{when(a.created_at)}</dd>
        </div>
      </dl>
      <section className="msui-panel ms-empty" aria-labelledby="delete-head">
        <h2 id="delete-head" className="msui-headline">
          Delete the account
        </h2>
        <p className="msui-small">Everything goes: projects, keys, usage and records, and a paid plan is cancelled first. We mail a link to {a.email} to confirm, so nothing happens by accident.</p>
        <div className="ms-actions">
          <Button variant="danger" onClick={() => setDeleting(true)}>
            Delete my account
          </Button>
        </div>
      </section>
      {deleting && <DeleteDialog email={a.email} onClose={() => setDeleting(false)} />}
    </div>
  );
}

function DeleteDialog({ email, onClose }: { email: string; onClose: () => void }) {
  const turnstile = useTurnstile();
  const [sent, setSent] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const send = async () => {
    setBusy(true);
    setError("");
    try {
      await api("POST", "account/delete", { email, turnstile: turnstile.token });
      setSent(true);
    } catch (e) {
      setError(said(e));
      turnstile.reset();
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={sent ? "Check your mail" : "Delete your account?"}
      footer={
        sent ? (
          <Button onClick={onClose}>Close</Button>
        ) : (
          <div className="ms-actions">
            <Button variant="secondary" onClick={onClose}>
              Keep it
            </Button>
            <Button variant="danger" disabled={!turnstile.token} loading={busy} onClick={send}>
              Mail me the link
            </Button>
          </div>
        )
      }
    >
      {sent ? (
        <p className="msui-small">A link to {email} deletes the account when it's opened. It works once, for 15 minutes.</p>
      ) : (
        <div className="ms-stack">
          <p className="msui-small">A link goes to {email}; the account is deleted only when it's opened.</p>
          {error && <Alert tone="danger">{error}</Alert>}
          <div ref={turnstile.ref} className="ms-turnstile" />
        </div>
      )}
    </Dialog>
  );
}
