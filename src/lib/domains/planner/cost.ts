import {
  getShipCatalogOperator,
  isShipCatalogLoaded,
  maxSkillNodesFor,
  type CatalogSkill,
} from "#lib/domains/dijiang/catalog";
import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import type { WeaponProgressMap } from "#lib/domains/roster/weapons";
import {
  getForesightOperator,
  getForesightWeapon,
  getPlannerCatalog,
  getPlannerOperator,
  hasPlannerWeapon,
  type CatalogItem,
  type OperatorNodeCost,
} from "./catalog";
import {
  COGNITIVE_EQUIV_FACTOR,
  CURRENCY_EXP_STAGES,
  CURRENCY_EXP_UNIT_VALUE,
  EXP_EQUIV_PER_SANITY,
  TCREDS_PER_SANITY,
} from "./constants";
import {
  resolveGoalWithRoster,
  type ForesightGoal,
  type UpgradeGoal,
} from "./goal";

export function expToBooks(exp: number): number {
  return exp > 0 ? Math.ceil(exp / CURRENCY_EXP_UNIT_VALUE) : 0;
}

export function computeItemEquivalentSanity(
  meta: CatalogItem | undefined,
  count: number,
): number {
  if (!meta || count <= 0) return 0;
  if (meta.dungeon && meta.dungeon.yield > 0) {
    return (count / meta.dungeon.yield) * meta.dungeon.stamina;
  }
  if (meta.boss && meta.boss.yield > 0) {
    return (count / meta.boss.yield) * meta.boss.stamina;
  }
  return 0;
}

/**
 * Resolves the highest currently active level per base-skill slot for `rosterEntry`.
 * When `latestSpaceshipSkillNodes` is explicitly present (including `[]`), diffs against
 * the explicit active nodes; when omitted (`undefined`) on an owned operator, assumes all
 * nodes unlocked at `rosterEntry.elite`.
 */
function resolveCurrentBaseSkillLevels(
  operatorId: OperatorId,
  baseSkills: readonly OperatorNodeCost[],
  rosterEntry?: OperatorProfileEntry,
): Map<number, number> {
  const levels = new Map<number, number>();
  if (!rosterEntry?.owned) return levels;

  const activeNodes = rosterEntry.latestSpaceshipSkillNodes;
  if (Array.isArray(activeNodes)) {
    const activeSet = new Set(activeNodes);
    const shipOp = isShipCatalogLoaded() ? getShipCatalogOperator(operatorId) : undefined;
    if (shipOp) {
      for (const s of shipOp.skills) {
        if (s.unlock <= rosterEntry.elite && activeSet.has(s.skillId)) {
          levels.set(s.slot, Math.max(levels.get(s.slot) ?? 0, s.level));
        }
      }
    } else {
      for (const sid of activeNodes) {
        const match = /_(\d+)_(\d+)$/.exec(sid);
        if (!match) continue;
        const slot = Number(match[1]);
        const lv = Number(match[2]);
        const node = baseSkills.find((n) => n.slot === slot && n.level === lv);
        if (node && node.breakStage <= rosterEntry.elite) {
          levels.set(slot, Math.max(levels.get(slot) ?? 0, lv));
        }
      }
    }
    return levels;
  }

  for (const n of baseSkills) {
    if (n.breakStage <= rosterEntry.elite && n.slot != null && n.level != null) {
      levels.set(n.slot, Math.max(levels.get(n.slot) ?? 0, n.level));
    }
  }
  return levels;
}

/**
 * Computes the post-graduation `latestSpaceshipSkillNodes` for `rosterStore`.
 * - When `includeBaseSkills` is `true`, advances every slot up to `targetElite` without downgrading.
 * - When `includeBaseSkills` is `false`, preserves the operator's pre-graduation active nodes so
 *   unpaid base-skill nodes are not silently granted.
 */
