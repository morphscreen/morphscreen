// Usage drawn: a meter per limit with what happens next under it, and calls a
// day over the last 30 days in two series (on our model, on the customer's
// own key), with a tooltip per day and a table view.

import { useEffect, useRef, useState } from "react";
import { Button, Table, TableBody, TableCell, TableHead, TableHeaderCell, TableRow } from "hosanna-ui";
import { count, type Account } from "./api";

/** The first of next month (UTC), as "1 November". */
export function nextMonth(): string {
  const now = new Date();
  return new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() + 1, 1)).toLocaleDateString("en-GB", { day: "numeric", month: "long", timeZone: "UTC" });
}

/** When the daily count starts again (midnight UTC), in the reader's own time. */
function nextDay(): string {
  const now = new Date();
  const at = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + 1));
  return at.toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
}

/** A meter's tone: white while there's room, butter near the limit, rose at it. */
function tone(used: number, of: number) {
  if (of > 0 && used >= of) return "msui-rose";
  if (of > 0 && used / of >= 0.8) return "msui-butter";
  return "";
}

function Meter({ label, used, of, note }: { label: string; used: number; of: number; note: string }) {
  const share = of > 0 ? Math.min(used / of, 1) : 0;
  return (
    <div className="ms-meter">
      <div className="ms-meter__head">
        <span className="ms-meter__label">{label}</span>
        <span className="msui-num ms-meter__count">
          {count(used)} of {count(of)}
        </span>
      </div>
      <div className={`msui-meter ${tone(used, of)}`} role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={of} aria-valuenow={used}>
        <span style={{ width: `${share * 100}%` }} />
      </div>
      <span className="msui-caption">{note}</span>
    </div>
  );
}

export function Meters({ a }: { a: Account }) {
  const l = a.limits;
  return (
    <div className="msui-panel ms-meters">
      <Meter
        label="This month"
        used={a.usage.plan_calls}
        of={l.monthly}
        note={`${l.extra ? `Past ${count(l.monthly)}, calls go on as extra, billed with the month. ` : ""}Starts again on ${nextMonth()}${a.usage.plan_since ? `; counted from the day you moved to this plan` : ""}`}
      />
      {l.daily !== null && <Meter label="Today" used={a.usage.today_calls} of={l.daily} note={`Starts again at ${nextDay()} your time; paid plans have no daily limit`} />}
      {l.included === null ? (
        <p className="msui-small ms-meter-note">Every call can run on our model, with no OpenRouter key of yours.</p>
      ) : l.included === 0 ? (
        <p className="msui-small ms-meter-note">Calls here run on your own OpenRouter key: another account on this device already has the free calls on our model.</p>
      ) : (
        <Meter label="On our model" used={a.usage.month_included} of={l.included} note={`After ${count(l.included)}, calls need your OpenRouter key`} />
      )}
      <Meter label="Renders" used={a.usage.month_renders} of={l.renders} note="Free, within fair use" />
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
    const calls = u?.calls ?? 0;
    const ours = Math.min(u?.included ?? 0, calls);
    return { key, label: d.toLocaleDateString("en-GB", { day: "numeric", month: "short", timeZone: "UTC" }), calls, ours, theirs: calls - ours };
  });
}

/** A clean top for the axis: 1, 2 or 5 times a power of ten. */
function niceTop(n: number) {
  if (n <= 4) return 4;
  const p = 10 ** Math.floor(Math.log10(n));
  return [1, 2, 5, 10].map((m) => m * p).find((t) => t >= n)!;
}

const compact = (n: number) => (n >= 1000 ? `${n / 1000}K` : String(n));
const share = (part: number, whole: number) => (whole > 0 ? `${Math.round((part / whole) * 100)}%` : "0%");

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
  const total = data.reduce((s, d) => s + d.calls, 0);
  const ours = data.reduce((s, d) => s + d.ours, 0);
  const top = niceTop(Math.max(...data.map((d) => d.calls)));
  const [h, left, bottom, upper] = [196, 36, 22, 8];
  const plotW = width - left;
  const plotH = h - bottom - upper;
  const band = plotW / data.length;
  const barW = Math.max(2, Math.min(18, band - 4));
  const y = (v: number) => upper + plotH - (v / top) * plotH;
  // A bar's segment from v0 up to v1, the top one rounded.
  const seg = (x: number, v0: number, v1: number, round: boolean) => {
    const [b, t] = [y(v0), y(v1)];
    const r = round ? Math.min(4, barW / 2, b - t) : 0;
    return `M${x},${b}V${t + r}Q${x},${t} ${x + r},${t}H${x + barW - r}Q${x + barW},${t} ${x + barW},${t + r}V${b}Z`;
  };
  const tipped = hover === null ? null : data[hover];
  return (
    <div className="msui-panel ms-chart-panel">
      <div className="ms-panel-head">
        <h2 className="msui-headline">Calls a day</h2>
        <span className="msui-caption">last 30 days, {count(total)} in all</span>
        <span className="ms-spacer" />
        <Button variant="ghost" size="sm" onClick={() => setAsTable(!asTable)}>
          {asTable ? "Show the chart" : "Show as a table"}
        </Button>
      </div>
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
                  <TableCell numeric>{count(d.ours)}</TableCell>
                </TableRow>
              ))}
          </TableBody>
        </Table>
      ) : (
        <>
          <div className="ms-chart" ref={box} onMouseLeave={() => setHover(null)}>
            <svg width={width} height={h} role="img" aria-label={`Calls a day over the last 30 days: ${count(total)} in all, ${count(ours)} on our model`}>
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
                  <g key={d.key} onMouseEnter={() => setHover(i)} data-on={hover === i || undefined} className="ms-chart__day">
                    <rect x={left + i * band} y={upper} width={band} height={plotH} fill="transparent" />
                    {d.ours > 0 && <path className="ms-chart__ours" d={seg(x, 0, d.ours, d.theirs === 0)} />}
                    {d.theirs > 0 && <path className="ms-chart__theirs" d={seg(x, d.ours, d.calls, true)} transform={d.ours > 0 ? "translate(0 -1)" : undefined} />}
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
              <div className="ms-chart__tip" style={{ left: Math.min(Math.max(left + hover! * band + band / 2, 110), width - 110), top: Math.max(y(tipped.calls) - 10, 0) }}>
                <span className="ms-chart__tip-day">{tipped.label}</span>
                <span className="msui-caption">
                  {count(tipped.calls)} {tipped.calls === 1 ? "call" : "calls"}
                  {tipped.ours > 0 && `, ${count(tipped.ours)} on our model`}
                </span>
              </div>
            )}
          </div>
          <div className="ms-legend">
            <span className="ms-legend__item">
              <span className="ms-legend__swatch ms-chart__ours" />
              On our model <span className="msui-num msui-caption">{share(ours, total)}</span>
            </span>
            <span className="ms-legend__item">
              <span className="ms-legend__swatch ms-chart__theirs" />
              On your OpenRouter key <span className="msui-num msui-caption">{share(total - ours, total)}</span>
            </span>
          </div>
        </>
      )}
    </div>
  );
}
