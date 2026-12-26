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
 *   8. Keeps operator and gear implementations out of the engine and shared combat layers.
 *   9. Asserts every Rust combat buff key, hit key, and stance-block key exists in src/lib/i18n/combat-keys.ts.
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

// 4. Rust names are checked with production literals in the shared scan below.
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

// Keep line offsets intact for diagnostics. A test marker in a comment or
// string must not hide the production code that follows it.
function scanRustProduction(source) {
  const literals = [];
  const chunks = [];
  let start = 0;
  // Match the start of each comment, raw string, quoted string or character.
  // A lifetime has no closing apostrophe and remains part of the code.
  const token = /\/\/[^\n]*|\/\*|\b[bc]?r(#*)"|"(?:\\[\s\S]|[^"\\])*"|'(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|.)|[^'\\\n])'/gu;
  for (let match; (match = token.exec(source)); ) {
    const [text, hashes] = match;
    const index = match.index;
    let literal;
    if (text === "/*") {
      const delimiter = /\/\*|\*\//g;
      delimiter.lastIndex = token.lastIndex;
      let depth = 1;
      while (depth > 0) {
        const next = delimiter.exec(source);
        if (!next) {
          delimiter.lastIndex = source.length;
          break;
        }
        depth += next[0] === "/*" ? 1 : -1;
      }
      token.lastIndex = delimiter.lastIndex;
    } else if (hashes !== undefined) {
      const end = '"' + hashes;
      const close = source.indexOf(end, token.lastIndex);
      literal = source.slice(token.lastIndex, close < 0 ? source.length : close);
      token.lastIndex = close < 0 ? source.length : close + end.length;
    } else if (!text.startsWith("//")) {
      literal = text.slice(1, -1);
    }
    if (literal !== undefined) literals.push({ index, literal });
    chunks.push(source.slice(start, index), source.slice(index, token.lastIndex).replace(/[^\n]/g, " "));
    start = token.lastIndex;
  }
  chunks.push(source.slice(start));
  const rawWithoutTests = source.split(/#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]/, 1)[0];
  const code = chunks.join("").slice(0, rawWithoutTests.length);
  return { code, rawProd: rawWithoutTests, literals: literals.filter(({ index }) => index < code.length) };
}

function parseTsObjectKeys(tsSource, constName) {
  const re = new RegExp(`(?:export\\s+)?const\\s+${constName}\\s*:[^=]+=\\s*\\{([\\s\\S]*?)\\n\\};`);
  const match = re.exec(tsSource);
  if (!match) {
    fail(`Could not locate ${constName} in src/lib/i18n/combat-keys.ts`);
    return new Set();
  }
  const keys = new Set();
  for (const m of match[1].matchAll(/^\s*(?:"([^"]+)"|([a-zA-Z0-9_]+))\s*:/gm)) {
    keys.add(m[1] || m[2]);
  }
  return keys;
}

const combatKeysSource = fs.readFileSync(path.join(ROOT, "src/lib/i18n/combat-keys.ts"), "utf8");
const i18nBuffKeys = parseTsObjectKeys(combatKeysSource, "BUFF_KEY_LABELS");
const i18nHitKeys = parseTsObjectKeys(combatKeysSource, "HIT_KEY_SPECS");
const i18nAlreadyInStanceKeys = parseTsObjectKeys(combatKeysSource, "ALREADY_IN_STANCE_LABELS");
const i18nNeedsPriorStateKeys = parseTsObjectKeys(combatKeysSource, "NEEDS_PRIOR_STATE_LABELS");
const i18nBadgeKeys = parseTsObjectKeys(combatKeysSource, "BADGE_KEY_LABELS");
const i18nFollowUpWindowKeys = parseTsObjectKeys(combatKeysSource, "FOLLOWUP_WINDOW_LABELS");
const i18nFieldKeys = parseTsObjectKeys(combatKeysSource, "FIELD_KEY_LABELS");

// Every ALREADY_IN_STANCE_LABELS & NEEDS_PRIOR_STATE_LABELS key can flow into formatBadgeLabel via StanceLockout fallbacks.
for (const k of i18nAlreadyInStanceKeys) {
  if (!i18nBadgeKeys.has(k)) {
    fail(`src/lib/i18n/combat-keys.ts: ALREADY_IN_STANCE_LABELS key "${k}" must also exist in BADGE_KEY_LABELS`);
  }
}
for (const k of i18nNeedsPriorStateKeys) {
  if (!i18nBadgeKeys.has(k)) {
    fail(`src/lib/i18n/combat-keys.ts: NEEDS_PRIOR_STATE_LABELS key "${k}" must also exist in BADGE_KEY_LABELS`);
  }
}
if (!i18nBadgeKeys.has("stance")) {
  fail('src/lib/i18n/combat-keys.ts: StanceSwitchCooldown fallback key "stance" must exist in BADGE_KEY_LABELS');
}

function splitBalancedCallArgs(src, openParenIdx) {
  const args = [];
  let depth = 0;
  let curStart = openParenIdx + 1;
  let inStr = false;
  for (let i = openParenIdx + 1; i < src.length; i += 1) {
    const ch = src[i];
    if (inStr) {
      if (ch === "\\") {
        i += 1;
        continue;
      }
      if (ch === '"') inStr = false;
      continue;
    }
    if (ch === '"') {
      inStr = true;
    } else if (ch === "(" || ch === "[" || ch === "{") {
      depth += 1;
    } else if (ch === ")" || ch === "]" || ch === "}") {
      if (depth === 0 && ch === ")") {
        args.push(src.slice(curStart, i).trim());
        return args;
      }
      depth -= 1;
    } else if (ch === "," && depth === 0) {
      args.push(src.slice(curStart, i).trim());
      curStart = i + 1;
    }
  }
  return args;
}

function resolveArgStringLiterals(argExpr, rawNoComments, callIndex) {
  const direct = [...argExpr.matchAll(/"([a-z0-9_]+)"/g)].map((m) => m[1]);
  if (direct.length > 0 || !/^[a-z_][a-z0-9_]*$/.test(argExpr)) {
    return direct;
  }
  const varName = argExpr;
  const prefix = rawNoComments.slice(Math.max(0, callIndex - 1400), callIndex);
  const resolved = [];
  const bindRe = new RegExp(
    `(?:let\\s+(?:mut\\s+)?(?:\\([^)]*\\b${varName}\\b[^)]*\\)|${varName})\\s*=\\s*([\\s\\S]*?);|for\\s+(?:\\([^)]*\\b${varName}\\b[^)]*\\)|${varName})\\s+in\\s+(\\[[\\s\\S]*?\\])\\s*\\{)`,
    "g",
  );
  for (const m of prefix.matchAll(bindRe)) {
    const rhs = m[1] || m[2] || "";
    for (const lit of rhs.matchAll(/"([a-z][a-z0-9_]+)"/g)) {
      resolved.push(lit[1]);
    }
  }
  return resolved;
}

function checkCombatI18nKeys(rel, rawProd, report) {
  if (!rel.includes("/combat/") || rel.endsWith("registry_gen.rs")) return;
  const cleaned = rawProd.replace(/\/\/[^\n]*/g, (m) => " ".repeat(m.length));

  // 1. Buff keys: BuffRequest::*(key, ...) + weapon_kits local helpers + buff_key fields
  for (const m of cleaned.matchAll(/\bBuffRequest::(?!with_)\w+\s*\(/g)) {
    const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
    if (args.length >= 1) {
      for (const k of resolveArgStringLiterals(args[0], cleaned, m.index)) {
        if (!i18nBuffKeys.has(k)) {
          report(m.index, `missing BUFF_KEY_LABELS translation in combat-keys.ts for "${k}"`);
        }
      }
    }
  }
  if (rel.endsWith("/weapon_kits.rs")) {
    for (const m of cleaned.matchAll(/\b(?:shared|buff|damage|attack)\s*\(/g)) {
      const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
      if (args.length >= 1) {
        for (const k of resolveArgStringLiterals(args[0], cleaned, m.index)) {
          if (!i18nBuffKeys.has(k)) {
            report(m.index, `missing BUFF_KEY_LABELS translation in combat-keys.ts for "${k}"`);
          }
        }
      }
    }
  }

  // 2. Hit keys: HitOrder::new(elem, mult, kind, hit_key, poise) + hit_key / expiry_hit_key fields
  for (const m of cleaned.matchAll(/\bHitOrder::new\s*\(/g)) {
    const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
    if (args.length >= 4) {
      for (const k of resolveArgStringLiterals(args[3], cleaned, m.index)) {
        if (!i18nHitKeys.has(k)) {
          report(m.index, `missing HIT_KEY_SPECS translation in combat-keys.ts for "${k}"`);
        }
      }
    }
  }
  for (const m of cleaned.matchAll(/\b(?:expiry_hit_key|hit_key)\s*:\s*([^,\n}]+)/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nHitKeys.has(lit[1])) {
        report(m.index, `missing HIT_KEY_SPECS translation in combat-keys.ts for "${lit[1]}"`);
      }
    }
  }

  // 3. Stance-block keys: AlreadyInStance { key }, blocks_ground_footwork, NeedsPriorState { key }
  for (const m of cleaned.matchAll(/\bAlreadyInStance\s*\{\s*key\s*:\s*([^}]+)\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nAlreadyInStanceKeys.has(lit[1])) {
        report(m.index, `missing ALREADY_IN_STANCE_LABELS translation in combat-keys.ts for "${lit[1]}"`);
      }
    }
  }
  for (const m of cleaned.matchAll(/\bfn\s+blocks_ground_footwork[\s\S]*?\{([\s\S]*?)\n\s*\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nAlreadyInStanceKeys.has(lit[1])) {
        report(m.index, `missing ALREADY_IN_STANCE_LABELS translation in combat-keys.ts for "${lit[1]}"`);
      }
    }
  }
  for (const m of cleaned.matchAll(/\bNeedsPriorState\s*\{\s*key\s*:\s*([^}]+)\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nNeedsPriorStateKeys.has(lit[1])) {
        report(m.index, `missing NEEDS_PRIOR_STATE_LABELS translation in combat-keys.ts for "${lit[1]}"`);
      }
      if (!i18nBadgeKeys.has(lit[1])) {
        report(m.index, `missing BADGE_KEY_LABELS translation in combat-keys.ts for "${lit[1]}"`);
      }
    }
  }

  // 4. Badge, stance-window, field, followup_window, and DerivedFollowUp form_id keys
  for (const m of cleaned.matchAll(/\b(?:badge_key|stance_key)\s*:\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS translation in combat-keys.ts for "${m[1]}"`);
    }
  }
  for (const m of cleaned.matchAll(/\b(?:opens_aerial_volley|opens_final_strike_window)\s*=\s*Some\(\s*\(\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS translation in combat-keys.ts for "${m[1]}"`);
    }
  }
  const slotWindowKeys = new Set(["battle", "combo", "ult", "ultimate"]);
  for (const m of cleaned.matchAll(/\bfollowup_window\s*[=:]\s*[\s\S]{0,60}?"([a-z0-9_]+)"/g)) {
    if (!slotWindowKeys.has(m[1]) && !i18nFollowUpWindowKeys.has(m[1]) && !i18nBadgeKeys.has(m[1])) {
      report(m.index, `missing FOLLOWUP_WINDOW_LABELS / BADGE_KEY_LABELS translation in combat-keys.ts for "${m[1]}"`);
    }
  }
  for (const m of cleaned.matchAll(/\bMoveDescriptor::(?:battle|combo|ultimate)\s*\(\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1]) && !i18nFollowUpWindowKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS / FOLLOWUP_WINDOW_LABELS translation in combat-keys.ts for form_id "${m[1]}"`);
    }
  }
  for (const m of cleaned.matchAll(/\bform_id\s*[=:]\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1]) && !i18nFollowUpWindowKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS / FOLLOWUP_WINDOW_LABELS translation in combat-keys.ts for form_id "${m[1]}"`);
    }
  }
  for (const m of cleaned.matchAll(/\b(?:field_key\s*:\s*|NeedsField\s*\{\s*key\s*:\s*)"([a-z0-9_]+)"/g)) {
    if (!i18nFieldKeys.has(m[1])) {
      report(m.index, `missing FIELD_KEY_LABELS translation in combat-keys.ts for "${m[1]}"`);
    }
  }
}

