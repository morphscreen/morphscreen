// Sign-ups and accounts (roadmap V3): every sign-up with where it came from,
// and an account's page with what it holds and what an admin can do to it.
// The server writes each view and action to the audit log.

import { useCallback, useEffect, useState } from "react";
import {
  Badge,
  Button,
  Checkbox,
  ConfirmDialog,
  Dialog,
  EmptyState,
  ErrorState,
  Field,
  Input,
  PageHeader,
  Pagination,
  Select,
  SelectItem,
  Stack,
  Switch,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeaderCell,
  TableRow,
  TabList,
  TabPanel,
  Tabs,
  Text,
  Textarea,
  useToast,
} from "hosanna-ui";
import { api, ApiError, count, type AccountList, type Holdings, when } from "./api";

const go = (hash: string) => (location.hash = hash);

function source(s: Record<string, string>): string {
  return [s.ref, s.utm_source, s.utm_campaign].filter(Boolean).join(" / ");
}

function StatusBadges({ a }: { a: { verified?: boolean; verified_at?: string | null; suspended: boolean; shared_device: boolean; admin: boolean } }) {
  const verified = a.verified ?? Boolean(a.verified_at);
  return (
    <Stack direction="row" gap={1} wrap>
      {verified ? <Badge tone="success" dot>verified</Badge> : <Badge tone="warning" dot>not verified</Badge>}
      {a.suspended && <Badge tone="danger" dot>suspended</Badge>}
      {a.shared_device && <Badge tone="warning">shared device</Badge>}
      {a.admin && <Badge tone="info">admin</Badge>}
    </Stack>
  );
}

