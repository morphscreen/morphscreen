// The analytics (roadmap V4): every number docs/tracking.md defines, as its
// own query reads it, with the definition above its rows. The funnel and
// calls a day are drawn as well; every number keeps its table.

import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, CardBody, ErrorState, Heading, PageHeader, Stack, Table, TableBody, TableCell, TableHead, TableHeaderCell, TableRow, Text } from "hosanna-ui";
import { api, ApiError, count } from "./api";

type Cell = string | number | boolean | null | Record<string, unknown>;
interface NumberRows {
  section: string;
  title: string;
  definition: string;
  columns?: string[];
  rows?: Cell[][];
  error?: string;
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** A cell as the table shows it: a day for midnight, a number grouped, nothing for null. */
function show(v: Cell): string {
  if (v === null) return "";
  if (typeof v === "number") return Number.isInteger(v) ? count(v) : v.toLocaleString("en-US", { maximumFractionDigits: 2 });
  if (typeof v === "boolean") return v ? "yes" : "no";
  if (typeof v === "object") return JSON.stringify(v);
  const m = v.match(/^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2}))?/);
  if (!m) return v;
  const day = `${Number(m[3])} ${MONTHS[Number(m[2]) - 1]} ${m[1]}`;
  return !m[4] || (m[4] === "00" && m[5] === "00") ? day : `${day}, ${m[4]}:${m[5]}`;
}

const column = (n: NumberRows, name: string) => n.columns?.indexOf(name) ?? -1;
const total = (n: NumberRows, name: string) => (n.rows ?? []).reduce((s, r) => s + Number(r[column(n, name)] ?? 0), 0);

/** The funnel's steps over every week and source: how many reached each, and the drop from the step before. */
function Funnel({ n }: { n: NumberRows }) {
  const steps: [string, string][] = [
    ["signed_up", "Signed up"],
    ["verified", "Verified their email"],
    ["made_a_key", "Made a key"],
    ["called_in_week_1", "Called in week 1"],
    ["called_in_week_2", "Called in week 2"],
    ["paid", "Paid"],
  ];
  const values = steps.map(([c]) => total(n, c));
  const top = Math.max(values[0], 1);
  return (
    <div className="ms-funnel" role="img" aria-label={steps.map(([, l], i) => `${l}: ${values[i]}`).join(", ")}>
      {steps.map(([c, label], i) => (
        <div className="ms-funnel__row" key={c}>
          <Text size="sm">{label}</Text>
          <div className="ms-funnel__track">
            <div className="ms-funnel__bar" style={{ width: `${(values[i] / top) * 100}%` }} />
          </div>
          <Text size="sm" numeric className="ms-funnel__n">
            {count(values[i])}
            {i > 0 && values[i - 1] > 0 && (
              <Text as="span" size="sm" tone="muted">
                {" "}
                ({Math.round((values[i] / values[i - 1]) * 100)}% of the step before)
              </Text>
            )}
          </Text>
        </div>
      ))}
    </div>
  );
}

/** Calls a day: one series, so no legend; the day and its count on hover. */
function Daily({ n }: { n: NumberRows }) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(640);
  const [hover, setHover] = useState<number | null>(null);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(Math.max(260, e.contentRect.width)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  const [d, c] = [column(n, "day"), column(n, "calls")];
  const data = (n.rows ?? []).map((r) => ({ day: show(r[d]), calls: Number(r[c] ?? 0) }));
  if (data.length === 0) return null;
  const max = Math.max(...data.map((x) => x.calls), 1);
  const p = 10 ** Math.floor(Math.log10(max));
  const top = [1, 2, 5, 10].map((m) => m * p).find((t) => t >= max)!;
  const [h, left, bottom, upper] = [150, 44, 20, 8];
  const band = (width - left) / Math.max(data.length, 1);
  const barW = Math.min(24, Math.max(band - 2, 1));
  const plotH = h - bottom - upper;
  const y = (v: number) => upper + plotH - (v / top) * plotH;
  return (
    <div className="ms-chart" ref={box} onMouseLeave={() => setHover(null)}>
      <svg width={width} height={h} role="img" aria-label={`Calls a day: ${count(data.reduce((s, x) => s + x.calls, 0))} over ${data.length} days`}>
        {[0, top / 2, top].map((t) => (
          <g key={t}>
            <line className="ms-chart__grid" x1={left} x2={width} y1={y(t)} y2={y(t)} />
            <text className="ms-chart__tick" x={left - 8} y={y(t)} dy="0.32em" textAnchor="end">
              {t >= 1000 ? `${t / 1000}K` : t}
            </text>
          </g>
        ))}
        {data.map((x, i) => {
          const bx = left + i * band + (band - barW) / 2;
          const t = y(x.calls);
          const r = Math.min(4, barW / 2, upper + plotH - t);
          const b = upper + plotH;
          return (
            <g key={i} onMouseEnter={() => setHover(i)}>
              <rect x={left + i * band} y={upper} width={band} height={plotH} fill="transparent" />
              {x.calls > 0 && <path className="ms-chart__bar" data-on={hover === i || undefined} d={`M${bx},${b}V${t + r}Q${bx},${t} ${bx + r},${t}H${bx + barW - r}Q${bx + barW},${t} ${bx + barW},${t + r}V${b}Z`} />}
            </g>
          );
        })}
        <text className="ms-chart__tick" x={left} y={h - 4}>
          {data[0].day}
        </text>
        <text className="ms-chart__tick" x={width} y={h - 4} textAnchor="end">
          {data[data.length - 1].day}
        </text>
      </svg>
      {hover !== null && (
        <div className="ms-chart__tip" style={{ left: Math.min(Math.max(left + hover * band + band / 2, 80), width - 80), top: Math.max(y(data[hover].calls) - 8, 0) }}>
          <Text size="sm" weight="medium">
            {data[hover].day}
          </Text>
          <Text size="sm" tone="muted" numeric>
            {count(data[hover].calls)} calls
          </Text>
        </div>
      )}
    </div>
  );
}