// 8. Core architecture isolation. Operator identities come from the same
// catalog as codegen. Lowercase associated functions remain usable on gear.
const slugs = [...slugById.values()];
const operatorKey = new RegExp("^(" + slugs.join("|") + ")(?:_|$)");
const kitNames = slugs.map((slug) => slug.split("_").map((word) => word[0].toUpperCase() + word.slice(1)).join(""));
const operatorName = new RegExp(
  "\\b(?:(?:" + slugs.join("|") + ")(?:_\\w+|(?=\\s*::))|(?:" + kitNames.join("|") + ")(?:[A-Z]\\w*|\\b))",
  "g"
);
const privateMechanic = /\b(?:GravityField|GravityVuln|gravity_\w+|originium_crystal|(?:plunge_)?water_field|ApplyCorruptingInfliction|ApplySecondaryAnomaly|ConsumeSecondaryCorruption|ConsumeArtsInflictionStacks|GainTimedLink|EndSlow|SelfShield|CrushDamage|target_has_\w+_vuln)\b/g;
const kitTypes = ["OperatorId", "LocalStateEnum", "LocalCueEnum", "CompiledKitEnum"];
const gearTypes = ["Weapon", "CompiledWeaponPassive", "SuitProcKind", "WeaponLocalState", "SuitLocalState"];

