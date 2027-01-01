#!/usr/bin/env node
/**
 * Static consistency & canonical naming verifier for efkit:
 *   1. Asserts generated files (operators.gen.ts, crates/operators/src/id_gen.rs,
 *      crates/combat-solver/src/operators/registry_gen.rs) match --check.
 *   2. Asserts all playable operators and live weapons match across operator-identity,
 *      weapons-meta, ship-data, dijiang-solver, planner-catalog, essence-catalog,
 *      combat-solver, combat-ui, atlas-details, portrait PNGs, and Rust <slug>.rs modules.
 *   3. Asserts crates/combat-solver/src/operators/*.rs match canonical operator slugs.
 *   4. Asserts zero hardcoded Chinese operator name literals in Rust/TS production code
 *      (outside generated registries and test modules).
 *   5. Asserts zero Chinese text heuristic matching (.includes/.contains) in Dijiang domain/tests.
 *   6. Asserts zero middle-dot characters (U+00B7) across src/, crates/, and scripts/.
 *   7. Asserts zero Chinese (CJK U+4E00..U+9FFF) string literals in Rust production code
 *      across crates/operators, crates/dijiang-solver, and crates/combat-solver.
 *   8. Keeps operator and gear implementations out of the engine and shared combat layers.
 *   9. Asserts every Rust combat action, buff, hit, badge, field, and stance-block key exists
 *      in src/lib/i18n/combat-{action,buff,hit}-keys.ts.
 *  10. Forbids removed legacy wire names anywhere in production code, keeps SimMove compact, and keeps FormId static (< 16).
 */
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const { values } = parseArgs({
  options: {
    "data-only": { type: "boolean", default: false },
  },
  strict: true,
});
const dataOnly = values["data-only"];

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

// 2. Load split catalogs and verify operator/weapon set equality + portraits
const identity = JSON.parse(fs.readFileSync(path.join(ROOT, "scripts/operator-identity.json"), "utf8"));
const weaponsMeta = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/weapons-meta.json"), "utf8"));
const ship = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/ship-data.json"), "utf8"));
const dijiangSolver = JSON.parse(
  fs.readFileSync(path.join(ROOT, "crates/dijiang-solver/data/dijiang-solver.json"), "utf8"),
);
const planner = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/planner-catalog.json"), "utf8"));
const essence = JSON.parse(fs.readFileSync(path.join(ROOT, "src/lib/data/essence-catalog.json"), "utf8"));
const combatSolver = JSON.parse(fs.readFileSync(path.join(ROOT, "crates/combat-solver/data/combat-solver.json"), "utf8"));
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

function assertExactIdSet(label, actual, expected) {
  const missing = [...expected].filter((id) => !actual.has(id));
  const extra = [...actual].filter((id) => !expected.has(id));
  if (missing.length > 0) {
    fail(`${label} missing ${missing.length} ID(s): ${missing.slice(0, 5).join(", ")}`);
  }
  if (extra.length > 0) {
    fail(`${label} has ${extra.length} unexpected ID(s): ${extra.slice(0, 5).join(", ")}`);
  }
}

if (identityIds.size === 0) fail("scripts/operator-identity.json has 0 operators");
assertExactIdSet("ship-data.json", shipIds, identityIds);
assertExactIdSet("planner-catalog.json", plannerIds, identityIds);
assertExactIdSet("combat-solver.json", combatSolverIds, identityIds);
assertExactIdSet("combat-ui.json", combatUiIds, identityIds);
assertExactIdSet("atlas-details.json", atlasIds, identityIds);
assertExactIdSet("weapons-meta.json operatorWeapons", wpnOpIds, identityIds);

const expectedDijiangIds = new Set([...identityIds].filter((id) => id !== "chr_9000_endmin"));
assertExactIdSet("dijiang-solver.json", dijiangIds, expectedDijiangIds);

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
      `Slug mismatch for ${id}: identity=${ident.slug}, combat=${cOp?.slug}, planner=${pOp?.slug}, ship=${sOp?.slug}`,
    );
  }
  const portraitRel = sOp?.portrait ? sOp.portrait.replace(/^\//, "") : "";
  if (!portraitRel || !fs.existsSync(path.join(ROOT, "src/lib/assets", portraitRel))) {
    fail(`Missing portrait asset for ${id}: ${sOp?.portrait}`);
  }
  slugById.set(id, ident.slug);
  if (cOp?.name) zhNames.add(cOp.name);
}

