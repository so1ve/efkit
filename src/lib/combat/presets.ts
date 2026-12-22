import rawPresetDefs from "../../data/combat-presets.json";
import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
  type OperatorSlug,
} from "../operators.gen";
import type { OperatorProfileEntry } from "../profile";
import { COMBAT_CATALOG, getCombatOperator, type CombatElement } from "./catalog";
import type { RoleIntent, SlotLoadoutState } from "./types";

export type SquadPresetGroup =
  | "cryst"
  | "fire"
  | "pulse"
  | "natural"
  | "physical"
  | "hybrid";

export type SquadPresetOrigin =
  | "wheelchair"
  | "meta"
  | "offmeta"
  | "budget";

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
  /** 代表不同主C或核心机制的首发配队优先展示在顶栏；同体系变体收纳至更多配队面板 */
  readonly featured: boolean;
  readonly origin: SquadPresetOrigin;
  /** 简短定位角标（如 "别礼主C"、"单金低配"、"四五星"、"带盾生存"） */
  readonly badge: string;
  /** 兼容旧字段的简短定位标签 */
  readonly tag: string;
  /** 一句话说明关键站位、锁武器或机制配合，不堆砌形容词 */
  readonly description: string;
  readonly pinnedMainControl: string | null;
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
    roster?: Record<string, OperatorProfileEntry>
  ) => [SlotLoadoutState, SlotLoadoutState, SlotLoadoutState, SlotLoadoutState];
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
  roleIntent: RoleIntent = "auto"
): string {
  if (overrideWeaponId && COMBAT_CATALOG.weapons[overrideWeaponId]) {
    return overrideWeaponId;
  }
  if (
    opId === OPERATOR_ID.kay &&
    (roleIntent === "primary_core" || roleIntent === "sub_core") &&
    COMBAT_CATALOG.weapons["wpn_lance_0011"]
  ) {
    return "wpn_lance_0011";
  }
  if (
    opId === OPERATOR_ID.arcane &&
    COMBAT_CATALOG.weapons["wpn_funnel_0016"]
  ) {
    return "wpn_funnel_0016";
  }
  const catOp = getCombatOperator(opId);
  if (!catOp) return "";
  return catOp.recommendedWeapons[0] ?? catOp.defaultWeaponId ?? "";
}

function buildMemberPreview(
  spec: SquadPresetSlotSpec,
  slotIndex: number,
  pinnedMainName: string | null
): SquadMemberPreview {
  const opId = OPERATOR_ID[spec.slug];
  const meta = OPERATOR_META[opId];
  const weaponId = resolvePreviewWeaponId(
    opId,
    spec.overrideWeaponId,
    spec.roleIntent
  );
  const wpn = COMBAT_CATALOG.weapons[weaponId];
  const isMainControl = pinnedMainName
    ? meta.name === pinnedMainName
    : slotIndex === 0;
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
  highlightedNewNames?: ReadonlySet<string>
): SquadMemberPreview[] {
  const out: SquadMemberPreview[] = [];
  for (let i = 0; i < operatorRefs.length; i++) {
    const id = resolveOperatorId(operatorRefs[i]);
    if (!id) continue;
    const meta = OPERATOR_META[id];
    const weaponId = resolvePreviewWeaponId(id);
    const wpn = COMBAT_CATALOG.weapons[weaponId];
    const isMain = mainControlOp
      ? meta.name === mainControlOp || id === resolveOperatorId(mainControlOp)
      : i === 0;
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

const RAW_PRESET_DEFS: readonly RawSquadPresetDef[] = rawPresetDefs as unknown as readonly RawSquadPresetDef[];

export function instantiateCombatSquadPresets(
  createLoadoutFn: (
    operatorIdOrName: string,
    rosterEntry?: OperatorProfileEntry,
    roleIntent?: RoleIntent,
    overrideWeaponId?: string
  ) => SlotLoadoutState
): readonly CombatSquadPreset[] {
  return RAW_PRESET_DEFS.map((def) => {
    const pinnedMainControl = def.pinnedMain
      ? OPERATOR_META[OPERATOR_ID[def.pinnedMain]].name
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
      tag: def.badge,
      description: def.description,
      pinnedMainControl,
      slots: def.slots,
      members,
      buildSquad: (roster) => {
        const mk = (spec: SquadPresetSlotSpec) => {
          const opId = OPERATOR_ID[spec.slug];
          const opName = OPERATOR_META[opId].name;
          return createLoadoutFn(
            opId,
            roster?.[opName],
            spec.roleIntent ?? "auto",
            spec.overrideWeaponId
          );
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
