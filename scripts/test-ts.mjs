import { build } from "esbuild";
import { mkdtemp, readdir, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const rootDir = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const sourceDirs = ["src", "scripts"];
const testFilePattern = /\.test\.(?:ts|tsx|mjs)$/;

async function collectTests(dir) {
  let entries;
  try {
    entries = await readdir(dir, { withFileTypes: true });
  } catch {
    return [];
  }
  const files = [];
  for (const entry of entries.sort((a, b) => a.name.localeCompare(b.name))) {
    if (entry.name === "node_modules" || entry.name.startsWith(".")) continue;
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      files.push(...(await collectTests(fullPath)));
    } else if (testFilePattern.test(entry.name)) {
      files.push(fullPath);
    }
  }
  return files;
}

const testFiles = (
  await Promise.all(
    sourceDirs.map((dir) => collectTests(path.join(rootDir, dir)))
  )
).flat();

if (testFiles.length === 0) {
  console.error("No TypeScript test files found (*.test.ts, *.test.tsx, *.test.mjs).");
  process.exit(1);
}

const outDir = await mkdtemp(path.join(tmpdir(), "efkit-ts-tests-"));

try {
  const result = await build({
    absWorkingDir: rootDir,
    entryPoints: testFiles,
    outdir: outDir,
    outbase: rootDir,
    bundle: true,
    platform: "node",
    format: "esm",
    target: "node22",
    sourcemap: "inline",
    logLevel: "info",
    loader: {
      ".css": "empty",
      ".png": "dataurl",
      ".jpg": "dataurl",
      ".jpeg": "dataurl",
      ".svg": "dataurl",
    },
    metafile: true,
    jsx: "automatic",
  });

  const outputs = testFiles
    .map((file) =>
      path.join(
        outDir,
        path.relative(rootDir, file).replace(/\.[^.]+$/, ".js")
      )
    )
    .filter((file) => Object.keys(result.metafile.outputs).some(
      (output) => path.resolve(rootDir, output) === file
    ));

  if (outputs.length !== testFiles.length) {
    console.error("Failed to map all TypeScript test bundles.");
    process.exitCode = 1;
  } else {
    for (const output of outputs) {
      const child = spawnSync(process.execPath, [output], {
        cwd: rootDir,
        stdio: "inherit",
      });
      if (child.status !== 0) {
        process.exitCode = child.status ?? 1;
        break;
      }
    }
  }
} finally {
  await rm(outDir, { recursive: true, force: true });
}
