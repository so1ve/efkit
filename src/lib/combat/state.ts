import {
  OPERATOR_ID,
  OPERATOR_META,
  resolveOperatorId,
  type OperatorId,
} from "../operators.gen";
import type { OperatorProfileEntry } from "../profile";
import {
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  getCombatOperator,
  timelineKindToInstructionAction,
  type AttrKey,
  type CombatElement,
  type CombatT4Equip,
  type TimelineActionKind,
} from "./catalog";
import type {
  CombatSolveV2Request,
  CueConditionKind,
  DerivedMovePolicyMode,
  DerivedPolicyEntry,
  EnemyTargetConfig,
  GearScope,
  HoldKind,
  ProgressionSource,
  ProgramInstruction,
  RoleIntent,
  ScenarioMode,
  SectionKind,
  SlotGearChoice,
  SlotLoadoutState,
  TierKey,
} from "./types";

export interface CombatPlannerState {
  version: 9;
  presetId: string;
  scenario: ScenarioMode;
  timedSeconds: number;
  activeTier: TierKey;
  progressionSource: ProgressionSource;
  gearScope: GearScope;
  /** null = 自动寻优驻场主控; string = 手动锁定驻场主控 */
  pinnedMainControl: string | null;
  squad: [
    SlotLoadoutState,
    SlotLoadoutState,
    SlotLoadoutState,
    SlotLoadoutState,
  ];
  target: EnemyTargetConfig;
  derivedPolicies: Record<string, DerivedMovePolicyMode>;
  /** null = 跟随三档自动求解推荐轴; non-null = 手排或口令导入轴 */
  customProgram: ProgramInstruction[] | null;
}

export interface CombatSquadPreset {
  id: string;
  name: string;
  tag: string;
  description: string;
  pinnedMainControl: string | null;
  buildSquad: (
    roster?: Record<string, OperatorProfileEntry>
  ) => CombatPlannerState["squad"];
}

/**
 * Weapon refinement mapping: R1 = `[9, 9, 4]` (maxed essence + base skill rank 4), R6 = `[9, 9, 9]`.
 */
export function weaponRanksFromRefine(refine: number): [number, number, number] {
  const clamped = Math.max(1, Math.min(6, Math.round(refine)));
  return [9, 9, 3 + clamped];
}

export function weaponRefineFromRanks(ranks: readonly number[]): number {
  const r2 = Number(ranks[2] ?? 4);
  return Math.max(1, Math.min(6, r2 - 3));
}