export function resolveGraduatedSpaceshipSkillNodes(
  operatorId: OperatorId,
  targetElite: number,
  includeBaseSkills: boolean,
  prevEntry?: OperatorProfileEntry,
): string[] | undefined {
  if (!isShipCatalogLoaded()) {
    return prevEntry?.latestSpaceshipSkillNodes;
  }
  const shipOp = getShipCatalogOperator(operatorId);
  if (!shipOp) {
    return prevEntry?.latestSpaceshipSkillNodes;
  }

  const skillById = new Map<string, CatalogSkill>(
    shipOp.skills.map((s) => [s.skillId, s]),
  );

  const currentNodes: string[] = !prevEntry?.owned
    ? []
    : Array.isArray(prevEntry.latestSpaceshipSkillNodes)
      ? prevEntry.latestSpaceshipSkillNodes.filter((sid) => {
          const sk = skillById.get(sid);
          return sk !== undefined && sk.unlock <= prevEntry.elite;
        })
      : maxSkillNodesFor(shipOp, prevEntry.elite);

  if (!includeBaseSkills) {
    return currentNodes;
  }

  const targetNodes = maxSkillNodesFor(shipOp, targetElite);
  const bestBySlot = new Map<number, CatalogSkill>();
  for (const sid of [...currentNodes, ...targetNodes]) {
    const sk = skillById.get(sid);
    if (!sk || sk.unlock > targetElite) continue;
    const prev = bestBySlot.get(sk.slot);
    if (!prev || sk.level > prev.level) {
      bestBySlot.set(sk.slot, sk);
    }
  }
  return [...bestBySlot.values()].map((s) => s.skillId);
}

export interface GoalCostBreakdown {
  combatExp: number;
  cognitiveExp: number;
  weaponExp: number;
  tcreds: number;
  tcredsByPart: {
    level: number;
    elite: number;
    skills: number;
    nodes: number;
    weapon: number;
  };
  /** Exact material counts (excluding EXP & T-Creds) */
  items: Record<string, number>;
  /** Equivalent sanity if everything in this goal were farmed in Protocol Space Stage V */
  sanityEquiv: number;
}

