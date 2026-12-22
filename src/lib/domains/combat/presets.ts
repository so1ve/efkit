import { loadJsonModule } from "#lib/utils/json";
import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "#lib/domains/operators/operators.gen";
import {
  ensureCombatCatalog,
  getCombatCatalog,
  getCombatOperator,
  isCombatCatalogLoaded,
  type CombatElement,
} from "./catalog";
import { createSlotUserInput } from "./loadout";
import type { CombatRosterEntry, RoleIntent, SlotUserInput } from "./types";

export type SquadPresetGroup =
  | "cryst"
  | "fire"
  | "pulse"
  | "natural"
  | "physical"
  | "hybrid";

export type SquadPresetOrigin = "wheelchair" | "meta" | "offmeta" | "budget";

export interface SquadPresetGroupMeta {
  readonly key: SquadPresetGroup;
  readonly label: string;
  readonly shortLabel: string;
  readonly color: string;
}

export const SQUAD_PRESET_GROUPS: readonly SquadPresetGroupMeta[] = [
  { key: "cryst", label: "寒冷", shortLabel: "寒冷", color: "#2d87b8" },
  { key: "fire", label: "灼热", shortLabel: "灼热", color: "#d94e34" },
  { key: "pulse", label: "电磁", shortLabel: "电磁", color: "#c78d0a" },
  { key: "natural", label: "自然", shortLabel: "自然", color: "#2c9665" },
  { key: "physical", label: "物理", shortLabel: "物理", color: "var(--ink-secondary)" },
  { key: "hybrid", label: "混伤 / 跨系", shortLabel: "混伤", color: "#9333ea" },
] as const;

export const SQUAD_PRESET_GROUP_BY_KEY: Record<
  SquadPresetGroup,
  SquadPresetGroupMeta
> = {
  cryst: SQUAD_PRESET_GROUPS[0],
  fire: SQUAD_PRESET_GROUPS[1],
  pulse: SQUAD_PRESET_GROUPS[2],
  natural: SQUAD_PRESET_GROUPS[3],
  physical: SQUAD_PRESET_GROUPS[4],
  hybrid: SQUAD_PRESET_GROUPS[5],
};

export interface SquadPresetSlotSpec {
  readonly slug: OperatorSlug;
  readonly roleIntent?: RoleIntent;
  readonly overrideWeaponId?: string;
}

export interface SquadMemberPreview {
  readonly slotIndex: number;
  readonly operatorId: OperatorId;
  readonly slug: OperatorSlug;
  readonly name: string;
  readonly enName: string;
  readonly portrait: string;
  readonly rarity: number;
  readonly element: CombatElement;
  readonly roleIntent: RoleIntent;
  readonly weaponId: string;
  readonly weaponName: string;
  readonly weaponIcon: string;
  readonly weaponRarity: number;
  readonly isLockedWeapon: boolean;
  readonly isMainControl: boolean;
  readonly isHighlightedNew?: boolean;
}