function pickSeedEquipsForSuit(
  suitId: string,
  opMainAttr: AttrKey,
  opSubAttr: AttrKey,
  preferAttr: AttrKey,
  wantCharge: boolean
): [string, string, string, string] {
  const toCap = (a: AttrKey) =>
    a === "str" ? "Str" : a === "agi" ? "Agi" : a === "wisd" ? "Wisd" : "Will";
  const preferCap = toCap(preferAttr);

  const scorePiece = (e: CombatT4Equip, wantSuit: boolean): number => {
    let s = wantSuit && e.suitId === suitId ? 1000 : 0;
    if (!wantSuit && e.suitId === "suit_generaltype") s -= 120;
    for (const m of e.mods) {
      const v3 = m.values[3] ?? m.values[0] ?? 0;
      const resolvedAttr =
        m.attr === "Main"
          ? toCap(opMainAttr)
          : m.attr === "Sub"
            ? toCap(opSubAttr)
            : m.attr;
      if (resolvedAttr === preferCap) {
        s += v3 < 2 ? v3 * 720 : v3 * 2.4;
      } else if (m.attr === "Main" && preferAttr === opMainAttr) {
        s += v3 < 2 ? v3 * 650 : v3 * 1.2;
      } else if (m.attr === "Sub") {
        s += v3 < 2 ? v3 * 220 : v3 * 0.5;
      }
      if (wantCharge && m.attr === "UltimateSpGainScalar") s += 190;
      if (!wantCharge && m.attr === "CriticalRate") s += 150;
      if (
        !wantCharge &&
        (m.attr === "AllSkillDamageIncrease" ||
          m.attr === "PhysicalDamageIncrease" ||
          m.attr === "CrystAndPulseDamageIncrease" ||
          m.attr === "FireAndNaturalDamageIncrease" ||
          m.attr === "SpellDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease")
      ) {
        s += 150;
      }
    }
    return s;
  };

  const nonGeneralOff = (part: 0 | 1 | 2) => {
    const filtered = EQUIPS_BY_PART[part].filter(
      (e) => e.suitId !== "suit_generaltype" && e.suitId !== "suit_heal01"
    );
    return filtered.length > 0 ? filtered : EQUIPS_BY_PART[part];
  };

  const bestBodySuit = [...EQUIPS_BY_PART[0]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  )[0];
  const bestHandSuit = [...EQUIPS_BY_PART[1]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  )[0];
  const edcSuitSorted = [...EQUIPS_BY_PART[2]].sort(
    (a, b) => scorePiece(b, true) - scorePiece(a, true)
  );
  const edcOffSorted = [...nonGeneralOff(2)].sort(
    (a, b) => scorePiece(b, false) - scorePiece(a, false)
  );

  const suitBodyOk = bestBodySuit?.suitId === suitId;
  const suitHandOk = bestHandSuit?.suitId === suitId;
  const body =
    (suitBodyOk
      ? bestBodySuit
      : [...nonGeneralOff(0)].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";
  const hand =
    (suitHandOk
      ? bestHandSuit
      : [...nonGeneralOff(1)].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";
  const suitHave = (suitBodyOk ? 1 : 0) + (suitHandOk ? 1 : 0);
  const suitEdcs = edcSuitSorted.filter((e) => e.suitId === suitId);
  const needEdcCount = Math.max(0, 3 - suitHave);
  const edc1 =
    (needEdcCount >= 1 && suitEdcs[0] ? suitEdcs[0] : edcOffSorted[0])?.id ??
    "";
  const edc2 =
    (needEdcCount >= 2 && (suitEdcs[1] ?? suitEdcs[0])
      ? (suitEdcs[1] ?? suitEdcs[0])
      : edcOffSorted.find((e) => e.id !== edc1) ?? edcOffSorted[0]
    )?.id ?? "";
  return [body, hand, edc1, edc2];
}

export function pickRecommendedEquipSetForSuit(
  slot: Pick<SlotLoadoutState, "operatorId" | "operatorName" | "roleIntent" | "equipIds">,
  suitId: string
): [string, string, string, string] {
  const op = getCombatOperator(slot.operatorId || slot.operatorName);
  if (!op) return [...slot.equipIds];
  const wantCharge =
    slot.roleIntent === "pure_support" ||
    suitId === "suit_atb01" ||
    suitId === "suit_usp02";
  const preferAttr: AttrKey =
    op.id === OPERATOR_ID.arcane && suitId === "suit_usp02"
      ? "will"
      : op.mainAttr;
  return pickSeedEquipsForSuit(
    suitId,
    op.mainAttr,
    op.subAttr,
    preferAttr,
    wantCharge
  );
}

const DEDICATED_SUPPORT_WEAPON_BY_OP: Partial<Record<OperatorId, string>> = {
  [OPERATOR_ID.wulfgard]: "wpn_pistol_0013",
  [OPERATOR_ID.fluorite]: "wpn_pistol_0013",
  [OPERATOR_ID.mimino]: "wpn_pistol_0013",
  [OPERATOR_ID.perlica]: "wpn_funnel_0004",
  [OPERATOR_ID.chen_qianyu]: "wpn_sword_0026",
  [OPERATOR_ID.purrchena]: "wpn_sword_0026",
  [OPERATOR_ID.akekuri]: "wpn_sword_0012",
  [OPERATOR_ID.alesh]: "wpn_sword_0020",
};

const CRUSH_FRACTURE_CARRIES = new Set<OperatorId>([
  OPERATOR_ID.endministrator,
  OPERATOR_ID.da_pan,
  OPERATOR_ID.mifu,
  OPERATOR_ID.pogranichnik,
]);

const LEGACY_POLICY_KEY_MAP: Record<string, string> = {
  jsspsi_ink_soul: "si_ink_soul",
  tang_plunge: "tangtang_plunge",
  jue_prison_detonate: "arcane_prison_detonate",
  wulfa_combo_p2: "rossi_combo_p2",
  sweetpie_pickup: "kay_pickup",
  bounda_early_bomb: "fluorite_early_bomb",
};

const LEGACY_FORM_ID_MAP: Record<string, string> = {
  ink_open: "si_ink_open",
  ink_close: "si_ink_close",
  battle_detonate: "arcane_detonate",
  combo_p2: "rossi_combo_p2",
  minghe_benting: "argent_flow_benting",
};

export function normalizeCanonicalFormId(formId?: string): string | undefined {
  if (!formId) return undefined;
  return LEGACY_FORM_ID_MAP[formId] ?? formId;
}

export function normalizeCanonicalPolicyKey(key: string): string {
  return LEGACY_POLICY_KEY_MAP[key] ?? key;
}

function defaultSeedGear(
  operatorIdOrName: string,
  roleIntent: RoleIntent,
  overrideWeaponId?: string
): {
  weaponId: string;
  equipIds: [string, string, string, string];
  weaponLocked: boolean;
} {
  const op = getCombatOperator(operatorIdOrName);
  if (!op) {
    return {
      weaponId: "",
      equipIds: ["", "", "", ""],
      weaponLocked: false,
    };
  }

  if (
    op.id === OPERATOR_ID.kay &&
    (overrideWeaponId === "wpn_lance_0011" ||
      roleIntent === "sub_core" ||
      roleIntent === "primary_core")
  ) {
    return {
      weaponId: overrideWeaponId ?? "wpn_lance_0011",
      equipIds: pickSeedEquipsForSuit(
        "suit_fire_natr01",
        op.mainAttr,
        op.subAttr,
        "str",
        false
      ),
      weaponLocked: true,
    };
  }

  const supportWpn =
    roleIntent === "pure_support"
      ? DEDICATED_SUPPORT_WEAPON_BY_OP[op.id]
      : undefined;

  const weaponId =
    (overrideWeaponId && COMBAT_CATALOG.weapons[overrideWeaponId]
      ? overrideWeaponId
      : undefined) ||
    (supportWpn && COMBAT_CATALOG.weapons[supportWpn] ? supportWpn : undefined) ||
    (op.id === OPERATOR_ID.arcane && COMBAT_CATALOG.weapons["wpn_funnel_0016"]
      ? "wpn_funnel_0016"
      : undefined) ||
    op.recommendedWeapons[0] ||
    Object.values(COMBAT_CATALOG.weapons)
      .filter((w) => w.weaponType === op.weaponType)
      .sort((a, b) => b.rarity - a.rarity)[0]?.id ||
    op.defaultWeaponId;

  let suitId = "suit_atk02";
  let wantCharge = false;
  let preferAttr: AttrKey = op.mainAttr;

  if (op.id === OPERATOR_ID.arcane) {
    if (roleIntent === "primary_core" || roleIntent === "sub_core") {
      suitId = "suit_fire_natr01";
      preferAttr = "wisd";
    } else {
      suitId = "suit_usp02";
      preferAttr = "will";
      wantCharge = true;
    }
  } else if (roleIntent === "pure_support" || op.profession === 7) {
    suitId = op.id === OPERATOR_ID.si ? "suit_atk02" : "suit_usp02";
    wantCharge = op.id !== OPERATOR_ID.si;
  } else if (op.element === "Physical") {
    suitId = CRUSH_FRACTURE_CARRIES.has(op.id)
      ? "suit_crush_fracture"
      : "suit_poise01";
  } else if (op.element === "Fire") {
    suitId = "suit_fire_natr01";
  } else if (op.element === "Pulse" || op.element === "Cryst") {
    suitId =
      op.id === OPERATOR_ID.last_rite
        ? "suit_burst01"
        : op.id === OPERATOR_ID.tangtang
          ? "suit_attri01"
          : "suit_pulse_cryst01";
  } else if (op.element === "Natural") {
    suitId =
      op.id === OPERATOR_ID.typhoeus ? "suit_spellburst" : "suit_burst01";
  }

  return {
    weaponId,
    equipIds: pickSeedEquipsForSuit(
      suitId,
      op.mainAttr,
      op.subAttr,
      preferAttr,
      wantCharge
    ),
    weaponLocked: Boolean(overrideWeaponId),
  };
}

export function syncLoadoutFromRoster(
  slot: SlotLoadoutState,
  entry?: Pick<
    OperatorProfileEntry,
    "owned" | "elite" | "level" | "skills" | "weaponId" | "weaponLevel"
  >
): SlotLoadoutState {
  if (!entry?.owned) return slot;
  const entryWpn = COMBAT_CATALOG.weapons[entry.weaponId];
  const slotOp = getCombatOperator(slot.operatorId || slot.operatorName);
  const keepLockedWpn =
    slot.weaponLocked ||
    (slotOp?.id === OPERATOR_ID.kay && slot.weaponId === "wpn_lance_0011");
  return {
    ...slot,
    elite: entry.elite,
    level: entry.level,
    skillLevels: [...entry.skills],
    weaponId:
      !keepLockedWpn &&
      entryWpn &&
      (entryWpn.rarity >= 5 || entry.weaponId !== slotOp?.defaultWeaponId)
        ? entry.weaponId
        : slot.weaponId,
    weaponLevel: Math.max(
      1,
      Math.min(90, Math.round(entry.weaponLevel) || slot.weaponLevel)
    ),
  };
}

export function createOperatorLoadout(
  operatorIdOrName: string,
  rosterEntry?: OperatorProfileEntry,
  roleIntent: RoleIntent = "auto",
  overrideWeaponId?: string
): SlotLoadoutState {
  const resolvedId = resolveOperatorId(operatorIdOrName);
  const canonicalName = resolvedId
    ? OPERATOR_META[resolvedId].name
    : operatorIdOrName;
  const seed = defaultSeedGear(
    resolvedId ?? operatorIdOrName,
    roleIntent,
    overrideWeaponId
  );
  const base: SlotLoadoutState = {
    operatorId: resolvedId ?? "",
    operatorName: canonicalName,
    level: 90,
    elite: 4,
    potential: 0,
    skillLevels: [12, 12, 12, 12],
    weaponId: seed.weaponId,
    weaponLevel: 90,
    weaponRanks: [9, 9, 4],
    equipIds: seed.equipIds,
    equipForge: 3,
    roleIntent,
    weaponLocked: seed.weaponLocked,
    equipLocked: [false, false, false, false],
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };
  return rosterEntry ? syncLoadoutFromRoster(base, rosterEntry) : base;
}

export function applyProgressionSourceToSquad(
  squad: CombatPlannerState["squad"],
  source: ProgressionSource,
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState["squad"] {
  if (source === "custom") {
    return squad.map((s) => ({ ...s })) as CombatPlannerState["squad"];
  }
  if (source === "roster") {
    return squad.map((slot) =>
      syncLoadoutFromRoster({ ...slot }, roster?.[slot.operatorName])
    ) as CombatPlannerState["squad"];
  }
  const is56 = source === "benchmark_56";
  return squad.map((slot) => ({
    ...slot,
    elite: 4,
    level: 90,
    potential: (is56 ? 5 : 0) as 0 | 1 | 2 | 3 | 4 | 5,
    skillLevels: [12, 12, 12, 12] as [number, number, number, number],
    weaponLevel: 90,
    weaponRanks: weaponRanksFromRefine(is56 ? 6 : 1),
    equipForge: 3 as const,
  })) as CombatPlannerState["squad"];
}

export function applyTierGearChoicesToSquad(
  squad: CombatPlannerState["squad"],
  choices: readonly SlotGearChoice[]
): CombatPlannerState["squad"] {
  return squad.map((slot, idx) => {
    const choice = choices.find((c) => c.slot === idx);
    if (
      !choice ||
      (choice.operatorId && slot.operatorId
        ? choice.operatorId !== slot.operatorId
        : choice.operatorName !== slot.operatorName)
    ) {
      return slot;
    }
    return {
      ...slot,
      weaponId: slot.weaponLocked ? slot.weaponId : choice.weaponId,
      equipIds: [
        slot.equipLocked[0] ? slot.equipIds[0] : choice.equipIds[0],
        slot.equipLocked[1] ? slot.equipIds[1] : choice.equipIds[1],
        slot.equipLocked[2] ? slot.equipIds[2] : choice.equipIds[2],
        slot.equipLocked[3] ? slot.equipIds[3] : choice.equipIds[3],
      ],
    };
  }) as CombatPlannerState["squad"];
}

export function buildCombatSolveV2Request(
  state: CombatPlannerState,
  roster?: Record<string, OperatorProfileEntry>,
  options?: { pinCurrentProgram?: boolean }
): CombatSolveV2Request {
  const workingSquad = applyProgressionSourceToSquad(
    state.squad,
    state.progressionSource,
    roster
  );
  const derivedPolicies: DerivedPolicyEntry[] = Object.entries(
    state.derivedPolicies
  )
    .filter(([, mode]) => mode && mode !== "auto")
    .map(([key, mode]) => ({ key: normalizeCanonicalPolicyKey(key), mode }));

  return {
    squad: workingSquad,
    target: state.target,
    scenario: state.scenario,
    timedSeconds: state.timedSeconds,
    gearScope: state.gearScope,
    pinnedMainControl: state.pinnedMainControl,
    derivedPolicies,
    pinnedProgram:
      options?.pinCurrentProgram && state.customProgram
        ? state.customProgram
        : undefined,
  };
}

export const COMBAT_SQUAD_PRESETS: readonly CombatSquadPreset[] = [
  {
    id: "cryst_jsspsi_lastrite",
    name: "祀别汤诀 冰队",
    tag: "01祀主控 + 三充一爆",
    description:
      "01号位祀主控（开大减01位20s连携CD + 笔意20s记录13%固定真伤）+ 别礼（低温脆性1.5倍寒冷脆弱三段安魂核爆）+ 汤汤（大招水阵内下落爆浪补冰）+ 诀（阵诀 意 双技能复制寒冷附着）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.si].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.si, r?.[OPERATOR_META[OPERATOR_ID.si].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.last_rite, r?.[OPERATOR_META[OPERATOR_ID.last_rite].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.tangtang, r?.[OPERATOR_META[OPERATOR_ID.tangtang].name], "sub_core"),
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "auto"),
    ],
  },
  {
    id: "fire_laevat_jsspsi",
    name: "莱万汀 火队",
    tag: "01火主控转祀挂火",
    description:
      "01号位莱万汀主控（激活祀战技转挂灼热附着 + 黄昏魔剑强化重击）+ 祀（挂火 + 36%灼热增幅 + 笔意真伤）+ 卡缪（吸火回技 + 大招派生0技力追猎）+ 诀（阵诀 意 复制灼热附着速叠熔火）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.laevatain].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.laevatain, r?.[OPERATOR_META[OPERATOR_ID.laevatain].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.si, r?.[OPERATOR_META[OPERATOR_ID.si].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.camille, r?.[OPERATOR_META[OPERATOR_ID.camille].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "auto"),
    ],
  },
  {
    id: "nature_jet_offmeta",
    name: "小刻 J.E.T.",
    tag: "邪修双核 + 意诀拐",
    description:
      "提弗洛斯主控 + 小刻（锁定 J.E.T. 强制燃烧点亮动火双乘区邪修副核）+ 诀（阵诀 意 复制自然附着速叠启示）+ 梨诺（0.25格技力穿插开关战技刷充能）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.typhoeus].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.typhoeus, r?.[OPERATOR_META[OPERATOR_ID.typhoeus].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.kay, r?.[OPERATOR_META[OPERATOR_ID.kay].name], "sub_core", "wpn_lance_0011"),
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.liino, r?.[OPERATOR_META[OPERATOR_ID.liino].name], "auto"),
    ],
  },
  {
    id: "nature_jue_main",
    name: "智诀主核",
    tag: "阵诀 智 腐蚀动火",
    description:
      "01号位诀主控（四二式 肃阵 + 动火3件，跨属性22s腐蚀 + 囹圄提前引爆返0.3格技力 + 1440%破晦诀明）+ 佩丽卡（重击闪链导电垫标）+ 洁尔佩塔（法术脆弱）+ 梨诺（高歌自然增幅）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.arcane].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "primary_core", "wpn_funnel_0016"),
      createOperatorLoadout(OPERATOR_ID.perlica, r?.[OPERATOR_META[OPERATOR_ID.perlica].name], "sub_core"),
      createOperatorLoadout(OPERATOR_ID.gilberta, r?.[OPERATOR_META[OPERATOR_ID.gilberta].name], "pure_support"),
      createOperatorLoadout(OPERATOR_ID.liino, r?.[OPERATOR_META[OPERATOR_ID.liino].name], "pure_support"),
    ],
  },
  {
    id: "pulse_zhuangfy_conduct",
    name: "庄方宜 电磁",
    tag: "高频连携雷暴",
    description:
      "庄方宜主控（破茧成雷天理合真3段重击）+ 佩丽卡（重击闪链常驻导电）+ 弧光（短CD连携 + 消导电高额回技）+ 诀（阵诀 意 复制电磁附着）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.zhuang_fangyi, r?.[OPERATOR_META[OPERATOR_ID.zhuang_fangyi].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.perlica, r?.[OPERATOR_META[OPERATOR_ID.perlica].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.arclight, r?.[OPERATOR_META[OPERATOR_ID.arclight].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "auto"),
    ],
  },
  {
    id: "cryst_yvonne_freeze",
    name: "伊冯 碎冰",
    tag: "冻结重击 + 下落爆浪",
    description:
      "伊冯主控（冰冰弹消多层冰强制冻结高额回能 + 冷冻射手碎冰核爆）+ 汤汤（水阵内下落爆浪补冰）+ 赛希（晶球法术增幅）+ 诀（阵诀 意 复制寒冷附着）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.yvonne].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.yvonne, r?.[OPERATOR_META[OPERATOR_ID.yvonne].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.tangtang, r?.[OPERATOR_META[OPERATOR_ID.tangtang].name], "sub_core"),
      createOperatorLoadout(OPERATOR_ID.xaihi, r?.[OPERATOR_META[OPERATOR_ID.xaihi].name], "pure_support"),
      createOperatorLoadout(OPERATOR_ID.arcane, r?.[OPERATOR_META[OPERATOR_ID.arcane].name], "auto"),
    ],
  },
  {
    id: "phys_lifeng_pograni",
    name: "管理员 物理",
    tag: "4破防碎甲 + 源石结晶",
    description:
      "管理员主控（连携封存源石结晶 + 80能量大招核爆）+ 陈千语（破防追击）+ 黎风（物理脆弱 + 连击增幅）+ 骏卫（消破防挂碎甲物易伤 + 高额回技）",
    pinnedMainControl: OPERATOR_META[OPERATOR_ID.endministrator].name,
    buildSquad: (r) => [
      createOperatorLoadout(OPERATOR_ID.endministrator, r?.[OPERATOR_META[OPERATOR_ID.endministrator].name], "primary_core"),
      createOperatorLoadout(OPERATOR_ID.chen_qianyu, r?.[OPERATOR_META[OPERATOR_ID.chen_qianyu].name], "auto"),
      createOperatorLoadout(OPERATOR_ID.lifeng, r?.[OPERATOR_META[OPERATOR_ID.lifeng].name], "sub_core"),
      createOperatorLoadout(OPERATOR_ID.pogranichnik, r?.[OPERATOR_META[OPERATOR_ID.pogranichnik].name], "auto"),
    ],
  },
];

