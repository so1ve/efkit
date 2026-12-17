import {
  loadCombatState,
  sanitizeCombatState,
  saveCombatState,
  type CombatPlannerState,
} from "./combat-data";
import {
  ESSENCE_CATALOG,
  loadEssenceState,
  saveEssenceState,
  type EssencePlannerState,
} from "./essence-data";
import { CATALOG, createMaxedRoster } from "./game-data";
import {
  computeGoalCost,
  loadPlannerState,
  sanitizeGoal,
  savePlannerState,
  type PlannerState,
  type PlannerSummary,
  type UpgradeGoal,
} from "./planner-data";
import {
  createDefaultProfileRoster,
  createGoalFromRosterEntry,
  loadProfileRoster,
  loadSharedInventory,
  mergeSolverEntriesIntoProfile,
  profileRosterToSolverEntries,
  sanitizeProfileEntry,
  saveProfileRoster,
  saveSharedInventory,
  type OperatorProfileEntry,
} from "./profile";
import {
  loadWorkspace,
  parseImportedJson,
  saveWorkspace,
} from "./storage";
import type { RosterEntry, WorkspaceConfig } from "./types";

export interface AppSnapshot {
  profileRoster: Record<string, OperatorProfileEntry>;
  sharedInventory: Record<string, number>;
  plannerState: PlannerState;
  essenceState: EssencePlannerState;
  combatState: CombatPlannerState;
  config: WorkspaceConfig;
}

const DEFAULT_ESSENCE_FALLBACK_WEAPONS = [
  "wpn_lance_0017",
  "wpn_sword_0006",
  "wpn_sword_0021",
];

export function loadInitialSnapshot(): AppSnapshot {
  const profileRoster = loadProfileRoster();
  const sharedInventory = loadSharedInventory();
  const plannerState = loadPlannerState();
  const ws = loadWorkspace();
  const config: WorkspaceConfig = {
    ...ws,
    operators: profileRosterToSolverEntries(profileRoster),
  };

  const plWeapons = plannerState.goals
    .filter((g) => g.enabled && g.includeWeapon && g.weaponId)
    .map((g) => g.weaponId);
  const rosWeapons = Object.values(profileRoster)
    .filter((e) => e.owned && e.weaponId)
    .map((e) => e.weaponId);
  const fallbackBase = plWeapons.length > 0 ? plWeapons : rosWeapons.slice(0, 5);
  const fallbackUniq = [...new Set(fallbackBase)].filter(
    (id) => ESSENCE_CATALOG.weapons[id]
  );
  const essenceState = loadEssenceState(
    fallbackUniq.length > 0 ? fallbackUniq : DEFAULT_ESSENCE_FALLBACK_WEAPONS
  );
  const combatState = loadCombatState(profileRoster);

  return {
    profileRoster,
    sharedInventory,
    plannerState,
    essenceState,
    combatState,
    config,
  };
}

export function persistSnapshot(snapshot: AppSnapshot): void {
  saveWorkspace(snapshot.config);
  saveProfileRoster(snapshot.profileRoster);
  saveSharedInventory(snapshot.sharedInventory);
  savePlannerState({
    ...snapshot.plannerState,
    inventory: snapshot.sharedInventory,
  });
  saveEssenceState(snapshot.essenceState);
  saveCombatState(snapshot.combatState);
}

/**
 * Single-boundary serialization for full efkit profile archives.
 */
export function buildEfkitArchive(snapshot: AppSnapshot) {
  return {
    kind: "efkit-archive" as const,
    version: 1,
    dijiang: snapshot.config,
    roster: snapshot.profileRoster,
    inventory: snapshot.sharedInventory,
    planner: {
      goals: snapshot.plannerState.goals,
      dailySanity: snapshot.plannerState.dailySanity,
      includeBaseOutput: snapshot.plannerState.includeBaseOutput,
    },
    essence: snapshot.essenceState,
    combat: snapshot.combatState,
  };
}

