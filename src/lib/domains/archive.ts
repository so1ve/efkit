import { sanitizeCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import {
  filterLocksByOwnedOperators,
  hasDuplicateRoomLocks,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import type { DijiangConfig } from "#lib/domains/dijiang/types";
import {
  sanitizeEssenceState,
  type EssenceCatalog,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import {
  parseEndfieldIsShare,
  type EndfieldIsImportResult,
} from "#lib/domains/integrations/endfield-is";
import {
  isMaaEndEssenceInventory,
  parseMaaEndEssenceInventory,
  type MaaEndEssencePreview,
} from "#lib/domains/integrations/maaend-essence";
import {
  isSklandRawPayload,
  parseSklandSyncData,
  type SklandSyncPreview,
} from "#lib/domains/integrations/skland-parser";
import {
  OPERATOR_ID,
  resolveOperatorId,
  type OperatorId,
} from "#lib/domains/operators/operators.gen";
import { getPlannerCatalog, isPlannerCatalogLoaded } from "#lib/domains/planner/catalog";
import {
  sanitizeGoal,
  sanitizePlannerState,
  type PlannerState,
  type UpgradeGoal,
} from "#lib/domains/planner/goal";
import {
  mergeSolverEntriesIntoProfile,
  projectProfileToCombatRoster,
  sanitizeProfileRoster,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import {
  sanitizeWeaponProgressMap,
  type WeaponProgressMap,
} from "#lib/domains/roster/weapons";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";

export interface EfkitArchiveSnapshot {
  roster: ProfileRosterMap;
  weapons: WeaponProgressMap;
  inventory: Record<string, number>;
  dijiang: DijiangConfig;
  planner: PlannerState;
  essence: EssencePlannerState;
  combat: CombatPlannerState;
}

export interface EfkitArchiveV2 {
  kind: "efkit-archive";
  version: 2;
  roster: ProfileRosterMap;
  weapons: WeaponProgressMap;
  inventory: Record<string, number>;
  dijiang: DijiangConfig;
  planner: {
    version: 3;
    goals: UpgradeGoal[];
    dailySanity: number;
    includeBaseOutput: boolean;
  };
  essence: EssencePlannerState;
  combat: CombatPlannerState;
}

export interface ParsedArchiveResult {
  snapshot: EfkitArchiveSnapshot;
  label: string;
  summary: string;
  importedSections?: string[];
}
const DIJIANG_KEYS = [
  "levels",
  "mfg",
  "grow",
  "priority",
  "objective",
  "weights",
  "assist",
  "cluePolicy",
  "locks",
  "operators",
  "options",
  "version",
] as const;

function isSafeInventoryKey(key: string): boolean {
  return isSafeRecordKey(key) && !Object.hasOwn(Object.prototype, key);
}

function isNonNegativeNumericValue(val: unknown): boolean {
  if (typeof val === "number") return Number.isFinite(val) && val >= 0;
  if (typeof val === "string" && val.trim() !== "") {
    const n = Number(val);
    return Number.isFinite(n) && n >= 0;
  }
  return false;
}

export function sanitizeInventoryMap(raw: unknown): Record<string, number> {
  if (!isPlainObject(raw)) return {};
  const catalog = isPlannerCatalogLoaded() ? getPlannerCatalog() : null;
  const out: Record<string, number> = {};
  for (const [key, val] of Object.entries(raw)) {
    if (!isSafeInventoryKey(key) || !isNonNegativeNumericValue(val)) continue;
    if (catalog && !Object.hasOwn(catalog.items, key)) continue;
    const rawNum = Number(val);
    const num = key === "item_gold" ? Math.round(rawNum * 10) / 10 : Math.round(rawNum);
    if (Number.isFinite(num) && num > 0) out[key] = num;
  }
  return out;
}

function ownedShipOperatorIds(roster: ProfileRosterMap): Set<OperatorId> {
  const out = new Set<OperatorId>();
  for (const entry of Object.values(roster)) {
    if (entry.owned && entry.id !== OPERATOR_ID.endministrator) {
      out.add(entry.id);
    }
  }
  return out;
}

/**
 * Single-boundary serialization for full efkit profile archives.
 */
export function buildEfkitArchive(snapshot: EfkitArchiveSnapshot): EfkitArchiveV2 {
  return {
    kind: "efkit-archive",
    version: 2,
    roster: snapshot.roster,
    weapons: snapshot.weapons,
    inventory: snapshot.inventory,
    dijiang: snapshot.dijiang,
    planner: {
      version: 3,
      goals: snapshot.planner.goals,
      dailySanity: snapshot.planner.dailySanity,
      includeBaseOutput: snapshot.planner.includeBaseOutput,
    },
    essence: snapshot.essence,
    combat: snapshot.combat,
  };
}

function parseDijiangSection(raw: unknown): DijiangConfig {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「帝江号排班」格式无效，已取消导入");
  }
  if (hasDuplicateRoomLocks(raw.locks)) {
    throw new Error("档案中的「帝江号排班」包含重复舱室锁定，已取消导入");
  }
  const djKeys = Object.keys(raw);
  if (djKeys.length > 0 && !DIJIANG_KEYS.some((k) => Object.hasOwn(raw, k))) {
    throw new Error("档案中的「帝江号排班」数据损坏，已取消导入");
  }
  return sanitizeDijiangConfig(raw);
}

function parseRosterSection(raw: unknown): ProfileRosterMap {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「干员名册」格式无效，已取消导入");
  }
  const entries = Object.entries(raw);
  if (entries.length === 0) {
    throw new Error("档案中的「干员名册」为空，已取消导入以保护现有名册");
  }
  let validOpCount = 0;
  for (const [key, val] of entries) {
    if (!isPlainObject(val)) continue;
    const id =
      resolveOperatorId(typeof val.id === "string" ? val.id : undefined) ??
      resolveOperatorId(key) ??
      resolveOperatorId(typeof val.name === "string" ? val.name : undefined);
    if (id) validOpCount++;
  }
  if (validOpCount === 0) {
    throw new Error("档案中的「干员名册」数据损坏，已取消导入以保护现有名册");
  }
  return sanitizeProfileRoster(raw);
}

function parseInventorySection(raw: unknown): Record<string, number> {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「材料仓库」格式无效，已取消导入");
  }
  const entries = Object.entries(raw);
  if (entries.length > 0) {
    const validCount = entries.filter(
      ([k, v]) => isSafeInventoryKey(k) && isNonNegativeNumericValue(v),
    ).length;
    if (validCount === 0) {
      throw new Error("档案中的「材料仓库」数据损坏，已取消导入以保护现有库存");
    }
  }
  return sanitizeInventoryMap(raw);
}

function parsePlannerSection(raw: unknown, currentPlanner: PlannerState): PlannerState {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「养成规划」格式无效，已取消导入");
  }
  const hasKnownPlannerField =
    raw.goals !== undefined ||
    raw.dailySanity !== undefined ||
    raw.includeBaseOutput !== undefined;
  if (!hasKnownPlannerField) {
    throw new Error("档案中的「养成规划」数据损坏，已取消导入以保护现有队列");
  }
  if (raw.goals !== undefined) {
    if (!Array.isArray(raw.goals)) {
      throw new Error("档案中的「养成规划」目标列表格式无效，已取消导入");
    }
    if (raw.goals.length > 0) {
      const validGoalCount = raw.goals.filter((g) => sanitizeGoal(g) !== null).length;
      if (validGoalCount === 0) {
        throw new Error("档案中的「养成规划」目标列表已损坏，已取消导入以保护现有队列");
      }
    }
  }
  return sanitizePlannerState(
    raw.goals === undefined ? { ...currentPlanner, ...raw } : raw,
  );
}

