// Builds dist/: the SDK (ESM), the React component, the WASM core and the
// stylesheet. Tools live outside the repo (TOOLS, default ~/.cache/houndui-web)
// so node_modules never lands in a synced folder:
//   npm i --prefix ~/.cache/houndui-web esbuild typescript motion react react-dom @types/react @types/react-dom
//   (the tests also use puppeteer-core, axe-core and maplibre-gl)
//   node sdk/web/build.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants } from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "../..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/houndui-web");
const require = createRequire(join(tools, "package.json"));
const esbuild = require("esbuild");
const dist = join(here, "dist");
mkdirSync(dist, { recursive: true });

// The WASM core: smallest build, then wasm-opt.
const rust = join(repo, "rust");
execFileSync("cargo", ["build", "-p", "houndui-ffi", "--target", "wasm32-unknown-unknown", "--profile", "wasm"], { cwd: rust, stdio: "inherit" });
execFileSync("wasm-opt", ["-Os", "--enable-bulk-memory", "--enable-nontrapping-float-to-int", "--enable-sign-ext", "--enable-mutable-globals", "-o", join(dist, "houndui.wasm"), join(rust, "target.nosync/wasm32-unknown-unknown/wasm/houndui.wasm")]);
// The tokens (generated from spec/tokens.json) come first, then the theme.
writeFileSync(join(dist, "houndui.css"), readFileSync(join(repo, "render/tokens.css"), "utf8") + "\n" + readFileSync(join(repo, "render/theme.css"), "utf8"));

const common = { bundle: true, format: "esm", platform: "browser", target: "es2022", minify: true, nodePaths: [join(tools, "node_modules")], logLevel: "warning" };
await esbuild.build({ ...common, entryPoints: [join(here, "src/index.ts")], outfile: join(dist, "index.js") });
await esbuild.build({ ...common, entryPoints: [join(here, "src/react.tsx")], outfile: join(dist, "react.js"), jsx: "automatic", external: ["react", "react-dom", "react/jsx-runtime", "react-dom/client", "./index.js"] });
execFileSync(join(tools, "node_modules/.bin/tsc"), ["-p", join(here, "tsconfig.json")], { stdio: "inherit", env: { ...process.env, NODE_PATH: join(tools, "node_modules") } });

const br = (f) => brotliCompressSync(readFileSync(join(dist, f)), { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
for (const f of ["index.js", "react.js", "houndui.wasm", "houndui.css"]) console.log(`${f.padEnd(14)} ${String(statSync(join(dist, f)).size).padStart(7)} B, ${String(br(f)).padStart(6)} B brotli`);
