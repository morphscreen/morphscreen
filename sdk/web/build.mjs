// Builds dist/: the SDK (ESM), the React component, the WASM core and the
// stylesheet. Tools live outside the repo (TOOLS, default ~/.cache/morphscreen-web)
// so node_modules never lands in a synced folder. The versions are pinned in
// sdk/web/tools (the same install CI uses):
//   mkdir -p ~/.cache/morphscreen-web && cp sdk/web/tools/package*.json ~/.cache/morphscreen-web/
//   npm ci --prefix ~/.cache/morphscreen-web && ln -sfn ~/.cache/morphscreen-web/node_modules sdk/web/node_modules
//   node sdk/web/build.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "../..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const esbuild = require("esbuild");
const dist = join(here, "dist");
mkdirSync(dist, { recursive: true });

// The WASM core: smallest build, then wasm-opt. Two of them: the core, and
// the core with the AG-UI client (connectAgent) for pages that talk to an agent.
const rust = join(repo, "rust");
for (const [file, features] of [["morphscreen.wasm", ["--no-default-features"]], ["morphscreen-agent.wasm", []]]) {
  execFileSync("cargo", ["build", "-p", "morphscreen-ffi", "--target", "wasm32-unknown-unknown", "--profile", "wasm", ...features], { cwd: rust, stdio: "inherit" });
  execFileSync("wasm-opt", ["-Os", "--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext", "--enable-mutable-globals", "-o", join(dist, file), join(rust, "target.nosync/wasm32-unknown-unknown/wasm/morphscreen.wasm")]);
}
// The tokens (generated from spec/tokens.json) come first, then the theme.
writeFileSync(join(dist, "morphscreen.css"), readFileSync(join(repo, "render/tokens.css"), "utf8") + "\n" + readFileSync(join(repo, "render/theme.css"), "utf8"));

const common = { bundle: true, format: "esm", platform: "browser", target: "es2022", minify: true, nodePaths: [join(tools, "node_modules")], logLevel: "warning" };
await esbuild.build({ ...common, entryPoints: [join(here, "src/index.ts")], outfile: join(dist, "index.js") });
await esbuild.build({ ...common, entryPoints: [join(here, "src/react.tsx")], outfile: join(dist, "react.js"), jsx: "automatic", external: ["react", "react-dom", "react/jsx-runtime", "react-dom/client", "./index.js"] });
execFileSync(join(tools, "node_modules/.bin/tsc"), ["-p", join(here, "tsconfig.json")], { stdio: "inherit", env: { ...process.env, NODE_PATH: join(tools, "node_modules") } });

const br = (f) => brotliCompressSync(readFileSync(join(dist, f)), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
for (const f of ["index.js", "react.js", "morphscreen.wasm", "morphscreen-agent.wasm", "morphscreen.css"]) console.log(`${f.padEnd(22)} ${String(statSync(join(dist, f)).size).padStart(7)} B, ${String(br(f)).padStart(6)} B brotli`);
