import { sanitizeCombatState } from "#lib/domains/combat/state";
import type { CombatPlannerState } from "#lib/domains/combat/types";
import { parseRiicWebImport } from "#lib/domains/dijiang/riic-import";
import { sanitizeDijiangConfig, type DijiangConfig } from "#lib/domains/dijiang/types";
import {
  sanitizeEssenceState,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import {
  sanitizePlannerState,
  type PlannerState,
  type UpgradeGoal,
} from "#lib/domains/planner/goal";
import {
  mergeSolverEntriesIntoProfile,
  sanitizeProfileRoster,
  type ProfileRosterMap,
} from "#lib/domains/roster/profile";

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
}

export function sanitizeInventoryMap(raw: unknown): Record<string, number> {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  const out: Record<string, number> = {};
  for (const [key, val] of Object.entries(raw as Record<string, unknown>)) {
    const num = Math.round((Number(val) || 0) * 10) / 10;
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

  if (
    raw &&
    typeof raw === "object" &&
    !Array.isArray(raw) &&
    (raw as Record<string, unknown>).kind === "efkit-archive"
  ) {
    const rec = raw as Record<string, unknown>;

    const nextDijiang =
      rec.dijiang && typeof rec.dijiang === "object" && !Array.isArray(rec.dijiang)
        ? sanitizeDijiangConfig(rec.dijiang)
        : current.dijiang;

    let nextRoster = current.roster;
    if (rec.roster && typeof rec.roster === "object" && !Array.isArray(rec.roster)) {
      nextRoster = sanitizeProfileRoster(rec.roster);
    } else if (
      rec.dijiang &&
      typeof rec.dijiang === "object" &&
      !Array.isArray(rec.dijiang)
    ) {
      const fromDijiang = parseRiicWebImport(rec.dijiang);
      if (fromDijiang?.operators) {
        nextRoster = mergeSolverEntriesIntoProfile(current.roster, fromDijiang.operators);
      }
    }

    const nextInventory =
      rec.inventory &&
      typeof rec.inventory === "object" &&
      !Array.isArray(rec.inventory)
        ? sanitizeInventoryMap(rec.inventory)
        : current.inventory;

    const nextPlanner =
      rec.planner && typeof rec.planner === "object" && !Array.isArray(rec.planner)
        ? sanitizePlannerState(rec.planner)
        : current.planner;

    const nextEssence =
      rec.essence && typeof rec.essence === "object" && !Array.isArray(rec.essence)
        ? sanitizeEssenceState(rec.essence)
        : current.essence;

    const nextCombat =
      rec.combat && typeof rec.combat === "object" && !Array.isArray(rec.combat)
        ? sanitizeCombatState(rec.combat, nextRoster)
        : current.combat;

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
      summary:
        "已导入 efkit 完整档案（名册、材料仓库、养成规划、基质、连携排轴与基建配置）",
    };
  }

  const riic = parseRiicWebImport(raw);
  if (riic) {
    const nextRoster = riic.operators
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