function OneNumber({ n }: { n: NumberRows }) {
  const [all, setAll] = useState(false);
  const rows = n.rows ?? [];
  const shown = all ? rows : rows.slice(0, 12);
  return (
    <Card>
      <CardBody>
        <Stack gap={3}>
          <Heading level={3} size="md">
            {n.title}
          </Heading>
          <Text size="sm" tone="muted" className="ms-definition">
            {n.definition}
          </Text>
          {n.error && <Alert tone="danger">This query failed: {n.error}</Alert>}
          {n.title === "The funnel" && rows.length > 0 && <Funnel n={n} />}
          {n.title === "Calls a day" && <Daily n={n} />}
          {n.columns && rows.length === 0 && (
            <Text size="sm" tone="muted">
              No rows yet.
            </Text>
          )}
          {n.columns && rows.length > 0 && (
            <Table density="compact" aria-label={n.title}>
              <TableHead>
                <TableRow>
                  {n.columns.map((c) => (
                    <TableHeaderCell key={c} numeric={rows.some((r) => typeof r[n.columns!.indexOf(c)] === "number")}>
                      {c.replace(/_/g, " ")}
                    </TableHeaderCell>
                  ))}
                </TableRow>
              </TableHead>
              <TableBody>
                {shown.map((r, i) => (
                  <TableRow key={i}>
                    {r.map((v, j) => (
                      <TableCell key={j} numeric={rows.some((x) => typeof x[j] === "number")}>
                        {show(v)}
                      </TableCell>
                    ))}
                  </TableRow>
                ))}
              </TableBody>
            </Table>
          )}
          {rows.length > 12 && (
            <div>
              <Button variant="ghost" size="sm" onClick={() => setAll(!all)}>
                {all ? "Show the first 12" : `Show all ${count(rows.length)} rows`}
              </Button>
            </div>
          )}
        </Stack>
      </CardBody>
    </Card>
  );
}

export function Analytics() {
  const [data, setData] = useState<{ numbers: NumberRows[]; at: number } | null>(null);
  const [error, setError] = useState("");
  const load = () => {
    setError("");
    api<{ numbers: NumberRows[]; at: number }>("GET", "analytics").then(setData, (e) => setError(e instanceof ApiError ? e.message : "The server can't be reached."));
  };
  useEffect(load, []);
  const sections = data ? [...new Set(data.numbers.map((n) => n.section))] : [];
  return (
    <Stack gap={6}>
      <PageHeader
        title="Analytics"
        description={
          <>
            Every number in docs/tracking.md, read by its own query, in UTC. Countries from <a href="https://db-ip.com">IP to Country Lite by DB-IP</a> (CC BY 4.0).
          </>
        }
        actions={
          <Button variant="secondary" size="sm" onClick={load}>
            Refresh
          </Button>
        }
      />
      {error && <ErrorState title="The analytics didn't load" description={error} onRetry={load} />}
      {sections.map((s) => (
        <Stack gap={4} key={s}>
          <Heading level={2} size="lg">
            {s}
          </Heading>
          {data!.numbers
            .filter((n) => n.section === s)
            .map((n) => (
              <OneNumber key={n.title + n.definition.length} n={n} />
            ))}
        </Stack>
      ))}
    </Stack>
  );
}
