import { loadJsonModule } from "#lib/utils/json";
import {
  resolveOperatorId,
  resolveOperatorPortrait,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { compareOperatorsDefault } from "#lib/domains/operators/sort";
import { EMPTY_CELL } from "#lib/utils/format";
import type { Category, OperatorInput, RosterSolverEntry } from "./types";

export interface CatalogSkill {
  skillId: string;
  slot: number;
  level: number;
  roomType: number;
  roomName: string;
  name: string;
  desc: string;
  icon: string;
  unlock: number;
  effectKey: string;
  rate: number;
  clueIndex: number;
  clueTier: number;
}

export interface CatalogOperator {
  id: OperatorId;
  slug?: OperatorSlug;
  name: string;
  enName: string;
  rarity: number;
  profession: string;
  portrait: string;
  skills: CatalogSkill[];
}

export const CLUE_LABELS: readonly string[] = [
  "线索 1 联盟工团",
  "线索 2 环塔商会",
  "线索 3 宏山科学院",
  "线索 4 铁誓军",
  "线索 5 寂语修会",
  "线索 6 众生长地",
  "线索 7 塞什卡",
];

export const CATEGORY_LABELS: Record<Category, string> = {
  clue: "线索",
  op_exp: "干员经验",
  wp_exp: "武器经验",
  grow: "培养",
};

interface RawShipSkill {
  slot: number;
  roomType: number;
  roomName: string;
  skillId?: string;
  name: string;
  level: number;
  icon?: string;
  desc: string;
  unlock?: number;
  effect?: {
    key?: string;
    rate?: number;
    clueIndex?: number;
    tier?: number;
  };
}

interface RawOperator {
  charId: OperatorId;
  slug?: OperatorSlug;
  name: string;
  enName?: string;
  portrait?: string;
  rarity: number;
  professionName?: string;
  shipSkills?: RawShipSkill[];
}

interface RawShipData {
  operators: RawOperator[];
}

let cachedCatalog: CatalogOperator[] | null = null;
let cachedById: Map<OperatorId, CatalogOperator> | null = null;
let cachedByName: Map<string, CatalogOperator> | null = null;
let loadPromise: Promise<CatalogOperator[]> | null = null;

function buildCatalog(raw: RawShipData): CatalogOperator[] {
  return raw.operators
    .filter((op) => Array.isArray(op.shipSkills) && op.shipSkills.length > 0)
    .map((op) => ({
      id: op.charId,
      slug: op.slug,
      name: op.name,
      enName: op.enName ?? op.name,
      rarity: op.rarity,
      profession: op.professionName ?? "",
      portrait: op.portrait ?? resolveOperatorPortrait(op.charId),
      skills: (op.shipSkills ?? []).map((s) => {
        const slot = Number(s.slot) === 1 ? 1 : 2;
        const tier = Number(s.effect?.tier) === 2 ? 2 : 1;
        const derivedUnlock =
          typeof s.unlock === "number"
            ? s.unlock
            : slot === 1
              ? tier === 1
                ? 1
                : 3
              : tier === 1
                ? 2
                : 4;
        return {
          skillId: s.skillId ?? `spaceship_skill_${op.charId}_${slot}_${s.level}`,
          slot,
          level: Number(s.level) || 1,
          roomType: s.roomType,
          roomName: s.roomName,
          name: s.name,
          desc: s.desc.replace(/<[^>]*>/g, ""),
          icon: s.icon ? `/images/skills/${s.icon}.png` : "",
          unlock: derivedUnlock,
          effectKey: s.effect?.key ?? "",
          rate: Number(s.effect?.rate) || 0,
          clueIndex: Number(s.effect?.clueIndex) || 0,
          clueTier: s.effect?.key === "ClueProbabilityUp" ? tier : 0,
        };
      }),
    }))
    .sort(compareOperatorsDefault);
}

export async function ensureShipCatalog(): Promise<CatalogOperator[]> {
  if (cachedCatalog) return cachedCatalog;
  if (!loadPromise) {
    loadPromise = loadJsonModule<RawShipData>(() => import("#lib/data/ship-data.json"))
      .then((raw) => {
        const list = buildCatalog(raw);
        cachedCatalog = list;
        cachedById = new Map(list.map((op) => [op.id, op]));
        cachedByName = new Map(list.map((op) => [op.name, op]));
        return list;
      })
      .catch((err: unknown) => {
        loadPromise = null;
        throw err;
      });
  }
  return loadPromise;
}

export function isShipCatalogLoaded(): boolean {
  return cachedCatalog !== null;
}

export function getShipCatalog(): CatalogOperator[] {
  if (!cachedCatalog) {
    throw new Error("Ship catalog not loaded. Call ensureShipCatalog() first.");
  }
  return cachedCatalog;
}

export function getShipCatalogOperator(
  idOrName: string | null | undefined,
): CatalogOperator | undefined {
  if (!cachedById || !cachedByName) {
    throw new Error("Ship catalog not loaded. Call ensureShipCatalog() first.");
  }
  const id = resolveOperatorId(idOrName);
  if (id) return cachedById.get(id);
  return idOrName ? cachedByName.get(idOrName) : undefined;
}

export function maxSkillNodesFor(op: CatalogOperator, elite: number): string[] {
  const topBySlot = new Map<number, CatalogSkill>();
  for (const s of op.skills) {
    if (s.unlock > elite) continue;
    const prev = topBySlot.get(s.slot);
    if (!prev || s.level > prev.level) {
      topBySlot.set(s.slot, s);
    }
  }
  return [...topBySlot.values()].map((s) => s.skillId);
}

export function resolveOperatorForSolver(entry: RosterSolverEntry): OperatorInput | null {
  const cat = getShipCatalogOperator(entry.id) ?? getShipCatalogOperator(entry.name);
  if (!cat) return null;

  const activeSkills = Array.isArray(entry.latestSpaceshipSkillNodes)
    ? cat.skills.filter(
        (s) => s.unlock <= entry.elite && entry.latestSpaceshipSkillNodes!.includes(s.skillId),
      )
    : cat.skills.filter((s) => s.unlock <= entry.elite);

  const out: OperatorInput = {
    id: cat.id,
    name: cat.name,
    elite: entry.elite,
    center_recovery: 0,
    mfg_op_exp: 0,
    mfg_wp_exp: 0,
    mfg_mood_down: 0,
    grow_crystal: 0,
    grow_fungus: 0,
    grow_mineral: 0,
    grow_mood_down: 0,
    guest_efficiency: 0,
    guest_mood_down: 0,
    clue_index: 0,
    clue_tier: 0,
  };

  for (const s of activeSkills) {
    if (s.roomType === 0 && s.effectKey === "MoodRecoveryAll") {
      out.center_recovery = Math.max(out.center_recovery, s.rate);
    } else if (s.roomType === 1 && s.effectKey === "RoomMoodConsumeDown") {
      out.mfg_mood_down = Math.max(out.mfg_mood_down, s.rate);
    } else if (s.roomType === 1 && s.effectKey === "ManufactureEfficiencyUp") {
      if (s.desc.includes("干员经验")) out.mfg_op_exp = Math.max(out.mfg_op_exp, s.rate);
      else if (s.desc.includes("武器经验")) out.mfg_wp_exp = Math.max(out.mfg_wp_exp, s.rate);
    } else if (s.roomType === 2 && s.effectKey === "RoomMoodConsumeDown") {
      out.grow_mood_down = Math.max(out.grow_mood_down, s.rate);
    } else if (s.roomType === 2 && s.effectKey === "GrowSpeedUp") {
      if (s.desc.includes("晶植")) out.grow_crystal = Math.max(out.grow_crystal, s.rate);
      else if (s.desc.includes("菌类")) out.grow_fungus = Math.max(out.grow_fungus, s.rate);
      else if (s.desc.includes("矿物")) out.grow_mineral = Math.max(out.grow_mineral, s.rate);
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueEfficiencyUp") {
      out.guest_efficiency = Math.max(out.guest_efficiency, s.rate);
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "RoomMoodConsumeDown") {
      out.guest_mood_down = Math.max(out.guest_mood_down, s.rate);
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueProbabilityUp") {
      if (s.clueIndex >= 1 && s.clueIndex <= 7 && s.clueTier > out.clue_tier) {
        out.clue_index = s.clueIndex;
        out.clue_tier = s.clueTier;
      }
    }
  }

  return out;
}

export function operatorTagSummary(op: CatalogOperator): string[] {
  const tags: string[] = [];
  const seen = new Set<string>();
  for (const s of op.skills) {
    let label = "";
    if (s.roomType === 0 && s.effectKey === "MoodRecoveryAll") label = "中枢恢复";
    else if (s.roomType === 1 && s.effectKey === "ManufactureEfficiencyUp")
      label = s.desc.includes("干员") ? "干员经验" : "武器经验";
    else if (s.roomType === 1 && s.effectKey === "RoomMoodConsumeDown") label = "制造减耗";
    else if (s.roomType === 2 && s.effectKey === "GrowSpeedUp")
      label = s.desc.includes("晶植") ? "晶植" : s.desc.includes("菌类") ? "菌类" : "矿物";
    else if (s.roomType === 2 && s.effectKey === "RoomMoodConsumeDown") label = "培养减耗";
    else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueEfficiencyUp")
      label = "线索效率";
    else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "RoomMoodConsumeDown")
      label = "会客减耗";
    else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueProbabilityUp")
      label = `线索${s.clueIndex}`;
    if (label && !seen.has(label)) {
      seen.add(label);
      tags.push(label);
    }
  }
  return tags;
}

