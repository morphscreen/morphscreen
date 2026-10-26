// Usage drawn: a meter per limit, and calls a day over the last 30 days
// (one series, so no legend; a tooltip per day and a table view).

import { useEffect, useRef, useState } from "react";
import { Button, Heading, Stack, Table, TableBody, TableCell, TableHead, TableHeaderCell, TableRow, Text } from "hosanna-ui";
import { count, type Account } from "./api";

export function Meter({ label, used, of }: { label: string; used: number; of: number }) {
  const share = of > 0 ? Math.min(used / of, 1) : 0;
  const state = used >= of ? "full" : share >= 0.8 ? "near" : "ok";
  return (
    <div className="ms-meter" data-state={state}>
      <div className="ms-meter__head">
        <Text size="sm" weight="medium">
          {label}
        </Text>
        <Text size="sm" tone="muted" numeric>
          {count(used)} of {count(of)}
          {state === "full" ? ", limit reached" : state === "near" ? ", over 80%" : ""}
        </Text>
      </div>
      <div className="ms-meter__track" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={of} aria-valuenow={used}>
        <div className="ms-meter__fill" style={{ width: `${share * 100}%` }} />
      </div>
    </div>
  );
}

/** The last 30 days (UTC), oldest first, each with what was used that day. */
function lastDays(days: Account["days"]) {
  const by = new Map(days.map((d) => [d.day, d]));
  const today = new Date();
  return Array.from({ length: 30 }, (_, i) => {
    const d = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate() - 29 + i));
    const key = d.toISOString().slice(0, 10);
    const u = by.get(key);
    return { key, label: d.toLocaleDateString("en-GB", { day: "numeric", month: "short", timeZone: "UTC" }), calls: u?.calls ?? 0, included: u?.included ?? 0 };
  });
}

/** A clean top for the axis: 1, 2 or 5 times a power of ten. */
function niceTop(n: number) {
  if (n <= 4) return 4;
  const p = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 5, 10].map((m) => m * p).find((t) => t >= n)!;
}

const compact = (n: number) => (n >= 1000 ? `${n / 1000}K` : String(n));

export function DailyCalls({ days }: { days: Account["days"] }) {
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(600);
  const [hover, setHover] = useState<number | null>(null);
  const [asTable, setAsTable] = useState(false);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setWidth(Math.max(260, e.contentRect.width)));
    ro.observe(el);
    return () => ro.disconnect();
  }, [asTable]);
  const data = lastDays(days);
  const top = niceTop(Math.max(...data.map((d) => d.calls)));
  const [h, left, bottom, upper] = [160, 36, 22, 8];
  const plotW = width - left;
  const plotH = h - bottom - upper;
  const band = plotW / data.length;
  const barW = Math.min(24, band - 2);
  const y = (v: number) => upper + plotH - (v / top) * plotH;
  const bar = (x: number, v: number) => {
    const t = y(v);
    const r = Math.min(4, barW / 2, upper + plotH - t);
    const b = upper + plotH;
    return `M${x},${b}V${t + r}Q${x},${t} ${x + r},${t}H${x + barW - r}Q${x + barW},${t} ${x + barW},${t + r}V${b}Z`;
  };
  const tipped = hover === null ? null : data[hover];
  return (
    <Stack gap={3}>
      <Stack direction="row" gap={3} align="baseline" wrap>
        <Heading level={2} size="md">
          Calls a day, last 30 days
        </Heading>
        <span className="ms-spacer" />
        <Button variant="ghost" size="sm" onClick={() => setAsTable(!asTable)}>
          {asTable ? "Show the chart" : "Show as a table"}
        </Button>
      </Stack>
      {asTable ? (
        <Table density="compact" aria-label="Calls a day">
          <TableHead>
            <TableRow>
              <TableHeaderCell>Day (UTC)</TableHeaderCell>
              <TableHeaderCell numeric>Calls</TableHeaderCell>
              <TableHeaderCell numeric>On our model</TableHeaderCell>
            </TableRow>
          </TableHead>
          <TableBody>
            {data
              .filter((d) => d.calls > 0)
              .reverse()
              .map((d) => (
                <TableRow key={d.key}>
                  <TableCell>{d.label}</TableCell>
                  <TableCell numeric>{count(d.calls)}</TableCell>
                  <TableCell numeric>{count(d.included)}</TableCell>
                </TableRow>
              ))}
          </TableBody>
        </Table>
      ) : (
        <div className="ms-chart" ref={box} onMouseLeave={() => setHover(null)}>
          <svg width={width} height={h} role="img" aria-label={`Calls a day over the last 30 days: ${count(data.reduce((s, d) => s + d.calls, 0))} in all`}>
            {[0, top / 2, top].map((t) => (
              <g key={t}>
                <line className="ms-chart__grid" x1={left} x2={width} y1={y(t)} y2={y(t)} />
                <text className="ms-chart__tick" x={left - 8} y={y(t)} dy="0.32em" textAnchor="end">
                  {compact(t)}
                </text>
              </g>
            ))}
            {data.map((d, i) => {
              const x = left + i * band + (band - barW) / 2;
              return (
                <g key={d.key} onMouseEnter={() => setHover(i)}>
                  <rect x={left + i * band} y={upper} width={band} height={plotH} fill="transparent" />
                  {d.calls > 0 && <path className="ms-chart__bar" data-on={hover === i || undefined} d={bar(x, d.calls)} />}
                </g>
              );
            })}
            {[0, 14, 29].map((i) => (
              <text key={i} className="ms-chart__tick" x={left + i * band + band / 2} y={h - 6} textAnchor={i === 0 ? "start" : i === 29 ? "end" : "middle"}>
                {i === 29 ? "Today" : data[i].label}
              </text>
            ))}
          </svg>
          {tipped && (
            <div className="ms-chart__tip" style={{ left: Math.min(Math.max(left + hover! * band + band / 2, 96), width - 96), top: Math.max(y(tipped.calls) - 8, 0) }}>
              <Text size="sm" weight="medium">
                {tipped.label}
              </Text>
              <Text size="sm" tone="muted" numeric>
                {count(tipped.calls)} {tipped.calls === 1 ? "call" : "calls"}
                {tipped.included > 0 && `, ${count(tipped.included)} on our model`}
              </Text>
            </div>
          )}
        </div>
      )}
    </Stack>
  );
}
