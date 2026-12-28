import { sanitizeCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import {
  hasDuplicateRoomLocks,
  sanitizeDijiangConfig,
} from "#lib/domains/dijiang/config";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import type { DijiangConfig } from "#lib/domains/dijiang/types";
import {
  sanitizeEssenceState,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import { resolveOperatorId } from "#lib/domains/operators/operators.gen";
import {
  sanitizeGoal,
  sanitizePlannerState,
  type PlannerState,
  type UpgradeGoal,
} from "#lib/domains/planner/goal";
import {
  mergeSolverEntriesIntoProfile,
  sanitizeProfileRoster,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";
import { isPlainObject, isSafeRecordKey } from "#lib/utils/json";

export interface EfkitArchiveSnapshot {
  roster: ProfileRosterMap;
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
  warnings?: string[];
}

const SUPPORTED_ARCHIVE_VERSIONS = new Set<number>([1, 2]);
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
  const out: Record<string, number> = {};
  for (const [key, val] of Object.entries(raw)) {
    if (!isSafeInventoryKey(key) || !isNonNegativeNumericValue(val)) continue;
    const num = Math.round(Number(val) * 10) / 10;
    if (Number.isFinite(num) && num > 0) out[key] = num;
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
): { combat: CombatPlannerState; imported: boolean; warning?: string } {
  if (!isPlainObject(raw)) {
    throw new Error("档案中的「连携排轴」格式无效，已取消导入");
  }
  let validSlotCount = 0;
  if (raw.squad !== undefined) {
    if (!Array.isArray(raw.squad)) {
      throw new Error("档案中的「连携排轴」编队格式无效，已取消导入");
    }
    if (raw.squad.length > 0) {
      validSlotCount = raw.squad.filter(
        (slot) =>
          isPlainObject(slot) &&
          resolveOperatorId(
            typeof slot.operatorId === "string" ? slot.operatorId : undefined,
          ) !== null,
      ).length;
      if (validSlotCount === 0) {
        throw new Error("档案中的「连携排轴」编队数据损坏，已取消导入");
      }
    }
  }

  const combatVer = raw.version;
  const isCurrentCombatVer = combatVer === undefined || combatVer === 10;
  const isLegacyCombatVer = typeof combatVer === "number" && combatVer < 10;
  const hasPresetField =
    typeof raw.presetId === "string" && raw.presetId.trim().length > 0;

  if (isCurrentCombatVer) {
    return { combat: sanitizeCombatState(raw, nextRoster), imported: true };
  }
  if (isLegacyCombatVer && (validSlotCount === 4 || hasPresetField)) {
    return {
      combat: sanitizeCombatState({ ...raw, version: 10, customProgram: null }, nextRoster),
      imported: true,
      warning: "旧版连携编队已迁移，旧版自定义排轴已重置",
    };
  }
  return {
    combat: sanitizeCombatState(raw, nextRoster),
    imported: false,
    warning: "旧版连携排轴版本不兼容，已重置为默认编队",
  };
}

function parseEfkitArchive(
  rec: Record<string, unknown>,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult {
  if (
    typeof rec.version !== "number" ||
    !SUPPORTED_ARCHIVE_VERSIONS.has(rec.version)
  ) {
    throw new Error(
      `不支持的 efkit 档案版本：${String(rec.version ?? "未知")}（仅支持 v1 / v2）`,
    );
  }

  let appliedSections = 0;
  const importedSections: string[] = [];
  const warnings: string[] = [];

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
  } else if (
    isPlainObject(rec.dijiang) &&
    Array.isArray(rec.dijiang.operators) &&
    rec.dijiang.operators.length > 0
  ) {
    const fromDijiang = parseRiicWebImport(rec.dijiang);
    if (!fromDijiang?.operators || fromDijiang.operators.length === 0) {
      throw new Error("档案中的「帝江号排班」干员数据损坏，已取消导入");
    }
    nextRoster = mergeSolverEntriesIntoProfile(current.roster, fromDijiang.operators);
    importedSections.push("名册");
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

  let nextCombat = current.combat;
  if (rec.combat !== undefined) {
    const parsedCombat = parseCombatSection(rec.combat, nextRoster);
    nextCombat = parsedCombat.combat;
    if (parsedCombat.imported) importedSections.push("连携排轴");
    if (parsedCombat.warning) warnings.push(parsedCombat.warning);
    appliedSections++;
  }

  if (hasDijiangSection) {
    importedSections.push("基建配置");
  }

  if (appliedSections === 0) {
    throw new Error("efkit 档案不包含任何有效的数据分区");
  }

  const isFullSix = importedSections.length === 6 && warnings.length === 0;
  const sectionSummary =
    importedSections.length > 0
      ? isFullSix
        ? "已导入 efkit 完整档案（名册、材料仓库、养成规划、基质、连携排轴与基建配置）"
        : `已导入 efkit 档案（${importedSections.join("、")}）`
      : "已导入 efkit 档案";
  const summary =
    warnings.length > 0 ? `${sectionSummary}；${warnings.join("；")}` : sectionSummary;

  return {
    snapshot: {
      roster: nextRoster,
      inventory: nextInventory,
      dijiang: nextDijiang,
      planner: nextPlanner,
      essence: nextEssence,
      combat: nextCombat,
    },
    label: "导入 efkit 档案",
    summary,
    importedSections,
    ...(warnings.length > 0 ? { warnings } : {}),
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
  const nextDijiang = riic.configPatch
    ? sanitizeDijiangConfig({ ...current.dijiang, ...riic.configPatch })
    : current.dijiang;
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

/**
 * Single ingress boundary for all JSON imports:
 * 1) Full `efkit-archive` (canonical v2 and v1 archive JSON)
 * 2) RIIC-Web `endfield-workspace.json` / `endfield-roster.json` / dijiang workspace / raw operator arrays
 */
export function parseImportedArchive(
  jsonText: string,
  current: EfkitArchiveSnapshot,
): ParsedArchiveResult {
  const raw = JSON.parse(jsonText) as unknown;

  if (isPlainObject(raw) && raw.kind === "efkit-archive") {
    return parseEfkitArchive(raw, current);
  }

  const riicResult = parseRiicArchive(raw, current);
  if (riicResult) return riicResult;

  throw new Error("无法识别的 JSON 结构，请提供 efkit 档案、排班配置或干员名册 JSON");
}