const COMBAT_STORAGE_KEY = "efkit:combat:v1";

export function createDefaultCombatState(
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  const defaultEnemy = COMBAT_CATALOG.enemies[0];
  const defaultPreset = COMBAT_SQUAD_PRESETS[0];
  return {
    version: 9,
    presetId: defaultPreset.id,
    scenario: "sustained",
    timedSeconds: 45,
    activeTier: "standard",
    progressionSource: "benchmark_01",
    gearScope: "keep_weapons",
    pinnedMainControl: defaultPreset.pinnedMainControl,
    squad: defaultPreset.buildSquad(roster),
    target: {
      enemyId: defaultEnemy.id,
      level: 90,
      def: defaultEnemy.def,
      poise: defaultEnemy.poise,
      res: { ...defaultEnemy.res },
    },
    derivedPolicies: {},
    customProgram: null,
  };
}

function migrateLegacyRole(rawRole: unknown): RoleIntent {
  if (
    rawRole === "auto" ||
    rawRole === "primary_core" ||
    rawRole === "sub_core" ||
    rawRole === "pure_support"
  ) {
    return rawRole;
  }
  if (rawRole === "main_dps") return "primary_core";
  if (rawRole === "sub_dps") return "sub_core";
  return "auto";
}

function migrateLegacyTimelineToProgram(
  rawTimeline: unknown,
  squad: readonly SlotLoadoutState[]
): ProgramInstruction[] | null {
  if (!Array.isArray(rawTimeline)) return null;
  const out: ProgramInstruction[] = [];
  for (let i = 0; i < rawTimeline.length; i++) {
    const item = rawTimeline[i] as Record<string, unknown> | null;
    if (!item || typeof item !== "object") continue;

    // Already a V2 ProgramInstruction
    if (
      typeof item.action === "string" &&
      [
        "battle",
        "combo",
        "ultimate",
        "ultimate_p2",
        "plunge",
        "pickup",
        "hold",
      ].includes(item.action)
    ) {
      const rawOpRef =
        typeof item.operatorId === "string" && item.operatorId.trim()
          ? item.operatorId
          : typeof item.operatorName === "string"
            ? item.operatorName
            : (squad[0]?.operatorId || squad[0]?.operatorName || "");
      const resolvedId = resolveOperatorId(rawOpRef);
      const opName = resolvedId
        ? OPERATOR_META[resolvedId].name
        : typeof item.operatorName === "string"
          ? item.operatorName
          : (squad[0]?.operatorName ?? "");
      const slotIdx = Math.max(
        0,
        squad.findIndex(
          (s) =>
            (resolvedId && s.operatorId === resolvedId) ||
            s.operatorName === opName
        )
      );
      out.push({
        id: typeof item.id === "string" ? item.id : `m-${i}`,
        slot:
          typeof item.slot === "number"
            ? Math.max(0, Math.min(3, Math.round(item.slot)))
            : slotIdx,
        operatorId: resolvedId ?? "",
        operatorName: opName,
        action: item.action as ProgramInstruction["action"],
        formId:
          typeof item.formId === "string"
            ? normalizeCanonicalFormId(item.formId)
            : undefined,
        cue:
          typeof item.cue === "string"
            ? (item.cue as CueConditionKind)
            : "on_ready",
        cueValue:
          typeof item.cueValue === "number"
            ? Math.max(0, Math.min(12, Math.round(item.cueValue)))
            : 0,
        holdKind:
          typeof item.holdKind === "string"
            ? (item.holdKind as HoldKind)
            : undefined,
        holdMs:
          typeof item.holdMs === "number"
            ? Math.max(100, Math.min(20000, Math.round(item.holdMs)))
            : undefined,
        section:
          typeof item.section === "string"
            ? (item.section as SectionKind)
            : "charge_loop",
        loopRound:
          typeof item.loopRound === "number"
            ? Math.max(0, Math.round(item.loopRound))
            : 0,
      });
      continue;
    }

    // Legacy v1..v8 RotationStepSpec migration
    const kind = item.kind as TimelineActionKind | undefined;
    if (!kind || kind === "attack_chain") {
      // V2 automatically weaves controller normal attack chains continuously!
      continue;
    }
    if (kind === "wait_sp") {
      // Drop legacy passive SP filler steps; keep only intentional multi-second holds
      const waitSec = Number(item.waitSeconds ?? 0);
      if (waitSec < 2.5) continue;
      const opName =
        typeof item.operatorName === "string"
          ? item.operatorName
          : (squad[0]?.operatorName ?? "");
      const slotIdx = Math.max(
        0,
        squad.findIndex((s) => s.operatorName === opName)
      );
      out.push({
        id: typeof item.id === "string" ? item.id : `hold-${i}`,
        slot: slotIdx,
        operatorName: opName,
        action: "hold",
        cue: "immediate",
        cueValue: 0,
        holdKind: "custom_duration",
        holdMs: Math.round(waitSec * 1000),
        section: "burst_payoff",
        loopRound: 0,
      });
      continue;
    }

    const opName =
      typeof item.operatorName === "string"
        ? item.operatorName
        : (squad[0]?.operatorName ?? "");
    const slotIdx = squad.findIndex((s) => s.operatorName === opName);
    if (slotIdx < 0) continue;
    const mapped = timelineKindToInstructionAction(kind);
    const section: SectionKind =
      item.phase === "burst" || item.phase === "setup"
        ? "burst_payoff"
        : "charge_loop";
    out.push({
      id: typeof item.id === "string" ? item.id : `mig-${i}`,
      slot: slotIdx,
      operatorName: opName,
      action: mapped.action,
      formId: mapped.formId,
      cue: "on_ready",
      cueValue: 0,
      section,
      loopRound: 0,
    });
  }
  return out.length > 0 ? out : null;
}

