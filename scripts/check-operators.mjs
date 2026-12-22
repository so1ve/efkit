#!/usr/bin/env node
/**
 * Static consistency & canonical naming verifier for efkit:
 *   1. Asserts generated files (src/lib/domains/operators/operators.gen.ts, registry_gen.rs) match --check.
 *   2. Asserts all 36 playable operators and 87 weapons match across operator-identity,
 *      weapons-meta, ship-data, dijiang-solver, planner-catalog, essence-catalog,
 *      combat-solver, combat-ui, atlas-details, portrait PNGs, and Rust <slug>.rs modules.
 *   3. Asserts crates/solver/src/combat/operators/*.rs match exact 36 canonical slugs.
 *   4. Asserts zero hardcoded Chinese operator name literals in Rust/TS production code
 *      (outside generated registries and test modules).
 *   5. Asserts zero Chinese text heuristic matching (.includes/.contains) in Dijiang domain/tests.
 *   6. Asserts zero middle-dot characters (U+00B7) across src/, crates/, and scripts/.
 *   7. Asserts zero Chinese (CJK U+4E00..U+9FFF) string literals in crates/solver/src/ production code.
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

// 2. Load split catalogs and verify 36 operators + 87 weapons + portraits
const legacyCombatPath = path.join(ROOT, "src/lib/data/combat-catalog.json");
if (fs.existsSync(legacyCombatPath)) {
  fail("Legacy monolithic src/lib/data/combat-catalog.json still exists; it must be deleted.");
}

const identity = JSON.parse(fs.readFileSync(path.join(ROOT, "scripts/operator-identity.json"), "utf8"));
const weaponsMeta = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/weapons-meta.json"), "utf8"));
const ship = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/ship-data.json"), "utf8"));
const dijiangSolver = JSON.parse(fs.readFileSync(path.join(ROOT, "crates/solver/data/dijiang-solver.json"), "utf8"));
const planner = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/planner-catalog.json"), "utf8"));
const essence = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/essence-catalog.json"), "utf8"));
const combatSolver = JSON.parse(fs.readFileSync(path.join(ROOT, "crates/solver/data/combat-solver.json"), "utf8"));
const combatUi = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/combat-ui.json"), "utf8"));
const atlasDetails = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/atlas-details.json"), "utf8"));

const identityIds = new Set(identity.operators.map((op) => op.charId));
const shipIds = new Set(ship.operators.map((op) => op.charId));
const dijiangIds = new Set(dijiangSolver.operators.map((op) => op.id));
const plannerIds = new Set(Object.keys(planner.operators));
const combatSolverIds = new Set(Object.keys(combatSolver.operators));
const combatUiIds = new Set(Object.keys(combatUi.operators));
const atlasIds = new Set(Object.keys(atlasDetails.operators));
const wpnOpIds = new Set(Object.keys(weaponsMeta.operatorWeapons || {}));

if (identityIds.size !== 36) fail(`scripts/operator-identity.json has ${identityIds.size} operators (expected 36)`);
if (shipIds.size !== 36) fail(`ship-data.json has ${shipIds.size} operators (expected 36)`);
if (dijiangIds.size !== 35) fail(`dijiang-solver.json has ${dijiangIds.size} schedulable operators (expected 35)`);
if (plannerIds.size !== 36) fail(`planner-catalog.json has ${plannerIds.size} operators (expected 36)`);
if (combatSolverIds.size !== 36) fail(`combat-solver.json has ${combatSolverIds.size} operators (expected 36)`);
if (combatUiIds.size !== 36) fail(`combat-ui.json has ${combatUiIds.size} operators (expected 36)`);
if (atlasIds.size !== 36) fail(`atlas-details.json has ${atlasIds.size} operators (expected 36)`);
if (wpnOpIds.size !== 36) fail(`weapons-meta.json operatorWeapons has ${wpnOpIds.size} operators (expected 36)`);

const slugById = new Map();
const zhNames = new Set();

for (const ident of identity.operators) {
  const id = ident.charId;
  const cOp = combatSolver.operators[id];
  const uiOp = combatUi.operators[id];
  const aOp = atlasDetails.operators[id];
  const pOp = planner.operators[id];
  const sOp = ship.operators.find((o) => o.charId === id);
  if (!cOp) fail(`Missing ${id} in combat-solver.json`);
  if (!uiOp) fail(`Missing ${id} in combat-ui.json`);
  if (!aOp) fail(`Missing ${id} in atlas-details.json`);
  if (!pOp) fail(`Missing ${id} in planner-catalog.json`);
  if (!sOp) fail(`Missing ${id} in ship-data.json`);
  if (id !== "chr_9000_endmin" && !dijiangIds.has(id)) {
    fail(`Missing ${id} in dijiang-solver.json`);
  }
  if (!ident.slug || ident.slug !== cOp?.slug || ident.slug !== pOp?.slug || ident.slug !== sOp?.slug) {
    fail(
      `Slug mismatch for ${id}: identity=${ident.slug}, combat=${cOp?.slug}, planner=${pOp?.slug}, ship=${sOp?.slug}`
    );
  }
  const portraitRel = sOp?.portrait ? sOp.portrait.replace(/^\//, "") : "";
  if (!portraitRel || !fs.existsSync(path.join(ROOT, "src/lib/assets", portraitRel))) {
    fail(`Missing portrait asset for ${id}: ${sOp?.portrait}`);
  }
  slugById.set(id, ident.slug);
  if (cOp?.name) zhNames.add(cOp.name);
}

// Verify 87 weapons across all weapon-bearing catalogs
const metaWpnIds = new Set(Object.keys(weaponsMeta.weapons));
const plannerWpnIds = new Set(Object.keys(planner.weapons));
const solverWpnIds = new Set(Object.keys(combatSolver.weapons));
const uiWpnIds = new Set(Object.keys(combatUi.weapons));
const atlasWpnIds = new Set(Object.keys(atlasDetails.weapons));
const essenceWpnIds = new Set(Object.keys(essence.weapons));

if (metaWpnIds.size !== 87) fail(`weapons-meta.json has ${metaWpnIds.size} weapons (expected 87)`);
if (plannerWpnIds.size !== 87) fail(`planner-catalog.json has ${plannerWpnIds.size} weapons (expected 87)`);
if (solverWpnIds.size !== 87) fail(`combat-solver.json has ${solverWpnIds.size} weapons (expected 87)`);
if (uiWpnIds.size !== 87) fail(`combat-ui.json has ${uiWpnIds.size} weapons (expected 87)`);
if (atlasWpnIds.size !== 87) fail(`atlas-details.json has ${atlasWpnIds.size} weapons (expected 87)`);

for (const wid of metaWpnIds) {
  if (!plannerWpnIds.has(wid)) fail(`Missing weapon ${wid} in planner-catalog.json`);
  if (!solverWpnIds.has(wid)) fail(`Missing weapon ${wid} in combat-solver.json`);
  if (!uiWpnIds.has(wid)) fail(`Missing weapon ${wid} in combat-ui.json`);
  if (!atlasWpnIds.has(wid)) fail(`Missing weapon ${wid} in atlas-details.json`);
  const w = weaponsMeta.weapons[wid];
  for (const refId of [...(w.signatureFor || []), ...(w.recommendedFor || [])]) {
    if (!identityIds.has(refId)) {
      fail(`weapons-meta.json weapon ${wid} references non-canonical operator key ${JSON.stringify(refId)}`);
    }
  }
}
for (const wid of essenceWpnIds) {
  if (!metaWpnIds.has(wid)) {
    fail(`essence-catalog.json references unknown weapon ${wid}`);
  }
}

// 3. Check operators/*.rs match exact 36 slugs
const opsDir = path.join(ROOT, "crates/solver/src/combat/operators");
const expectedRsFiles = new Set([
  "mod.rs",
  "types.rs",
  "effects.rs",
  "builder.rs",
  "helpers.rs",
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

// 4. Inspect Rust combat files for hardcoded Chinese operator names
const combatRsFiles = walkFiles(path.join(ROOT, "crates/solver/src/combat"), [".rs"]);
for (const file of combatRsFiles) {
  const rel = path.relative(ROOT, file);
  if (rel.endsWith("registry_gen.rs")) continue;
  const content = fs.readFileSync(file, "utf8");
  const prodPart = content.split("#[cfg(test)]")[0];

  for (const zhName of zhNames) {
    if (prodPart.includes(`"${zhName}"`)) {
      fail(`${rel} contains hardcoded Chinese operator string literal "${zhName}"`);
    }
  }
}

// 4b. Inspect TypeScript production files for hardcoded Chinese operator string literals
const tsProdFiles = walkFiles(path.join(ROOT, "src"), [".ts", ".svelte"]).filter((f) => {
  const rel = path.relative(ROOT, f).replace(/\\/g, "/");
  return (
    rel !== "src/lib/domains/operators/operators.gen.ts" &&
    rel !== "src/lib/components/game/enemy-avatar.ts" &&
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

// 5. Assert zero Chinese substring matching in Dijiang catalog/tests
const dijiangTsFiles = walkFiles(path.join(ROOT, "src/lib/domains/dijiang"), [".ts"]);
const zhIncludesRe = /\.includes\(\s*["'][^"']*[\u4e00-\u9fff]/;
for (const file of dijiangTsFiles) {
  const rel = path.relative(ROOT, file);
  const text = fs.readFileSync(file, "utf8");
  if (zhIncludesRe.test(text)) {
    fail(`${rel} uses forbidden Chinese .includes(...) text matching instead of structured effect fields`);
  }
}
const dijiangTestPath = path.join(ROOT, "crates/solver/tests/dijiang.rs");
const zhContainsRe = /\.contains\(\s*"[^"]*[\u4e00-\u9fff]/;
if (fs.existsSync(dijiangTestPath) && zhContainsRe.test(fs.readFileSync(dijiangTestPath, "utf8"))) {
  fail("crates/solver/tests/dijiang.rs uses forbidden Chinese .contains(...) text matching");
}

// 6. Assert zero U+00B7 across src/, crates/, scripts/
const allCheckedFiles = [
  ...walkFiles(path.join(ROOT, "src"), [".ts", ".svelte", ".css", ".json"]),
  ...walkFiles(path.join(ROOT, "crates"), [".rs", ".toml", ".json"]),
  ...walkFiles(path.join(ROOT, "scripts"), [".py", ".mjs", ".js", ".json"]),
];

for (const file of allCheckedFiles) {
  const rel = path.relative(ROOT, file);
  const text = fs.readFileSync(file, "utf8");
  if (text.includes("\u00b7")) {
    fail(`${rel} contains forbidden middle-dot character (U+00B7)`);
  }
}

// 7. Permanent 0-Chinese Rust production guard across crates/solver/src/
const CJK_RE = /[\u4e00-\u9fff]/;

function findRustProdCjkStrings(source) {
  const prod = source.split("#[cfg(test)]")[0];
  const hits = [];
  const len = prod.length;
  let i = 0;
  let line = 1;

  while (i < len) {
    const ch = prod[i];
    if (ch === "\n") {
      line += 1;
      i += 1;
      continue;
    }
    // Line comment
    if (ch === "/" && prod[i + 1] === "/") {
      i += 2;
      while (i < len && prod[i] !== "\n") i += 1;
      continue;
    }
    // Nested block comment
    if (ch === "/" && prod[i + 1] === "*") {
      let depth = 1;
      i += 2;
      while (i < len && depth > 0) {
        if (prod[i] === "\n") {
          line += 1;
          i += 1;
        } else if (prod[i] === "/" && prod[i + 1] === "*") {
          depth += 1;
          i += 2;
        } else if (prod[i] === "*" && prod[i + 1] === "/") {
          depth -= 1;
          i += 2;
        } else {
          i += 1;
        }
      }
      continue;
    }
    // Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
    const prev = i > 0 ? prod[i - 1] : "";
    const isRawPrefix =
      !/[A-Za-z0-9_]/.test(prev) &&
      (ch === "r" || ((ch === "b" || ch === "c") && prod[i + 1] === "r"));
    if (isRawPrefix) {
      let j = ch === "r" ? i + 1 : i + 2;
      let hashes = 0;
      while (j < len && prod[j] === "#") {
        hashes += 1;
        j += 1;
      }
      if (prod[j] === '"') {
        const startLine = line;
        const startIdx = j + 1;
        j += 1;
        while (j < len) {
          if (prod[j] === "\n") {
            line += 1;
            j += 1;
            continue;
          }
          if (prod[j] === '"') {
            let h = 0;
            while (h < hashes && prod[j + 1 + h] === "#") h += 1;
            if (h === hashes) {
              const literal = prod.slice(startIdx, j);
              if (CJK_RE.test(literal)) {
                hits.push({ line: startLine, literal });
              }
              i = j + 1 + hashes;
              j = -1;
              break;
            }
          }
          j += 1;
        }
        if (j === -1) continue;
        i = len;
        continue;
      }
    }
    // Char literal (avoid misinterpreting '"' or '\"' as string start)
    if (ch === "'") {
      if (prod[i + 1] === "\\") {
        i += 2;
        if (i < len && prod[i] !== "\n") i += 1;
        while (i < len && prod[i] !== "'" && prod[i] !== "\n") i += 1;
        if (i < len && prod[i] === "'") i += 1;
        continue;
      }
      if (i + 2 < len && prod[i + 2] === "'" && prod[i + 1] !== "\n") {
        if (CJK_RE.test(prod[i + 1])) {
          hits.push({ line, literal: prod[i + 1] });
        }
        i += 3;
        continue;
      }
      i += 1;
      continue;
    }
    // Regular string literal "..."
    if (ch === '"') {
      const startLine = line;
      const startIdx = i + 1;
      i += 1;
      while (i < len) {
        if (prod[i] === "\\") {
          if (prod[i + 1] === "\n") line += 1;
          i += 2;
          continue;
        }
        if (prod[i] === "\n") {
          line += 1;
          i += 1;
          continue;
        }
        if (prod[i] === '"') {
          const literal = prod.slice(startIdx, i);
          if (CJK_RE.test(literal)) {
            hits.push({ line: startLine, literal });
          }
          i += 1;
          break;
        }
        i += 1;
      }
      continue;
    }
    i += 1;
  }
  return hits;
}

const allSolverRsFiles = walkFiles(path.join(ROOT, "crates/solver/src"), [".rs"]);
for (const file of allSolverRsFiles) {
  const rel = path.relative(ROOT, file);
  const content = fs.readFileSync(file, "utf8");
  for (const hit of findRustProdCjkStrings(content)) {
    const snippet = hit.literal.length > 40 ? `${hit.literal.slice(0, 40)}...` : hit.literal;
    fail(`${rel}:${hit.line} contains forbidden Chinese string literal in Rust production code: ${JSON.stringify(snippet)}`);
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
  `Operator consistency check PASSED: 36 operators, 35 dijiang ops, 87 weapons (${essenceWpnIds.size} essence), 36 canonical <slug>.rs kits, 0 U+00B7, 0 Rust prod CJK strings.`
);