/**
 * Concise, room-relevant skill label for an operator chip inside a specific room.
 * Guaranteed short (3-6 chars) so it never truncates at desktop widths.
 */
export function operatorRoomTag(
  op: CatalogOperator,
  roomKey: string,
  roomCategory?: Category,
): string {
  if (roomKey === "center") {
    let bestRec = 0;
    for (const s of op.skills) {
      if (s.roomType === 0 && s.effectKey === "MoodRecoveryAll") {
        bestRec = Math.max(bestRec, s.rate);
      }
    }
    if (bestRec > 0) return `回心情 +${Math.round(bestRec * 100)}%`;
    return "中枢轮值";
  }

  if (roomKey === "guest") {
    let hasEff = false;
    let hasDown = false;
    let clueIdx = 0;
    for (const s of op.skills) {
      if (s.roomType !== 3 && s.roomType !== 5) continue;
      if (s.effectKey === "ClueEfficiencyUp") hasEff = true;
      else if (s.effectKey === "RoomMoodConsumeDown") hasDown = true;
      else if (s.effectKey === "ClueProbabilityUp" && s.clueIndex > 0) clueIdx = s.clueIndex;
    }
    if (hasEff && hasDown) return "效率+减耗";
    if (hasEff && clueIdx > 0) return `效率+线索${clueIdx}`;
    if (hasDown && clueIdx > 0) return `减耗+线索${clueIdx}`;
    if (hasEff) return "线索效率";
    if (hasDown) return "会客减耗";
    if (clueIdx > 0) return `线索${clueIdx}概率`;
    return "辅助位";
  }

  if (roomKey === "mfg1" || roomKey === "mfg2") {
    let hasMatchEff = false;
    let hasDown = false;
    for (const s of op.skills) {
      if (s.roomType !== 1) continue;
      if (s.effectKey === "ManufactureEfficiencyUp") {
        if (roomCategory === "op_exp" && s.desc.includes("干员")) hasMatchEff = true;
        if (roomCategory === "wp_exp" && s.desc.includes("武器")) hasMatchEff = true;
      } else if (s.effectKey === "RoomMoodConsumeDown") {
        hasDown = true;
      }
    }
    if (hasMatchEff && hasDown) return "效率+减耗";
    if (hasMatchEff) return roomCategory === "wp_exp" ? "武器经验" : "干员经验";
    if (hasDown) return "制造减耗";
    return "辅助位";
  }

  if (roomKey === "grow") {
    let kind = "";
    let hasDown = false;
    for (const s of op.skills) {
      if (s.roomType !== 2) continue;
      if (s.effectKey === "GrowSpeedUp") {
        kind = s.desc.includes("晶植") ? "晶植" : s.desc.includes("菌类") ? "菌类" : "矿物";
      } else if (s.effectKey === "RoomMoodConsumeDown") {
        hasDown = true;
      }
    }
    if (kind && hasDown) return `${kind}+减耗`;
    if (kind) return `${kind}培养`;
    if (hasDown) return "培养减耗";
    return "辅助位";
  }

  return operatorTagSummary(op)[0] ?? EMPTY_CELL;
}