function parseEssenceSection(raw: unknown): EssencePlannerState {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「基质联刷」格式无效，已取消导入");
  }
  if (raw.selectedWeaponIds !== undefined && !Array.isArray(raw.selectedWeaponIds)) {
    throw new Error("档案中的「基质联刷」武器列表格式无效，已取消导入");
  }
  if (raw.graduatedWeaponIds !== undefined && !Array.isArray(raw.graduatedWeaponIds)) {
    throw new Error("档案中的「基质联刷」毕业列表格式无效，已取消导入");
  }
  const sanitized = sanitizeEssenceState(raw);
  if (
    Array.isArray(raw.selectedWeaponIds) &&
    raw.selectedWeaponIds.length > 0 &&
    sanitized.selectedWeaponIds.length === 0
  ) {
    throw new Error("档案中的「基质联刷」武器列表已损坏，已取消导入以保护现有队列");
  }
  return sanitized;
}

function parseCombatSection(
  raw: unknown,
  nextRoster: ProfileRosterMap,
  nextWeapons: WeaponProgressMap,
  graduatedWeaponIds: readonly string[],
): CombatPlannerState {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「战斗排轴」格式无效，已取消导入");
  }
  if (raw.version !== undefined && raw.version !== 10) {
    throw new Error(`档案中的「战斗排轴」版本不支持（${String(raw.version)}），已取消导入`);
  }
  if (raw.squad !== undefined) {
    if (!Array.isArray(raw.squad)) {
      throw new Error("档案中的「战斗排轴」编队格式无效，已取消导入");
    }
    if (raw.squad.length > 0) {
      const validSlotCount = raw.squad.filter(
        (slot) =>
          isPlainObject(slot) &&
          resolveOperatorId(
            typeof slot.operatorId === "string" ? slot.operatorId : undefined,
          ) !== null,
      ).length;
      if (validSlotCount === 0) {
        throw new Error("档案中的「战斗排轴」编队数据损坏，已取消导入");
      }
    }
  }

  const combatRoster = projectProfileToCombatRoster(
    nextRoster,
    nextWeapons,
    graduatedWeaponIds,
  );
  return sanitizeCombatState(raw, combatRoster);
}

