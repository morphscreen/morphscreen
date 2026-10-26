// The signed-in dashboard (roadmap H3): usage, keys, calls, billing and the
// account, each a tab (#keys, #calls, #billing, #account).

import { useCallback, useEffect, useState } from "react";
import {
  Alert,
  Badge,
  Button,
  Card,
  CardBody,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  Heading,
  PageHeader,
  Stack,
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
  Text,
  useToast,
} from "hosanna-ui";
import { api, ApiError, count, planName, rupees, said, when, whenShort, type Account, type Billing, type Call, type NewKey } from "./api";
import { useTurnstile } from "./human";
import { KeyOnce } from "./signin";
import { DailyCalls, Meter } from "./usage";

const TABS = ["overview", "keys", "calls", "billing", "account"] as const;
type TabName = (typeof TABS)[number];

const fromHash = (): TabName => ((TABS as readonly string[]).includes(location.hash.slice(1)) ? (location.hash.slice(1) as TabName) : "overview");

export function Home({ account, reload, signOut }: { account: Account; reload: () => void; signOut: () => void }) {
  const [tab, setTab] = useState<TabName>(fromHash);
  useEffect(() => {
    const on = () => setTab(fromHash());
    addEventListener("hashchange", on);
    return () => removeEventListener("hashchange", on);
  }, []);
  const pick = (v: string) => {
    setTab(v as TabName);
    history.replaceState(null, "", v === "overview" ? "/" : `/#${v}`);
  };
  return (
    <Tabs value={tab} onValueChange={pick}>
      <TabList>
        <Tab value="overview">Overview</Tab>
        <Tab value="keys">Keys</Tab>
        <Tab value="calls">Calls</Tab>
        <Tab value="billing">Billing</Tab>
        <Tab value="account">Account</Tab>
      </TabList>
      <TabPanel value="overview">
        <Overview a={account} />
      </TabPanel>
      <TabPanel value="keys">
        <Keys a={account} reload={reload} />
      </TabPanel>
      <TabPanel value="calls">
        <Calls />
      </TabPanel>
      <TabPanel value="billing">
        <BillingTab a={account} reload={reload} />
      </TabPanel>
      <TabPanel value="account">
        <AccountTab a={account} signOut={signOut} />
      </TabPanel>
    </Tabs>
  );
}

function Overview({ a }: { a: Account }) {
  const l = a.limits;
  return (
    <Stack gap={6} className="ms-panel">
      <PageHeader title="Usage" description="This month, in UTC. A call counts when it brought an answer back." meta={<Badge>{planName(a.plan)} plan</Badge>} />
      <Card>
        <CardBody>
          <Stack gap={4}>
            <Meter label="Calls this month" used={a.usage.month_calls} of={l.monthly} />
            {l.daily !== null && <Meter label="Calls today" used={a.usage.today_calls} of={l.daily} />}
            {l.included === null ? (
              <Text size="sm" tone="muted">
                Every call can run on our model, with no OpenRouter key of yours.
              </Text>
            ) : l.included === 0 ? (
              <Text size="sm" tone="muted">
                Calls on this account run on your own OpenRouter key: another account on this device already has the free calls on our model.
              </Text>
            ) : (
              <Meter label="On our model this month" used={a.usage.month_included} of={l.included} />
            )}
            <Meter label="Renders this month" used={a.usage.month_renders} of={l.renders} />
          </Stack>
        </CardBody>
      </Card>
      <DailyCalls days={a.days} />
      <Stack gap={3}>
        <Heading level={2} size="md">
          A first call
        </Heading>
        <pre className="ms-code">{`curl https://api.morphscreen.com/v1/chat/completions \\
  -H "X-MorphScreen-Key: $MORPHSCREEN_KEY" \\
  -H "Content-Type: application/json" \\
  -d '{"model": "deepseek/deepseek-v4.1-flash", "messages": [{"role": "user", "content": "Plan a weekend in Lisbon"}]}'`}</pre>
        <Text size="sm" tone="muted">
          Add your own OpenRouter key as <code>Authorization: Bearer sk-or-...</code> to run any other model.
        </Text>
      </Stack>
    </Stack>
  );
}

