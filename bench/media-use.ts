// How answers to everyday questions use media (roadmap Q12): of the answers a
// person would want photos in, how many ask for one with find; of those about
// places to go, how many draw a Map, and how many of those Maps give Lat and
// Lng (an Address-only Map is a list on the web, which has no geocoder);
// photos linked from other sites, which never load; how specific the photo
// requests are (a bare "Mars" finds the chocolate bar); and photos in answers
// that shouldn't have any. Validity as the scoreboard judges it.
//   node bench/media-use.ts LABEL      (bench/raw/LABEL, run with BENCH_BRIEFS=everyday)
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { evaluate } from "../validator/validate.ts";
import { buildCatalog } from "../spec/catalog.ts";
import { EVERYDAY_BRIEFS, type Wants } from "./briefs/everyday.ts";

const here = dirname(fileURLToPath(import.meta.url));
const label = process.argv[2];
if (!label) {
  console.error("node bench/media-use.ts LABEL");
  process.exit(2);
}
const dir = join(here, "raw", label);
const meta = new Map<string, { truncated?: boolean; packs?: string[] }>(
  readFileSync(join(dir, "meta.jsonl"), "utf8").split("\n").filter(Boolean).map((l) => { const m = JSON.parse(l); return [m.id, m]; }),
);
const wants = new Map(EVERYDAY_BRIEFS.map((b) => [b.name, b.wants]));

type One = { brief: string; wants: Wants[]; valid: boolean; finds: string[]; hotlinks: number; galleries: number; maps: { coords: boolean; address: boolean }[] };
const answers: One[] = [];
for (const f of readdirSync(dir).sort()) {
  const m = f.match(/^ours__(.+)__r\d+\.txt$/);
  if (!m || !wants.has(m[1])) continue;
  const text = readFileSync(join(dir, f), "utf8");
  const info = meta.get(f.replace(/\.txt$/, ""));
  const catalog = info?.packs?.length ? buildCatalog({ packs: info.packs }) : undefined;
  const maps = [...text.matchAll(/<Map\b[^>]*>([\s\S]*?)<\/Map>/g)].map((x) => {
    const head = (x[1].split("\n").find((l) => l.trim().startsWith("|")) ?? "").toLowerCase().split("|").map((c) => c.trim());
    return { coords: head.includes("lat") && (head.includes("lng") || head.includes("lon") || head.includes("long")), address: head.includes("address") };
  });
  answers.push({
    brief: m[1],
    wants: wants.get(m[1])!,
    valid: evaluate(text, { truncated: info?.truncated ?? false, catalog }).complete,
    finds: [...text.matchAll(/!\[([^\]]*)\]\(find\)/g)].map((x) => x[1]),
    hotlinks: [...text.matchAll(/!\[[^\]]*\]\(\s*https?:/g)].length,
    galleries: [...text.matchAll(/<(Gallery|Carousel)\b/g)].length,
    maps,
  });
}

const share = (n: number, d: number) => `${n} of ${d}${d ? ` (${Math.round((100 * n) / d)}%)` : ""}`;
const photos = answers.filter((a) => a.wants.includes("photos"));
const places = answers.filter((a) => a.wants.includes("map"));
const none = answers.filter((a) => a.wants.includes("none"));
const maps = places.flatMap((a) => a.maps);
const alts = answers.flatMap((a) => a.finds);
const words = alts.map((a) => a.trim().split(/\s+/).filter(Boolean).length).sort((x, y) => x - y);
const summary = {
  label,
  answers: answers.length,
  valid: share(answers.filter((a) => a.valid).length, answers.length),
  photos_where_wanted: share(photos.filter((a) => a.finds.length > 0).length, photos.length),
  galleries_where_wanted: share(photos.filter((a) => a.galleries > 0).length, photos.length),
  map_where_wanted: share(places.filter((a) => a.maps.length > 0).length, places.length),
  maps_with_coordinates: share(maps.filter((m) => m.coords).length, maps.length),
  hotlinked_photos: answers.reduce((n, a) => n + a.hotlinks, 0),
  photo_requests: alts.length,
  alt_words_median: words.length ? words[Math.floor(words.length / 2)] : 0,
  alts_of_three_words_or_more: share(words.filter((w) => w >= 3).length, words.length),
  photos_where_not_wanted: share(none.filter((a) => a.finds.length + a.hotlinks > 0).length, none.length),
  by_brief: Object.fromEntries(EVERYDAY_BRIEFS.map((b) => {
    const mine = answers.filter((a) => a.brief === b.name);
    return [b.name, { answers: mine.length, valid: mine.filter((a) => a.valid).length, with_photos: mine.filter((a) => a.finds.length).length, with_map: mine.filter((a) => a.maps.length).length, hotlinks: mine.reduce((n, a) => n + a.hotlinks, 0) }];
  })),
  alts: [...new Set(alts)].slice(0, 40),
};
writeFileSync(join(here, "results", `media-${label}.json`), JSON.stringify(summary, null, 1) + "\n");
console.log(JSON.stringify({ ...summary, by_brief: undefined, alts: undefined }, null, 1));
