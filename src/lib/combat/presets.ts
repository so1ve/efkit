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

const RAW_PRESET_DEFS: readonly RawSquadPresetDef[] = [
  // =========================================================================
  // 1. 寒冷 (8 套)
  // =========================================================================
  {
    id: "cryst_jsspsi_lastrite",
    name: "祀别汤诀",
    shortName: "祀别汤诀",
    group: "cryst",
    archetypeKey: "cryst_lastrite",
    featured: true,
    origin: "meta",
    badge: "别礼主C",
    description:
      "01位祀主控减连携冷却并开笔意记伤，汤汤水阵下落与意诀复制攒满4层寒冷，别礼噬冬接终结技。",
    pinnedMain: "si",
    slots: [
      { slug: "si" },
      { slug: "last_rite" },
      { slug: "tangtang" },
      { slug: "arcane" },
    ],
  },
  {
    id: "cryst_si_tangtang_carry",
    name: "祀汤诀梨",
    shortName: "祀汤诀梨",
    group: "cryst",
    archetypeKey: "cryst_tangtang",
    featured: true,
    origin: "wheelchair",
    badge: "汤汤主C",
    description:
      "01位祀主控记伤减冷却，意诀与梨诺提供增幅和充能，汤汤单核吃满拐力打水阵下落与双涡流战技。",
    pinnedMain: "si",
    slots: [
      { slug: "si" },
      { slug: "tangtang" },
      { slug: "arcane" },
      { slug: "liino" },
    ],
  },
  {
    id: "cryst_yvonne_freeze",
    name: "伊汤赛诀",
    shortName: "伊冯碎冰",
    group: "cryst",
    archetypeKey: "cryst_yvonne",
    featured: true,
    origin: "meta",
    badge: "伊冯主C",
    description:
      "伊冯战技消寒冷附着触发冻结回能，赛希与意诀挂法术增幅脆弱，开大进入冷冻射手打强化重击。",
    pinnedMain: "yvonne",
    slots: [
      { slug: "yvonne" },
      { slug: "tangtang" },
      { slug: "xaihi" },
      { slug: "arcane" },
    ],
  },
  {
    id: "cryst_lastrite_classic_gilberta",
    name: "别汤赛洁",
    shortName: "别汤赛洁",
    group: "cryst",
    archetypeKey: "cryst_lastrite",
    featured: false,
    origin: "wheelchair",
    badge: "别礼主C",
    description:
      "不占祀与诀的别礼冰队，赛希供能增幅，汤汤与洁尔佩塔在别礼大招前叠法术脆弱。",
    pinnedMain: "last_rite",
    slots: [
      { slug: "last_rite" },
      { slug: "tangtang" },
      { slug: "xaihi" },
      { slug: "gilberta" },
    ],
  },
  {
    id: "cryst_dual_lastrite_yvonne",
    name: "祀别伊汤",
    shortName: "祀别伊汤",
    group: "cryst",
    archetypeKey: "cryst_lastrite",
    featured: false,
    origin: "wheelchair",
    badge: "别礼+伊冯双C",
    description:
      "别礼与伊冯双C编队，祀20s笔意同时记录两人终结技伤害，汤汤水阵补寒冷层数。",
    pinnedMain: "si",
    slots: [
      { slug: "si" },
      { slug: "last_rite", roleIntent: "primary_core" },
      { slug: "yvonne", roleIntent: "sub_core" },
      { slug: "tangtang" },
    ],
  },
  {
    id: "cryst_lastrite_alesh_wheelchair",
    name: "别赛阿洁",
    shortName: "别赛阿洁",
    group: "cryst",
    archetypeKey: "cryst_lastrite",
    featured: false,
    origin: "wheelchair",
    badge: "无汤无祀",
    description:
      "阿列什消冰回技维持战技循环，赛希挂寒冷与增幅，洁尔佩塔补法术脆弱。",
    pinnedMain: "last_rite",
    slots: [
      { slug: "last_rite" },
      { slug: "xaihi" },
      { slug: "alesh" },
      { slug: "gilberta" },
    ],
  },
  {
    id: "cryst_yvonne_alesh_freeze",
    name: "伊赛阿诀",
    shortName: "伊赛阿诀",
    group: "cryst",
    archetypeKey: "cryst_yvonne",
    featured: false,
    origin: "wheelchair",
    badge: "无汤伊冯",
    description:
      "阿列什回技支撑伊冯高频放战技冻结回能，意诀复制寒冷层数并补破晦增幅。",
    pinnedMain: "yvonne",
    slots: [
      { slug: "yvonne" },
      { slug: "xaihi" },
      { slug: "alesh" },
      { slug: "arcane" },
    ],
  },
  {
    id: "cryst_budget_estella_aurora",
    name: "埃阿昼赛",
    shortName: "埃阿昼赛",
    group: "cryst",
    archetypeKey: "cryst_yvonne",
    featured: false,
    origin: "budget",
    badge: "四五星低配",
    description:
      "零六星寒冷队，昼雪提供护盾，阿列什回技，赛希增幅埃特拉打冻结碎冰。",
    pinnedMain: "estella",
    slots: [
      { slug: "estella", roleIntent: "primary_core" },
      { slug: "alesh" },
      { slug: "snowshine" },
      { slug: "xaihi" },
    ],
  },

  // =========================================================================
  // 2. 灼热 (6 套)
  // =========================================================================
  {
    id: "fire_laevat_jsspsi",
    name: "莱祀卡诀",
    shortName: "莱万汀火队",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: true,
    origin: "meta",
    badge: "莱万汀主C",
    description:
      "01位莱万汀使祀战技转挂灼热，配合意诀复制与重击叠4层熔火，卡缪吸火衔接大招0技力追猎。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "si" },
      { slug: "camille" },
      { slug: "arcane" },
    ],
  },
  {
    id: "fire_laevat_wolf_gilberta",
    name: "莱狼洁秋",
    shortName: "莱狼洁秋",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: false,
    origin: "wheelchair",
    badge: "常规火队",
    description:
      "狼卫锁辅助挂灼热不放战技吞火，秋栗回技，洁尔佩塔在莱万汀强化战技前开大挂法术脆弱。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "wulfgard", roleIntent: "pure_support" },
      { slug: "gilberta" },
      { slug: "akekuri" },
    ],
  },
  {
    id: "fire_laevat_antal_akekuri",
    name: "莱狼安秋",
    shortName: "莱狼安秋",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: false,
    origin: "budget",
    badge: "单金低配",
    description:
      "仅需莱万汀一名六星，狼卫与秋栗挂火回技，安塔尔挂灼热脆弱。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "wulfgard", roleIntent: "pure_support" },
      { slug: "antal" },
      { slug: "akekuri" },
    ],
  },
  {
    id: "fire_laevat_ember_sustain",
    name: "莱祀卡余",
    shortName: "莱祀卡余",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: false,
    origin: "wheelchair",
    badge: "带盾生存",
    description:
      "用余烬替换诀，补充护盾治疗与倒地控制，适合高压生存环境。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "si" },
      { slug: "camille" },
      { slug: "ember" },
    ],
  },
  {
    id: "fire_laevat_liino_hyper",
    name: "莱祀梨诀",
    shortName: "莱祀梨诀",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: false,
    origin: "meta",
    badge: "三拐单核",
    description:
      "祀、梨诺与意诀三辅助保莱万汀，梨诺穿插开关战技补全队充能。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "si" },
      { slug: "liino" },
      { slug: "arcane" },
    ],
  },
  {
    id: "fire_camille_main_hunt",
    name: "卡祀秋诀",
    shortName: "卡祀秋诀",
    group: "fire",
    archetypeKey: "fire_laevat",
    featured: false,
    origin: "offmeta",
    badge: "卡缪主C",
    description:
      "卡缪驻场主C，秋栗与01火位祀高频挂火，卡缪吸火回技并在大招后打0技力追猎。",
    pinnedMain: "camille",
    slots: [
      { slug: "camille", roleIntent: "primary_core" },
      { slug: "si" },
      { slug: "akekuri" },
      { slug: "arcane" },
    ],
  },

  // =========================================================================
  // 3. 电磁 (6 套)
  // =========================================================================
  {
    id: "pulse_zhuangfy_conduct",
    name: "庄佩诀梨",
    shortName: "庄方宜电磁",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: true,
    origin: "meta",
    badge: "庄方宜主C",
    description:
      "庄方宜4+5攒满9柄青霆剑进大招，佩丽卡重击常驻导电，03意诀与04梨诺提供充能与增幅。",
    pinnedMain: "zhuang_fangyi",
    slots: [
      { slug: "zhuang_fangyi" },
      { slug: "perlica" },
      { slug: "arcane" },
      { slug: "liino" },
    ],
  },
  {
    id: "pulse_zhuangfy_arclight",
    name: "庄佩弧诀",
    shortName: "庄佩弧诀",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: false,
    origin: "wheelchair",
    badge: "弧光回技",
    description:
      "弧光替换梨诺，借佩丽卡常驻导电触发短冷却连携与消导电回技，技力更宽裕。",
    pinnedMain: "zhuang_fangyi",
    slots: [
      { slug: "zhuang_fangyi" },
      { slug: "perlica" },
      { slug: "arclight" },
      { slug: "arcane" },
    ],
  },
  {
    id: "pulse_zhuangfy_arclight_gilberta",
    name: "庄佩弧洁",
    shortName: "庄佩弧洁",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: false,
    origin: "wheelchair",
    badge: "聚怪清杂",
    description:
      "不占诀与梨诺的电磁队，洁尔佩塔提供聚怪并在万钧风雷收尾前挂法术脆弱。",
    pinnedMain: "zhuang_fangyi",
    slots: [
      { slug: "zhuang_fangyi" },
      { slug: "perlica" },
      { slug: "arclight" },
      { slug: "gilberta" },
    ],
  },
  {
    id: "pulse_minghe_hyper_thunder",
    name: "明佩诀梨",
    shortName: "明佩诀梨",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: false,
    origin: "wheelchair",
    badge: "明河主C",
    description:
      "明河纯电磁单核队，佩丽卡挂导电，意诀与04梨诺增幅明河强化战技奔霆与终结技。",
    pinnedMain: "argent_flow",
    slots: [
      { slug: "argent_flow", roleIntent: "primary_core" },
      { slug: "perlica" },
      { slug: "arcane" },
      { slug: "liino" },
    ],
  },
  {
    id: "pulse_avywenna_spear",
    name: "艾弧佩安",
    shortName: "艾弧佩安",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: false,
    origin: "budget",
    badge: "四五星低配",
    description:
      "零六星电磁队，弧光回技，佩丽卡与安塔尔挂导电和电磁脆弱，艾维文娜战技回收雷枪输出。",
    pinnedMain: "avywenna",
    slots: [
      { slug: "avywenna", roleIntent: "primary_core" },
      { slug: "arclight" },
      { slug: "perlica" },
      { slug: "antal" },
    ],
  },
  {
    id: "pulse_minghe_avywenna_dual",
    name: "明艾弧梨",
    shortName: "明艾弧梨",
    group: "pulse",
    archetypeKey: "pulse_zhuangfy",
    featured: false,
    origin: "meta",
    badge: "明河+艾维双C",
    description:
      "明河与艾维文娜双电磁输出，弧光回技支撑双人战技消耗，梨诺大招覆盖爆发期。",
    pinnedMain: "argent_flow",
    slots: [
      { slug: "argent_flow", roleIntent: "primary_core" },
      { slug: "avywenna", roleIntent: "sub_core" },
      { slug: "arclight" },
      { slug: "liino" },
    ],
  },

  // =========================================================================
  // 4. 自然 (5 套)
  // =========================================================================
  {
    id: "natural_typhoeus_super",
    name: "提刻诀梨",
    shortName: "提刻诀梨",
    group: "natural",
    archetypeKey: "natural_typhoeus",
    featured: true,
    origin: "wheelchair",
    badge: "提弗洛斯主C",
    description:
      "小刻带本职武器高频挂自然并回技，意诀与梨诺提供增幅充能，提弗洛斯叠启示转猎矢输出。",
    pinnedMain: "typhoeus",
    slots: [
      { slug: "typhoeus" },
      { slug: "kay" },
      { slug: "arcane" },
      { slug: "liino" },
    ],
  },
  {
    id: "nature_jue_main",
    name: "智诀主C",
    shortName: "智诀主C",
    group: "natural",
    archetypeKey: "natural_arcane",
    featured: true,
    origin: "meta",
    badge: "诀主C",
    description:
      "01位诀锁四二式走阵诀 智，佩丽卡导电转22s腐蚀触发动火套，轮间提前引爆囹圄返技，爆发打二段大招。",
    pinnedMain: "arcane",
    slots: [
      {
        slug: "arcane",
        roleIntent: "primary_core",
        overrideWeaponId: "wpn_funnel_0016",
      },
      { slug: "perlica", roleIntent: "sub_core" },
      { slug: "gilberta" },
      { slug: "liino" },
    ],
  },
  {
    id: "natural_typhoeus_ardelia_safe",
    name: "提刻洁羊",
    shortName: "提刻洁羊",
    group: "natural",
    archetypeKey: "natural_typhoeus",
    featured: false,
    origin: "wheelchair",
    badge: "带奶生存",
    description:
      "艾尔黛拉负责群体治疗与腐蚀减抗，洁尔佩塔聚怪挂法术脆弱，小刻挂自然回技。",
    pinnedMain: "typhoeus",
    slots: [
      { slug: "typhoeus" },
      { slug: "kay" },
      { slug: "gilberta" },
      { slug: "ardelia" },
    ],
  },
  {
    id: "natural_typhoeus_fluorite_budget",
    name: "提萤赛梨",
    shortName: "提萤赛梨",
    group: "natural",
    archetypeKey: "natural_typhoeus",
    featured: false,
    origin: "budget",
    badge: "无刻低配",
    description:
      "无小刻与诀时用四星萤石延迟引爆补自然附着，赛希与梨诺提供法术增幅。",
    pinnedMain: "typhoeus",
    slots: [
      { slug: "typhoeus" },
      { slug: "fluorite" },
      { slug: "xaihi" },
      { slug: "liino" },
    ],
  },
  {
    id: "natural_kay_carry_honey",
    name: "刻洁萤梨",
    shortName: "刻洁萤梨",
    group: "natural",
    archetypeKey: "natural_typhoeus",
    featured: false,
    origin: "offmeta",
    badge: "小刻主C",
    description:
      "小刻单核驻场输出，萤石补自然附着，洁尔佩塔与梨诺提供脆弱和增幅。",
    pinnedMain: "kay",
    slots: [
      { slug: "kay", roleIntent: "primary_core" },
      { slug: "gilberta" },
      { slug: "fluorite" },
      { slug: "liino" },
    ],
  },

  // =========================================================================
  // 5. 物理 (8 套)
  // =========================================================================
  {
    id: "phys_lifeng_pograni",
    name: "管陈黎骏",
    shortName: "管理员物理",
    group: "physical",
    archetypeKey: "phys_endmin",
    featured: true,
    origin: "wheelchair",
    badge: "管理员主C",
    description:
      "陈千语与黎风叠4层破防并挂物理脆弱，骏卫消破防挂碎甲回技，管理员连携封存源石结晶接大招。",
    pinnedMain: "endministrator",
    slots: [
      { slug: "endministrator" },
      { slug: "chen_qianyu" },
      { slug: "lifeng" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "phys_mifu_minghe_crush",
    name: "弭明陈骏",
    shortName: "弭弗明河",
    group: "physical",
    archetypeKey: "phys_mifu",
    featured: true,
    origin: "meta",
    badge: "弭弗+明河",
    description:
      "弭弗打三段战技与终结技，明河终结技直挂破防与殷雷使猛击倍率提升1.2倍，骏卫碎甲回技。",
    pinnedMain: "mifu",
    slots: [
      { slug: "mifu", roleIntent: "primary_core" },
      { slug: "argent_flow", roleIntent: "sub_core" },
      { slug: "chen_qianyu" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "phys_endmin_mimino_pograni",
    name: "管陈米骏",
    shortName: "管陈米骏",
    group: "physical",
    archetypeKey: "phys_endmin",
    featured: false,
    origin: "budget",
    badge: "单金骏卫",
    description:
      "管理员主C配单六星骏卫，陈千语击飞触发米米诺连携与物理增幅，骏卫消4层破防挂碎甲回技。",
    pinnedMain: "endministrator",
    slots: [
      { slug: "endministrator" },
      { slug: "chen_qianyu" },
      { slug: "mimino" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "phys_mifu_lifeng_standard",
    name: "弭黎陈骏",
    shortName: "弭黎陈骏",
    group: "physical",
    archetypeKey: "phys_mifu",
    featured: false,
    origin: "wheelchair",
    badge: "纯物弭弗",
    description:
      "纯物理弭弗队，黎风挂物理脆弱与连击增幅，陈千语补破防，骏卫碎甲回技。",
    pinnedMain: "mifu",
    slots: [
      { slug: "mifu" },
      { slug: "lifeng" },
      { slug: "chen_qianyu" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "phys_mifu_ember_fortress",
    name: "弭骏黎余",
    shortName: "弭骏黎余",
    group: "physical",
    archetypeKey: "phys_mifu",
    featured: false,
    origin: "wheelchair",
    badge: "带盾生存",
    description:
      "余烬替换陈千语提供护盾与治疗，减少弭弗近战打三段战技时的生存压力。",
    pinnedMain: "mifu",
    slots: [
      { slug: "mifu" },
      { slug: "pogranichnik" },
      { slug: "lifeng" },
      { slug: "ember" },
    ],
  },
  {
    id: "phys_dapan_mimino_slam",
    name: "潘陈米骏",
    shortName: "潘陈米骏",
    group: "physical",
    archetypeKey: "phys_endmin",
    featured: false,
    origin: "offmeta",
    badge: "大潘主C",
    description:
      "大潘主C消耗破防层数打猛击，陈千语击飞触发米米诺连携增幅，骏卫负责回技与碎甲。",
    pinnedMain: "da_pan",
    slots: [
      { slug: "da_pan", roleIntent: "primary_core" },
      { slug: "chen_qianyu" },
      { slug: "mimino" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "phys_budget_mimino_purrche",
    name: "管陈米噗",
    shortName: "管陈米噗",
    group: "physical",
    archetypeKey: "phys_endmin",
    featured: false,
    origin: "budget",
    badge: "免费全五星",
    description:
      "无需抽卡六星，噗切娜提供护盾并补破防，米米诺提供物理增幅，管理员主C输出。",
    pinnedMain: "endministrator",
    slots: [
      { slug: "endministrator" },
      { slug: "chen_qianyu" },
      { slug: "mimino" },
      { slug: "purrchena" },
    ],
  },
  {
    id: "phys_starter_catcher_guard",
    name: "管陈卡秋",
    shortName: "管陈卡秋",
    group: "physical",
    archetypeKey: "phys_endmin",
    featured: false,
    origin: "budget",
    badge: "开荒初始队",
    description:
      "初始干员物理队，秋栗回技，卡契尔架盾减伤补破防，管理员与陈千语主输出。",
    pinnedMain: "endministrator",
    slots: [
      { slug: "endministrator" },
      { slug: "chen_qianyu" },
      { slug: "catcher" },
      { slug: "akekuri" },
    ],
  },

  // =========================================================================
  // 6. 混伤 / 跨系 (5 套)
  // =========================================================================
  {
    id: "hybrid_rossi_dual_combo",
    name: "洛佩卡安",
    shortName: "洛茜混伤",
    group: "hybrid",
    archetypeKey: "hybrid_rossi",
    featured: true,
    origin: "meta",
    badge: "洛茜主C",
    description:
      "佩丽卡与卡缪补法术附着配合洛茜物理破防，触发洛茜二段连携与物火易伤。",
    pinnedMain: "rossi",
    slots: [
      { slug: "rossi" },
      { slug: "perlica" },
      { slug: "camille" },
      { slug: "antal" },
    ],
  },
  {
    id: "nature_jet_offmeta",
    name: "小刻 J.E.T.",
    shortName: "小刻 J.E.T.",
    group: "hybrid",
    archetypeKey: "hybrid_jet",
    featured: true,
    origin: "offmeta",
    badge: "J.E.T.副C",
    description:
      "小刻锁 J.E.T. 强制触发燃烧点亮动火套当副C，意诀复制自然叠提弗洛斯启示，梨诺开关刷充能。",
    pinnedMain: "typhoeus",
    slots: [
      { slug: "typhoeus" },
      { slug: "kay", roleIntent: "auto", overrideWeaponId: "wpn_lance_0011" },
      { slug: "arcane" },
      { slug: "liino" },
    ],
  },
  {
    id: "hybrid_laevat_rossi_dream",
    name: "莱洛狼洁",
    shortName: "莱洛狼洁",
    group: "hybrid",
    archetypeKey: "hybrid_rossi",
    featured: false,
    origin: "wheelchair",
    badge: "莱万汀+洛茜",
    description:
      "洛茜挂物火易伤并借洁尔佩塔自然附着打二段连携，狼卫锁辅助挂火供莱万汀叠熔火。",
    pinnedMain: "laevatain",
    slots: [
      { slug: "laevatain" },
      { slug: "rossi" },
      { slug: "wulfgard", roleIntent: "pure_support" },
      { slug: "gilberta" },
    ],
  },
  {
    id: "hybrid_rossi_ember_wheelchair",
    name: "洛余狼骏",
    shortName: "洛余狼骏",
    group: "hybrid",
    archetypeKey: "hybrid_rossi",
    featured: false,
    origin: "offmeta",
    badge: "物火带盾",
    description:
      "不带杂色法术角色避免吞火，余烬提供护盾，骏卫4层破防挂碎甲，狼卫挂灼热配洛茜。",
    pinnedMain: "rossi",
    slots: [
      { slug: "rossi", roleIntent: "primary_core" },
      { slug: "ember" },
      { slug: "wulfgard", roleIntent: "pure_support" },
      { slug: "pogranichnik" },
    ],
  },
  {
    id: "hybrid_z7_action_team",
    name: "Z7行动组",
    shortName: "Z7行动组",
    group: "hybrid",
    archetypeKey: "hybrid_jet",
    featured: false,
    origin: "budget",
    badge: "全四星",
    description:
      "Z7行动组四星队，秋栗回技挂火，萤石挂自然，安塔尔聚焦增伤，埃特拉驻场碎冰。",
    pinnedMain: "estella",
    slots: [
      { slug: "estella", roleIntent: "primary_core" },
      { slug: "akekuri" },
      { slug: "antal" },
      { slug: "fluorite" },
    ],
  },
];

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