function sanitizeInventoryMap(raw: unknown): Record<string, number> {
  if (!raw || typeof raw !== "object") return {};
  const out: Record<string, number> = {};
  for (const [key, val] of Object.entries(raw as Record<string, unknown>)) {
    const num = Math.round((Number(val) || 0) * 10) / 10;
    if (num > 0) out[key] = num;
  }
  return out;
}

/**
 * Single ingress boundary for all JSON imports:
 * 1) Full `efkit-archive` v1 profile JSON
 * 2) Native `WorkspaceConfig` v2
 * 3) RIIC-Web `endfield-workspace.json` / `endfield-roster.json` / raw operator arrays
 */
export function parseImportedArchiveOrWorkspace(
  jsonText: string,
  current: AppSnapshot
): {
  snapshot: AppSnapshot;
  label: string;
  summary: string;
} {
  const raw = JSON.parse(jsonText) as unknown;

  if (
    raw &&
    typeof raw === "object" &&
    !Array.isArray(raw) &&
    (raw as Record<string, unknown>).kind === "efkit-archive"
  ) {
    const rec = raw as Record<string, unknown>;
    let nextCfg = current.config;
    if (rec.dijiang && typeof rec.dijiang === "object") {
      nextCfg = parseImportedJson(
        JSON.stringify(rec.dijiang),
        current.config
      ).config;
    }

    let nextRoster = current.profileRoster;
    if (rec.roster && typeof rec.roster === "object") {
      nextRoster = createDefaultProfileRoster("maxed");
      for (const [name, val] of Object.entries(
        rec.roster as Record<string, Partial<OperatorProfileEntry>>
      )) {
        if (nextRoster[name]) {
          nextRoster[name] = sanitizeProfileEntry({ ...val, name });
        }
      }
      nextCfg = {
        ...nextCfg,
        operators: profileRosterToSolverEntries(nextRoster),
      };
    } else if (rec.dijiang && typeof rec.dijiang === "object") {
      nextRoster = mergeSolverEntriesIntoProfile(nextRoster, nextCfg.operators);
    }

    const nextInv =
      rec.inventory && typeof rec.inventory === "object"
        ? sanitizeInventoryMap(rec.inventory)
        : current.sharedInventory;

    let nextPlanner = current.plannerState;
    if (rec.planner && typeof rec.planner === "object") {
      const pl = rec.planner as Partial<PlannerState>;
      nextPlanner = {
        ...current.plannerState,
        goals: Array.isArray(pl.goals)
          ? pl.goals
              .filter((g): g is UpgradeGoal => Boolean(g && typeof g === "object"))
              .map(sanitizeGoal)
          : current.plannerState.goals,
        dailySanity: Math.max(
          40,
          Number(pl.dailySanity) || current.plannerState.dailySanity
        ),
        includeBaseOutput: pl.includeBaseOutput !== false,
      };
    }

    let nextEssence = current.essenceState;
    if (rec.essence && typeof rec.essence === "object") {
      const es = rec.essence as Partial<EssencePlannerState>;
      if (Array.isArray(es.selectedWeaponIds)) {
        nextEssence = {
          selectedWeaponIds: es.selectedWeaponIds.filter(
            (id): id is string =>
              typeof id === "string" && Boolean(ESSENCE_CATALOG.weapons[id])
          ),
          graduatedWeaponIds: Array.isArray(es.graduatedWeaponIds)
            ? es.graduatedWeaponIds.filter(
                (id): id is string =>
                  typeof id === "string" && Boolean(ESSENCE_CATALOG.weapons[id])
              )
            : [],
          mode: es.mode === "raw" ? "raw" : "engrave",
          initialized: true,
        };
      }
    }

    const nextCombat =
      rec.combat && typeof rec.combat === "object"
        ? sanitizeCombatState(
            rec.combat as Partial<CombatPlannerState>,
            nextRoster
          )
        : current.combatState;

    return {
      snapshot: {
        profileRoster: nextRoster,
        sharedInventory: nextInv,
        plannerState: nextPlanner,
        essenceState: nextEssence,
        combatState: nextCombat,
        config: nextCfg,
      },
      label: "导入 efkit 档案",
      summary:
        "已导入 efkit 完整档案（名册、材料仓库、养成规划、基质、连携排轴与基建配置）",
    };
  }

  const { config: imported, summary } = parseImportedJson(
    jsonText,
    current.config
  );
  const nextRoster = mergeSolverEntriesIntoProfile(
    current.profileRoster,
    imported.operators
  );
  return {
    snapshot: {
      ...current,
      profileRoster: nextRoster,
      config: imported,
    },
    label: "导入排班配置",
    summary,
  };
}

