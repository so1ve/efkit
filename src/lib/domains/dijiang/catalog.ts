import {
  resolveOperatorId,
  resolveOperatorPortrait,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import { compareOperatorsDefault } from "#lib/domains/operators/sort";
import { createLazyCatalog, loadJsonModule } from "#lib/utils/json";

export type ShipSkillEffect =
  | { kind: "mood_recovery_all"; rate: number }
  | { kind: "room_mood_consume_down"; rate: number }
  | { kind: "manufacture_efficiency_up"; expType: "op_exp" | "wp_exp"; rate: number }
  | { kind: "grow_speed_up"; growType: "fungus" | "crystal" | "mineral"; rate: number }
  | { kind: "clue_efficiency_up"; rate: number }
  | { kind: "clue_probability_up"; clueNo: number; tier: 1 | 2 };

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
  effect: ShipSkillEffect | null;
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
  effect?: ShipSkillEffect;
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

interface LoadedShipCatalog {
  list: CatalogOperator[];
  byId: Map<OperatorId, CatalogOperator>;
}

function buildCatalog(raw: RawShipData): LoadedShipCatalog {
  const list = raw.operators
    .filter((op) => Array.isArray(op.shipSkills) && op.shipSkills.length > 0)
    .map((op) => ({
      id: op.charId,
      slug: op.slug,
      name: op.name,
      enName: op.enName ?? op.name,
      rarity: op.rarity,
      profession: op.professionName ?? "",
      portrait: op.portrait ?? resolveOperatorPortrait(op.charId),
      skills: (op.shipSkills ?? []).map((s) => ({
        skillId: s.skillId,
        slot: Number(s.slot) === 1 ? 1 : 2,
        level: Number(s.level) || 1,
        roomType: s.roomType,
        roomName: s.roomName,
        name: s.name,
        desc: s.desc,
        icon: s.icon ? `/images/skills/${s.icon}.png` : "",
        unlock: Number(s.unlock) || 1,
        effect: s.effect ?? null,
      })),
    }))
    .sort(compareOperatorsDefault);

  return {
    list,
    byId: new Map(list.map((op) => [op.id, op])),
  };
}

const shipCatalog = createLazyCatalog<LoadedShipCatalog>(async () => {
  const raw = await loadJsonModule<RawShipData>(() => import("#lib/data/ship-data.json"));
  return buildCatalog(raw);
}, "Ship catalog not loaded. Call ensureShipCatalog() first.");

export async function ensureShipCatalog(): Promise<CatalogOperator[]> {
  return (await shipCatalog.ensure()).list;
}

export function isShipCatalogLoaded(): boolean {
  return shipCatalog.isLoaded();
}

export function getShipCatalog(): CatalogOperator[] {
  return shipCatalog.get().list;
}

export function getShipCatalogOperator(
  idOrName: string | null | undefined,
): CatalogOperator | undefined {
  const id = resolveOperatorId(idOrName);
  return id ? shipCatalog.get().byId.get(id) : undefined;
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