function Keys({ a, reload }: { a: Account; reload: () => void }) {
  const { toast } = useToast();
  const [made, setMade] = useState<NewKey | null>(null);
  const [revoking, setRevoking] = useState<string | null>(null);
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
  const revoke = async (prefix: string) => {
    try {
      await api("POST", "account/keys/revoke", { prefix });
      toast({ title: `${prefix}... revoked`, tone: "success" });
      reload();
    } catch (e) {
      toast({ title: "The key wasn't revoked", description: said(e), tone: "danger" });
    }
  };
  const debug = async (project: string, on: boolean) => {
    try {
      await api("POST", "account/debug", { project, on });
      reload();
    } catch (e) {
      toast({ title: "That didn't change", description: said(e), tone: "danger" });
    }
  };
  return (
    <Stack gap={6} className="ms-panel">
      <PageHeader title="Keys" description="A key goes in the X-MorphScreen-Key header. Each is shown once when it's made; we keep only its hash." />
      {a.projects.map((p) => (
        <Stack gap={4} key={p.name}>
          <Stack direction="row" gap={3} align="center" wrap>
            <Heading level={2} size="md">
              Project {p.name}
            </Heading>
            <span className="ms-spacer" />
            <Button size="sm" onClick={() => make(p.name)} loading={busy === p.name}>
              New key
            </Button>
          </Stack>
          {p.keys.length === 0 ? (
            <EmptyState size="sm" title="No keys yet" description="Make one to start calling the API." />
          ) : (
            <Table density="compact" aria-label={`Keys of ${p.name}`}>
              <TableHead>
                <TableRow>
                  <TableHeaderCell>Key</TableHeaderCell>
                  <TableHeaderCell>Made</TableHeaderCell>
                  <TableHeaderCell>Last used</TableHeaderCell>
                  <TableHeaderCell width={110}>{""}</TableHeaderCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {p.keys.map((k) => (
                  <TableRow key={k.prefix}>
                    <TableCell>
                      <code>{k.prefix}...</code>
                    </TableCell>
                    <TableCell>{when(k.created_at)}</TableCell>
                    <TableCell>{k.last_used ? when(k.last_used) : <Text tone="muted" as="span">Never</Text>}</TableCell>
                    <TableCell>
                      <Button variant="ghost" size="sm" onClick={() => setRevoking(k.prefix)}>
                        Revoke
                      </Button>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
          <Switch
            checked={p.debug_logs}
            onChange={(e) => debug(p.name, e.currentTarget.checked)}
            label="Keep prompts and answers for 7 days"
            description="To debug a project: we keep nothing a reader or a model wrote unless this is on, and delete it after 7 days."
          />
        </Stack>
      ))}
      <Dialog open={made !== null} onOpenChange={(o) => !o && setMade(null)} title="Your new key" description={made ? `For the project called ${made.project}.` : undefined}>
        {made && <KeyOnce k={made} />}
      </Dialog>
      <ConfirmDialog
        open={revoking !== null}
        onOpenChange={(o) => !o && setRevoking(null)}
        title="Revoke this key?"
        description={`Every call with ${revoking}... is turned away from now on. Apps using it need a new key.`}
        confirmLabel="Revoke"
        destructive
        onConfirm={() => (revoking ? revoke(revoking) : undefined)}
      />
    </Stack>
  );
}

/** A call's outcome in words, with the tone that goes with it. */
function outcome(c: Call): [string, "success" | "warning" | "danger" | "neutral"] {
  if (c.outcome === "done") return c.valid === false ? ["Not valid", "danger"] : c.repaired ? ["Repaired", "warning"] : ["Answered", "success"];
  if (c.outcome === "cut") return ["Cut at the length limit", "warning"];
  if (c.outcome === "gone") return ["Reader left", "neutral"];
  if (c.outcome === "failed") return ["Model failed", "danger"];
  return [c.outcome.replace(/_/g, " "), "danger"];
}

function Calls() {
  const [failed, setFailed] = useState(false);
  const [calls, setCalls] = useState<Call[] | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => {
    setError("");
    api<{ calls: Call[] }>("GET", `account/calls${failed ? "?failed=true" : ""}`).then(
      (v) => setCalls(v.calls),
      (e) => setError(said(e)),
    );
  }, [failed]);
  useEffect(load, [load]);
  return (
    <Stack gap={5} className="ms-panel">
      <PageHeader
        title="Calls"
        description="The newest 100, with what each answer was like and what repair did. Never a prompt or an answer."
        actions={
          <Stack direction="row" gap={3} align="center">
            <Switch checked={failed} onChange={(e) => setFailed(e.currentTarget.checked)} label="Only failed" />
            <Button variant="secondary" size="sm" onClick={load}>
              Refresh
            </Button>
          </Stack>
        }
      />
      {error && <ErrorState title="The calls didn't load" description={error} onRetry={load} />}
      {calls && calls.length === 0 && <EmptyState title={failed ? "No failed calls" : "No calls yet"} description={failed ? "Every call in the newest 100 brought a valid answer back." : "Calls show here as they're made."} />}
      {calls && calls.length > 0 && (
        <Table density="compact" aria-label="Calls">
          <TableHead>
            <TableRow>
              <TableHeaderCell>When</TableHeaderCell>
              <TableHeaderCell>Model</TableHeaderCell>
              <TableHeaderCell>Outcome</TableHeaderCell>
              <TableHeaderCell>Errors the model made</TableHeaderCell>
              <TableHeaderCell numeric>First part</TableHeaderCell>
              <TableHeaderCell numeric>Whole answer</TableHeaderCell>
              <TableHeaderCell>Key</TableHeaderCell>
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
                    {c.answered_by && c.answered_by !== c.model && (
                      <Text size="sm" tone="muted" as="span">
                        {" "}
                        answered by {c.answered_by}
                      </Text>
                    )}
                  </TableCell>
                  <TableCell>
                    <Badge tone={tone} dot className="ms-nowrap">
                      {label}
                    </Badge>
                  </TableCell>
                  <TableCell>
                    {errors.length === 0 ? (
                      ""
                    ) : (
                      <Text size="sm" as="span">
                        {errors.slice(0, 3).join(", ")}
                        {errors.length > 3 && ` and ${errors.length - 3} more`}
                        {c.repair_rounds ? `; ${c.repair_rounds} repair ${c.repair_rounds === 1 ? "round" : "rounds"}` : ""}
                      </Text>
                    )}
                  </TableCell>
                  <TableCell numeric>{c.first_ms === null ? "" : `${count(c.first_ms)} ms`}</TableCell>
                  <TableCell numeric>{count(c.ms)} ms</TableCell>
                  <TableCell>{c.ours ? "Our model" : "Yours"}</TableCell>
                </TableRow>
              );
            })}
          </TableBody>
        </Table>
      )}
    </Stack>
  );
}