// Verify weapons match across all weapon-bearing catalogs
const metaWpnIds = new Set(Object.keys(weaponsMeta.weapons));
const plannerWpnIds = new Set(Object.keys(planner.weapons));
const solverWpnIds = new Set(Object.keys(combatSolver.weapons));
const uiWpnIds = new Set(Object.keys(combatUi.weapons));
const atlasWpnIds = new Set(Object.keys(atlasDetails.weapons));
const essenceWpnIds = new Set(Object.keys(essence.weapons));

if (metaWpnIds.size === 0) fail("weapons-meta.json has 0 weapons");
assertExactIdSet("planner-catalog.json weapons", plannerWpnIds, metaWpnIds);
assertExactIdSet("combat-solver.json weapons", solverWpnIds, metaWpnIds);
assertExactIdSet("combat-ui.json weapons", uiWpnIds, metaWpnIds);
assertExactIdSet("atlas-details.json weapons", atlasWpnIds, metaWpnIds);

const VALID_WEAPON_OBTAIN_SOURCES = new Set([
  "limited_signature",
  "standard_signature",
  "battle_pass",
  "standard",
  "activity",
  "explore",
]);

for (const wid of metaWpnIds) {
  if (!plannerWpnIds.has(wid)) fail(`Missing weapon ${wid} in planner-catalog.json`);
  if (!solverWpnIds.has(wid)) fail(`Missing weapon ${wid} in combat-solver.json`);
  if (!uiWpnIds.has(wid)) fail(`Missing weapon ${wid} in combat-ui.json`);
  if (!atlasWpnIds.has(wid)) fail(`Missing weapon ${wid} in atlas-details.json`);
  const w = weaponsMeta.weapons[wid];
  if (!VALID_WEAPON_OBTAIN_SOURCES.has(w.obtainSource)) {
    fail(`weapons-meta.json weapon ${wid} has invalid obtainSource ${JSON.stringify(w.obtainSource)}`);
  }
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

// Verify combat-ui.json stays slim (excludes solver-only tables)
if ("battleConst" in combatUi) fail("combat-ui.json must not contain battleConst");
for (const [cid, op] of Object.entries(combatUi.operators)) {
  if ("baseCurves" in op) fail(`combat-ui.json operator ${cid} must not contain baseCurves`);
  if ("potentials" in op) fail(`combat-ui.json operator ${cid} must not contain potentials`);
  if ("talents" in op) fail(`combat-ui.json operator ${cid} must not contain talents`);
  for (const [skName, sk] of Object.entries(op.skills || {})) {
    if ("subSkills" in sk) fail(`combat-ui.json ${cid}.${skName} must not contain subSkills`);
  }
}
for (const [wid, w] of Object.entries(combatUi.weapons)) {
  if ("baseAtk" in w) fail(`combat-ui.json weapon ${wid} must not contain baseAtk`);
}
for (const [sid, s] of Object.entries(combatUi.suits || {})) {
  if ("bb" in s) fail(`combat-ui.json suit ${sid} must not contain bb`);
}
for (const en of combatUi.enemies || []) {
  if ("hpByLevel" in en) fail(`combat-ui.json enemy ${en.id} must not contain hpByLevel`);
}

// Verify foresight entries remain disjoint from live catalogs and have valid assets/refs
const fsPlannerOps = planner.foresight?.operators || {};
const fsPlannerWpns = planner.foresight?.weapons || {};
const fsEssenceWpns = essence.foresightWeapons || {};

for (const [cid, fop] of Object.entries(fsPlannerOps)) {
  if (identityIds.has(cid)) {
    fail(`planner-catalog.json foresight operator ${cid} overlaps live operator`);
  }
  const portraitRel = fop?.portrait ? fop.portrait.replace(/^\//, "") : "";
  if (!portraitRel || !fs.existsSync(path.join(ROOT, "src/lib/assets", portraitRel))) {
    fail(`Missing foresight portrait asset for ${cid}: ${fop?.portrait}`);
  }
  for (const st of Object.values(fop?.stages || {})) {
    for (const [iid] of st?.items || []) {
      if (!Object.hasOwn(planner.items, iid)) {
        fail(`Foresight operator ${cid} references unknown planner item ${iid}`);
      }
    }
  }
}

for (const [wid, fwpn] of Object.entries(fsPlannerWpns)) {
  if (metaWpnIds.has(wid)) {
    fail(`planner-catalog.json foresight weapon ${wid} overlaps live weapon`);
  }
  const iconRel = fwpn?.icon ? fwpn.icon.replace(/^\//, "") : "";
  if (!iconRel || !fs.existsSync(path.join(ROOT, "src/lib/assets", iconRel))) {
    fail(`Missing foresight weapon icon asset for ${wid}: ${fwpn?.icon}`);
  }
  for (const st of Object.values(fwpn?.stages || {})) {
    for (const [iid] of st?.items || []) {
      if (!Object.hasOwn(planner.items, iid)) {
        fail(`Foresight weapon ${wid} references unknown planner item ${iid}`);
      }
    }
  }
}

for (const [wid, few] of Object.entries(fsEssenceWpns)) {
  if (metaWpnIds.has(wid)) {
    fail(`essence-catalog.json foresight weapon ${wid} overlaps live weapon`);
  }
  const iconRel = few?.icon ? few.icon.replace(/^\//, "") : "";
  if (!iconRel || !fs.existsSync(path.join(ROOT, "src/lib/assets", iconRel))) {
    fail(`Missing foresight essence weapon icon asset for ${wid}: ${few?.icon}`);
  }
  for (const tid of few?.terms || []) {
    if (!Object.hasOwn(essence.terms, tid)) {
      fail(`Foresight essence weapon ${wid} references unknown term ${tid}`);
    }
  }
  if (few?.farmable && (few.terms || []).length !== 3) {
    fail(`Farmable foresight essence weapon ${wid} must have 3 resolved terms`);
  }
  if (few?.farmable && (few.terms || []).some((tid) => essence.terms[tid]?.unreleased)) {
    fail(`Farmable foresight essence weapon ${wid} must not reference unreleased terms`);
  }
}

if (dataOnly) {
  const dataFiles = [
    "src/lib/data/ship-data.json",
    "crates/dijiang-solver/data/dijiang-solver.json",
    "src/lib/data/weapons-meta.json",
    "src/lib/data/planner-catalog.json",
    "src/lib/data/essence-catalog.json",
    "crates/combat-solver/data/combat-solver.json",
    "src/lib/data/combat-ui.json",
    "src/lib/data/atlas-details.json",
  ];
  for (const rel of dataFiles) {
    if (fs.readFileSync(path.join(ROOT, rel), "utf8").includes("\u00b7")) {
      fail(`${rel} contains forbidden middle-dot character (U+00B7)`);
    }
  }
  if (errors.length > 0) {
    console.error(`Data consistency check FAILED (${errors.length} issue(s)):`);
    for (const e of errors) console.error(`  - ${e}`);
    process.exit(1);
  }
  console.log(
    `Data consistency check PASSED: ${identityIds.size} operators (+${Object.keys(fsPlannerOps).length} foresight), ${dijiangIds.size} dijiang ops, ${metaWpnIds.size} weapons (${essenceWpnIds.size} essence, +${Object.keys(fsEssenceWpns).length} foresight), 0 U+00B7.`,
  );
  process.exit(0);
}

// 3. Check kits/operators/*.rs match canonical operator slugs
const opsDir = path.join(ROOT, "crates/combat-solver/src/kits/operators");
const expectedRsFiles = new Set([
  "mod.rs",
  "helpers.rs",
  ...[...slugById.values()].map((s) => `${s}.rs`),
]);

for (const entry of fs.readdirSync(opsDir)) {
  if (!entry.endsWith(".rs")) continue;
  if (!expectedRsFiles.has(entry)) {
    fail(`Unexpected Rust operator kit file crates/combat-solver/src/kits/operators/${entry}`);
  }
}
for (const expected of expectedRsFiles) {
  if (!fs.existsSync(path.join(opsDir, expected))) {
    fail(`Missing expected Rust operator kit file crates/combat-solver/src/kits/operators/${expected}`);
  }
}
if (!fs.existsSync(path.join(ROOT, "crates/combat-solver/src/kits/registry_gen.rs"))) {
  fail("Missing generated crates/combat-solver/src/kits/registry_gen.rs");
}
for (const legacyPath of [
  "crates/combat-solver/src/operators",
  "crates/combat-solver/src/equipment",
  "crates/combat-solver/src/plan",
  "crates/combat-solver/src/build/roles.rs",
  "src/lib/domains/combat/box-builder.ts",
  "src/lib/domains/combat/probe-batch.ts",
  "src/lib/domains/combat/slot0-advice.ts",
  "src/lib/stores/combat-slot0-probe.svelte.ts",
  "src/lib/domains/combat/forms.ts",
]) {
  if (fs.existsSync(path.join(ROOT, legacyPath))) {
    fail(`Legacy file/directory must be deleted: ${legacyPath}`);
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
const dijiangTestPath = path.join(ROOT, "crates/dijiang-solver/tests/dijiang_solver.rs");
const zhContainsRe = /\.contains\(\s*"[^"]*[\u4e00-\u9fff]/;
if (fs.existsSync(dijiangTestPath) && zhContainsRe.test(fs.readFileSync(dijiangTestPath, "utf8"))) {
  fail("crates/dijiang-solver/tests/dijiang_solver.rs uses forbidden Chinese .contains(...) text matching");
}

// 6. Assert zero U+00B7 across src/, crates/, scripts/, and Check #10a forbidding removed wire names
const allCheckedFiles = [
  ...walkFiles(path.join(ROOT, "src"), [".ts", ".svelte", ".css", ".json"]),
  ...walkFiles(path.join(ROOT, "crates"), [".rs", ".toml", ".json"]),
  ...walkFiles(path.join(ROOT, "scripts"), [".py", ".mjs", ".js", ".json"]),
];

const legacyWireLiteral = /["'\x60](?:ultimate_p2|after_p2_open)["'\x60]/;
const testFile = /(?:^|\/)(?:__tests__|tests(?:\.rs)?|gear_tests[^/]*)(?:\/|$)|\.(?:test|spec)\.[jt]s$/;

for (const file of allCheckedFiles) {
  const rel = path.relative(ROOT, file);
  const text = fs.readFileSync(file, "utf8");
  const normalized = rel.replace(/\\/g, "/");
  if (
    !testFile.test(normalized) &&
    legacyWireLiteral.test(file.endsWith(".rs") ? scanRustProduction(text).rawProd : text)
  ) {
    fail(`${rel}: #10a removed legacy wire name found in production code`);
  }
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
  const token =
    /\/\/[^\n]*|\/\*|\b[bc]?r(#*)"|"(?:\\[\s\S]|[^"\\])*"|'(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|.)|[^'\\\n])'/gu;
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
  // Mask each test item separately. Production methods can follow a test helper.
  const stripped = chunks.join("");
  let code = stripped;
  let rawProd = source;
  for (const match of stripped.matchAll(/#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]/g)) {
    let end = match.index + match[0].length;
    let depth = 0;
    while (end < stripped.length) {
      const ch = stripped[end++];
      if (ch === ";" && depth === 0) break;
      if (ch === "{") depth++;
      if (ch === "}" && --depth === 0) break;
    }
    const blank = stripped.slice(match.index, end).replace(/[^\n]/g, " ");
    code = code.slice(0, match.index) + blank + code.slice(end);
    rawProd = rawProd.slice(0, match.index) + blank + rawProd.slice(end);
  }
  return { code, rawProd, literals: literals.filter(({ index }) => rawProd[index] !== " ") };
}

function parseTsObjectKeys(tsSource, fileLabel, constName) {
  const re = new RegExp(`(?:export\\s+)?const\\s+${constName}\\s*:[^=]+=\\s*\\{([\\s\\S]*?)\\n\\};`);
  const match = re.exec(tsSource);
  if (!match) {
    fail(`Could not locate ${constName} in ${fileLabel}`);
    return new Set();
  }
  const keys = new Set();
  for (const m of match[1].matchAll(/^\s*(?:"([^"]+)"|([a-zA-Z0-9_]+))\s*:/gm)) {
    keys.add(m[1] || m[2]);
  }
  return keys;
}

const actionKeysPath = "src/lib/i18n/combat-action-keys.ts";
const buffKeysPath = "src/lib/i18n/combat-buff-keys.ts";
const hitKeysPath = "src/lib/i18n/combat-hit-keys.ts";
const coreKeysPath = "src/lib/i18n/combat-core.ts";
const actionKeysSource = fs.readFileSync(path.join(ROOT, actionKeysPath), "utf8");
const buffKeysSource = fs.readFileSync(path.join(ROOT, buffKeysPath), "utf8");
const hitKeysSource = fs.readFileSync(path.join(ROOT, hitKeysPath), "utf8");
const coreKeysSource = fs.readFileSync(path.join(ROOT, coreKeysPath), "utf8");

const i18nActionKeys = parseTsObjectKeys(actionKeysSource, actionKeysPath, "ACTION_KEY_SPECS");
const i18nVariantKeys = parseTsObjectKeys(actionKeysSource, actionKeysPath, "VARIANT_KEY_LABELS");
const i18nHintKeys = parseTsObjectKeys(actionKeysSource, actionKeysPath, "CUE_HINT_LABELS");
const i18nAlreadyInStanceKeys = parseTsObjectKeys(
  actionKeysSource,
  actionKeysPath,
  "ALREADY_IN_STANCE_LABELS",
);
const i18nNeedsPriorStateKeys = parseTsObjectKeys(
  actionKeysSource,
  actionKeysPath,
  "NEEDS_PRIOR_STATE_LABELS",
);
const i18nBuffKeys = parseTsObjectKeys(buffKeysSource, buffKeysPath, "BUFF_KEY_LABELS");
const i18nBadgeKeys = parseTsObjectKeys(buffKeysSource, buffKeysPath, "BADGE_KEY_LABELS");
const i18nFollowUpWindowKeys = parseTsObjectKeys(buffKeysSource, buffKeysPath, "FOLLOWUP_WINDOW_LABELS");
const i18nFieldKeys = parseTsObjectKeys(buffKeysSource, buffKeysPath, "FIELD_KEY_LABELS");
const i18nHitKeys = parseTsObjectKeys(hitKeysSource, hitKeysPath, "HIT_KEY_SPECS");
const i18nComboTriggerKeys = parseTsObjectKeys(coreKeysSource, coreKeysPath, "COMBO_TRIGGER_LABELS");

// Every ALREADY_IN_STANCE_LABELS & NEEDS_PRIOR_STATE_LABELS key can flow into formatBadgeLabel via StanceLockout fallbacks.
for (const k of i18nAlreadyInStanceKeys) {
  if (!i18nBadgeKeys.has(k)) {
    fail(`${actionKeysPath}: ALREADY_IN_STANCE_LABELS key "${k}" must also exist in ${buffKeysPath} BADGE_KEY_LABELS`);
  }
}
for (const k of i18nNeedsPriorStateKeys) {
  if (!i18nBadgeKeys.has(k)) {
    fail(`${actionKeysPath}: NEEDS_PRIOR_STATE_LABELS key "${k}" must also exist in ${buffKeysPath} BADGE_KEY_LABELS`);
  }
}
if (!i18nBadgeKeys.has("stance")) {
  fail(`${buffKeysPath}: StanceSwitchCooldown fallback key "stance" must exist in BADGE_KEY_LABELS`);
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
  if (!rel.startsWith("crates/combat-solver/src/") || rel.endsWith("registry_gen.rs")) return;
  const cleaned = rawProd.replace(/\/\/[^\n]*/g, (m) => " ".repeat(m.length));

  // 1. Buff keys: BuffRequest::*(key, ...) + weapon_kits local helpers + buff_key fields
  for (const m of cleaned.matchAll(/\bBuffRequest::(?!with_)\w+\s*\(/g)) {
    const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
    if (args.length >= 1) {
      for (const k of resolveArgStringLiterals(args[0], cleaned, m.index)) {
        if (!i18nBuffKeys.has(k)) {
          report(m.index, `missing BUFF_KEY_LABELS translation in ${buffKeysPath} for "${k}"`);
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
            report(m.index, `missing BUFF_KEY_LABELS translation in ${buffKeysPath} for "${k}"`);
          }
        }
      }
    }
    for (const m of cleaned.matchAll(/\bbuff_key\s*:\s*"([a-z0-9_]+)"/g)) {
      if (!i18nBuffKeys.has(m[1])) {
        report(m.index, `missing BUFF_KEY_LABELS translation in ${buffKeysPath} for "${m[1]}"`);
      }
    }
  }

  // 2. Hit keys: HitOrder::new(elem, mult, kind, hit_key, poise) + hit_key / expiry_hit_key fields
  for (const m of cleaned.matchAll(/\bHitOrder::new\s*\(/g)) {
    const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
    if (args.length >= 4) {
      for (const k of resolveArgStringLiterals(args[3], cleaned, m.index)) {
        if (!i18nHitKeys.has(k)) {
          report(m.index, `missing HIT_KEY_SPECS translation in ${hitKeysPath} for "${k}"`);
        }
      }
    }
  }
  for (const m of cleaned.matchAll(/\b(?:expiry_hit_key|hit_key)\s*:\s*([^,\n}]+)/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nHitKeys.has(lit[1])) {
        report(m.index, `missing HIT_KEY_SPECS translation in ${hitKeysPath} for "${lit[1]}"`);
      }
    }
  }

  // 3. Stance-block keys: AlreadyInStance { key }, stance_block_key, NeedsPriorState { key }
  for (const m of cleaned.matchAll(/\bAlreadyInStance\s*\{\s*key\s*:\s*([^}]+)\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nAlreadyInStanceKeys.has(lit[1])) {
        report(m.index, `missing ALREADY_IN_STANCE_LABELS translation in ${actionKeysPath} for "${lit[1]}"`);
      }
    }
  }
  for (const m of cleaned.matchAll(/\bfn\s+stance_block_key[\s\S]*?\{([\s\S]*?)\n\s*\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nAlreadyInStanceKeys.has(lit[1])) {
        report(m.index, `missing ALREADY_IN_STANCE_LABELS translation in ${actionKeysPath} for "${lit[1]}"`);
      }
    }
  }
  for (const m of cleaned.matchAll(/\bNeedsPriorState\s*\{\s*key\s*:\s*([^}]+)\}/g)) {
    for (const lit of m[1].matchAll(/"([a-z0-9_]+)"/g)) {
      if (!i18nNeedsPriorStateKeys.has(lit[1])) {
        report(m.index, `missing NEEDS_PRIOR_STATE_LABELS translation in ${actionKeysPath} for "${lit[1]}"`);
      }
      if (!i18nBadgeKeys.has(lit[1])) {
        report(m.index, `missing BADGE_KEY_LABELS translation in ${buffKeysPath} for "${lit[1]}"`);
      }
    }
  }

  // Check both literal and state-dependent labels in cold move presentations.
  for (const m of cleaned.matchAll(/\bMovePresentation::(new|battle|combo|ultimate)\s*\(/g)) {
    const args = splitBalancedCallArgs(cleaned, m.index + m[0].length - 1);
    const isCustom = m[1] === "new";
    const actions = isCustom ? resolveArgStringLiterals(args[0], cleaned, m.index) : [m[1]];
    for (const key of actions) {
      if (!i18nActionKeys.has(key)) {
        report(m.index, `missing ACTION_KEY_SPECS translation in ${actionKeysPath} for "${key}"`);
      }
    }
    for (const key of resolveArgStringLiterals(args[isCustom ? 2 : 0], cleaned, m.index)) {
      if (!i18nHintKeys.has(key)) {
        report(m.index, `missing CUE_HINT_LABELS translation in ${actionKeysPath} for "${key}"`);
      }
    }
  }
  for (const m of cleaned.matchAll(/\bvariant_key\s*:\s*(?:Some\(\s*)?"([a-z0-9_]+)"/g)) {
    if (!i18nVariantKeys.has(m[1])) {
      report(m.index, `missing VARIANT_KEY_LABELS translation in ${actionKeysPath} for "${m[1]}"`);
    }
  }

  // 4. Badge, stance-window, field, followup_window, and DerivedFollowUp form_id keys
  for (const m of cleaned.matchAll(/\b(?:badge_key|stance_key)\s*:\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS translation in ${buffKeysPath} for "${m[1]}"`);
    }
  }
  for (const m of cleaned.matchAll(
    /\b(?:opens_aerial_volley|opens_final_strike_window_meta)\s*:\s*(?:Some|[^;]{0,100}?\.then_some)\(\s*\(\s*"([a-z0-9_]+)"/g,
  )) {
    if (!i18nBadgeKeys.has(m[1])) {
      report(m.index, `missing BADGE_KEY_LABELS translation in ${buffKeysPath} for "${m[1]}"`);
    }
  }
  const slotWindowKeys = new Set(["battle", "combo", "ult", "ultimate"]);
  for (const m of cleaned.matchAll(/\bfollowup_window_key\s*:\s*Some\(\s*"([a-z0-9_]+)"/g)) {
    if (!slotWindowKeys.has(m[1]) && !i18nFollowUpWindowKeys.has(m[1]) && !i18nBadgeKeys.has(m[1])) {
      report(
        m.index,
        `missing FOLLOWUP_WINDOW_LABELS / BADGE_KEY_LABELS translation in ${buffKeysPath} for "${m[1]}"`,
      );
    }
  }
  for (const m of cleaned.matchAll(/(?:\bform_id\s*[=:]|\bFormId::\w+\s*=>|\(\s*FORM_\w+\s*,)\s*"([a-z0-9_]+)"/g)) {
    if (!i18nBadgeKeys.has(m[1]) && !i18nFollowUpWindowKeys.has(m[1])) {
      report(
        m.index,
        `missing BADGE_KEY_LABELS / FOLLOWUP_WINDOW_LABELS translation in ${buffKeysPath} for form_id "${m[1]}"`,
      );
    }
  }
  for (const m of cleaned.matchAll(/\b(?:field_key\s*:\s*|NeedsField\s*\{\s*key\s*:\s*)"([a-z0-9_]+)"/g)) {
    if (!i18nFieldKeys.has(m[1])) {
      report(m.index, `missing FIELD_KEY_LABELS translation in ${buffKeysPath} for "${m[1]}"`);
    }
  }
  // 5. Combo trigger keys declared in IR must have COMBO_TRIGGER_LABELS entries
  for (const m of cleaned.matchAll(/\btrigger_key\s*:\s*"([a-z0-9_]+)"/g)) {
    if (!i18nComboTriggerKeys.has(m[1])) {
      report(m.index, `missing COMBO_TRIGGER_LABELS translation in ${coreKeysPath} for "${m[1]}"`);
    }
  }
}

// 8. Core architecture isolation across ALL 8 core layers (complemented by AST syn gate in xtask).
const slugs = [...slugById.values()];
const operatorKey = new RegExp("^(" + slugs.join("|") + ")(?:_|$)");
const kitNames = slugs.map((slug) =>
  slug
    .split("_")
    .map((word) => word[0].toUpperCase() + word.slice(1))
    .join(""),
);
const operatorName = new RegExp(
  "\\b(?:(?:" + slugs.join("|") + ")(?:_\\w+|(?=\\s*::))|(?:" + kitNames.join("|") + ")(?:[A-Z]\\w*|\\b))",
  "g",
);
const kitTypes = ["OperatorId"];

function checkCombatLayers(file, code, literals, report) {
  const inCore = /^(?:rules|compile|engine|analysis|build|search|discovery|runtime)\//.test(file);
  if (!inCore) return;

  for (const { index, literal } of literals) {
    if (operatorKey.test(literal) || identityIds.has(literal)) {
      report(index, "operator-specific literal " + JSON.stringify(literal));
    }
  }
  const types = new Map(kitTypes.map((name) => [name, name]));
  for (const [, name, alias] of code.matchAll(/\b(\w+)\s+as\s+(\w+)/g)) {
    if (types.has(name)) types.set(alias, types.get(name));
  }
  for (const match of code.matchAll(/\b(\w+)\s*::\s*(?=(\w+|\*|\{))/g)) {
    const [, name, variant] = match;
    const type = types.get(name);
    if (!type) continue;
    if (type === "OperatorId" && ["from_id_or_alias", "as_char_id", "as_slug", "ALL", "COUNT"].includes(variant)) {
      continue;
    }
    report(match.index, "forbidden combat reference " + name + "::" + variant);
  }
}

// 10b & 10c. Keep hot-path SimMove compact and FormId static (< 16).
function checkActionContracts(file, code, report) {
  if (file === "engine/types.rs") {
    const decl = /\bpub\s+struct\s+SimMove\s*\{/.exec(code);
    if (!decl) return report(0, "#10b missing SimMove declaration");
    let depth = 0;
    let count = 0;
    let start = decl.index + decl[0].length;
    for (let i = start; i < code.length; i++) {
      const ch = code[i];
      if (depth === 0 && (ch === "," || ch === "}")) {
        const field = code.slice(start, i).trim();
        if (field) {
          count++;
          if (/&\s*'static\s+str\b|\bString\b/.test(field)) {
            report(start, "#10b strings are forbidden on SimMove");
          }
        }
        if (ch === "}") break;
        start = i + 1;
      } else if ("<([{".includes(ch)) depth++;
      else if (">)]}".includes(ch) && code[i - 1] !== "-") depth--;
    }
    if (count > 16) report(decl.index, "#10b SimMove has " + count + " fields (maximum 16)");
  }
  if (/^kits\/operators\/[^/]+\.rs$/.test(file)) {
    const impls = [...code.matchAll(/\bimpl\s+FormId\s*\{[\s\S]*?^}/gm)];
    for (const match of code.matchAll(/\b(FormId|Self)\s*\(\s*([^)]*)\)/g)) {
      if (match[1] === "Self" && !impls.some((m) => m.index < match.index && match.index < m.index + m[0].length)) {
        continue;
      }
      if (/\bstruct\s*$/.test(code.slice(0, match.index))) continue;
      const arg = match[2].trim().replace(/_?u8$/, "").replaceAll("_", "");
      if (!/^(?:\d+|0x[\da-f]+|0b[01]+|0o[0-7]+)$/i.test(arg) || Number(arg) >= 16) {
        report(match.index, "#10c FormId requires a static literal below 16");
      }
    }
  }
}

// Shared production-code scan for Checks #4 and #7 through #10 across all Rust library crates.
const rustProdDirs = [
  path.join(ROOT, "crates/operators/src"),
  path.join(ROOT, "crates/dijiang-solver/src"),
  path.join(ROOT, "crates/combat-solver/src"),
];
const combatRoot = path.join(ROOT, "crates/combat-solver/src");

for (const dir of rustProdDirs) {
  for (const file of walkFiles(dir, [".rs"])) {
    const rel = path.relative(ROOT, file).replace(/\\/g, "/");
    if (testFile.test(rel)) continue;
    const { code, rawProd, literals } = scanRustProduction(fs.readFileSync(file, "utf8"));
    function report(index, issue) {
      const line = code.slice(0, index).split("\n").length;
      fail(rel + ":" + line + ": " + issue);
    }
    for (const { index, literal } of literals) {
      if (/[\u4e00-\u9fff]/.test(literal)) {
        report(
          index,
          "forbidden Chinese string literal in Rust production code " + JSON.stringify(literal.slice(0, 40)),
        );
      }
      if (rel.startsWith("crates/combat-solver/src/") && !rel.endsWith("registry_gen.rs") && zhNames.has(literal)) {
        report(index, "hardcoded Chinese operator name " + JSON.stringify(literal));
      }
    }
    if (rel.startsWith("crates/combat-solver/src/")) {
      const combatPath = path.relative(combatRoot, file).replace(/\\/g, "/");
      checkCombatLayers(combatPath, code, literals, report);
      checkActionContracts(combatPath, code, report);
      checkCombatI18nKeys(rel, rawProd, report);
    }
  }
}

// Check #10d: Every `formId` in generated `src/lib/domains/combat/forms.gen.ts` must exist in Rust kits/operators/<slug>.rs
const formsTsPath = "src/lib/domains/combat/forms.gen.ts";
if (fs.existsSync(path.join(ROOT, formsTsPath))) {
  const formsTsSource = fs.readFileSync(path.join(ROOT, formsTsPath), "utf8");
  for (const block of formsTsSource.matchAll(/\{\s*operatorId:\s*OPERATOR_ID\.([a-z0-9_]+),([\s\S]*?)\},/g)) {
    const slug = block[1];
    const formMatch = /\bformId:\s*"([^"]+)"/.exec(block[2]);
    if (!formMatch) continue;
    const formId = formMatch[1];
    const rsPath = path.join(opsDir, `${slug}.rs`);
    const rsSrc = fs.existsSync(rsPath) ? fs.readFileSync(rsPath, "utf8") : "";
    if (!rsSrc.includes(`"${formId}"`)) {
      fail(`${formsTsPath}: formId "${formId}" for operator "${slug}" is not declared in crates/combat-solver/src/kits/operators/${slug}.rs`);
    }
  }
} else {
  fail(`Missing generated ${formsTsPath}; run: just codegen`);
}

if (errors.length > 0) {
  console.error(`Operator consistency check FAILED (${errors.length} issue(s)):`);
  for (const e of errors) {
    console.error(`  - ${e}`);
  }
  process.exit(1);
}

console.log(
  `Operator consistency check PASSED: ${identityIds.size} operators, ${dijiangIds.size} dijiang ops, ${metaWpnIds.size} weapons (${essenceWpnIds.size} essence), ${identityIds.size} canonical <slug>.rs kits, 0 U+00B7, 0 Rust prod CJK strings across operators/dijiang-solver/combat-solver. Check #8 core architecture isolation, Check #9 combat i18n coverage, and Checks #10a/#10b/#10c/#10d PASSED.`,
);
