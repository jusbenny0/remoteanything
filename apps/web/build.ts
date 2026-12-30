import { cp, rm } from "node:fs/promises";
import type { BuildOptions } from "esbuild";
import { build, context } from "esbuild";

const options: BuildOptions = {
  entryPoints: { app: "src/main.tsx", style: "src/style.css" },
  outdir: "dist",
  bundle: true,
  minify: true,
  format: "esm",
  target: ["chrome109", "firefox115", "safari16.4"],
  jsx: "automatic",
  jsxImportSource: "preact",
  loader: { ".svg": "text" },
  legalComments: "none",
};

await rm("dist", { recursive: true, force: true });
await cp("public", "dist", { recursive: true });
if (process.argv.includes("--watch")) await (await context(options)).watch();
else await build(options);