function checkCombatLayers(file, code, literals, report) {
  const engine = file.startsWith("engine/");
  const shared = /^operators\/(?:types|effects|helpers|builder)\.rs$/.test(file);
  const search = /^(?:plan|build)\//.test(file);
  if (!engine && !shared && !search) return;

  for (const { index, literal } of literals) {
    if (operatorKey.test(literal) || identityIds.has(literal) ||
        (!search && literal.match(privateMechanic))) {
      report(index, "operator-specific literal " + JSON.stringify(literal));
    }
  }
  if (!search) {
    for (const match of code.matchAll(operatorName)) {
      report(match.index, "operator-specific identifier " + match[0]);
    }
    for (const match of code.matchAll(privateMechanic)) {
      report(match.index, "operator-specific mechanic " + match[0]);
    }
  }
  const names = engine ? [...kitTypes, ...gearTypes] : kitTypes;
  const types = new Map(names.map((name) => [name, name]));
  for (const [, name, alias] of code.matchAll(/\b(\w+)\s+as\s+(\w+)/g)) {
    if (types.has(name)) types.set(alias, types.get(name));
  }
  for (const match of code.matchAll(/\b(\w+)\s*::\s*(?=(\w+|\*|\{))/g)) {
    const [, name, variant] = match;
    const type = types.get(name);
    if (!type) continue;
    if (type === "LocalStateEnum" && variant === "Empty") continue;
    if (type === "OperatorId" ? variant === "from_id_or_alias" : /^[a-z_]/.test(variant)) continue;
    report(match.index, "forbidden combat reference " + name + "::" + variant);
  }
}

// 4, 7 and 8 share a single production-code scan.
const solverSrc = path.join(ROOT, "crates/solver/src");
for (const file of walkFiles(solverSrc, [".rs"])) {
  const rel = path.relative(ROOT, file).replace(/\\/g, "/");
  if (/(?:^|\/)(?:tests(?:\.rs)?|gear_tests[^/]*)(?:\/|$)/.test(rel)) continue;
  const { code, rawProd, literals } = scanRustProduction(fs.readFileSync(file, "utf8"));
  function report(index, issue) {
    const line = code.slice(0, index).split("\n").length;
    fail(rel + ":" + line + ": " + issue);
  }
  for (const { index, literal } of literals) {
    if (/[\u4e00-\u9fff]/.test(literal)) {
      report(index, "forbidden Chinese string literal in Rust production code " + JSON.stringify(literal.slice(0, 40)));
    }
    if (rel.includes("/combat/") && !rel.endsWith("registry_gen.rs") && zhNames.has(literal)) {
      report(index, "hardcoded Chinese operator name " + JSON.stringify(literal));
    }
  }
  checkCombatLayers(path.relative(path.dirname(opsDir), file).replace(/\\/g, "/"), code, literals, report);
  checkCombatI18nKeys(rel, rawProd, report);
}

if (errors.length > 0) {
  console.error(`Operator consistency check FAILED (${errors.length} issue(s)):`);
  for (const e of errors) {
    console.error(`  - ${e}`);
  }
  process.exit(1);
}

console.log(
  `Operator consistency check PASSED: 36 operators, 35 dijiang ops, 87 weapons (${essenceWpnIds.size} essence), 36 canonical <slug>.rs kits, 0 U+00B7, 0 Rust prod CJK strings. Check #8 core architecture isolation & Check #9 combat-keys i18n coverage PASSED.`
);
