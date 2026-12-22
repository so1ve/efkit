import { loadJsonModule } from "#lib/utils/json";
import {
  resolveOperatorId,
  resolveOperatorPortrait,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { compareOperatorsDefault } from "#lib/domains/operators/sort";
import { formatDijiangGoal } from "#lib/i18n/dijiang";
import { EMPTY_CELL } from "#lib/utils/format";
import type { Category, RoomKey } from "./types";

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
  /** 1 = 干员经验素材, 2 = 武器经验素材 */
  expType: 0 | 1 | 2;
  /** 1 = 菌类, 2 = 晶植, 3 = 矿物 */
  growType: 0 | 1 | 2 | 3;
  clueNo: number;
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

interface RawShipSkillEffect {
  type?: number;
  key?: string;
  rate?: number;
  expType?: number;
  growType?: number;
  clueNo?: number;
  tier?: number;
}

interface RawShipSkill {
  slot: number;
  roomType: number;
  roomName: string;
  skillId: string;
  name: string;
  level: number;
  icon?: string;
  desc: string;
  unlock: number;
  effect?: RawShipSkillEffect;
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
        const rawExp = Number(s.effect?.expType);
        const expType: 0 | 1 | 2 = rawExp === 1 || rawExp === 2 ? rawExp : 0;
        const rawGrow = Number(s.effect?.growType);
        const growType: 0 | 1 | 2 | 3 =
          rawGrow === 1 || rawGrow === 2 || rawGrow === 3 ? rawGrow : 0;
        const clueNo = Number(s.effect?.clueNo) || 0;
        const clueTier =
          s.effect?.key === "ClueProbabilityUp"
            ? Number(s.effect?.tier) === 2
              ? 2
              : 1
            : 0;
        return {
          skillId: s.skillId,
          slot,
          level: Number(s.level) || 1,
          roomType: s.roomType,
          roomName: s.roomName,
          name: s.name,
          desc: s.desc,
          icon: s.icon ? `/images/skills/${s.icon}.png` : "",
          unlock: Number(s.unlock) || 1,
          effectKey: s.effect?.key ?? "",
          rate: Number(s.effect?.rate) || 0,
          expType,
          growType,
          clueNo,
          clueTier,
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
  if (!cachedById) {
    throw new Error("Ship catalog not loaded. Call ensureShipCatalog() first.");
  }
  const id = resolveOperatorId(idOrName);
  return id ? cachedById.get(id) : undefined;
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

function growTypeLabel(growType: 0 | 1 | 2 | 3): string {
  if (growType === 2) return formatDijiangGoal("crystal");
  if (growType === 1) return formatDijiangGoal("fungus");
  if (growType === 3) return formatDijiangGoal("mineral");
  return "";
}

export function operatorTagSummary(op: CatalogOperator): string[] {
  const tags: string[] = [];
  const seen = new Set<string>();
  for (const s of op.skills) {
    let label = "";
    if (s.roomType === 0 && s.effectKey === "MoodRecoveryAll") {
      label = "中枢恢复";
    } else if (s.roomType === 1 && s.effectKey === "ManufactureEfficiencyUp") {
      label =
        s.expType === 1
          ? formatDijiangGoal("op_exp")
          : s.expType === 2
            ? formatDijiangGoal("wp_exp")
            : "";
    } else if (s.roomType === 1 && s.effectKey === "RoomMoodConsumeDown") {
      label = "制造减耗";
    } else if (s.roomType === 2 && s.effectKey === "GrowSpeedUp") {
      label = growTypeLabel(s.growType);
    } else if (s.roomType === 2 && s.effectKey === "RoomMoodConsumeDown") {
      label = "培养减耗";
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueEfficiencyUp") {
      label = "线索效率";
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "RoomMoodConsumeDown") {
      label = "会客减耗";
    } else if ((s.roomType === 3 || s.roomType === 5) && s.effectKey === "ClueProbabilityUp") {
      label = `线索${s.clueNo}`;
    }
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
  roomKey: RoomKey,
  roomCategory?: Category,
): string {
  if (roomKey === "control_center") {
    let bestRec = 0;
    for (const s of op.skills) {
      if (s.roomType === 0 && s.effectKey === "MoodRecoveryAll") {
        bestRec = Math.max(bestRec, s.rate);
      }
    }
    if (bestRec > 0) return `回心情 +${Math.round(bestRec * 100)}%`;
    return "中枢轮值";
  }

  if (roomKey === "reception") {
    let hasEff = false;
    let hasDown = false;
    let clueNo = 0;
    for (const s of op.skills) {
      if (s.roomType !== 3 && s.roomType !== 5) continue;
      if (s.effectKey === "ClueEfficiencyUp") hasEff = true;
      else if (s.effectKey === "RoomMoodConsumeDown") hasDown = true;
      else if (s.effectKey === "ClueProbabilityUp" && s.clueNo > 0) clueNo = s.clueNo;
    }
    if (hasEff && hasDown) return "效率+减耗";
    if (hasEff && clueNo > 0) return `效率+线索${clueNo}`;
    if (hasDown && clueNo > 0) return `减耗+线索${clueNo}`;
    if (hasEff) return "线索效率";
    if (hasDown) return "会客减耗";
    if (clueNo > 0) return `线索${clueNo}概率`;
    return "辅助位";
  }

  if (roomKey === "manufacture1" || roomKey === "manufacture2") {
    let hasMatchEff = false;
    let hasDown = false;
    for (const s of op.skills) {
      if (s.roomType !== 1) continue;
      if (s.effectKey === "ManufactureEfficiencyUp") {
        if (roomCategory === "op_exp" && s.expType === 1) hasMatchEff = true;
        if (roomCategory === "wp_exp" && s.expType === 2) hasMatchEff = true;
      } else if (s.effectKey === "RoomMoodConsumeDown") {
        hasDown = true;
      }
    }
    if (hasMatchEff && hasDown) return "效率+减耗";
    if (hasMatchEff) {
      return roomCategory === "wp_exp"
        ? formatDijiangGoal("wp_exp")
        : formatDijiangGoal("op_exp");
    }
    if (hasDown) return "制造减耗";
    return "辅助位";
  }

  if (roomKey === "growth_chamber") {
    let kind = "";
    let hasDown = false;
    for (const s of op.skills) {
      if (s.roomType !== 2) continue;
      if (s.effectKey === "GrowSpeedUp") {
        kind = growTypeLabel(s.growType);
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
