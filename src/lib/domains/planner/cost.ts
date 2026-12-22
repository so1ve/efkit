import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";
import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
import { getPlannerCatalog, getPlannerOperator } from "./catalog";
import { resolveGoalWithRoster, type UpgradeGoal } from "./goal";

const COMBAT_EXP_PER_80 = 170_000;
const COGNITIVE_RAW_EXP_PER_80 = 68_000;
const TCREDS_PER_80 = 34_000;
const EXP_EQUIV_PER_SANITY = COMBAT_EXP_PER_80 / 80;
const COGNITIVE_EQUIV_FACTOR = COMBAT_EXP_PER_80 / COGNITIVE_RAW_EXP_PER_80;
const TCREDS_PER_SANITY = TCREDS_PER_80 / 80;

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
): GoalCostBreakdown {
  const goal = resolveGoalWithRoster(rawGoal, rosterEntry);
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

  // 1. Operator leveling (1..90 exact table)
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
    // 2. Elite breakthroughs + equip tier breaks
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

    // 3. Four battle skills (Lv.2..12)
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

    // 4. Optional Talent / Attribute / BaseSkill nodes unlocked in (curElite, targetElite]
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
    if (goal.includeBaseSkills) {
      for (const n of op.baseSkills) {
        if (n.breakStage > goal.curElite && n.breakStage <= goal.targetElite) {
          tcredsByPart.nodes += n.gold;
          addItems(n.items);
        }
      }
    }
  }

  // 5. Companion weapon exact leveling & tuning breakthroughs
  if (goal.includeWeapon && goal.weaponId) {
    const wpn = catalog.weapons[goal.weaponId];
    if (wpn) {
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
  }

  const tcreds =
    tcredsByPart.level +
    tcredsByPart.elite +
    tcredsByPart.skills +
    tcredsByPart.nodes +
    tcredsByPart.weapon;

  // Equivalent sanity (EXP + T-Creds + farmable dungeon mats + boss hunter mats)
  let matSanity = 0;
  for (const [iid, cnt] of Object.entries(items)) {
    const meta = catalog.items[iid];
    if (meta?.dungeon) {
      matSanity += (cnt / meta.dungeon.yield) * meta.dungeon.stamina;
    } else if (iid.startsWith("item_char_skill_specialize_")) {
      matSanity += (cnt / 3) * 120;
    }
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

export interface ItemOperatorDemand {
  operatorId: OperatorId;
  name: string;
  count: number;
}

export function selectOperatorsByItem(
  goals: readonly UpgradeGoal[],
  roster?: Partial<Record<OperatorId, OperatorProfileEntry>>,
): Record<string, ItemOperatorDemand[]> {
  const map: Record<string, ItemOperatorDemand[]> = {};
  const add = (itemId: string, operatorId: OperatorId, rawCount: number) => {
    const count = Math.round(rawCount * 10) / 10;
    if (count <= 0) return;
    if (!map[itemId]) map[itemId] = [];
    const existing = map[itemId].find((x) => x.operatorId === operatorId);
    if (existing) {
      existing.count = Math.round((existing.count + count) * 10) / 10;
    } else {
      map[itemId].push({ operatorId, name: OPERATOR_META[operatorId].name, count });
    }
  };

  for (const g of goals) {
    if (!g.enabled) continue;
    const cost = computeGoalCost(g, roster?.[g.operatorId]);
    add("item_gold", g.operatorId, cost.tcreds / 10_000);
    add("item_expcard_stage1_high", g.operatorId, Math.ceil(cost.combatExp / 10_000));
    add("item_expcard_stage2_high", g.operatorId, Math.ceil(cost.cognitiveExp / 10_000));
    if (g.includeWeapon) {
      add("item_weapon_expcard_high", g.operatorId, Math.ceil(cost.weaponExp / 10_000));
    }
    for (const [iid, cnt] of Object.entries(cost.items)) {
      add(iid, g.operatorId, cnt);
    }
  }

  for (const list of Object.values(map)) {
    list.sort((a, b) => b.count - a.count);
  }
  return map;
}
