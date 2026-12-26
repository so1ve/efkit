import { sanitizeCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import {
  hasDuplicateRoomLocks,
  sanitizeDijiangConfig,
  type DijiangConfig,
} from "#lib/domains/dijiang/types";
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

export interface SafeStorageOptions {
  onStorageUnavailable?: (error: unknown) => void;
  onWriteError?: (key: string, error: unknown) => void;
}

export interface SafeStorageState {
  readonly memoryFallback: boolean;
  readonly lastWriteError: unknown;
  clearLastWriteError(): void;
}

export interface SafeStorageWindowResult {
  window: typeof globalThis & Window;
  state: SafeStorageState;
}

function isSecurityStorageError(err: unknown): boolean {
  if (!err || typeof err !== "object") return false;
  const name = "name" in err ? String((err as { name?: unknown }).name ?? "") : "";
  return name === "SecurityError" || /security/i.test(name);
}

/**
 * Checks whether real `window.localStorage` can be read without throwing `SecurityError`.
 */
export function isRealLocalStorageAvailable(): boolean {
  if (typeof globalThis.window === "undefined") return false;
  try {
    const storage = globalThis.window.localStorage;
    if (!storage) return false;
    storage.getItem("__efkit_storage_probe__");
    return true;
  } catch {
    return false;
  }
}

/**
 * Wraps `window.localStorage` for `runed` `PersistedState` so:
 * - `SecurityError` during storage access or `getItem` cleanly degrades into a reactive in-memory store.
 * - Non-security write errors (e.g. `QuotaExceededError`) record `lastWriteError` and propagate to the caller
 *   instead of silently overwriting memory state with unpersisted values.
 * - Node / non-browser environments automatically back `PersistedState` with an in-memory map.
 */
export function createSafeLocalStorageWindow(
  options?: SafeStorageOptions,
): SafeStorageWindowResult {
  const mem = new Map<string, string>();
  let memoryFallback = false;
  let notifiedUnavailable = false;
  let lastWriteError: unknown = null;

  const enterMemoryFallback = (err: unknown) => {
    memoryFallback = true;
    if (!notifiedUnavailable) {
      notifiedUnavailable = true;
      options?.onStorageUnavailable?.(err);
    }
  };

  const getRealStorage = (): Storage | null => {
    if (memoryFallback || typeof globalThis.window === "undefined") return null;
    try {
      return globalThis.window.localStorage ?? null;
    } catch (err) {
      enterMemoryFallback(err);
      return null;
    }
  };

  const safeStorage: Storage = {
    get length(): number {
      const real = getRealStorage();
      if (!real) return mem.size;
      try {
        return real.length;
      } catch (err) {
        enterMemoryFallback(err);
        return mem.size;
      }
    },
    clear(): void {
      mem.clear();
      const real = getRealStorage();
      if (!real) return;
      try {
        real.clear();
      } catch (err) {
        if (isSecurityStorageError(err)) enterMemoryFallback(err);
      }
    },
    key(index: number): string | null {
      const real = getRealStorage();
      if (!real) return [...mem.keys()][index] ?? null;
      try {
        return real.key(index);
      } catch (err) {
        enterMemoryFallback(err);
        return [...mem.keys()][index] ?? null;
      }
    },
    getItem(key: string): string | null {
      const real = getRealStorage();
      if (!real) return mem.get(key) ?? null;
      try {
        const val = real.getItem(key);
        if (val !== null) mem.set(key, val);
        return val;
      } catch (err) {
        enterMemoryFallback(err);
        return mem.get(key) ?? null;
      }
    },
    setItem(key: string, value: string): void {
      lastWriteError = null;
      const real = getRealStorage();
      if (!real) {
        mem.set(key, value);
        return;
      }
      try {
        real.setItem(key, value);
        mem.set(key, value);
      } catch (err) {
        if (isSecurityStorageError(err)) {
          enterMemoryFallback(err);
          mem.set(key, value);
          return;
        }
        lastWriteError = err;
        options?.onWriteError?.(key, err);
        throw err;
      }
    },
    removeItem(key: string): void {
      mem.delete(key);
      const real = getRealStorage();
      if (!real) return;
      try {
        real.removeItem(key);
      } catch (err) {
        if (isSecurityStorageError(err)) enterMemoryFallback(err);
      }
    },
  };

  const safeWindow = {
    localStorage: safeStorage,
    addEventListener(
      type: string,
      listener: EventListenerOrEventListenerObject,
      opts?: boolean | AddEventListenerOptions,
    ) {
      if (typeof globalThis.window === "undefined") return;
      try {
        globalThis.window.addEventListener?.(type, listener, opts);
      } catch {
        // Ignore restricted environments
      }
    },
    removeEventListener(
      type: string,
      listener: EventListenerOrEventListenerObject,
      opts?: boolean | EventListenerOptions,
    ) {
      if (typeof globalThis.window === "undefined") return;
      try {
        globalThis.window.removeEventListener?.(type, listener, opts);
      } catch {
        // Ignore restricted environments
      }
    },
  } as unknown as typeof globalThis & Window;

  return {
    window: safeWindow,
    state: {
      get memoryFallback() {
        return memoryFallback;
      },
      get lastWriteError() {
        return lastWriteError;
      },
      clearLastWriteError() {
        lastWriteError = null;
      },
    },
  };
}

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

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function isSafeRecordKey(key: string): boolean {
  return key.length > 0 && key !== "__proto__" && !Object.hasOwn(Object.prototype, key);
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
    if (!isSafeRecordKey(key) || !isNonNegativeNumericValue(val)) continue;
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
    const rec = raw;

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
      if (!isPlainObject(rec.dijiang)) {
        throw new Error("档案中的「帝江号排班」格式无效，已取消导入");
      }
      if (hasDuplicateRoomLocks(rec.dijiang.locks)) {
        throw new Error("档案中的「帝江号排班」包含重复舱室锁定，已取消导入");
      }
      const djKeys = Object.keys(rec.dijiang);
      if (
        djKeys.length > 0 &&
        !DIJIANG_KEYS.some((k) => Object.hasOwn(rec.dijiang as object, k))
      ) {
        throw new Error("档案中的「帝江号排班」数据损坏，已取消导入");
      }
      nextDijiang = sanitizeDijiangConfig(rec.dijiang);
      hasDijiangSection = true;
      appliedSections++;
    }

    let nextRoster = current.roster;
    if (rec.roster !== undefined) {
      if (!isPlainObject(rec.roster)) {
        throw new Error("档案中的「干员名册」格式无效，已取消导入");
      }
      const entries = Object.entries(rec.roster);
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
      nextRoster = sanitizeProfileRoster(rec.roster);
      importedSections.push("名册");
      appliedSections++;
    } else if (isPlainObject(rec.dijiang) && Array.isArray(rec.dijiang.operators)) {
      if (rec.dijiang.operators.length > 0) {
        const fromDijiang = parseRiicWebImport(rec.dijiang);
        if (!fromDijiang?.operators || fromDijiang.operators.length === 0) {
          throw new Error("档案中的「帝江号排班」干员数据损坏，已取消导入");
        }
        nextRoster = mergeSolverEntriesIntoProfile(current.roster, fromDijiang.operators);
        importedSections.push("名册");
      }
    }

    let nextInventory = current.inventory;
    if (rec.inventory !== undefined) {
      if (!isPlainObject(rec.inventory)) {
        throw new Error("档案中的「材料仓库」格式无效，已取消导入");
      }
      const entries = Object.entries(rec.inventory);
      if (entries.length > 0) {
        const validCount = entries.filter(
          ([k, v]) => isSafeRecordKey(k) && isNonNegativeNumericValue(v),
        ).length;
        if (validCount === 0) {
          throw new Error("档案中的「材料仓库」数据损坏，已取消导入以保护现有库存");
        }
      }
      nextInventory = sanitizeInventoryMap(rec.inventory);
      importedSections.push("材料仓库");
      appliedSections++;
    }

    let nextPlanner = current.planner;
    if (rec.planner !== undefined) {
      if (!isPlainObject(rec.planner)) {
        throw new Error("档案中的「养成规划」格式无效，已取消导入");
      }
      const hasKnownPlannerField =
        rec.planner.goals !== undefined ||
        rec.planner.dailySanity !== undefined ||
        rec.planner.includeBaseOutput !== undefined;
      if (!hasKnownPlannerField) {
        throw new Error("档案中的「养成规划」数据损坏，已取消导入以保护现有队列");
      }
      if (rec.planner.goals !== undefined) {
        if (!Array.isArray(rec.planner.goals)) {
          throw new Error("档案中的「养成规划」目标列表格式无效，已取消导入");
        }
        if (rec.planner.goals.length > 0) {
          const validGoalCount = rec.planner.goals.filter(
            (g) => sanitizeGoal(g) !== null,
          ).length;
          if (validGoalCount === 0) {
            throw new Error("档案中的「养成规划」目标列表已损坏，已取消导入以保护现有队列");
          }
        }
      }
      nextPlanner = sanitizePlannerState(
        rec.planner.goals === undefined
          ? { ...current.planner, ...rec.planner }
          : rec.planner,
      );
      importedSections.push("养成规划");
      appliedSections++;
    }

    let nextEssence = current.essence;
    if (rec.essence !== undefined) {
      if (!isPlainObject(rec.essence)) {
        throw new Error("档案中的「基质联刷」格式无效，已取消导入");
      }
      if (rec.essence.selectedWeaponIds !== undefined) {
        if (!Array.isArray(rec.essence.selectedWeaponIds)) {
          throw new Error("档案中的「基质联刷」武器列表格式无效，已取消导入");
        }
      }
      if (
        rec.essence.graduatedWeaponIds !== undefined &&
        !Array.isArray(rec.essence.graduatedWeaponIds)
      ) {
        throw new Error("档案中的「基质联刷」毕业列表格式无效，已取消导入");
      }
      const sanitizedEssence = sanitizeEssenceState(rec.essence);
      if (
        Array.isArray(rec.essence.selectedWeaponIds) &&
        rec.essence.selectedWeaponIds.length > 0 &&
        sanitizedEssence.selectedWeaponIds.length === 0
      ) {
        throw new Error("档案中的「基质联刷」武器列表已损坏，已取消导入以保护现有队列");
      }
      nextEssence = sanitizedEssence;
      importedSections.push("基质");
      appliedSections++;
    }

    let nextCombat = current.combat;
    if (rec.combat !== undefined) {
      if (!isPlainObject(rec.combat)) {
        throw new Error("档案中的「连携排轴」格式无效，已取消导入");
      }
      let validSlotCount = 0;
      if (rec.combat.squad !== undefined) {
        if (!Array.isArray(rec.combat.squad)) {
          throw new Error("档案中的「连携排轴」编队格式无效，已取消导入");
        }
        if (rec.combat.squad.length > 0) {
          validSlotCount = rec.combat.squad.filter(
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
      const combatVer = rec.combat.version;
      const isCurrentCombatVer = combatVer === undefined || combatVer === 10;
      const isLegacyCombatVer = typeof combatVer === "number" && combatVer < 10;
      const hasPresetField =
        typeof rec.combat.presetId === "string" && rec.combat.presetId.trim().length > 0;

      if (isCurrentCombatVer) {
        nextCombat = sanitizeCombatState(rec.combat, nextRoster);
        importedSections.push("连携排轴");
      } else if (isLegacyCombatVer && (validSlotCount === 4 || hasPresetField)) {
        nextCombat = sanitizeCombatState(
          {
            ...rec.combat,
            version: 10,
            customProgram: null,
          },
          nextRoster,
        );
        importedSections.push("连携排轴");
        warnings.push("旧版连携编队已迁移，旧版自定义排轴已重置");
      } else {
        nextCombat = sanitizeCombatState(rec.combat, nextRoster);
        warnings.push("旧版连携排轴版本不兼容，已重置为默认编队");
      }
      appliedSections++;
    }

    if (hasDijiangSection) {
      importedSections.push("基建配置");
    }

    if (appliedSections === 0) {
      throw new Error("efkit 档案不包含任何有效的数据分区");
    }

    const isFullSix =
      importedSections.length === 6 && warnings.length === 0;
    const sectionSummary =
      importedSections.length > 0
        ? isFullSix
          ? "已导入 efkit 完整档案（名册、材料仓库、养成规划、基质、连携排轴与基建配置）"
          : `已导入 efkit 档案（${importedSections.join("、")}）`
        : "已导入 efkit 档案";
    const summary =
      warnings.length > 0
        ? `${sectionSummary}；${warnings.join("；")}`
        : sectionSummary;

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

  const riic = parseRiicWebImport(raw);
  if (riic) {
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

  throw new Error("无法识别的 JSON 结构，请提供 efkit 档案、排班配置或干员名册 JSON");
}