/**
 * Updates `profileRoster`, keeps `config.operators` derived from it, and advances
 * any active `UpgradeGoal` baselines for operators whose roster entry changed.
 */
export function applyRosterUpdate(
  prev: AppSnapshot,
  nextRoster: Record<string, OperatorProfileEntry>
): AppSnapshot {
  const syncedGoals = prev.plannerState.goals.map((g) => {
    const nextEntry = nextRoster[g.operatorName];
    const prevEntry = prev.profileRoster[g.operatorName];
    if (
      !nextEntry?.owned ||
      JSON.stringify(nextEntry) === JSON.stringify(prevEntry)
    ) {
      return g;
    }
    return sanitizeGoal({
      ...g,
      curElite: nextEntry.elite,
      curLevel: nextEntry.level,
      curSkills: [...nextEntry.skills] as [number, number, number, number],
      ...(g.weaponId === nextEntry.weaponId
        ? {
            curWeaponBreak: nextEntry.weaponBreak,
            curWeaponLevel: nextEntry.weaponLevel,
          }
        : {}),
      targetElite: Math.max(g.targetElite, nextEntry.elite),
      targetLevel: Math.max(g.targetLevel, nextEntry.level),
      targetSkills: [
        Math.max(g.targetSkills[0], nextEntry.skills[0]),
        Math.max(g.targetSkills[1], nextEntry.skills[1]),
        Math.max(g.targetSkills[2], nextEntry.skills[2]),
        Math.max(g.targetSkills[3], nextEntry.skills[3]),
      ],
      ...(g.weaponId === nextEntry.weaponId
        ? {
            targetWeaponBreak: Math.max(
              g.targetWeaponBreak,
              nextEntry.weaponBreak
            ),
            targetWeaponLevel: Math.max(
              g.targetWeaponLevel,
              nextEntry.weaponLevel
            ),
          }
        : {}),
    });
  });

  return {
    ...prev,
    profileRoster: nextRoster,
    plannerState: {
      ...prev.plannerState,
      goals: syncedGoals,
    },
    config: {
      ...prev.config,
      operators: profileRosterToSolverEntries(nextRoster),
    },
  };
}

export function applySolverOperatorsUpdate(
  prev: AppSnapshot,
  operators: RosterEntry[]
): AppSnapshot {
  const nextRoster = mergeSolverEntriesIntoProfile(prev.profileRoster, operators);
  return {
    ...prev,
    profileRoster: nextRoster,
    config: {
      ...prev.config,
      operators,
    },
  };
}

