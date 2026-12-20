#!/usr/bin/env node
/**
 * Static consistency & canonical naming verifier for efkit:
 *   1. Asserts generated files (src/lib/operators.gen.ts, registry_gen.rs) match --check.
 *   2. Asserts all 36 playable operators match across ship-data, planner-catalog,
 *      combat-catalog, essence-catalog references, portrait PNGs, and Rust <slug>.rs modules.
 *   3. Asserts zero leftover prototype codename filenames (chr_*.rs) or prototype
 *      policy/form/buff prefixes in crates/solver/src/combat/operators/*.rs.
 *   4. Asserts zero hardcoded Chinese operator name literals in Rust combat solver
 *      (outside generated registry_gen.rs and test modules).
 *   5. Asserts zero middle-dot characters (U+00B7) across src/, crates/, and scripts/.
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");

const errors = [];
function fail(msg) {
  errors.push(msg);
}

// 1. Verify codegen-operators.mjs --check
try {
  execFileSync(process.execPath, [path.join(__dirname, "codegen-operators.mjs"), "--check"], {
    stdio: "pipe",
  });
} catch (err) {
  fail(`Generated operator registries are stale: ${err.stderr?.toString() || err.message}`);
}

// 2. Load catalogs and verify 36 operators + portraits
const ship = JSON.parse(fs.readFileSync(path.join(ROOT, "src/data/ship-data.json"), "utf8"));
const planner = JSON.parse(fs.readFileSync(path.join(ROOT, "src/data/planner-catalog.json"), "utf8"));
const essence = JSON.parse(fs.readFileSync(path.join(ROOT, "src/data/essence-catalog.json"), "utf8"));
const combat = JSON.parse(fs.readFileSync(path.join(ROOT, "src/data/combat-catalog.json"), "utf8"));

const shipIds = new Set(ship.operators.map((op) => op.charId));
const plannerIds = new Set(Object.keys(planner.operators));
const combatIds = new Set(Object.keys(combat.operators));

if (shipIds.size !== 36) fail(`ship-data.json has ${shipIds.size} operators (expected 36)`);
if (plannerIds.size !== 36) fail(`planner-catalog.json has ${plannerIds.size} operators (expected 36)`);
if (combatIds.size !== 36) fail(`combat-catalog.json has ${combatIds.size} operators (expected 36)`);

const slugById = new Map();
const zhNames = new Set();

for (const id of combatIds) {
  const cOp = combat.operators[id];
  const pOp = planner.operators[id];
  const sOp = ship.operators.find((o) => o.charId === id);
  if (!pOp) fail(`Missing ${id} in planner-catalog.json`);
  if (!sOp) fail(`Missing ${id} in ship-data.json`);
  if (!cOp.slug || cOp.slug !== pOp?.slug || cOp.slug !== sOp?.slug) {
    fail(`Slug mismatch for ${id}: combat=${cOp.slug}, planner=${pOp?.slug}, ship=${sOp?.slug}`);
  }
  if (!cOp.portrait || !fs.existsSync(path.join(ROOT, "public", cOp.portrait))) {
    fail(`Missing portrait asset for ${id}: ${cOp.portrait}`);
  }
  slugById.set(id, cOp.slug);
  zhNames.add(cOp.name);
}

for (const [wid, w] of Object.entries(essence.weapons)) {
  for (const refId of [...(w.signatureFor || []), ...(w.recommendedFor || [])]) {
    if (!combatIds.has(refId)) {
      fail(`essence-catalog.json weapon ${wid} references non-canonical operator key ${JSON.stringify(refId)}`);
    }
  }
}

// 3. Check crates/solver/build.rs is removed and operators/*.rs match exact 36 slugs
if (fs.existsSync(path.join(ROOT, "crates/solver/build.rs"))) {
  fail("crates/solver/build.rs should be removed in favor of scripts/codegen-operators.mjs");
}

const opsDir = path.join(ROOT, "crates/solver/src/combat/operators");
const expectedRsFiles = new Set([
  "mod.rs",
  "registry_gen.rs",
  ...[...slugById.values()].map((s) => `${s}.rs`),
]);

for (const entry of fs.readdirSync(opsDir)) {
  if (!entry.endsWith(".rs")) continue;
  if (!expectedRsFiles.has(entry)) {
    fail(`Unexpected Rust operator file crates/solver/src/combat/operators/${entry}`);
  }
}
for (const expected of expectedRsFiles) {
  if (!fs.existsSync(path.join(opsDir, expected))) {
    fail(`Missing expected Rust operator file crates/solver/src/combat/operators/${expected}`);
  }
}

// Prototype prefixes that must never appear in identifiers/string keys inside combat/*.rs
const BANNED_PROTOTYPE_EXACT = [
  "aglina",
  "aurora",
  "karin",
  "meurs",
  "whiten",
  "ikut",
  "azrila",
  "seraph",
  "bounda",
  "deepfin",
  "wulfa",
  "lizhiyan",
  "jsspsi",
  "sweetpie",
  "wolfgd",
  "pograni",
  "avywen",
  "lastrite",
  "zhuangfy",
  "typhoea",
  "purrche",
  "minghe",
];
const BANNED_PROTOTYPE_PREFIXES = [
  ...BANNED_PROTOTYPE_EXACT.map((t) => `${t}_`),
  "endmin_",
  "jue_",
  "tang_",
];
const bannedRegex = new RegExp(
  `(?:\\b(?:${BANNED_PROTOTYPE_EXACT.join("|")})\\b|\\b(?:${BANNED_PROTOTYPE_PREFIXES.join("|")}))`
);

function walkFiles(dir, exts) {
  const out = [];
  for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
    if (ent.name === "node_modules" || ent.name === "target" || ent.name === "dist") continue;
    const full = path.join(dir, ent.name);
    if (ent.isDirectory()) {
      out.push(...walkFiles(full, exts));
    } else if (exts.some((ext) => ent.name.endsWith(ext))) {
      out.push(full);
    }
  }
  return out;
}

// 4. Inspect Rust combat files for prototype tokens & hardcoded Chinese operator names
const combatRsFiles = walkFiles(path.join(ROOT, "crates/solver/src/combat"), [".rs"]);
for (const file of combatRsFiles) {
  const rel = path.relative(ROOT, file);
  if (rel.endsWith("registry_gen.rs")) continue;
  const content = fs.readFileSync(file, "utf8");
  // Strip #[cfg(test)] tail if any
  const prodPart = content.split("#[cfg(test)]")[0];

  const m = bannedRegex.exec(prodPart);
  if (m) {
    fail(`${rel} still contains prototype codename token ${JSON.stringify(m[0])}`);
  }

  for (const zhName of zhNames) {
    if (prodPart.includes(`"${zhName}"`)) {
      fail(`${rel} contains hardcoded Chinese operator string literal "${zhName}"`);
    }
  }
}


// 4b. Inspect TypeScript production files for hardcoded Chinese operator string literals
const tsProdFiles = walkFiles(path.join(ROOT, "src"), [".ts", ".tsx"]).filter((f) => {
  const rel = path.relative(ROOT, f).replace(/\\/g, "/");
  return (
    rel !== "src/lib/operators.gen.ts" &&
    rel !== "src/components/EnemyAvatar.tsx" &&
    !rel.includes("/__tests__/")
  );
});
for (const file of tsProdFiles) {
  const rel = path.relative(ROOT, file);
  const content = fs.readFileSync(file, "utf8");
  for (const zhName of zhNames) {
    if (content.includes(`"${zhName}"`)) {
      fail(`${rel} contains hardcoded Chinese operator string literal "${zhName}"`);
    }
  }
}

// 5. Assert zero U+00B7 across src/, crates/, scripts/
const allCheckedFiles = [
  ...walkFiles(path.join(ROOT, "src"), [".ts", ".tsx", ".css", ".json"]),
  ...walkFiles(path.join(ROOT, "crates"), [".rs", ".toml"]),
  ...walkFiles(path.join(ROOT, "scripts"), [".py", ".mjs", ".js"]),
];

for (const file of allCheckedFiles) {
  const rel = path.relative(ROOT, file);
  const text = fs.readFileSync(file, "utf8");
  if (text.includes("\u00b7")) {
    fail(`${rel} contains forbidden middle-dot character (U+00B7)`);
  }
}

if (errors.length > 0) {
  console.error(`Operator consistency check FAILED (${errors.length} issue(s)):`);
  for (const e of errors) {
    console.error(`  - ${e}`);
  }
  process.exit(1);
}

console.log(
  `Operator consistency check PASSED: 36 operators, 36 canonical <slug>.rs kits, 4 clean catalogs, 0 prototype tokens, 0 U+00B7.`
);