const LIVE = ["authenticated", "active", "pending"];

function BillingTab({ a, reload }: { a: Account; reload: () => void }) {
  const { toast } = useToast();
  const [b, setB] = useState<Billing | null>(null);
  const [error, setError] = useState("");
  const [yearly, setYearly] = useState(false);
  const [busy, setBusy] = useState("");
  const [cancelling, setCancelling] = useState(false);
  const load = useCallback(() => {
    api<Billing>("GET", "billing").then(setB, (e) => setError(e instanceof ApiError && e.status === 503 ? "Paying for a plan opens soon. Until then, the free plan is yours." : said(e)));
  }, []);
  useEffect(load, [load]);
  const live = b?.subscription && LIVE.includes(b.subscription.status) ? b.subscription : null;
  const choose = async (plan: string) => {
    setBusy(plan);
    try {
      if (live) {
        await api("POST", "billing/change", { plan, yearly });
        toast({ title: `You're on ${planName(plan)} now`, tone: "success" });
        load();
        reload();
      } else {
        const v = await api<{ pay_at: string }>("POST", "billing/subscribe", { plan, yearly, currency: "INR" });
        location.assign(v.pay_at);
      }
    } catch (e) {
      toast({ title: "That didn't go through", description: said(e), tone: "danger" });
    } finally {
      setBusy("");
    }
  };
  const cancel = async () => {
    try {
      await api("POST", "billing/cancel");
      toast({ title: "Cancelled", description: "Your plan runs to the end of what's paid, then you're on the free plan.", tone: "success" });
      load();
    } catch (e) {
      toast({ title: "It wasn't cancelled", description: said(e), tone: "danger" });
    }
  };
  if (error) return <Alert tone="info" className="ms-panel">{error}</Alert>;
  if (!b) return null;
  return (
    <Stack gap={6} className="ms-panel">
      <PageHeader
        title="Billing"
        description={live ? `${planName(live.plan)}, paid ${live.yearly ? "yearly" : "monthly"}${live.current_end ? `, renews ${when(live.current_end)}` : ""}.` : `You're on the ${planName(a.plan)} plan.`}
        actions={live && <Button variant="secondary" size="sm" onClick={() => setCancelling(true)}>Cancel plan</Button>}
      />
      {b.subscription && !live && b.subscription.status === "created" && (
        <Alert tone="warning">Your last checkout wasn't finished. Choose a plan again to get a fresh payment page.</Alert>
      )}
      <Switch checked={yearly} onChange={(e) => setYearly(e.currentTarget.checked)} label="Pay yearly" description="20% off twelve months." />
      <div className="ms-plans">
        {b.prices.map((p) => {
          const current = live?.plan === p.plan && live.yearly === yearly;
          return (
            <Card key={p.plan}>
              <CardBody>
                <Stack gap={3}>
                  <Heading level={2} size="md">
                    {planName(p.plan)}
                  </Heading>
                  <Text>
                    <Text as="span" size="xl" weight="semibold" numeric>
                      {rupees(yearly ? p.INR.year : p.INR.month)}
                    </Text>{" "}
                    <Text as="span" tone="muted">
                      a {yearly ? "year" : "month"}
                    </Text>
                  </Text>
                  <Text size="sm" tone="muted">
                    {count(p.calls)} calls a month, every one able to run on our model; past that, each extra call is billed.
                  </Text>
                  <Button variant={current ? "secondary" : "primary"} disabled={current} loading={busy === p.plan} onClick={() => choose(p.plan)}>
                    {current ? "Your plan" : live ? `Change to ${planName(p.plan)}` : `Choose ${planName(p.plan)}`}
                  </Button>
                </Stack>
              </CardBody>
            </Card>
          );
        })}
      </div>
      <Text size="sm" tone="muted">
        Prices in rupees{b.gst_percent > 0 ? `, ${b.gst_percent}% GST included` : ""}. Payments go through Razorpay; a change of plan takes effect at once. Paying in dollars comes later.
      </Text>
      <ConfirmDialog
        open={cancelling}
        onOpenChange={setCancelling}
        title="Cancel your plan?"
        description="It runs to the end of what's paid, then the account moves to the free plan. Your keys keep working."
        confirmLabel="Cancel plan"
        cancelLabel="Keep it"
        destructive
        onConfirm={cancel}
      />
    </Stack>
  );
}

