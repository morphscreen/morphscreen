// The public repository (github.com/morphscreen/morphscreen) from this one:
// the open core as committed at HEAD, with oss/ laid over it (its README,
// licence, contributing guide, issue forms, CI and a Rust workspace without
// the server, with that workspace's own Cargo.lock: refresh it in the public
// checkout with `cargo update -w` when the core's dependencies change). Everything in OUT but its .git is replaced, so a file dropped
// here is dropped there too. Nothing is written if a private name, a server
// detail or anything like a secret turns up in what would go out.
//
//   node tools/export-oss.mjs ../morphscreen-public
//   cd ../morphscreen-public && git add -A && git commit
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";

const repo = join(import.meta.dirname, "..");
const out = process.argv[2];
if (!out) throw new Error("usage: node tools/export-oss.mjs OUT (a clone of the public repository)");

// What goes public: the open core. Everything else here (the API server,
// photos, billing, the dashboard and admin, server tools and ops, the
// roadmap and the decision log) stays in this repository.
const OPEN = /^(rust\/(core|ffi|cli)\/|rust\/\.cargo\/|rust\/api\/src\/plans\.rs$|rust\/api\/openapi\.json$|sdk\/|spec\/|validator\/|render\/|prompt\/|ui\/|site\/|compare\/|bench\/|test\/|examples\/|tools\/(sbom|api-reference)\.mjs$|docs\/(agui|api|custom-components|media|security|theme)\.md$|\.github\/workflows\/(release-web|swift)\.yml$|THIRD_PARTY_NOTICES\.md$|SUPPORT\.md$|SECURITY\.md$|\.gitignore$)/;
// Inside the open core, what needs the private server or is about running it.
const CLOSED = /^(bench\/load\/|bench\/api-run\.ts$|bench\/repair\.mjs$|test\/api-sdks\.mjs$|test\/decisions\.test\.ts$|sdk\/web\/test-api\.mjs$|site\/docs\/test-snippets\.mjs$|site\/deploy\.sh$)/;
// Never in public text: prospects' names, our servers, and the shapes of secrets.
const PRIVATE = [
  /\bmiyagi\b/i, /\bolark\b/i, /\bkapa\b/i,
  /\bbadal/i, /\b200\.141\.\d/, /\b72\.61\.\d/, /\/srv\/morphscreen/, /\/etc\/morphscreen/, /server-env\.sh/, /\bapi\.env\b/,
  /sk-or-v1-[0-9a-f]{16}/, /\bghp_[A-Za-z0-9]{20}/, /github_pat_[A-Za-z0-9_]{20}/, /\bAKIA[0-9A-Z]{16}\b/, /-----BEGIN [A-Z ]*PRIVATE KEY-----/,
  /\b(sk|pk)_live_[A-Za-z0-9]{8}/, /\bwhsec_[A-Za-z0-9]{8}/, /re_[A-Za-z0-9]{8}_[A-Za-z0-9]{8}/,
  /[A-Za-z0-9._%+-]+@gmail\.com/,
];

const tracked = execFileSync("git", ["ls-files"], { cwd: repo, encoding: "utf8" }).split("\n").filter(Boolean);
const files = tracked.filter((f) => OPEN.test(f) && !CLOSED.test(f));
// Only what's committed goes out, never a work in progress.
const dirty = execFileSync("git", ["status", "--porcelain", "--", ...new Set(files.map((f) => f.split("/")[0]))], { cwd: repo, encoding: "utf8" }).trim();
if (dirty) console.warn(`not committed, so not exported:\n${dirty}`);

const staging = join(repo, "rust/target.nosync/oss-export");
rmSync(staging, { recursive: true, force: true });
mkdirSync(staging, { recursive: true });
// git archive takes the paths in batches, so a long list fits on a command line.
for (let i = 0; i < files.length; i += 400) {
  const tar = execFileSync("git", ["archive", "--format=tar", "HEAD", "--", ...files.slice(i, i + 400)], { cwd: repo, maxBuffer: 1 << 30 });
  execFileSync("tar", ["-x", "-C", staging], { input: tar });
}
cpSync(join(repo, "oss"), staging, { recursive: true });
// The site's security policies, as Caddy sends them (site/test.mjs serves the pages with them), without the rest of ops/.
const caddy = readFileSync(join(repo, "ops/site/Caddyfile.block"), "utf8");
const headers = Object.fromEntries([...caddy.matchAll(/header @(\w+) \{\s*X-Frame-Options (\w+)\s*Content-Security-Policy "([^"]+)"/g)].map(([, name, frame, csp]) => [name, { "x-frame-options": frame, "content-security-policy": csp.replace("; upgrade-insecure-requests", "") }]));
writeFileSync(join(staging, "site/headers.json"), JSON.stringify(headers, null, 1) + "\n");

// The check, on every text file that would go out.
const walk = (dir) => readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]));
const found = [];
for (const path of walk(staging)) {
  const buf = readFileSync(path);
  if (buf.includes(0)) continue;
  buf.toString("utf8").split("\n").forEach((line, k) => {
    for (const p of PRIVATE) if (p.test(line)) found.push(`${relative(staging, path)}:${k + 1}: ${p} in "${line.trim().slice(0, 100)}"`);
  });
}
if (found.length) {
  console.error(`not exported: ${found.length} private matches\n${found.slice(0, 40).join("\n")}`);
  process.exit(1);
}

mkdirSync(out, { recursive: true });
for (const n of readdirSync(out)) if (n !== ".git") rmSync(join(out, n), { recursive: true, force: true });
cpSync(staging, out, { recursive: true });
rmSync(staging, { recursive: true, force: true });
const head = execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: repo, encoding: "utf8" }).trim();
console.log(`${out}: ${walk(out).filter((p) => !p.includes("/.git/")).length} files from ${head}, nothing private found`);