export function computeGoalCost(
  rawGoal: UpgradeGoal,
  rosterEntry?: OperatorProfileEntry,
  weapons?: Readonly<WeaponProgressMap>,
): GoalCostBreakdown {
  const goal = resolveGoalWithRoster(rawGoal, rosterEntry, weapons);
  const catalog = getPlannerCatalog();
  const op = getPlannerOperator(goal.operatorId);

  let combatExp = 0;
  let cognitiveExp = 0;
  let weaponExp = 0;
  const tcredsByPart = { level: 0, elite: 0, skills: 0, nodes: 0, weapon: 0 };
  const items: Record<string, number> = {};

  const addItems = (pairs: [string, number][]) => {
    for (const [iid, cnt] of pairs) {
      if (cnt > 0) items[iid] = (items[iid] ?? 0) + cnt;
    }
  };

  for (let lv = goal.curLevel; lv < goal.targetLevel; lv++) {
    const row = catalog.charLevelUp[lv - 1];
    if (!row) continue;
    if (lv < 60) {
      combatExp += row[0];
    } else {
      cognitiveExp += row[0];
    }
    tcredsByPart.level += row[1];
  }

  if (op) {
    for (let e = goal.curElite + 1; e <= goal.targetElite; e++) {
      const brk = op.breaks[String(e)];
      if (brk) {
        tcredsByPart.elite += brk.gold;
        addItems(brk.items);
      }
      const eq = op.equipBreaks[String(e)];
      if (eq && (goal.includeTalents || goal.includeAttributes)) {
        tcredsByPart.nodes += eq.gold;
        addItems(eq.items);
      }
    }

    for (let s = 0; s < Math.min(4, op.skills.length); s++) {
      const sk = op.skills[s];
      for (let lv = goal.curSkills[s] + 1; lv <= goal.targetSkills[s]; lv++) {
        const step = sk.levels[String(lv)];
        if (step) {
          tcredsByPart.skills += step.gold;
          addItems(step.items);
        }
      }
    }

    if (goal.includeTalents) {
      for (const n of op.talents) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
    if (goal.includeAttributes) {
      for (const n of op.attributes) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
    if (goal.includeBaseSkills && op.baseSkills.length > 0) {
      const curLevels = resolveCurrentBaseSkillLevels(
        goal.operatorId,
        op.baseSkills,
        rosterEntry,
      );
      for (const n of op.baseSkills) {
        if (n.breakStage > goal.targetElite) continue;
        if (n.slot != null && n.level != null) {
          if (n.level <= (curLevels.get(n.slot) ?? 0)) continue;
        } else if (n.breakStage <= goal.curElite) {
          continue;
        }
        tcredsByPart.nodes += n.gold;
        addItems(n.items);
      }
    }
  }

  if (goal.includeWeapon && hasPlannerWeapon(catalog, goal.weaponId)) {
    const wpn = catalog.weapons[goal.weaponId];
    const curve = catalog.weaponLevelCurves[wpn.levelTemplate] ?? [];
    for (let lv = goal.curWeaponLevel; lv < goal.targetWeaponLevel; lv++) {
      const row = curve[lv - 1];
      if (row) {
        weaponExp += row[0];
        tcredsByPart.weapon += row[1];
      }
    }
    const brkTpl = catalog.weaponBreakTemplates[wpn.breakTemplate] ?? {};
    for (let b = goal.curWeaponBreak + 1; b <= goal.targetWeaponBreak; b++) {
      const step = brkTpl[String(b)];
      if (step) {
        tcredsByPart.weapon += step.gold;
        addItems(step.items);
      }
    }
  }

  const tcreds =
    tcredsByPart.level +
    tcredsByPart.elite +
    tcredsByPart.skills +
    tcredsByPart.nodes +
    tcredsByPart.weapon;

  let matSanity = 0;
  for (const [iid, cnt] of Object.entries(items)) {
    matSanity += computeItemEquivalentSanity(catalog.items[iid], cnt);
  }

  const sanityEquiv =
    (combatExp + cognitiveExp * COGNITIVE_EQUIV_FACTOR + weaponExp) /
      EXP_EQUIV_PER_SANITY +
    tcreds / TCREDS_PER_SANITY +
    matSanity;

  return {
    combatExp,
    cognitiveExp,
    weaponExp,
    tcreds,
    tcredsByPart,
    items,
    sanityEquiv,
  };
}

export function computeForesightGoalCost(goal: ForesightGoal): GoalCostBreakdown {
  const catalog = getPlannerCatalog();
  const op = getForesightOperator(goal.charId);
  const stageKey = String(goal.stage);
  const opStage = op?.stages[stageKey];

  let combatExp = 0;
  let cognitiveExp = 0;
  let weaponExp = 0;
  const tcredsByPart = { level: 0, elite: 0, skills: 0, nodes: 0, weapon: 0 };
  const items: Record<string, number> = {};

  const addItems = (pairs: readonly [string, number][]) => {
    for (const [iid, cnt] of pairs) {
      if (cnt > 0) items[iid] = (items[iid] ?? 0) + cnt;
    }
  };

  if (opStage) {
    combatExp += opStage.combatExp;
    cognitiveExp += opStage.cognitiveExp;
    tcredsByPart.level += opStage.upGold;
    tcredsByPart.skills += opStage.skillGold;
    addItems(opStage.items);
  }

  if (goal.includeWeapon && goal.weaponId) {
    const wpn = getForesightWeapon(goal.weaponId);
    const wpnStage = wpn?.stages[stageKey];
    if (wpnStage) {
      weaponExp += wpnStage.weaponExp;
      tcredsByPart.weapon += wpnStage.gold;
      addItems(wpnStage.items);
    }
  }

  const tcreds =
    tcredsByPart.level +
    tcredsByPart.elite +
    tcredsByPart.skills +
    tcredsByPart.nodes +
    tcredsByPart.weapon;

  let matSanity = 0;
  for (const [iid, cnt] of Object.entries(items)) {
    matSanity += computeItemEquivalentSanity(catalog.items[iid], cnt);
  }

  const sanityEquiv =
    (combatExp + cognitiveExp * COGNITIVE_EQUIV_FACTOR + weaponExp) /
      EXP_EQUIV_PER_SANITY +
    tcreds / TCREDS_PER_SANITY +
    matSanity;

  return {
    combatExp,
    cognitiveExp,
    weaponExp,
    tcreds,
    tcredsByPart,
    items,
    sanityEquiv,
  };
}

/**
 * Converts a goal's cost breakdown into inventory-unit item quantities
 * (EXP books, T-Creds in `万`, and exact material counts).
 */
export function goalCostToItemAmounts(
  cost: GoalCostBreakdown,
): Record<string, number> {
  const amounts: Record<string, number> = {};
  const goldWan = Math.round((cost.tcreds / CURRENCY_EXP_UNIT_VALUE) * 10) / 10;
  if (goldWan > 0) amounts[CURRENCY_EXP_STAGES.tcreds.itemId] = goldWan;
  const combatBooks = expToBooks(cost.combatExp);
  if (combatBooks > 0) amounts[CURRENCY_EXP_STAGES.combatExp.itemId] = combatBooks;
  const cognitiveBooks = expToBooks(cost.cognitiveExp);
  if (cognitiveBooks > 0) amounts[CURRENCY_EXP_STAGES.cognitiveExp.itemId] = cognitiveBooks;
  const weaponBooks = expToBooks(cost.weaponExp);
  if (weaponBooks > 0) amounts[CURRENCY_EXP_STAGES.weaponExp.itemId] = weaponBooks;
  for (const [iid, cnt] of Object.entries(cost.items)) {
    if (cnt > 0) amounts[iid] = cnt;
  }
  return amounts;
}

export interface ItemOperatorDemand {
  operatorId: string;
  name: string;
  count: number;
  foresight?: boolean;
  portrait?: string;
}

export function selectOperatorsByItem(
  goals: readonly UpgradeGoal[],
  roster?: Partial<Record<OperatorId, OperatorProfileEntry>>,
  weapons?: Readonly<WeaponProgressMap>,
  foresightGoals?: readonly ForesightGoal[],
): Record<string, ItemOperatorDemand[]> {
  const map: Record<string, ItemOperatorDemand[]> = {};
  const add = (
    itemId: string,
    operatorId: string,
    name: string,
    rawCount: number,
    meta?: { foresight?: boolean; portrait?: string },
  ) => {
    const count = Math.round(rawCount * 10) / 10;
    if (count <= 0) return;
    if (!map[itemId]) map[itemId] = [];
    const existing = map[itemId].find((x) => x.operatorId === operatorId);
    if (existing) {
      existing.count = Math.round((existing.count + count) * 10) / 10;
    } else {
      map[itemId].push({ operatorId, name, count, ...meta });
    }
  };

  for (const g of goals) {
    if (!g.enabled) continue;
    const cost = computeGoalCost(g, roster?.[g.operatorId], weapons);
    for (const [iid, cnt] of Object.entries(goalCostToItemAmounts(cost))) {
      add(iid, g.operatorId, OPERATOR_META[g.operatorId].name, cnt);
    }
  }

  for (const fg of foresightGoals ?? []) {
    if (!fg.enabled) continue;
    const op = getForesightOperator(fg.charId);
    if (!op) continue;
    const cost = computeForesightGoalCost(fg);
    for (const [iid, cnt] of Object.entries(goalCostToItemAmounts(cost))) {
      add(iid, fg.charId, op.name, cnt, { foresight: true, portrait: op.portrait });
    }
  }

  for (const list of Object.values(map)) {
    list.sort((a, b) => b.count - a.count);
  }
  return map;
}