export function applyMaxedAllPreset(prev: AppSnapshot): {
  snapshot: AppSnapshot;
  label: string;
  undoNotice: string;
} {
  const maxedRoster = createDefaultProfileRoster("maxed");
  const nextConfig: WorkspaceConfig = {
    ...prev.config,
    operators: createMaxedRoster(),
    levels: { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
  };
  return {
    snapshot: {
      ...prev,
      profileRoster: maxedRoster,
      config: nextConfig,
    },
    label: "全干员精四满级",
    undoNotice: `已切换全 ${CATALOG.length} 名干员（含米米诺、小刻）精四满技能 + 全设施满级`,
  };
}

export function applyGoalGraduation(
  prev: AppSnapshot,
  goal: UpgradeGoal
): AppSnapshot {
  const cost = computeGoalCost(goal);
  const prevEntry = prev.profileRoster[goal.operatorName];
  const nextEntry = sanitizeProfileEntry({
    ...prevEntry,
    name: goal.operatorName,
    owned: true,
    elite: Math.max(prevEntry?.elite ?? 0, goal.targetElite),
    level: Math.max(prevEntry?.level ?? 1, goal.targetLevel),
    skills: [
      Math.max(prevEntry?.skills[0] ?? 1, goal.targetSkills[0]),
      Math.max(prevEntry?.skills[1] ?? 1, goal.targetSkills[1]),
      Math.max(prevEntry?.skills[2] ?? 1, goal.targetSkills[2]),
      Math.max(prevEntry?.skills[3] ?? 1, goal.targetSkills[3]),
    ],
    ...(goal.includeWeapon
      ? {
          weaponId: goal.weaponId,
          weaponBreak: Math.max(
            prevEntry?.weaponBreak ?? 0,
            goal.targetWeaponBreak
          ),
          weaponLevel: Math.max(
            prevEntry?.weaponLevel ?? 1,
            goal.targetWeaponLevel
          ),
        }
      : {}),
  });
  const nextRoster = {
    ...prev.profileRoster,
    [goal.operatorName]: nextEntry,
  };

  const nextInv = { ...prev.sharedInventory };
  const deduct = (itemId: string, amount: number) => {
    if (amount <= 0) return;
    const rem = Math.max(
      0,
      Math.round(((nextInv[itemId] ?? 0) - amount) * 10) / 10
    );
    if (rem <= 0) delete nextInv[itemId];
    else nextInv[itemId] = rem;
  };
  deduct("item_expcard_stage1_high", Math.ceil(cost.combatExp / 10_000));
  deduct("item_expcard_stage2_high", Math.ceil(cost.cognitiveExp / 10_000));
  deduct("item_weapon_expcard_high", Math.ceil(cost.weaponExp / 10_000));
  deduct("item_gold", Math.round((cost.tcreds / 10_000) * 10) / 10);
  for (const [iid, cnt] of Object.entries(cost.items)) {
    deduct(iid, cnt);
  }

  return {
    ...prev,
    profileRoster: nextRoster,
    sharedInventory: nextInv,
    plannerState: {
      ...prev.plannerState,
      goals: prev.plannerState.goals.filter((g) => g.id !== goal.id),
    },
    config: {
      ...prev.config,
      operators: profileRosterToSolverEntries(nextRoster),
    },
  };
}

export function applyTogglePlanOperator(
  prev: AppSnapshot,
  operatorName: string,
  preferredWeaponId?: string
): { snapshot: AppSnapshot; added: boolean } {
  const exists = prev.plannerState.goals.some(
    (g) => g.operatorName === operatorName
  );
  if (exists) {
    return {
      snapshot: {
        ...prev,
        plannerState: {
          ...prev.plannerState,
          goals: prev.plannerState.goals.filter(
            (g) => g.operatorName !== operatorName
          ),
        },
      },
      added: false,
    };
  }

  const entry = prev.profileRoster[operatorName];
  const preset = entry && entry.elite >= 4 ? "grad_90" : "core_m3";
  const baseGoal = createGoalFromRosterEntry(operatorName, preset, entry);
  const goal =
    preferredWeaponId && baseGoal.weaponId !== preferredWeaponId
      ? sanitizeGoal({
          ...baseGoal,
          includeWeapon: true,
          weaponId: preferredWeaponId,
        })
      : baseGoal;

  return {
    snapshot: {
      ...prev,
      plannerState: {
        ...prev.plannerState,
        goals: [goal, ...prev.plannerState.goals],
      },
    },
    added: true,
  };
}

export function applyToggleEssenceGraduated(
  prev: AppSnapshot,
  weaponId: string
): { snapshot: AppSnapshot; nowGraduated: boolean } {
  const wasGrad = prev.essenceState.graduatedWeaponIds.includes(weaponId);
  return {
    snapshot: {
      ...prev,
      essenceState: {
        ...prev.essenceState,
        graduatedWeaponIds: wasGrad
          ? prev.essenceState.graduatedWeaponIds.filter((id) => id !== weaponId)
          : [...prev.essenceState.graduatedWeaponIds, weaponId],
        initialized: true,
      },
    },
    nowGraduated: !wasGrad,
  };
}

export function applyToggleEssenceSelected(
  prev: AppSnapshot,
  weaponId: string
): { snapshot: AppSnapshot; nowInList: boolean } {
  const wasInList = prev.essenceState.selectedWeaponIds.includes(weaponId);
  return {
    snapshot: {
      ...prev,
      essenceState: {
        ...prev.essenceState,
        selectedWeaponIds: wasInList
          ? prev.essenceState.selectedWeaponIds.filter((id) => id !== weaponId)
          : [weaponId, ...prev.essenceState.selectedWeaponIds],
        initialized: true,
      },
    },
    nowInList: !wasInList,
  };
}

export function applyMergeEssenceSelected(
  prev: AppSnapshot,
  weaponIds: string[]
): { snapshot: AppSnapshot; addedCount: number } {
  const missing = weaponIds.filter(
    (id) =>
      ESSENCE_CATALOG.weapons[id] &&
      !prev.essenceState.selectedWeaponIds.includes(id)
  );
  if (missing.length === 0) {
    return { snapshot: prev, addedCount: 0 };
  }
  return {
    snapshot: {
      ...prev,
      essenceState: {
        ...prev.essenceState,
        selectedWeaponIds: [
          ...new Set([...missing, ...prev.essenceState.selectedWeaponIds]),
        ],
        initialized: true,
      },
    },
    addedCount: missing.length,
  };
}

/* --- Cross-page Derived Selectors --- */

export function selectDemandByItem(
  summary: PlannerSummary
): Record<string, number> {
  const map: Record<string, number> = {};
  for (const row of [
    ...summary.materials.currencyExp,
    ...summary.materials.growCabin,
    ...summary.materials.dungeon,
    ...summary.materials.rare,
  ]) {
    if (row.gross > 0) map[row.item.id] = row.gross;
  }
  return map;
}

export function selectPlannedGoalsByOperator(
  goals: readonly UpgradeGoal[]
): Map<string, UpgradeGoal> {
  const map = new Map<string, UpgradeGoal>();
  for (const g of goals) {
    if (!map.has(g.operatorName)) map.set(g.operatorName, g);
  }
  return map;
}

export function selectOperatorsByItem(
  goals: readonly UpgradeGoal[]
): Record<string, Array<{ name: string; count: number }>> {
  const map: Record<string, Array<{ name: string; count: number }>> = {};
  const add = (itemId: string, name: string, rawCount: number) => {
    const count = Math.round(rawCount * 10) / 10;
    if (count <= 0) return;
    if (!map[itemId]) map[itemId] = [];
    const existing = map[itemId].find((x) => x.name === name);
    if (existing) {
      existing.count = Math.round((existing.count + count) * 10) / 10;
    } else {
      map[itemId].push({ name, count });
    }
  };

  for (const g of goals) {
    if (!g.enabled) continue;
    const cost = computeGoalCost(g);
    add("item_gold", g.operatorName, cost.tcreds / 10_000);
    add(
      "item_expcard_stage1_high",
      g.operatorName,
      Math.ceil(cost.combatExp / 10_000)
    );
    add(
      "item_expcard_stage2_high",
      g.operatorName,
      Math.ceil(cost.cognitiveExp / 10_000)
    );
    if (g.includeWeapon) {
      add(
        "item_weapon_expcard_high",
        g.operatorName,
        Math.ceil(cost.weaponExp / 10_000)
      );
    }
    for (const [iid, cnt] of Object.entries(cost.items)) {
      add(iid, g.operatorName, cnt);
    }
  }

  for (const list of Object.values(map)) {
    list.sort((a, b) => b.count - a.count);
  }
  return map;
}

export function selectPlannerWeaponIds(
  goals: readonly UpgradeGoal[]
): string[] {
  return goals
    .filter((g) => g.enabled && g.includeWeapon && g.weaponId)
    .map((g) => g.weaponId);
}

export function selectRosterWeaponIds(
  roster: Record<string, OperatorProfileEntry>
): string[] {
  return Object.values(roster)
    .filter((e) => e.owned && e.weaponId)
    .map((e) => e.weaponId);
}
