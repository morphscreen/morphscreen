// npx morphscreen init on a fresh Next.js app, end to end: a new App Router
// app in a temporary folder, its packages installed from npm, then this
// repository's CLI (sdk/cli) run in it, `next build`, and the starters' check
// (tools/starters-e2e.mjs) typing a question at /morphscreen against msapi
// replaying a recorded answer. Needs the network for npm, and msapi built
// (cargo build --release -p morphscreen-api).
//
//   node tools/init-e2e.mjs [shot.png]
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const repo = join(import.meta.dirname, "..");
const dir = mkdtempSync(join(tmpdir(), "morphscreen-init-"));
const sh = (cmd, args, env = {}) => execFileSync(cmd, args, { cwd: dir, stdio: "inherit", env: { ...process.env, ...env } });
const file = (path, text) => (mkdirSync(join(dir, path, ".."), { recursive: true }), writeFileSync(join(dir, path), text));

file("package.json", JSON.stringify({ name: "fresh-next", private: true, type: "module", scripts: { dev: "next dev", build: "next build", start: "next start" } }, null, 2) + "\n");
file("app/layout.tsx", 'export const metadata = { title: "Fresh" };\n\nexport default function RootLayout({ children }: { children: React.ReactNode }) {\n  return (\n    <html lang="en">\n      <body>{children}</body>\n    </html>\n  );\n}\n');
file("app/page.tsx", "export default function Page() {\n  return <p>A fresh app.</p>;\n}\n");
file("tsconfig.json", JSON.stringify({ compilerOptions: { target: "ES2022", lib: ["dom", "dom.iterable", "esnext"], strict: true, noEmit: true, module: "esnext", moduleResolution: "bundler", jsx: "react-jsx", esModuleInterop: true, skipLibCheck: true, isolatedModules: true, resolveJsonModule: true, incremental: true, plugins: [{ name: "next" }] }, include: ["next-env.d.ts", "**/*.ts", "**/*.tsx"], exclude: ["node_modules"] }, null, 2));
file(".gitignore", "node_modules\n.next\n");
console.log(`a fresh Next.js app in ${dir}`);
sh("npm", ["install", "--no-audit", "--no-fund", "next@16", "react@19", "react-dom@19", "typescript@5", "@types/react@19", "@types/node@22"]);
sh(process.execPath, [join(repo, "sdk/cli/bin/morphscreen.mjs"), "init"]);
sh("npm", ["run", "build"]);
sh(process.execPath, [join(repo, "sdk/cli/bin/morphscreen.mjs"), "doctor", "--offline"], { MORPHSCREEN_KEY: `ms_live_${"0".repeat(48)}` });
sh(process.execPath, [join(repo, "tools/starters-e2e.mjs"), dir, "next", ...process.argv.slice(2)], { PAGE_PATH: "/morphscreen" });