/** Every sign-up, newest first, with search and filters; reread every 30 s. */
export function Accounts() {
  const [q, setQ] = useState("");
  const [plan, setPlan] = useState("all");
  const [status, setStatus] = useState("all");
  const [page, setPage] = useState(1);
  const [data, setData] = useState<AccountList | null>(null);
  const [error, setError] = useState("");
  const load = useCallback(() => {
    const p = new URLSearchParams({ q, plan: plan === "all" ? "" : plan, status: status === "all" ? "" : status, page: String(page) });
    api<AccountList>("GET", `accounts?${p}`).then(
      (d) => {
        setData(d);
        setError("");
      },
      (e) => setError(e instanceof ApiError ? e.message : "The server can't be reached."),
    );
  }, [q, plan, status, page]);
  useEffect(() => {
    const t = setTimeout(load, q ? 250 : 0);
    const every = setInterval(load, 30_000);
    return () => {
      clearTimeout(t);
      clearInterval(every);
    };
  }, [load, q]);
  const pages = data ? Math.max(1, Math.ceil(data.total / data.per_page)) : 1;
  return (
    <Stack gap={5}>
      <PageHeader title="Accounts" description={data ? `${count(data.total)} ${data.total === 1 ? "account" : "accounts"}` : undefined} />
      <Stack direction="row" gap={3} wrap align="end">
        <Field label="Address">
          <Input type="search" placeholder="Part of an address" value={q} onChange={(e) => (setQ(e.target.value), setPage(1))} />
        </Field>
        <Field label="Plan">
          <Select value={plan} onValueChange={(v) => (setPlan(v), setPage(1))}>
            <SelectItem value="all">Every plan</SelectItem>
            <SelectItem value="free">Free</SelectItem>
            <SelectItem value="build">Build</SelectItem>
            <SelectItem value="scale">Scale</SelectItem>
          </Select>
        </Field>
        <Field label="Status">
          <Select value={status} onValueChange={(v) => (setStatus(v), setPage(1))}>
            <SelectItem value="all">Any</SelectItem>
            <SelectItem value="verified">Verified</SelectItem>
            <SelectItem value="unverified">Not verified</SelectItem>
            <SelectItem value="suspended">Suspended</SelectItem>
            <SelectItem value="shared_device">Shared device</SelectItem>
            <SelectItem value="admin">Admins</SelectItem>
          </Select>
        </Field>
      </Stack>
      {error && <ErrorState title="The accounts didn't load" description={error} />}
      {data && data.accounts.length === 0 && <EmptyState title="No accounts match" description="Clear the search or the filters to see every sign-up." />}
      {data && data.accounts.length > 0 && (
        <Table density="compact" stickyHeader>
          <TableHead>
            <TableRow>
              <TableHeaderCell width="26%">Address</TableHeaderCell>
              <TableHeaderCell>Signed up</TableHeaderCell>
              <TableHeaderCell>From</TableHeaderCell>
              <TableHeaderCell>Country</TableHeaderCell>
              <TableHeaderCell>Status</TableHeaderCell>
              <TableHeaderCell>First key</TableHeaderCell>
              <TableHeaderCell>First call</TableHeaderCell>
              <TableHeaderCell>Plan</TableHeaderCell>
              <TableHeaderCell numeric>Calls this month</TableHeaderCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {data.accounts.map((a) => (
              <TableRow key={a.id} interactive onClick={() => go(`#/accounts/${a.id}`)}>
                <TableCell truncate>
                  <a href={`#/accounts/${a.id}`}>{a.email}</a>
                </TableCell>
                <TableCell>{when(a.created_at)}</TableCell>
                <TableCell>{source(a.source)}</TableCell>
                <TableCell>{a.country ?? ""}</TableCell>
                <TableCell>
                  <StatusBadges a={a} />
                </TableCell>
                <TableCell>
                  <code>{a.first_key ?? ""}</code>
                </TableCell>
                <TableCell>{when(a.first_call)}</TableCell>
                <TableCell>
                  {a.plan}
                  {a.yearly ? ", yearly" : ""}
                </TableCell>
                <TableCell numeric>{count(a.month_calls)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      )}
      {pages > 1 && <Pagination page={page} pageCount={pages} onPageChange={setPage} />}
    </Stack>
  );
}

type Action = "suspend" | "resend" | "delete" | "plan" | "bonus" | null;

/** One account: what it holds, and what can be done to it. */

/** Dodo's states of a subscription that still charges, or may again. */
const LIVE = ["pending", "active", "past_due", "on_hold", "paused"];
const paying = (s: Holdings["subscription"]) => s !== null && LIVE.includes(s.status);

/** What Dodo charges the account, in words. */
function billing(s: Holdings["subscription"]): string {
  if (!s) return "no subscription";
  const what = `${s.plan}, ${s.yearly ? "yearly" : "monthly"}, in ${s.currency}, through Dodo`;
  if (s.status === "active" && s.ends_at) return `${what}; cancelled, ends ${when(s.ends_at)}`;
  if (s.status === "active") return `${what}; renews ${when(s.current_end)}${s.next_plan ? `, then ${s.next_plan}` : ""}`;
  if (LIVE.includes(s.status)) return `${what}; ${s.status.replace("_", " ")}`;
  return `none now (the last, ${what}, ${s.status})`;
}

/** An amount in the currency's smallest unit, as money. */
const money = (n: number, currency: string) => (currency === "INR" ? `₹${(n / 100).toLocaleString("en-IN", { maximumFractionDigits: 2 })}` : `$${(n / 100).toLocaleString("en-US", { maximumFractionDigits: 2 })}`);

export function Account({ id }: { id: number }) {
  const [data, setData] = useState<Holdings | null>(null);
  const [error, setError] = useState("");
  const [open, setOpen] = useState<Action>(null);
  const [plan, setPlan] = useState("build");
  const [yearly, setYearly] = useState(false);
  const [bonus, setBonus] = useState("0");
  const [note, setNote] = useState("");
  const [refunding, setRefunding] = useState<Holdings["payments"][number] | null>(null);
  const [endPlan, setEndPlan] = useState(true);
  const { toast } = useToast();
  const load = useCallback(() => {
    api<Holdings>("GET", `accounts/${id}`).then(
      (d) => {
        setData(d);
        setPlan(d.account.plan);
        setYearly(d.account.yearly);
        setBonus(String(d.account.bonus_calls));
      },
      (e) => setError(e instanceof ApiError ? e.message : "The server can't be reached."),
    );
  }, [id]);
  useEffect(load, [load]);
  const act = async (what: string, method: string, path: string, body?: unknown) => {
    try {
      await api(method, path, body);
      toast({ title: what, tone: "success" });
      setOpen(null);
      if (method === "DELETE") go("#/accounts");
      else load();
    } catch (e) {
      toast({ title: "That didn't work", description: e instanceof ApiError ? e.message : "The server can't be reached.", tone: "danger" });
    }
  };
  const exportAll = async () => {
    try {
      const all = await api<unknown>("GET", `accounts/${id}/export`);
      const url = URL.createObjectURL(new Blob([JSON.stringify(all, null, 2)], { type: "application/json" }));
      const a = Object.assign(document.createElement("a"), { href: url, download: `morphscreen-account-${id}.json` });
      a.click();
      URL.revokeObjectURL(url);
    } catch (e) {
      toast({ title: "The export didn't work", description: e instanceof ApiError ? e.message : "", tone: "danger" });
    }
  };
  if (error) return <ErrorState title="This account didn't load" description={error} />;
  if (!data) return null;
  const a = data.account;
  return (
    <Stack gap={5}>
      <PageHeader
        title={a.email}
        breadcrumb={<a href="#/accounts">Accounts</a>}
        meta={<StatusBadges a={a} />}
        actions={
          <Stack direction="row" gap={2} wrap>
            <Button variant="secondary" size="sm" onClick={() => setOpen("plan")}>
              Plan
            </Button>
            <Button variant="secondary" size="sm" onClick={() => setOpen("bonus")}>
              Calls on top
            </Button>
            <Button variant="secondary" size="sm" onClick={() => setOpen("resend")}>
              Send a sign-in link
            </Button>
            <Button variant="secondary" size="sm" onClick={exportAll}>
              Export
            </Button>
            <Button variant="secondary" size="sm" onClick={() => setOpen("suspend")}>
              {a.suspended ? "Restore" : "Suspend"}
            </Button>
            <Button variant="danger" size="sm" onClick={() => setOpen("delete")}>
              Delete
            </Button>
          </Stack>
        }
      />
      <Tabs defaultValue="overview">
        <TabList>
          <Tab value="overview">Overview</Tab>
          <Tab value="keys">Projects and keys</Tab>
          <Tab value="usage">Usage</Tab>
          <Tab value="calls">Calls</Tab>
          <Tab value="payments" badge={data.payments.length || undefined}>
            Payments
          </Tab>
          <Tab value="events" badge={data.events.length || undefined}>
            Events
          </Tab>
          <Tab value="notes" badge={data.notes.length || undefined}>
            Notes
          </Tab>
        </TabList>
        <TabPanel value="overview">
          <Table density="compact">
            <TableBody>
              {[
                ["Plan", `${a.plan}${a.yearly ? ", yearly" : ""}${a.bonus_calls ? `, ${count(a.bonus_calls)} calls a month on top` : ""}`],
                ["Billing", billing(data.subscription)],
                ["Plan set by", a.plan_by === "billing" ? "its subscription" : a.plan_by === "admin" ? "an admin (given, not billed)" : "sign-up (the free plan)"],
                ["Calls this month", `${count(data.this_month.calls)} (${count(data.this_month.today)} today, ${count(data.this_month.on_our_key)} on our key)`],
                ["Renders this month", count(data.this_month.renders)],
                ["Signed up", when(a.created_at)],
                ["Verified", when(a.verified_at) || "not yet"],
                ["Consent", a.consent ? `${a.consent}, given ${when(a.consented_at)}` : "none recorded"],
                ["Device", a.device_known ? `known; ${a.same_device_accounts} other ${a.same_device_accounts === 1 ? "account" : "accounts"} from it` : "not recorded"],
              ].map(([k, v]) => (
                <TableRow key={k}>
                  <TableCell>
                    <Text tone="muted">{k}</Text>
                  </TableCell>
                  <TableCell>{v}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </TabPanel>
        <TabPanel value="keys">
          <Stack gap={4}>
            {data.projects.length === 0 && <EmptyState title="No projects yet" />}
            {data.projects.map((p) => (
              <Stack key={p.id} gap={2}>
                <Text weight="semibold">
                  {p.name}
                  {p.debug_logs ? " (keeps debug logs)" : ""}
                </Text>
                <Table density="compact">
                  <TableHead>
                    <TableRow>
                      <TableHeaderCell>Key</TableHeaderCell>
                      <TableHeaderCell>Made</TableHeaderCell>
                      <TableHeaderCell>Last used</TableHeaderCell>
                      <TableHeaderCell>Revoked</TableHeaderCell>
                    </TableRow>
                  </TableHead>
                  <TableBody>
                    {p.keys.map((k) => (
                      <TableRow key={k.prefix + k.created_at}>
                        <TableCell>
                          <code>{k.prefix}...</code>
                        </TableCell>
                        <TableCell>{when(k.created_at)}</TableCell>
                        <TableCell>{when(k.last_used)}</TableCell>
                        <TableCell>{when(k.revoked_at)}</TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </Stack>
            ))}
          </Stack>
        </TabPanel>
        <TabPanel value="usage">
          {data.usage.length === 0 ? (
            <EmptyState title="No calls yet" />
          ) : (
            <Table density="compact">
              <TableHead>
                <TableRow>
                  <TableHeaderCell>Day (UTC)</TableHeaderCell>
                  <TableHeaderCell numeric>Calls</TableHeaderCell>
                  <TableHeaderCell numeric>On our key</TableHeaderCell>
                  <TableHeaderCell numeric>Renders</TableHeaderCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {data.usage.map((u) => (
                  <TableRow key={u.day}>
                    <TableCell>{u.day}</TableCell>
                    <TableCell numeric>{count(u.calls)}</TableCell>
                    <TableCell numeric>{count(u.included)}</TableCell>
                    <TableCell numeric>{count(u.renders)}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </TabPanel>
        <TabPanel value="calls">
          {data.calls.length === 0 ? (
            <EmptyState title="No calls yet" />
          ) : (
            <Table density="compact">
              <TableHead>
                <TableRow>
                  <TableHeaderCell>When</TableHeaderCell>
                  <TableHeaderCell>Endpoint</TableHeaderCell>
                  <TableHeaderCell>Model</TableHeaderCell>
                  <TableHeaderCell>Ended</TableHeaderCell>
                  <TableHeaderCell numeric>First (ms)</TableHeaderCell>
                  <TableHeaderCell numeric>Whole (ms)</TableHeaderCell>
                  <TableHeaderCell>Valid</TableHeaderCell>
                  <TableHeaderCell numeric>Cost to us</TableHeaderCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {data.calls.map((c, i) => (
                  <TableRow key={i}>
                    <TableCell>{when(c.at)}</TableCell>
                    <TableCell>{c.endpoint}</TableCell>
                    <TableCell truncate>{c.answered_by ?? c.model}</TableCell>
                    <TableCell>{c.outcome}</TableCell>
                    <TableCell numeric>{c.first_ms ?? ""}</TableCell>
                    <TableCell numeric>{c.ms}</TableCell>
                    <TableCell>{c.valid === null ? "" : c.valid ? (c.repaired ? "repaired" : "yes") : "no"}</TableCell>
                    <TableCell numeric>{c.ours && c.cost !== null ? `$${c.cost.toFixed(5)}` : ""}</TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </TabPanel>
        <TabPanel value="payments">
          {data.payments.length === 0 ? (
            <EmptyState title="No payments" description="Each charge Dodo makes shows here, with what's been refunded of it." />
          ) : (
            <Table density="compact" aria-label="Payments">
              <TableHead>
                <TableRow>
                  <TableHeaderCell>When</TableHeaderCell>
                  <TableHeaderCell>Payment</TableHeaderCell>
                  <TableHeaderCell numeric>Amount</TableHeaderCell>
                  <TableHeaderCell numeric>Refunded</TableHeaderCell>
                  <TableHeaderCell>Give back</TableHeaderCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {data.payments.map((p) => (
                  <TableRow key={p.id}>
                    <TableCell>{when(p.at)}</TableCell>
                    <TableCell>
                      <code>{p.id}</code>
                    </TableCell>
                    <TableCell numeric>{money(p.amount, p.currency)}</TableCell>
                    <TableCell numeric>{p.refunded ? money(p.refunded, p.currency) : ""}</TableCell>
                    <TableCell>
                      {p.refunded < p.amount && (
                        <Button variant="ghost" size="sm" onClick={() => (setEndPlan(true), setRefunding(p))}>
                          Refund
                        </Button>
                      )}
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </TabPanel>
        <TabPanel value="events">
          {data.events.length === 0 ? (
            <EmptyState title="No events" description="Sign-up, plan changes, payments and refunds show here." />
          ) : (
            <Table density="compact">
              <TableHead>
                <TableRow>
                  <TableHeaderCell>When</TableHeaderCell>
                  <TableHeaderCell>Event</TableHeaderCell>
                  <TableHeaderCell>Details</TableHeaderCell>
                </TableRow>
              </TableHead>
              <TableBody>
                {data.events.map((e, i) => (
                  <TableRow key={i}>
                    <TableCell>{when(e.at)}</TableCell>
                    <TableCell>{e.name.replace(/_/g, " ")}</TableCell>
                    <TableCell>
                      <code>{JSON.stringify(e.props)}</code>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
        </TabPanel>
        <TabPanel value="notes">
          <Stack gap={4}>
            {data.notes.map((n, i) => (
              <Stack key={i} gap={1}>
                <Text size="sm" tone="muted">
                  {n.by}, {when(n.at)}
                </Text>
                <Text>{n.text}</Text>
              </Stack>
            ))}
            <Field label="A note">
              <Textarea autoResize value={note} onChange={(e) => setNote(e.target.value)} />
            </Field>
            <div>
              <Button size="sm" disabled={!note.trim()} onClick={() => act("Note added", "POST", `accounts/${id}/notes`, { text: note }).then(() => setNote(""))}>
                Add the note
              </Button>
            </div>
          </Stack>
        </TabPanel>
      </Tabs>

      <Dialog
        open={refunding !== null}
        onOpenChange={(o) => !o && setRefunding(null)}
        title="Refund this payment?"
        description={refunding ? `${money(refunding.amount - refunding.refunded, refunding.currency)} of ${refunding.id} goes back to where it was paid from.` : undefined}
        footer={
          <Stack direction="row" gap={2} justify="end">
            <Button variant="ghost" onClick={() => setRefunding(null)}>
              Cancel
            </Button>
            <Button
              variant="danger"
              onClick={() => refunding && act(endPlan ? "Refunded, and the plan ended" : "Refunded", "POST", `accounts/${id}/refund`, { payment: refunding.id, cancel: endPlan }).then(() => setRefunding(null))}
            >
              Refund
            </Button>
          </Stack>
        }
      >
        <Checkbox
          checked={endPlan}
          onChange={(e) => setEndPlan(e.currentTarget.checked)}
          label="End the plan too"
          description="Cancels the subscription now and puts the account on free. Without it, the plan runs on and Dodo charges it again at renewal."
        />
      </Dialog>
      <ConfirmDialog
        open={open === "suspend"}
        onOpenChange={(o) => !o && setOpen(null)}
        title={a.suspended ? "Restore this account?" : "Suspend this account?"}
        description={
          a.suspended
            ? "Its keys work again at once. Its plan doesn't come back: the customer subscribes again."
            : paying(data.subscription)
              ? `Its keys stop working at once and it can't sign in. Its ${data.subscription!.plan} subscription is cancelled now so it isn't charged while suspended (no refund on its own); nothing it holds is deleted.`
              : "Its keys stop working at once and it can't sign in; nothing it holds is deleted."
        }
        confirmLabel={a.suspended ? "Restore" : "Suspend"}
        destructive={!a.suspended}
        onConfirm={() => act(a.suspended ? "Restored" : "Suspended", "POST", `accounts/${id}/suspend`, { suspended: !a.suspended })}
      />
      <ConfirmDialog
        open={open === "resend"}
        onOpenChange={(o) => !o && setOpen(null)}
        title="Send a sign-in link?"
        description={`A link goes to ${a.email}; it works once, for 15 minutes.`}
        confirmLabel="Send it"
        onConfirm={() => act("Link sent", "POST", `accounts/${id}/resend`, {})}
      />
      <ConfirmDialog
        open={open === "delete"}
        onOpenChange={(o) => !o && setOpen(null)}
        title="Delete this account and everything it holds?"
        description="Its projects, keys, usage, calls, events and notes go at once. Backups keep them until they age out. This can't be undone here."
        confirmLabel="Delete"
        destructive
        onConfirm={() => act("Deleted", "DELETE", `accounts/${id}`)}
      />
      <Dialog
        open={open === "plan"}
        onOpenChange={(o) => !o && setOpen(null)}
        title="Set the plan"
        description={
          paying(data.subscription)
            ? `This account pays for ${data.subscription!.plan} through Dodo. Free cancels that subscription now (no refund on its own); another plan moves it there now, with nothing charged for the difference.`
            : "This account has no subscription, so a plan set here isn't billed: a plan given free."
        }
        footer={
          <Stack direction="row" gap={2} justify="end">
            <Button variant="ghost" onClick={() => setOpen(null)}>
              Cancel
            </Button>
            <Button onClick={() => act("Plan set", "POST", `accounts/${id}/plan`, { plan, yearly })}>Set the plan</Button>
          </Stack>
        }
      >
        <Stack gap={4}>
          <Field label="Plan">
            <Select value={plan} onValueChange={setPlan}>
              <SelectItem value="free">Free</SelectItem>
              <SelectItem value="build">Build</SelectItem>
              <SelectItem value="scale">Scale</SelectItem>
            </Select>
          </Field>
          <Switch label="Yearly" checked={yearly} onChange={(e) => setYearly(e.target.checked)} />
        </Stack>
      </Dialog>
      <Dialog
        open={open === "bonus"}
        onOpenChange={(o) => !o && setOpen(null)}
        title="Calls on top of the plan"
        description="Calls a month added to the plan's own, every month until changed. 0 takes them away."
        footer={
          <Stack direction="row" gap={2} justify="end">
            <Button variant="ghost" onClick={() => setOpen(null)}>
              Cancel
            </Button>
            <Button onClick={() => act("Calls set", "POST", `accounts/${id}/bonus`, { calls: Number(bonus) })}>Set them</Button>
          </Stack>
        }
      >
        <Field label="Calls a month">
          <Input type="number" min={0} max={10000000} value={bonus} onChange={(e) => setBonus(e.target.value)} />
        </Field>
      </Dialog>
    </Stack>
  );
}