export interface CombatSquadPreset {
  readonly id: string;
  readonly name: string;
  readonly shortName: string;
  readonly group: SquadPresetGroup;
  readonly archetypeKey: string;
  readonly featured: boolean;
  readonly origin: SquadPresetOrigin;
  readonly badge: string;
  readonly description: string;
  readonly pinnedMainControl: OperatorId | null;
  readonly slots: readonly [
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
  ];
  readonly members: readonly [
    SquadMemberPreview,
    SquadMemberPreview,
    SquadMemberPreview,
    SquadMemberPreview,
  ];
  readonly buildSquad: (
    roster?: Readonly<Record<string, CombatRosterEntry>>,
  ) => [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
}

interface RawSquadPresetDef {
  readonly id: string;
  readonly name: string;
  readonly shortName: string;
  readonly group: SquadPresetGroup;
  readonly archetypeKey: string;
  readonly featured: boolean;
  readonly origin: SquadPresetOrigin;
  readonly badge: string;
  readonly description: string;
  readonly pinnedMain: OperatorSlug | null;
  readonly slots: readonly [
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
    SquadPresetSlotSpec,
  ];
}

function resolvePreviewWeaponId(
  opId: OperatorId,
  overrideWeaponId?: string,
): string {
  if (!isCombatCatalogLoaded()) return overrideWeaponId ?? "";
  const catalog = getCombatCatalog();
  if (overrideWeaponId && catalog.weapons[overrideWeaponId]) {
    return overrideWeaponId;
  }
  const catOp = getCombatOperator(opId);
  if (!catOp) return "";
  return catOp.recommendedWeapons[0] ?? catOp.defaultWeaponId ?? "";
}

function buildMemberPreview(
  spec: SquadPresetSlotSpec,
  slotIndex: number,
  pinnedMainId: OperatorId | null,
): SquadMemberPreview {
  const opId = OPERATOR_ID[spec.slug];
  const meta = OPERATOR_META[opId];
  const weaponId = resolvePreviewWeaponId(opId, spec.overrideWeaponId);
  const wpn = isCombatCatalogLoaded() ? getCombatCatalog().weapons[weaponId] : undefined;
  const isMainControl = pinnedMainId ? opId === pinnedMainId : slotIndex === 0;
  return {
    slotIndex,
    operatorId: opId,
    slug: spec.slug,
    name: meta.name,
    enName: meta.enName,
    portrait: meta.portrait,
    rarity: meta.rarity,
    element: meta.element as CombatElement,
    roleIntent: spec.roleIntent ?? "auto",
    weaponId,
    weaponName: wpn?.name ?? "",
    weaponIcon: wpn?.icon ?? "",
    weaponRarity: wpn?.rarity ?? meta.rarity,
    isLockedWeapon: Boolean(spec.overrideWeaponId),
    isMainControl,
  };
}

export function buildSquadMemberPreviewsFromNames(
  operatorRefs: readonly string[],
  mainControlOp?: string | null,
  highlightedNewNames?: ReadonlySet<string>,
): SquadMemberPreview[] {
  const mainId = resolveOperatorId(mainControlOp);
  const out: SquadMemberPreview[] = [];
  for (let i = 0; i < operatorRefs.length; i++) {
    const id = resolveOperatorId(operatorRefs[i]);
    if (!id) continue;
    const meta = OPERATOR_META[id];
    const weaponId = resolvePreviewWeaponId(id);
    const wpn = isCombatCatalogLoaded() ? getCombatCatalog().weapons[weaponId] : undefined;
    const isMain = mainId ? id === mainId : i === 0;
    out.push({
      slotIndex: i,
      operatorId: id,
      slug: meta.slug,
      name: meta.name,
      enName: meta.enName,
      portrait: meta.portrait,
      rarity: meta.rarity,
      element: meta.element as CombatElement,
      roleIntent: "auto",
      weaponId,
      weaponName: wpn?.name ?? "",
      weaponIcon: wpn?.icon ?? "",
      weaponRarity: wpn?.rarity ?? meta.rarity,
      isLockedWeapon: false,
      isMainControl: isMain,
      isHighlightedNew: highlightedNewNames?.has(meta.name) ?? false,
    });
  }
  return out;
}

function instantiatePresets(
  defs: readonly RawSquadPresetDef[],
): readonly CombatSquadPreset[] {
  return defs.map((def) => {
    const pinnedMainControl: OperatorId | null = def.pinnedMain
      ? OPERATOR_ID[def.pinnedMain]
      : null;
    const members = [
      buildMemberPreview(def.slots[0], 0, pinnedMainControl),
      buildMemberPreview(def.slots[1], 1, pinnedMainControl),
      buildMemberPreview(def.slots[2], 2, pinnedMainControl),
      buildMemberPreview(def.slots[3], 3, pinnedMainControl),
    ] as const;
    return {
      id: def.id,
      name: def.name,
      shortName: def.shortName,
      group: def.group,
      archetypeKey: def.archetypeKey,
      featured: def.featured,
      origin: def.origin,
      badge: def.badge,
      description: def.description,
      pinnedMainControl,
      slots: def.slots,
      members,
      buildSquad: (roster) => {
        const mk = (spec: SquadPresetSlotSpec): SlotUserInput => {
          const opId = OPERATOR_ID[spec.slug];
          const opName = OPERATOR_META[opId].name;
          return createSlotUserInput(opId, {
            rosterEntry: roster?.[opId] ?? roster?.[opName],
            roleIntent: spec.roleIntent ?? "auto",
            weaponOverride: spec.overrideWeaponId ?? null,
          });
        };
        return [
          mk(def.slots[0]),
          mk(def.slots[1]),
          mk(def.slots[2]),
          mk(def.slots[3]),
        ];
      },
    };
  });
}

let presetsCache: readonly CombatSquadPreset[] | null = null;
let featuredCache: readonly CombatSquadPreset[] | null = null;
let presetByIdCache: Map<string, CombatSquadPreset> | null = null;
let presetsPromise: Promise<readonly CombatSquadPreset[]> | null = null;

export async function ensureCombatPresets(): Promise<readonly CombatSquadPreset[]> {
  if (presetsCache) return presetsCache;
  if (!presetsPromise) {
    presetsPromise = Promise.all([
      ensureCombatCatalog(),
      loadJsonModule<readonly RawSquadPresetDef[]>(() => import("#lib/data/combat-presets.json")),
    ])
      .then(([, defs]) => {
        const built = instantiatePresets(defs);
        presetsCache = built;
        featuredCache = built.filter((p) => p.featured);
        presetByIdCache = new Map(built.map((p) => [p.id, p]));
        return built;
      })
      .catch((err: unknown) => {
        presetsPromise = null;
        throw err;
      });
  }
  return presetsPromise;
}

export function isCombatPresetsLoaded(): boolean {
  return presetsCache !== null;
}

export function getCombatPresets(): readonly CombatSquadPreset[] {
  if (!presetsCache) {
    throw new Error("Combat presets not loaded; call ensureCombatPresets() first");
  }
  return presetsCache;
}

export function getFeaturedCombatPresets(): readonly CombatSquadPreset[] {
  return featuredCache ?? [];
}

export function getCombatPresetById(id: string): CombatSquadPreset | undefined {
  return presetByIdCache?.get(id);
}