function AccountTab({ a, signOut }: { a: Account; signOut: () => void }) {
  const [deleting, setDeleting] = useState(false);
  return (
    <Stack gap={6} className="ms-panel">
      <PageHeader title="Account" actions={<Button variant="secondary" size="sm" onClick={signOut}>Sign out</Button>} />
      <Table density="compact" aria-label="The account">
        <TableBody>
          <TableRow>
            <TableHeaderCell>Email</TableHeaderCell>
            <TableCell>{a.email}</TableCell>
          </TableRow>
          <TableRow>
            <TableHeaderCell>GitHub</TableHeaderCell>
            <TableCell>{a.github ? "Linked: you can sign in with it" : "Not linked: signing in with GitHub at this address links it"}</TableCell>
          </TableRow>
          <TableRow>
            <TableHeaderCell>Signed up</TableHeaderCell>
            <TableCell>{when(a.created_at)}</TableCell>
          </TableRow>
        </TableBody>
      </Table>
      <Card>
        <CardBody>
          <Stack gap={3}>
            <Heading level={2} size="md">
              Delete the account
            </Heading>
            <Text tone="muted">
              Everything goes: projects, keys, usage and records, and a paid plan is cancelled first. We mail a link to {a.email} to confirm, so nothing happens by accident.
            </Text>
            <div>
              <Button variant="danger" onClick={() => setDeleting(true)}>
                Delete my account
              </Button>
            </div>
          </Stack>
        </CardBody>
      </Card>
      {deleting && <DeleteDialog email={a.email} onClose={() => setDeleting(false)} />}
    </Stack>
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
          <Stack direction="row" gap={2}>
            <Button variant="secondary" onClick={onClose}>
              Keep it
            </Button>
            <Button variant="danger" disabled={!turnstile.token} loading={busy} onClick={send}>
              Mail me the link
            </Button>
          </Stack>
        )
      }
    >
      {sent ? (
        <Text>A link to {email} deletes the account when it's opened. It works once, for 15 minutes.</Text>
      ) : (
        <Stack gap={3}>
          <Text tone="muted">A link goes to {email}; the account is deleted only when it's opened.</Text>
          {error && <Alert tone="danger">{error}</Alert>}
          <div ref={turnstile.ref} className="ms-turnstile" />
        </Stack>
      )}
    </Dialog>
  );
}