function parseEfkitArchive(
  rec: Record<string, unknown>,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult {
  if (rec.version !== 2) {
    throw new Error(
      `不支持的 EFKit 档案版本：${String(rec.version ?? "未知")}（仅支持 v2）`,
    );
  }

  let appliedSections = 0;
  const importedSections: string[] = [];

  let nextDijiang = current.dijiang;
  let hasDijiangSection = false;
  if (rec.dijiang !== undefined) {
    nextDijiang = parseDijiangSection(rec.dijiang);
    hasDijiangSection = true;
    appliedSections++;
  }

  let nextRoster = current.roster;
  if (rec.roster !== undefined) {
    nextRoster = parseRosterSection(rec.roster);
    importedSections.push("名册");
    appliedSections++;
  }

  let nextInventory = current.inventory;
  if (rec.inventory !== undefined) {
    nextInventory = parseInventorySection(rec.inventory);
    importedSections.push("材料仓库");
    appliedSections++;
  }

  let nextPlanner = current.planner;
  if (rec.planner !== undefined) {
    nextPlanner = parsePlannerSection(rec.planner, current.planner);
    importedSections.push("养成规划");
    appliedSections++;
  }

  let nextEssence = current.essence;
  if (rec.essence !== undefined) {
    nextEssence = parseEssenceSection(rec.essence);
    importedSections.push("基质");
    appliedSections++;
  }

  let nextWeapons = current.weapons;
  if (rec.weapons !== undefined) {
    if (!isPlainObject(rec.weapons)) {
      throw new Error("档案中的「武器练度」格式无效，已取消导入");
    }
    nextWeapons = sanitizeWeaponProgressMap(rec.weapons);
    appliedSections++;
  }

  let nextCombat = current.combat;
  if (rec.combat !== undefined) {
    nextCombat = parseCombatSection(
      rec.combat,
      nextRoster,
      nextWeapons,
      nextEssence.graduatedWeaponIds,
    );
    importedSections.push("战斗排轴");
    appliedSections++;
  }

  const ownedShip = ownedShipOperatorIds(nextRoster);
  nextDijiang = {
    ...nextDijiang,
    locks: filterLocksByOwnedOperators(nextDijiang.locks, ownedShip),
  };

  if (hasDijiangSection) {
    importedSections.push("基建配置");
  }

  if (appliedSections === 0) {
    throw new Error("EFKit 档案不包含任何有效的数据分区");
  }

  const isFullSix = importedSections.length === 6;
  const summary =
    importedSections.length > 0
      ? isFullSix
        ? "已导入 EFKit 完整档案（名册、材料仓库、养成规划、基质、战斗排轴与基建配置）"
        : `已导入 EFKit 档案（${importedSections.join("、")}）`
      : "已导入 EFKit 档案";

  return {
    snapshot: {
      roster: nextRoster,
      weapons: nextWeapons,
      inventory: nextInventory,
      dijiang: nextDijiang,
      planner: nextPlanner,
      essence: nextEssence,
      combat: nextCombat,
    },
    label: "导入 EFKit 档案",
    summary,
    importedSections,
  };
}

function parseRiicArchive(
  raw: unknown,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult | null {
  const riic = parseRiicWebImport(raw);
  if (!riic) return null;
  const nextRoster =
    riic.operators && riic.operators.length > 0
      ? mergeSolverEntriesIntoProfile(current.roster, riic.operators)
      : current.roster;
  const rawDijiang = riic.configPatch
    ? sanitizeDijiangConfig({ ...current.dijiang, ...riic.configPatch })
    : current.dijiang;
  const nextDijiang: DijiangConfig = {
    ...rawDijiang,
    locks: filterLocksByOwnedOperators(rawDijiang.locks, ownedShipOperatorIds(nextRoster)),
  };
  return {
    snapshot: {
      ...current,
      roster: nextRoster,
      dijiang: nextDijiang,
    },
    label: "导入排班配置",
    summary: riic.summary,
  };
}

export type ExternalImportInspection =
  | { kind: "efkit-archive"; result: ParsedArchiveResult }
  | { kind: "riic-web"; result: ParsedArchiveResult }
  | {
      kind: "endfield-is";
      parsed: EndfieldIsImportResult;
      result: ParsedArchiveResult;
    }
  | { kind: "skland-raw"; preview: SklandSyncPreview }
  | { kind: "maaend-essence"; preview: MaaEndEssencePreview };

function projectEndfieldIsToArchive(
  parsed: EndfieldIsImportResult,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult {
  const nextRoster = mergeSolverEntriesIntoProfile(current.roster, parsed.operators);
  const rawDijiang = sanitizeDijiangConfig({
    ...current.dijiang,
    ...(parsed.mfg ? { mfg: parsed.mfg } : {}),
    ...(parsed.grow ? { grow: parsed.grow } : {}),
  });
  const nextDijiang: DijiangConfig = {
    ...rawDijiang,
    locks: filterLocksByOwnedOperators(rawDijiang.locks, ownedShipOperatorIds(nextRoster)),
  };
  return {
    snapshot: {
      ...current,
      roster: nextRoster,
      dijiang: nextDijiang,
    },
    label: "导入 Endfield-IS 分享配置",
    summary: parsed.summary,
  };
}

/**
 * Single ingress boundary for all JSON archive / RIIC-Web / Endfield-IS imports.
 */
export function parseImportedArchive(
  jsonText: string,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult {
  const trimmed = jsonText.trim();
  if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) {
    const maxPlots = current.dijiang.levels.grow * 3;
    const eis = parseEndfieldIsShare(trimmed, maxPlots);
    if (eis) return projectEndfieldIsToArchive(eis, current);
  }

  const raw = JSON.parse(jsonText) as unknown;

  if (isPlainObject(raw) && raw.kind === "efkit-archive") {
    return parseEfkitArchive(raw, current);
  }

  const riicResult = parseRiicArchive(raw, current);
  if (riicResult) return riicResult;

  throw new Error("无法识别的 JSON 结构，请提供 EFKit 档案、排班配置或干员名册 JSON");
}

/**
 * Unified auto-detector for the Sync & Interop Hub:
 * recognizes EFKit v2 archives, RIIC-Web exports, Endfield-IS `#config=` share links,
 * MaaEnd `maaend.essence_inventory` files, and raw Skland JSON responses.
 */
export function inspectExternalImport(
  inputText: string,
  current: EfkitArchiveSnapshot,
  opts: {
    essenceCatalog: EssenceCatalog;
    ownedWeaponIds: ReadonlySet<string>;
  },
): ExternalImportInspection {
  const trimmed = inputText.trim();
  if (!trimmed) {
    throw new Error("请粘贴数据文本或选择需要导入的 JSON 文件");
  }

  if (!trimmed.startsWith("{") && !trimmed.startsWith("[")) {
    const maxPlots = current.dijiang.levels.grow * 3;
    const eis = parseEndfieldIsShare(trimmed, maxPlots);
    if (eis) {
      return {
        kind: "endfield-is",
        parsed: eis,
        result: projectEndfieldIsToArchive(eis, current),
      };
    }
    throw new Error(
      "未识别为有效的 JSON 或 Endfield-IS 分享链接（#config=...）",
    );
  }

  let raw: unknown;
  try {
    raw = JSON.parse(trimmed);
  } catch {
    throw new Error("JSON 语法解析失败，请确认内容完整未被截断");
  }

  if (isPlainObject(raw) && raw.kind === "efkit-archive") {
    return { kind: "efkit-archive", result: parseEfkitArchive(raw, current) };
  }

  if (isMaaEndEssenceInventory(raw)) {
    return {
      kind: "maaend-essence",
      preview: parseMaaEndEssenceInventory(
        raw,
        opts.essenceCatalog,
        current.essence.graduatedWeaponIds,
        opts.ownedWeaponIds,
      ),
    };
  }

  if (isSklandRawPayload(raw)) {
    return {
      kind: "skland-raw",
      preview: parseSklandSyncData({ cardDetail: raw }),
    };
  }

  const riicResult = parseRiicArchive(raw, current);
  if (riicResult) {
    return { kind: "riic-web", result: riicResult };
  }

  throw new Error(
    "无法识别的格式，当前支持 EFKit 档案、森空岛原始 JSON、MaaEnd 基质库存、RIIC-Web 排班与 Endfield-IS 分享链接",
  );
}