/**
 * Lossless sanitizer & v1..v8 -> v9 save migrator for `efkit:combat:v1` and `efkit-archive`.
 */
export function sanitizeCombatState(
  raw: Record<string, unknown> | Partial<CombatPlannerState> | null | undefined,
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  const fallback = createDefaultCombatState(roster);
  if (!raw || typeof raw !== "object") return fallback;
  const rec = raw as Record<string, unknown>;

  const rawSquad = Array.isArray(rec.squad) ? rec.squad : null;
  const squad: CombatPlannerState["squad"] =
    rawSquad && rawSquad.length === 4
      ? (rawSquad.map((rawSlot, idx) => {
          if (!rawSlot || typeof rawSlot !== "object") {
            return fallback.squad[idx];
          }
          const s = rawSlot as Record<string, unknown>;
          const rawOpKey =
            typeof s.operatorId === "string" && s.operatorId.trim()
              ? s.operatorId
              : typeof s.operatorName === "string"
                ? s.operatorName
                : "";
          const resolvedOpId = resolveOperatorId(rawOpKey);
          if (!resolvedOpId || !COMBAT_CATALOG.operators[resolvedOpId]) {
            return fallback.squad[idx];
          }
          const opName = OPERATOR_META[resolvedOpId].name;
          const roleIntent = migrateLegacyRole(s.roleIntent ?? s.role);
          const base = createOperatorLoadout(
            resolvedOpId,
            roster?.[opName],
            roleIntent
          );
          const savedWpn =
            typeof s.weaponId === "string" && COMBAT_CATALOG.weapons[s.weaponId]
              ? s.weaponId
              : base.weaponId;
          const rawEquips = Array.isArray(s.equipIds) ? s.equipIds : [];
          const equipIds: [string, string, string, string] = [0, 1, 2, 3].map(
            (pIdx) => {
              const eid = rawEquips[pIdx];
              return typeof eid === "string" && EQUIP_BY_ID.has(eid)
                ? eid
                : base.equipIds[pIdx];
            }
          ) as [string, string, string, string];
          const rawRanks = Array.isArray(s.weaponRanks)
            ? s.weaponRanks
            : base.weaponRanks;
          const rawSkills = Array.isArray(s.skillLevels)
            ? s.skillLevels
            : base.skillLevels;
          const rawEqLock = Array.isArray(s.equipLocked)
            ? s.equipLocked
            : [false, false, false, false];

          return {
            ...base,
            operatorId: resolvedOpId,
            operatorName: opName,
            roleIntent,
            level: Math.max(
              1,
              Math.min(90, Math.round(Number(s.level) || base.level))
            ),
            elite: Math.max(
              0,
              Math.min(
                4,
                s.elite !== undefined && s.elite !== null
                  ? Math.round(Number(s.elite))
                  : base.elite
              )
            ),
            potential: Math.max(
              0,
              Math.min(5, Math.round(Number(s.potential ?? 0) || 0))
            ) as 0 | 1 | 2 | 3 | 4 | 5,
            skillLevels: [0, 1, 2, 3].map((k) =>
              Math.max(
                1,
                Math.min(
                  12,
                  Math.round(Number(rawSkills[k]) || base.skillLevels[k] || 12)
                )
              )
            ) as [number, number, number, number],
            weaponId: savedWpn,
            weaponLevel: Math.max(
              1,
              Math.min(
                90,
                Math.round(Number(s.weaponLevel) || base.weaponLevel)
              )
            ),
            weaponRanks: [0, 1, 2].map((k) =>
              Math.max(1, Math.min(9, Math.round(Number(rawRanks[k]) || 4)))
            ) as [number, number, number],
            equipIds,
            equipForge: Math.max(
              0,
              Math.min(3, Math.round(Number(s.equipForge ?? 3)))
            ) as 0 | 1 | 2 | 3,
            weaponLocked:
              typeof s.weaponLocked === "boolean"
                ? s.weaponLocked
                : resolvedOpId === OPERATOR_ID.kay && savedWpn === "wpn_lance_0011",
            equipLocked: [
              Boolean(rawEqLock[0]),
              Boolean(rawEqLock[1]),
              Boolean(rawEqLock[2]),
              Boolean(rawEqLock[3]),
            ],
            extraAtkPct: Number(s.extraAtkPct) || 0,
            extraElemDmg: Number(s.extraElemDmg) || 0,
            extraCritRate: Number(s.extraCritRate) || 0,
            extraCritDmg: Number(s.extraCritDmg) || 0,
            extraUltCharge: Number(s.extraUltCharge) || 0,
            extraArtsIntensity: Number(s.extraArtsIntensity) || 0,
          };
        }) as CombatPlannerState["squad"])
      : fallback.squad;

  // Scenario migration (v9 `scenario` OR legacy `startMode` + explicit timed `windowMode`)
  let scenario: ScenarioMode = "sustained";
  const rawTimed = Number(rec.timedSeconds);
  const rawHorizon = Number(rec.horizonSeconds);
  const timedSeconds = Math.max(
    3,
    Math.min(
      300,
      Math.round(rawTimed > 0 ? rawTimed : rawHorizon > 0 ? rawHorizon : 45)
    )
  );
  if (
    rec.scenario === "sustained" ||
    rec.scenario === "hot_burst" ||
    rec.scenario === "timed"
  ) {
    scenario = rec.scenario;
  } else if (rec.startMode === "hot") {
    scenario = "hot_burst";
  } else if (rec.windowMode === "timed" || rec.windowMode === "horizon") {
    scenario = "timed";
  }

  const activeTier: TierKey =
    rec.activeTier === "easy" ||
    rec.activeTier === "standard" ||
    rec.activeTier === "limit"
      ? rec.activeTier
      : Number(rec.tolerancePct) >= 10
        ? "easy"
        : Number(rec.tolerancePct) === 0 && typeof rec.tolerancePct === "number"
          ? "standard"
          : "standard";

  const activeSlots = squad.filter((s) => s.operatorName.trim() !== "");
  const isAllBenchmark01 =
    activeSlots.length > 0 &&
    activeSlots.every(
      (s) =>
        s.level === 90 &&
        s.elite === 4 &&
        s.potential === 0 &&
        s.skillLevels.every((lv) => lv === 12) &&
        s.weaponLevel === 90 &&
        weaponRefineFromRanks(s.weaponRanks) === 1 &&
        s.equipForge === 3
    );
  const isAllBenchmark56 =
    activeSlots.length > 0 &&
    activeSlots.every(
      (s) =>
        s.level === 90 &&
        s.elite === 4 &&
        s.potential === 5 &&
        s.skillLevels.every((lv) => lv === 12) &&
        s.weaponLevel === 90 &&
        weaponRefineFromRanks(s.weaponRanks) === 6 &&
        s.equipForge === 3
    );
  const matchesRoster =
    Boolean(roster) &&
    activeSlots.length > 0 &&
    activeSlots.every((s) => {
      const r = roster?.[s.operatorName];
      return (
        Boolean(r?.owned) &&
        s.level === r!.level &&
        s.elite === r!.elite &&
        s.weaponLevel === r!.weaponLevel &&
        s.skillLevels.every((lv, idx) => lv === r!.skills[idx])
      );
    });

  const progressionSource: ProgressionSource =
    rec.progressionSource === "roster" ||
    rec.progressionSource === "benchmark_01" ||
    rec.progressionSource === "benchmark_56" ||
    rec.progressionSource === "custom"
      ? rec.progressionSource
      : isAllBenchmark56
        ? "benchmark_56"
        : isAllBenchmark01
          ? "benchmark_01"
          : matchesRoster
            ? "roster"
            : "custom";

  const gearScope: GearScope =
    rec.gearScope === "keep_weapons" ||
    rec.gearScope === "weapons_and_equips" ||
    rec.gearScope === "locked_only"
      ? rec.gearScope
      : "keep_weapons";

  let pinnedMainControl: string | null = null;
  const resolveInSquad = (val: unknown): string | null => {
    if (typeof val !== "string" || !val.trim()) return null;
    const rid = resolveOperatorId(val);
    const found = squad.find(
      (s) => (rid && s.operatorId === rid) || s.operatorName === val.trim()
    );
    return found ? found.operatorName : null;
  };
  if (rec.pinnedMainControl === null) {
    pinnedMainControl = null;
  } else {
    pinnedMainControl =
      resolveInSquad(rec.pinnedMainControl) ?? resolveInSquad(rec.mainControlOp);
  }

  const rawTarget = (rec.target as Record<string, unknown> | undefined) ?? {};
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === rawTarget.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const rawRes = (rawTarget.res as Record<string, unknown> | undefined) ?? {};
  const clampRes = (val: unknown, defVal: number) =>
    Math.max(-80, Math.min(90, Number(val ?? defVal)));

  const derivedPolicies: Record<string, DerivedMovePolicyMode> = {};
  if (rec.derivedPolicies && typeof rec.derivedPolicies === "object") {
    for (const [k, v] of Object.entries(
      rec.derivedPolicies as Record<string, unknown>
    )) {
      if (
        v === "auto" ||
        v === "prefer" ||
        v === "once_per_round" ||
        v === "forbid"
      ) {
        derivedPolicies[normalizeCanonicalPolicyKey(k)] = v;
      }
    }
  } else if (rec.microTechs && typeof rec.microTechs === "object") {
    // Migrate legacy boolean microTechs if user had explicitly set non-defaults
    const mt = rec.microTechs as Record<string, unknown>;
    if (mt.liinoToggleCharge === true) {
      derivedPolicies["liino_toggle"] = "prefer";
    }
    if (mt.tangPlungeDetonate === false) {
      derivedPolicies["tangtang_plunge"] = "forbid";
    }
    if (mt.jsspsiInkSoulDetonate === true) {
      derivedPolicies["si_ink_soul"] = "prefer";
    }
    if (mt.sweetpieFieldPickup === true) {
      derivedPolicies["kay_pickup"] = "prefer";
    }
  }

  const customProgram = migrateLegacyTimelineToProgram(
    rec.customProgram ?? rec.customTimeline,
    squad
  );

  const res: Record<CombatElement, number> = {
    Physical: clampRes(rawRes.Physical, enemy.res.Physical),
    Fire: clampRes(rawRes.Fire, enemy.res.Fire),
    Pulse: clampRes(rawRes.Pulse, enemy.res.Pulse),
    Cryst: clampRes(rawRes.Cryst, enemy.res.Cryst),
    Natural: clampRes(rawRes.Natural, enemy.res.Natural),
  };

  return {
    version: 9,
    presetId:
      typeof rec.presetId === "string" ? rec.presetId : fallback.presetId,
    scenario,
    timedSeconds,
    activeTier,
    progressionSource,
    gearScope,
    pinnedMainControl,
    squad,
    target: {
      enemyId: enemy.id,
      level: Math.max(1, Math.min(90, Number(rawTarget.level) || 90)),
      def: Math.max(0, Math.min(2000, Number(rawTarget.def ?? enemy.def))),
      poise: Number(rawTarget.poise ?? enemy.poise),
      res,
    },
    derivedPolicies,
    customProgram,
  };
}

export function loadCombatState(
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  try {
    const raw = localStorage.getItem(COMBAT_STORAGE_KEY);
    if (!raw) return createDefaultCombatState(roster);
    return sanitizeCombatState(JSON.parse(raw) as Record<string, unknown>, roster);
  } catch {
    return createDefaultCombatState(roster);
  }
}

export function saveCombatState(state: CombatPlannerState): void {
  try {
    localStorage.setItem(COMBAT_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // ignore storage errors
  }
}
