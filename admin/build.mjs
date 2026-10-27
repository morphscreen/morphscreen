// Builds dist/: MorphScreen's admin page (roadmap V2, V3), React on
// hosanna-ui. msapi serves dist on the tailnet only (MORPHSCREEN_ADMIN_DIR).
// Packages live outside the repo (TOOLS, default ~/.cache/morphscreen-admin)
// so node_modules never lands in a synced folder; esbuild and tsc come from
// the web SDK's tools (~/.cache/morphscreen-web):
//   mkdir -p ~/.cache/morphscreen-admin && cp admin/package.json ~/.cache/morphscreen-admin/
//   (point its hosanna-ui at the local hosanna-ui/packages/hosanna-ui, absolute)
//   pnpm install --dir ~/.cache/morphscreen-admin && node admin/build.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const modules = join(process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-admin"), "node_modules");
const webTools = process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const esbuild = createRequire(join(webTools, "package.json"))("esbuild");
const dist = join(here, "dist");
mkdirSync(dist, { recursive: true });

// Types first: the admin's code against React's and hosanna-ui's own.
const tsconfig = join(dirname(modules), "tsconfig.admin.json");
writeFileSync(
  tsconfig,
  JSON.stringify({
    compilerOptions: { strict: true, jsx: "react-jsx", module: "esnext", moduleResolution: "bundler", target: "es2022", noEmit: true, skipLibCheck: true, baseUrl: modules, typeRoots: [join(modules, "@types")], paths: { "*": [join(modules, "@types/*"), join(modules, "*")] } },
    include: [join(here, "src")],
  }),
);
execFileSync(join(webTools, "node_modules/.bin/tsc"), ["-p", tsconfig], { stdio: "inherit" });

await esbuild.build({
  entryPoints: [join(here, "src/main.tsx")],
  outdir: dist,
  entryNames: "app",
  bundle: true,
  minify: true,
  format: "esm",
  target: "es2022",
  jsx: "automatic",
  nodePaths: [modules],
  define: { "process.env.NODE_ENV": '"production"' },
  legalComments: "none",
});
// MorphScreenUI's stylesheet and faces (node ui/build.mjs), served beside the app.
const ui = join(here, "../ui/dist");
copyFileSync(join(ui, "morphscreenui.css"), join(dist, "morphscreenui.css"));
mkdirSync(join(dist, "fonts"), { recursive: true });
for (const f of readdirSync(join(ui, "fonts"))) copyFileSync(join(ui, "fonts", f), join(dist, "fonts", f));
copyFileSync(join(here, "src/index.html"), join(dist, "index.html"));
console.log("admin/dist built");
