import type { OperatorProfileEntry } from "../profile";
import {
  COMBAT_CATALOG,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  type AttrKey,
  type BattleSkillRule,
  type CombatRole,
  type CombatT4Equip,
  type EnemyTargetConfig,
  type RotationStepSpec,
  type StartMode,
  type UltRule,
} from "./catalog";
import {
  computeOperatorPanelStats,
  weaponRanksFromRefine,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";

export interface CombatMicroTechConfig {
  /** 梨诺：攻击间隙后台穿插「姿态中止(0) → 闪耀焦点(25)」补齐能量缺口、叠曜夜/应龙，并在爆发末尾提前关高歌解锁下轮充能 */
  liinoToggleCharge: boolean;
  /** 诀：阵诀 意拉球聚怪双挂附着；阵诀 智战技提前引爆囹圄（+500%激光+返30技力）；破晦阵2次重击后秒接0耗能二段「破晦诀明」(1440%) */
  juePrisonPullAndDetonate: boolean;
  /** 汤汤：古老图形期间主控穿插下落攻击提前降下 700% 巨浪，并触发「呼风唤浪」免费生成+60%增伤水龙卷 */
  tangPlungeDetonate: boolean;
  /** 祀：河山共影后穿插 15 技力「起墨」拉出墨魂传导，爆发收尾施放 0 技力「收笔」提前引爆笔意记录的固定真伤 */
  jsspsiInkSoulDetonate: boolean;
  /** 小刻：主控走位顺路拾取掉落武器维持热切天性与无底武器库，失衡拾取蜜饼/大招点心额外回技力 */
  sweetpieFieldPickup: boolean;
  /** 派生与炸弹提前引爆：萤石大招提前引爆黏附炸弹(+30%)、卡缪大招派生0技力追猎(回40技力)、米米诺守备单元引爆 */
  earlyBombAndDerivedTech: boolean;
}

export const DEFAULT_MICRO_TECHS: CombatMicroTechConfig = {
  liinoToggleCharge: false,
  juePrisonPullAndDetonate: true,
  tangPlungeDetonate: true,
  jsspsiInkSoulDetonate: false,
  sweetpieFieldPickup: false,
  earlyBombAndDerivedTech: true,
};

export const MICRO_TECH_ITEMS: ReadonlyArray<{
  key: keyof CombatMicroTechConfig;
  operatorHint: string;
  title: string;
  detail: string;
}> = [
  {
    key: "liinoToggleCharge",
    operatorHint: "梨诺",
    title: "梨诺 开关战技穿插充能",
    detail:
      "后台零卡手穿插「姿态中止 0技力 → 闪耀焦点 0.25格技力」精确补齐终结能量、叠曜夜的首演/50式应龙，爆发后提前关高歌解锁下轮充能",
  },
  {
    key: "juePrisonPullAndDetonate",
    operatorHint: "诀",
    title: "诀 拉球聚怪 / 提前引爆囹圄 / 破晦诀明",
    detail:
      "阵诀 意拉球牵引双挂附着；阵诀 智战技命中囹圄提前引爆 500% 激光并返 0.3 格技力；破晦阵 2 次重击后立即施放 1440% 二段破晦诀明",
  },
  {
    key: "tangPlungeDetonate",
    operatorHint: "汤汤",
    title: "汤汤 下落攻击提前爆浪 (+1层寒冷附着)",
    detail:
      "古老图形期间主控穿插下落攻击提前结算 700% 强化巨浪（原 400%），触发呼风唤浪卷起 +60% 增伤水龙卷并施加 1 层寒冷附着（多水龙卷额外挂法术脆弱）",
  },
  {
    key: "jsspsiInkSoulDetonate",
    operatorHint: "祀",
    title: "祀 起墨拉魂 + 收笔 0技力提前引爆",
    detail:
      "河山共影后穿插 0.15 格技力起墨拉出墨魂传导伤害，爆发收尾施放 0 技力收笔提前引爆笔意记录的 13% 固定真伤",
  },
  {
    key: "sweetpieFieldPickup",
    operatorHint: "小刻",
    title: "小刻 顺路拾武与蜜饼点心回转",
    detail:
      "主控移动顺路触碰场地武器叠热切天性与无底武器库全队增伤，失衡掉落蜜饼与大招点心拾取额外回技力",
  },
  {
    key: "earlyBombAndDerivedTech",
    operatorHint: "萤石 / 卡缪 / 米米诺",
    title: "黏附炸弹提前引爆与 0技力派生技",
    detail:
      "萤石大招提前引爆自制炸弹(+30%)、卡缪大招后自动衔接 0 技力追猎连携(回 0.4 格技力)、米米诺守备单元连携击落/肃清引爆",
  },
];

export interface CombatPlannerState {
  version: 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8;
  presetId: string;
  startMode: StartMode;
  horizonSeconds: number;
  /** 0 = 自动最优充能轮数 (1..3轮满能即进爆发); 1..3 = 指定重复 N 轮充能小循环后打一套爆发 */
  chargeRounds: 0 | 1 | 2 | 3;
  /**
   * Allowed theoretical DPS concession budget (0..25, unit: %) in exchange for
   * fewer stationary heavies, higher round-to-round regularity, dodge timing buffer,
   * and anti-desync charge efficiency headroom.
   * 0 = 极限理论上限轴.
   */
  tolerancePct: number;
  /** Explicit on-field player-controlled operator (实战主控干员, decoupled from 01号位 formation slot) */
  mainControlOp: string;
  squad: [
    OperatorCombatLoadout,
    OperatorCombatLoadout,
    OperatorCombatLoadout,
    OperatorCombatLoadout,
  ];
  target: EnemyTargetConfig;
  microTechs: CombatMicroTechConfig;
  /** null = follow live multi-round auto-rotation solver; non-null = user customized timeline */
  customTimeline: RotationStepSpec[] | null;
}

export interface CombatSquadPreset {
  id: string;
  name: string;
  tag: string;
  description: string;
  mainControlOp: string;
  buildSquad: (
    roster?: Record<string, OperatorProfileEntry>
  ) => CombatPlannerState["squad"];
}

/**
 * Operators whose kits are dedicated to team buffing, infliction/anomaly setup,
 * SP battery, control, or survivability rather than personal Main/Sub DPS.
 */
export const FIXED_UTILITY_OPERATORS: ReadonlySet<string> = new Set([
  "狼卫",
  "佩丽卡",
  "陈千语",
  "埃特拉",
  "萤石",
  "安塔尔",
  "赛希",
  "艾尔黛拉",
  "洁尔佩塔",
  "梨诺",
  "祀",
  "米米诺",
  "秋栗",
  "阿列什",
  "余烬",
  "昼雪",
  "噗切娜",
  "卡契尔",
]);

/**
 * Pure utility / applier / healer / defender operators who only consider
 * team-aura, SP-refund, charge, or combo-CDR 3-piece suits (never personal DPS suits like 动火用 / 脉冲式).
 */
export const PURE_UTILITY_SUIT_OPERATORS: ReadonlySet<string> = new Set([
  "狼卫",
  "佩丽卡",
  "陈千语",
  "埃特拉",
  "萤石",
  "安塔尔",
  "赛希",
  "梨诺",
  "米米诺",
  "秋栗",
  "阿列什",
  "余烬",
  "昼雪",
  "噗切娜",
  "卡契尔",
]);

export function isFixedUtilityOperator(operatorName: string): boolean {
  return FIXED_UTILITY_OPERATORS.has(operatorName);
}

export function allowedRolesForOperator(
  _operatorName: string
): readonly CombatRole[] {
  return ["main_dps", "sub_dps", "support", "battery"];
}

export function recommendRoleForOperator(operatorName: string): CombatRole {
  const op = COMBAT_CATALOG.operators[operatorName];
  if (!op) return "support";
  if (
    [
      "莱万汀",
      "提弗洛斯",
      "庄方宜",
      "伊冯",
      "别礼",
      "黎风",
      "弭弗",
      "管理员",
      "洛茜",
    ].includes(operatorName)
  ) {
    return "main_dps";
  }
  if (op.profession === 7) {
    return "battery";
  }
  if (FIXED_UTILITY_OPERATORS.has(operatorName) || operatorName === "诀") {
    return "support";
  }
  return "sub_dps";
}

export function resolvePrimaryCarryLoadout(
  squad: readonly OperatorCombatLoadout[]
): OperatorCombatLoadout {
  const active = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (active.length === 0) return squad[0];
  const ultCostOf = (s: OperatorCombatLoadout) =>
    COMBAT_CATALOG.operators[s.operatorName]?.skills.ultimate.ultCost ?? 100;
  const mainDpsList = active.filter((s) => s.role === "main_dps");
  if (mainDpsList.length > 0) {
    return [...mainDpsList].sort((a, b) => ultCostOf(b) - ultCostOf(a))[0];
  }
  const subDpsList = active.filter((s) => s.role === "sub_dps");
  if (subDpsList.length > 0) {
    return [...subDpsList].sort((a, b) => ultCostOf(b) - ultCostOf(a))[0];
  }
  return active[0];
}

export function resolveMainControlOp(
  squad: readonly OperatorCombatLoadout[],
  preferredMainControlOp?: string
): string {
  const active = squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (active.length === 0) return squad[0]?.operatorName ?? "";
  if (
    preferredMainControlOp &&
    active.some((s) => s.operatorName === preferredMainControlOp)
  ) {
    return preferredMainControlOp;
  }
  return resolvePrimaryCarryLoadout(active).operatorName;
}

/**
 * Picks 4 real T4 gold equipment pieces matching a target 3-piece suit + desired stat focus.
 */
export function pickEquipSetForSuit(
  suitId: string,
  preferAttr: AttrKey,
  preferMod:
    | "charge"
    | "arts_intensity"
    | "skill_dmg"
    | "crit"
    | "phys_dmg"
    | "elem_dmg"
): [string, string, string, string] {
  const attrCap =
    preferAttr === "str"
      ? "Str"
      : preferAttr === "agi"
        ? "Agi"
        : preferAttr === "wisd"
          ? "Wisd"
          : "Will";

  const scorePiece = (e: CombatT4Equip, wantSuit: boolean): number => {
    let s = wantSuit && e.suitId === suitId ? 1000 : 0;
    for (const m of e.mods) {
      const v3 = m.values[3] ?? m.values[0] ?? 0;
      if (m.attr === attrCap) s += v3 * 1.2;
      if (m.attr === "Main") s += v3 < 2 ? v3 * 650 : v3 * 1.2;
      if (m.attr === "Sub") s += v3 < 2 ? v3 * 360 : v3 * 0.7;
      if (preferMod === "charge" && m.attr === "UltimateSpGainScalar") s += 180;
      if (
        preferMod === "arts_intensity" &&
        m.attr === "PhysicalAndSpellInflictionEnhance"
      ) {
        s += 160;
      }
      if (preferMod === "crit" && m.attr === "CriticalRate") s += 170;
      if (
        preferMod === "phys_dmg" &&
        (m.attr === "PhysicalDamageIncrease" ||
          m.attr === "AllSkillDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease")
      ) {
        s += 155;
      }
      if (
        preferMod === "elem_dmg" &&
        (m.attr === "CrystAndPulseDamageIncrease" ||
          m.attr === "FireAndNaturalDamageIncrease" ||
          m.attr === "SpellDamageIncrease" ||
          m.attr === "AllSkillDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease")
      ) {
        s += 155;
      }
      if (
        preferMod === "skill_dmg" &&
        (m.attr === "AllSkillDamageIncrease" ||
          m.attr === "FireAndNaturalDamageIncrease" ||
          m.attr === "CrystAndPulseDamageIncrease" ||
          m.attr === "SpellDamageIncrease" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease" ||
          m.attr === "Atk")
      ) {
        s += 150;
      }
    }
    return s;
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
  const edcOffSorted = [...EQUIPS_BY_PART[2]].sort(
    (a, b) => scorePiece(b, false) - scorePiece(a, false)
  );

  const suitBodyOk = bestBodySuit?.suitId === suitId;
  const suitHandOk = bestHandSuit?.suitId === suitId;

  const body =
    (suitBodyOk
      ? bestBodySuit
      : [...EQUIPS_BY_PART[0]].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";
  const hand =
    (suitHandOk
      ? bestHandSuit
      : [...EQUIPS_BY_PART[1]].sort(
          (a, b) => scorePiece(b, false) - scorePiece(a, false)
        )[0]
    )?.id ?? "";

  const suitHave = (suitBodyOk ? 1 : 0) + (suitHandOk ? 1 : 0);
  const suitEdcs = edcSuitSorted.filter((e) => e.suitId === suitId);
  const needEdcCount = Math.max(0, 3 - suitHave);
  const edc1 =
    (needEdcCount >= 1 && suitEdcs[0] ? suitEdcs[0] : edcOffSorted[0])?.id ?? "";
  const edc2 =
    (needEdcCount >= 2 && (suitEdcs[1] ?? suitEdcs[0])
      ? (suitEdcs[1] ?? suitEdcs[0])
      : edcOffSorted.find((e) => e.id !== edc1) ?? edcOffSorted[0]
    )?.id ?? "";

  return [body, hand, edc1, edc2];
}

const DEDICATED_SUPPORT_WEAPON_BY_OP: Record<string, string> = {
  狼卫: "wpn_pistol_0013", // 明日之星
  萤石: "wpn_pistol_0013", // 明日之星
  米米诺: "wpn_pistol_0013", // 明日之星
  佩丽卡: "wpn_funnel_0004", // 迷失荒野
  陈千语: "wpn_sword_0026", // 遥望
  噗切娜: "wpn_sword_0026", // 遥望
  秋栗: "wpn_sword_0012", // 热熔切割器
  阿列什: "wpn_sword_0020", // 逐鳞3.0
};

export function recommendGearForRole(
  operatorName: string,
  role: CombatRole
): {
  weaponId: string;
  equipIds: [string, string, string, string];
  battleRule: BattleSkillRule;
  ultRule: UltRule;
} {
  const op = COMBAT_CATALOG.operators[operatorName];
  if (!op) {
    return {
      weaponId: "",
      equipIds: ["", "", "", ""],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  if (operatorName === "小刻" && (role === "sub_dps" || role === "main_dps")) {
    return {
      weaponId: "wpn_lance_0011", // J.E.T.
      equipIds: pickEquipSetForSuit("suit_fire_natr01", "str", "skill_dmg"),
      battleRule: "max_stack",
      ultRule: "align_burst",
    };
  }

  if (operatorName === "诀") {
    const sigWpn = COMBAT_CATALOG.weapons["wpn_funnel_0016"]
      ? "wpn_funnel_0016"
      : (op.recommendedWeapons[0] ?? op.defaultWeaponId);
    if (role === "support" || role === "battery") {
      const willChangxiEquips: [string, string, string, string] =
        EQUIP_BY_ID.has("item_equip_t4_suit_usp02_body_03") &&
        EQUIP_BY_ID.has("item_equip_t4_parts_wuling02_hand_02") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_usp02_edc_04")
          ? [
              "item_equip_t4_suit_usp02_body_03",
              "item_equip_t4_parts_wuling02_hand_02",
              "item_equip_t4_suit_usp02_edc_04",
              "item_equip_t4_suit_usp02_edc_04",
            ]
          : pickEquipSetForSuit("suit_will01", "will", "charge");
      return {
        weaponId: sigWpn,
        equipIds: willChangxiEquips,
        battleRule: "conserve",
        ultRule: "align_burst",
      };
    }
    const wisdDonghuoEquips: [string, string, string, string] =
      EQUIP_BY_ID.has("item_equip_t4_suit_fire_natr01_body_02") &&
      EQUIP_BY_ID.has("item_equip_t4_suit_fire_natr01_hand_04") &&
      EQUIP_BY_ID.has("item_equip_t4_suit_fire_natr01_edc_02") &&
      EQUIP_BY_ID.has("item_equip_t4_suit_fire_natr01_edc_04")
        ? [
            "item_equip_t4_suit_fire_natr01_body_02",
            "item_equip_t4_suit_fire_natr01_hand_04",
            "item_equip_t4_suit_fire_natr01_edc_02",
            "item_equip_t4_suit_fire_natr01_edc_04",
          ]
        : pickEquipSetForSuit("suit_fire_natr01", "wisd", "elem_dmg");
    return {
      weaponId: sigWpn,
      equipIds: wisdDonghuoEquips,
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  const dedicatedSupportWpn = DEDICATED_SUPPORT_WEAPON_BY_OP[operatorName];
  const preferredSupportWpn =
    (role === "support" || role === "battery") &&
    dedicatedSupportWpn &&
    COMBAT_CATALOG.weapons[dedicatedSupportWpn]
      ? dedicatedSupportWpn
      : undefined;

  const defaultWpn =
    preferredSupportWpn ||
    op.recommendedWeapons[0] ||
    Object.values(COMBAT_CATALOG.weapons)
      .filter((w) => w.weaponType === op.weaponType)
      .sort((a, b) => b.rarity - a.rarity)[0]?.id ||
    op.defaultWeaponId;

  if (role === "battery") {
    return {
      weaponId: defaultWpn,
      equipIds: pickEquipSetForSuit("suit_atb01", op.mainAttr, "charge"),
      battleRule: operatorName === "狼卫" ? "conserve" : "auto",
      ultRule: "asap",
    };
  }

  if (role === "support") {
    if (operatorName === "祀") {
      const jsspsiYinglong: [string, string, string, string] =
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_body_05") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_hand_03") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_atk02_edc_06") &&
        EQUIP_BY_ID.has("item_equip_t4_suit_heal01_edc_03")
          ? [
              "item_equip_t4_suit_atk02_body_05",
              "item_equip_t4_suit_atk02_hand_03",
              "item_equip_t4_suit_atk02_edc_06",
              "item_equip_t4_suit_heal01_edc_03",
            ]
          : pickEquipSetForSuit("suit_atk02", op.mainAttr, "elem_dmg");
      return {
        weaponId: defaultWpn,
        equipIds: jsspsiYinglong,
        battleRule: "auto",
        ultRule: "align_burst",
      };
    }
    if (
      operatorName === "狼卫" ||
      operatorName === "佩丽卡" ||
      operatorName === "陈千语"
    ) {
      return {
        weaponId: defaultWpn,
        equipIds: pickEquipSetForSuit("suit_combo_cd01", op.mainAttr, "charge"),
        battleRule: operatorName === "狼卫" ? "conserve" : "auto",
        ultRule: "align_burst",
      };
    }
    const suit =
      operatorName === "艾尔黛拉" ||
      operatorName === "洁尔佩塔" ||
      operatorName === "安塔尔" ||
      operatorName === "梨诺" ||
      operatorName === "米米诺" ||
      operatorName === "余烬"
        ? "suit_usp02"
        : "suit_usp01";
    return {
      weaponId: defaultWpn,
      equipIds: pickEquipSetForSuit(suit, op.mainAttr, "charge"),
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  let suitId = "suit_atk01";
  let modFocus:
    | "skill_dmg"
    | "phys_dmg"
    | "elem_dmg"
    | "arts_intensity"
    | "charge" = "skill_dmg";

  if (op.element === "Physical") {
    suitId = ["管理员", "大潘", "弭弗", "骏卫"].includes(operatorName)
      ? "suit_crush_fracture"
      : "suit_poise01";
    modFocus = "phys_dmg";
  } else if (op.element === "Fire") {
    suitId = "suit_fire_natr01";
    modFocus = "skill_dmg";
  } else if (op.element === "Pulse" || op.element === "Cryst") {
    suitId =
      operatorName === "别礼"
        ? "suit_burst01"
        : operatorName === "汤汤"
          ? "suit_attri01"
          : "suit_pulse_cryst01";
    modFocus = "elem_dmg";
  } else if (op.element === "Natural") {
    suitId = operatorName === "提弗洛斯" ? "suit_spellburst" : "suit_burst01";
    modFocus = "skill_dmg";
  }

  if (
    operatorName === "别礼" &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_body_03") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_hand_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_burst01_edc_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_heal01_edc_03")
  ) {
    return {
      weaponId: defaultWpn,
      equipIds: [
        "item_equip_t4_suit_burst01_body_03",
        "item_equip_t4_suit_burst01_hand_01",
        "item_equip_t4_suit_burst01_edc_01",
        "item_equip_t4_suit_heal01_edc_03",
      ],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }
  if (
    operatorName === "汤汤" &&
    EQUIP_BY_ID.has("item_equip_t4_suit_attri01_body_05") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_criti01_hand_01") &&
    EQUIP_BY_ID.has("item_equip_t4_suit_attri01_edc_07")
  ) {
    return {
      weaponId: defaultWpn,
      equipIds: [
        "item_equip_t4_suit_attri01_body_05",
        "item_equip_t4_suit_criti01_hand_01",
        "item_equip_t4_suit_attri01_edc_07",
        "item_equip_t4_suit_attri01_edc_07",
      ],
      battleRule: "auto",
      ultRule: "align_burst",
    };
  }

  return {
    weaponId: defaultWpn,
    equipIds: pickEquipSetForSuit(suitId, op.mainAttr, modFocus),
    battleRule: operatorName === "莱万汀" ? "max_stack" : "auto",
    ultRule: "align_burst",
  };
}

export function createOperatorLoadout(
  operatorName: string,
  rosterEntry?: OperatorProfileEntry,
  overrideRole?: CombatRole
): OperatorCombatLoadout {
  const allowedRoles = allowedRolesForOperator(operatorName);
  const rawRole = overrideRole ?? recommendRoleForOperator(operatorName);
  const role = allowedRoles.includes(rawRole)
    ? rawRole
    : recommendRoleForOperator(operatorName);
  const rec = recommendGearForRole(operatorName, role);
  const ownedEntry = rosterEntry?.owned ? rosterEntry : undefined;
  const level = ownedEntry ? ownedEntry.level : 90;
  const elite = ownedEntry ? ownedEntry.elite : 4;
  const skillLevels: [number, number, number, number] = ownedEntry
    ? [...ownedEntry.skills]
    : [12, 12, 12, 12];
  const rosterWpn = ownedEntry?.weaponId
    ? COMBAT_CATALOG.weapons[ownedEntry.weaponId]
    : undefined;
  const opMeta = COMBAT_CATALOG.operators[operatorName];
  const hasDedicatedUtilityWeapon =
    FIXED_UTILITY_OPERATORS.has(operatorName) &&
    rec.weaponId !== (opMeta?.recommendedWeapons[0] ?? opMeta?.defaultWeaponId);
  const useRosterWpn =
    Boolean(rosterWpn && rosterWpn.rarity >= 5) &&
    !hasDedicatedUtilityWeapon &&
    !(operatorName === "小刻" && role === "sub_dps") &&
    operatorName !== "诀";

  return {
    operatorName,
    level,
    elite,
    potential: 0,
    skillLevels,
    weaponId: useRosterWpn ? ownedEntry!.weaponId : rec.weaponId,
    weaponLevel: ownedEntry ? Math.max(80, ownedEntry.weaponLevel) : 90,
    weaponRanks: [9, 9, 4],
    equipIds: rec.equipIds,
    equipForge: 3,
    role,
    battleRule: rec.battleRule,
    ultRule: rec.ultRule,
    extraAtkPct: 0,
    extraElemDmg: 0,
    extraCritRate: 0,
    extraCritDmg: 0,
    extraUltCharge: 0,
    extraArtsIntensity: 0,
  };
}

export function prepareWorkingSquadForTier(
  squad: CombatPlannerState["squad"],
  presetTier?: "0+1" | "5+6"
): CombatPlannerState["squad"] {
  return squad.map((slot) => {
    if (!presetTier) {
      return { ...slot, equipForge: 3 as const };
    }
    const isMax = presetTier === "5+6";
    const rec = recommendGearForRole(slot.operatorName, slot.role);
    return {
      ...slot,
      elite: 4,
      level: 90,
      potential: (isMax ? 5 : 0) as 0 | 1 | 2 | 3 | 4 | 5,
      skillLevels: [12, 12, 12, 12] as [number, number, number, number],
      weaponId: rec.weaponId || slot.weaponId,
      weaponLevel: 90,
      weaponRanks: weaponRanksFromRefine(isMax ? 6 : 1),
      equipForge: 3 as const,
    };
  }) as CombatPlannerState["squad"];
}

const EQUIP_CANDIDATE_CACHE = new Map<
  string,
  Array<{
    equipIds: [string, string, string, string];
    panel: OperatorPanelStats;
  }>
>();

/**
 * Generates up to 64 Pareto-optimal T4 3-piece equipment combinations across all
 * 0.1% Charge Efficiency steps appropriate for an operator's role, stance, and element.
 */
export function buildEquipCandidatesForSlot(
  slot: OperatorCombatLoadout,
  squad: readonly OperatorCombatLoadout[]
): Array<{
  equipIds: [string, string, string, string];
  panel: OperatorPanelStats;
}> {
  const op = COMBAT_CATALOG.operators[slot.operatorName];
  if (!op) return [];

  const aglinaSlot = squad.find((s) => s.operatorName === "洁尔佩塔");
  const aglinaTag = aglinaSlot
    ? (aglinaSlot.potential ?? 0) >= 3
      ? "ag2"
      : "ag1"
    : "ag0";
  const cacheKey = `${slot.operatorName}|${slot.level}|${slot.elite}|${slot.potential ?? 0}|${slot.weaponId}|${slot.weaponLevel}|${slot.weaponRanks.join(",")}|${slot.equipForge}|${slot.role}|${aglinaTag}|${slot.extraAtkPct},${slot.extraElemDmg},${slot.extraCritRate},${slot.extraCritDmg},${slot.extraUltCharge},${slot.extraArtsIntensity}`;
  const cachedCands = EQUIP_CANDIDATE_CACHE.get(cacheKey);
  if (
    cachedCands &&
    cachedCands.some((c) => c.equipIds.join(",") === slot.equipIds.join(","))
  ) {
    return cachedCands;
  }

  const isJueSupport =
    slot.operatorName === "诀" &&
    (slot.role === "support" || slot.role === "battery");
  const isJueDps =
    slot.operatorName === "诀" &&
    (slot.role === "main_dps" || slot.role === "sub_dps");
  const preferAttr: AttrKey = isJueSupport ? "will" : op.mainAttr;
  const attrCap =
    preferAttr === "str"
      ? "Str"
      : preferAttr === "agi"
        ? "Agi"
        : preferAttr === "wisd"
          ? "Wisd"
          : "Will";
  const subCap =
    op.subAttr === "str"
      ? "Str"
      : op.subAttr === "agi"
        ? "Agi"
        : op.subAttr === "wisd"
          ? "Wisd"
          : "Will";

  const isUtilityRole = slot.role === "support" || slot.role === "battery";
  const isMainDpsRole = slot.role === "main_dps";
  let suitPool: string[];
  if (isJueSupport) {
    suitPool = ["suit_usp02", "suit_usp01", "suit_atb01", "suit_will01"];
  } else if (
    isUtilityRole &&
    PURE_UTILITY_SUIT_OPERATORS.has(slot.operatorName)
  ) {
    suitPool = [
      "suit_usp02",
      "suit_atb01",
      "suit_usp01",
      "suit_combo_cd01",
      "suit_atk02",
    ];
  } else if (isUtilityRole) {
    suitPool = [
      "suit_usp02",
      "suit_atb01",
      "suit_usp01",
      "suit_atk02",
      "suit_burst01",
      "suit_attri01",
      "suit_combo_cd01",
    ];
  } else if (op.element === "Physical") {
    suitPool = isMainDpsRole
      ? [
          "suit_crush_fracture",
          "suit_poise01",
          "suit_phy01",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
        ]
      : [
          "suit_crush_fracture",
          "suit_poise01",
          "suit_phy01",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
          "suit_atb01",
          "suit_usp01",
        ];
  } else if (op.element === "Fire") {
    suitPool = isMainDpsRole
      ? [
          "suit_fire_natr01",
          "suit_burst01",
          "suit_spellburst",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
        ]
      : [
          "suit_fire_natr01",
          "suit_burst01",
          "suit_spellburst",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
          "suit_atb01",
          "suit_usp01",
        ];
  } else if (op.element === "Cryst" || op.element === "Pulse") {
    suitPool = isMainDpsRole
      ? [
          "suit_burst01",
          "suit_pulse_cryst01",
          "suit_spellburst",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
        ]
      : [
          "suit_burst01",
          "suit_pulse_cryst01",
          "suit_spellburst",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
          "suit_combo_cd01",
          "suit_atb01",
          "suit_usp01",
        ];
  } else {
    suitPool = isMainDpsRole
      ? [
          "suit_fire_natr01",
          "suit_spellburst",
          "suit_burst01",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
        ]
      : [
          "suit_fire_natr01",
          "suit_spellburst",
          "suit_burst01",
          "suit_atk01",
          "suit_atk02",
          "suit_attri01",
          "suit_atb01",
          "suit_usp02",
          "suit_usp01",
        ];
  }

  const rawCombos: Array<[string, string, string, string]> = [
    [...slot.equipIds],
    recommendGearForRole(slot.operatorName, slot.role).equipIds,
  ];

  const scoreOffPiece = (e: CombatT4Equip, wantCharge: boolean): number => {
    let s = 0;
    for (const m of e.mods) {
      const v = m.values[3] ?? m.values[0] ?? 0;
      if (m.attr === attrCap) s += v * 1.45;
      else if (m.attr === subCap) s += v * 0.55;
      if (isJueSupport && m.attr === "Wisd") s -= v * 1.3;
      if (m.attr === "Main") {
        s += v < 2 ? (isJueSupport ? -120 : v * 1680) : v * 1.45;
      }
      if (m.attr === "Sub") {
        s += v < 2 ? (isJueSupport ? v * 920 : v * 480) : v * 0.65;
      }
      if (m.attr === "UltimateSpGainScalar") {
        s += wantCharge ? v * 2600 : -40;
      }
      if (!wantCharge) {
        if (m.attr === "AllSkillDamageIncrease") s += v * 960;
        if (
          m.attr === "CriticalRate" ||
          m.attr === "NormalSkillDamageIncrease" ||
          m.attr === "ComboSkillDamageIncrease" ||
          m.attr === "UltimateSkillDamageIncrease"
        ) {
          s += v * 880;
        }
        if (m.attr === "PhysicalDamageIncrease" && op.element === "Physical") {
          s += v * 980;
        }
        if (
          m.attr === "CrystAndPulseDamageIncrease" &&
          (op.element === "Cryst" || op.element === "Pulse")
        ) {
          s += v * 980;
        }
        if (
          m.attr === "FireAndNaturalDamageIncrease" &&
          (op.element === "Fire" || op.element === "Natural")
        ) {
          s += v * 980;
        }
        if (m.attr === "SpellDamageIncrease" && op.element !== "Physical") {
          s += v * 920;
        }
        if (m.attr === "PhysicalAndSpellInflictionEnhance") {
          s +=
            slot.role === "support" || slot.role === "battery"
              ? v * 6.2
              : v * 4.2;
        }
        if (m.attr === "Atk") s += v < 2 ? v * 780 : v * 1.5;
      }
    }
    return s;
  };

  const hasChargeMod = (e: CombatT4Equip) =>
    e.mods.some((m) => m.attr === "UltimateSpGainScalar");
  const isOffStatBrokenPiece = (e: CombatT4Equip) =>
    e.mods.some((m) => m.attr === "DamageToBrokenUnitIncrease") &&
    !e.mods.some((m) => m.attr === attrCap || m.attr === "Main");

  const topOffBodies = [...EQUIPS_BY_PART[0]]
    .filter((e) => !hasChargeMod(e) && !isOffStatBrokenPiece(e))
    .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
    .slice(0, 4)
    .map((e) => e.id);
  const topChgBodies = [...EQUIPS_BY_PART[0]]
    .filter(hasChargeMod)
    .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
    .slice(0, 2)
    .map((e) => e.id);

  const topOffHands = [...EQUIPS_BY_PART[1]]
    .filter((e) => !hasChargeMod(e) && !isOffStatBrokenPiece(e))
    .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
    .slice(0, 4)
    .map((e) => e.id);
  const topChgHands = [...EQUIPS_BY_PART[1]]
    .filter(hasChargeMod)
    .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
    .slice(0, 2)
    .map((e) => e.id);

  const topOffEdcs = [...EQUIPS_BY_PART[2]]
    .filter((e) => !hasChargeMod(e) && !isOffStatBrokenPiece(e))
    .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
    .slice(0, 7)
    .map((e) => e.id);
  const topChgEdcs = [...EQUIPS_BY_PART[2]]
    .filter(hasChargeMod)
    .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
    .slice(0, 2)
    .map((e) => e.id);

  const focusModes: Array<
    "skill_dmg" | "elem_dmg" | "phys_dmg" | "crit" | "charge"
  > =
    op.element === "Physical"
      ? ["phys_dmg", "skill_dmg", "crit", "charge"]
      : ["elem_dmg", "skill_dmg", "crit", "charge"];

  for (const sid of suitPool) {
    for (const fm of focusModes) {
      rawCombos.push(pickEquipSetForSuit(sid, preferAttr, fm));
    }

    const sBodiesOff = EQUIPS_BY_PART[0]
      .filter((e) => e.suitId === sid && !hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
      .slice(0, 3)
      .map((e) => e.id);
    const sBodiesChg = EQUIPS_BY_PART[0]
      .filter((e) => e.suitId === sid && hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
      .slice(0, 2)
      .map((e) => e.id);
    const sBodies = [...new Set([...sBodiesOff, ...sBodiesChg])];

    const sHandsOff = EQUIPS_BY_PART[1]
      .filter((e) => e.suitId === sid && !hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
      .slice(0, 2)
      .map((e) => e.id);
    const sHandsChg = EQUIPS_BY_PART[1]
      .filter((e) => e.suitId === sid && hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
      .slice(0, 1)
      .map((e) => e.id);
    const sHands = [...new Set([...sHandsOff, ...sHandsChg])];

    const sEdcsOff = EQUIPS_BY_PART[2]
      .filter((e) => e.suitId === sid && !hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, false) - scoreOffPiece(a, false))
      .slice(0, 3)
      .map((e) => e.id);
    const sEdcsChg = EQUIPS_BY_PART[2]
      .filter((e) => e.suitId === sid && hasChargeMod(e))
      .sort((a, b) => scoreOffPiece(b, true) - scoreOffPiece(a, true))
      .slice(0, 2)
      .map((e) => e.id);
    const sEdcs = [...new Set([...sEdcsOff, ...sEdcsChg])];

    const fourthEdcPool = [
      ...new Set([...topOffEdcs, ...topChgEdcs, ...sEdcs]),
    ];
    for (const b of sBodies) {
      for (const h of sHands) {
        for (const e1 of sEdcs) {
          for (const e2 of fourthEdcPool) {
            rawCombos.push([b, h, e1, e2]);
          }
        }
      }
    }

    for (let i = 0; i < sEdcs.length; i++) {
      for (let j = i; j < sEdcs.length; j++) {
        const e1 = sEdcs[i];
        const e2 = sEdcs[j];
        for (const b of sBodies) {
          for (const h of [...topOffHands, ...topChgHands]) {
            rawCombos.push([b, h, e1, e2]);
          }
        }
        for (const b of [...topOffBodies, ...topChgBodies]) {
          for (const h of sHands) {
            rawCombos.push([b, h, e1, e2]);
          }
        }
      }
    }
  }

  // Also include high-charge & high-stat 2+2 / mixed off-piece combinations (no 3-piece lock-in)
  const mixedBodies = [...new Set([...topChgBodies, ...topOffBodies.slice(0, 2)])];
  const mixedHands = [...new Set([...topChgHands, ...topOffHands.slice(0, 2)])];
  const mixedEdcs = [...new Set([...topChgEdcs, ...topOffEdcs.slice(0, 3)])];
  for (const b of mixedBodies) {
    for (const h of mixedHands) {
      for (let i = 0; i < mixedEdcs.length; i++) {
        for (let j = i; j < mixedEdcs.length; j++) {
          rawCombos.push([b, h, mixedEdcs[i], mixedEdcs[j]]);
        }
      }
    }
  }

  const seen = new Set<string>();
  const bestBySuitAndChargeStep = new Map<
    string,
    {
      equipIds: [string, string, string, string];
      panel: OperatorPanelStats;
      utilityScore: number;
      hasAnyChargePiece: boolean;
    }
  >();

  for (const eqIds of rawCombos) {
    if (eqIds.some((id) => !id || !EQUIP_BY_ID.has(id))) continue;
    const eqKey =
      eqIds[2] <= eqIds[3]
        ? eqIds.join("|")
        : `${eqIds[0]}|${eqIds[1]}|${eqIds[3]}|${eqIds[2]}`;
    if (seen.has(eqKey)) continue;
    seen.add(eqKey);

    const panel = computeOperatorPanelStats({ ...slot, equipIds: eqIds }, squad);
    if (!panel) continue;
    if (isJueSupport && panel.activeStance !== "阵诀 意") continue;
    if (isJueDps && panel.activeStance !== "阵诀 智") continue;

    const critFactor = 1 + panel.critRate * panel.critDmg;
    const bonusFactor =
      1 +
      panel.elemDmgBonus[op.element] +
      panel.allSkillDmgBonus +
      panel.allDmgBonus +
      (op.element !== "Physical" ? panel.spellDmgBonus : 0) +
      0.45 *
        (panel.battleSkillDmgBonus +
          panel.comboSkillDmgBonus +
          panel.ultSkillDmgBonus);
    const artsFactor =
      1 +
      panel.artsIntensity *
        (slot.role === "support" || slot.role === "battery" ? 0.0032 : 0.0018);
    const suitBonusHint = panel.activeSuit ? 1.06 : 1.0;
    const utilityScore =
      panel.panelAtk * critFactor * bonusFactor * artsFactor * suitBonusHint +
      (isJueSupport ? Math.min(640, panel.will) * 12 + panel.will * 3 : 0);

    const hasAnyChargePiece = eqIds.some((id) => {
      const item = EQUIP_BY_ID.get(id);
      return item ? hasChargeMod(item) : false;
    });
    const chargeStep = Math.round(panel.ultChargeEff * 1000);
    const focusTag = !hasAnyChargePiece
      ? panel.comboSkillDmgBonus >= 0.7
        ? "combo"
        : panel.ultSkillDmgBonus >= 0.7
          ? "ult"
          : panel.battleSkillDmgBonus >= 0.7
            ? "battle"
            : panel.panelAtk >= 6000
              ? "atk"
              : "gen"
      : "chg";
    const suitKeyForBucket = panel.activeSuit?.id ?? "__mixed__";
    const chargeStepKey = `${suitKeyForBucket}@${chargeStep}@${focusTag}`;
    const prevBest = bestBySuitAndChargeStep.get(chargeStepKey);
    if (!prevBest || utilityScore > prevBest.utilityScore) {
      bestBySuitAndChargeStep.set(chargeStepKey, {
        equipIds: eqIds,
        panel,
        utilityScore,
        hasAnyChargePiece,
      });
    }
  }

  const byChargeAsc = [...bestBySuitAndChargeStep.values()].sort(
    (a, b) =>
      a.panel.ultChargeEff - b.panel.ultChargeEff ||
      b.utilityScore - a.utilityScore
  );

  const pruned: Array<{
    equipIds: [string, string, string, string];
    panel: OperatorPanelStats;
  }> = [];
  for (const cand of byChargeAsc) {
    if (!cand.hasAnyChargePiece) {
      pruned.push({ equipIds: cand.equipIds, panel: cand.panel });
      continue;
    }
    const suitKey = cand.panel.activeSuit?.id ?? "__none__";
    const dominated = byChargeAsc.some(
      (other) =>
        other !== cand &&
        (other.panel.activeSuit?.id ?? "__none__") === suitKey &&
        other.panel.ultChargeEff >= cand.panel.ultChargeEff - 1e-6 &&
        other.panel.ultChargeEff <= cand.panel.ultChargeEff + 0.015 &&
        other.utilityScore > cand.utilityScore * 1.001
    );
    if (!dominated) {
      pruned.push({ equipIds: cand.equipIds, panel: cand.panel });
    }
  }

  const finalCands = pruned.slice(0, 64);
  if (EQUIP_CANDIDATE_CACHE.size >= 128) {
    const oldest = EQUIP_CANDIDATE_CACHE.keys().next().value;
    if (oldest) EQUIP_CANDIDATE_CACHE.delete(oldest);
  }
  EQUIP_CANDIDATE_CACHE.set(cacheKey, finalCands);
  return finalCands;
}

export const COMBAT_SQUAD_PRESETS: readonly CombatSquadPreset[] = [
  {
    id: "cryst_jsspsi_lastrite",
    name: "祀别汤诀 冰队",
    tag: "01祀主控 + 三充一爆",
    description:
      "01号位祀（实战中距离安全主控/开大自减20s连携CD打双墨龙+笔意20s结算13%真伤）+ 别礼（3潮涌零充能三轮噬冬满能+低温脆性1.5倍寒冷脆弱核爆）+ 汤汤（3碾骨/涡流返技力+大招下落爆浪补冰）+ 诀（阵诀 意 3长息640+意志双技能复制寒冷附着）",
    mainControlOp: "祀",
    buildSquad: (r) => [
      createOperatorLoadout("祀", r?.["祀"], "support"),
      createOperatorLoadout("别礼", r?.["别礼"], "main_dps"),
      createOperatorLoadout("汤汤", r?.["汤汤"], "sub_dps"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "fire_laevat_jsspsi",
    name: "莱万汀 火队",
    tag: "01火位转祀挂火",
    description:
      "01号位莱万汀（主控/激活祀战技转挂灼热附着+开大减沸腾CD）+ 祀（挂火+36%灼热增幅+笔意真伤）+ 卡缪（吸火回0.2格技力+大招0技力追猎回0.4格技力）+ 诀（阵诀 意 复制灼热附着一击吸满熔火）",
    mainControlOp: "莱万汀",
    buildSquad: (r) => [
      createOperatorLoadout("莱万汀", r?.["莱万汀"], "main_dps"),
      createOperatorLoadout("祀", r?.["祀"], "support"),
      createOperatorLoadout("卡缪", r?.["卡缪"], "battery"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "nature_jet_offmeta",
    name: "小刻 J.E.T.",
    tag: "邪修双核 + 意诀拐",
    description:
      "提弗洛斯主控 + 小刻（J.E.T. + 动火套邪修副C，满3武强制燃烧点亮双乘区）+ 诀（阵诀 意 专武肃阵+长息复制自然附着速叠启示）+ 梨诺（0.25格技力穿插开关战技刷充能）",
    mainControlOp: "提弗洛斯",
    buildSquad: (r) => [
      createOperatorLoadout("提弗洛斯", r?.["提弗洛斯"], "main_dps"),
      createOperatorLoadout("小刻", r?.["小刻"], "sub_dps"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
      createOperatorLoadout("梨诺", r?.["梨诺"], "support"),
    ],
  },
  {
    id: "nature_jue_main",
    name: "智诀主C",
    tag: "阵诀 智 腐蚀动火",
    description:
      "01号位诀（实战主控 / 四二式 肃阵+动火3件，跨属性22s腐蚀+50%自然增伤+应龙设囹圄战技提前引爆返0.3格技力+1440%破晦诀明）+ 佩丽卡（重击闪链常驻导电易伤+电磁垫标触发腐蚀）+ 洁尔佩塔（信使充能+使命必达法伤+重力场法术脆弱）+ 梨诺（演唱攻刃+连携返技+高歌自然增幅）",
    mainControlOp: "诀",
    buildSquad: (r) => {
      const aglina = createOperatorLoadout("洁尔佩塔", r?.["洁尔佩塔"], "support");
      aglina.equipIds = pickEquipSetForSuit("suit_atk02", "wisd", "elem_dmg");
      return [
        createOperatorLoadout("诀", r?.["诀"], "main_dps"),
        createOperatorLoadout("佩丽卡", r?.["佩丽卡"], "sub_dps"),
        aglina,
        createOperatorLoadout("梨诺", r?.["梨诺"], "support"),
      ];
    },
  },
  {
    id: "pulse_zhuangfy_conduct",
    name: "庄方宜 电磁",
    tag: "高频连携雷暴",
    description:
      "庄方宜主控 + 佩丽卡（重击闪链常驻导电+电磁附着）+ 弧光（3秒CD连携+战技消导电高额回技力永动机）+ 诀（阵诀 意 复制电磁附着速充庄方宜）",
    mainControlOp: "庄方宜",
    buildSquad: (r) => [
      createOperatorLoadout("庄方宜", r?.["庄方宜"], "main_dps"),
      createOperatorLoadout("佩丽卡", r?.["佩丽卡"], "support"),
      createOperatorLoadout("弧光", r?.["弧光"], "battery"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "cryst_yvonne_freeze",
    name: "伊冯 碎冰",
    tag: "冻结重击 + 下落爆浪",
    description:
      "伊冯主控（冰冰弹消多层冰强制冻结高额回能+冷冻射手碎冰核爆）+ 汤汤（下落提前引爆700%巨浪+1层冰+水龙卷法术脆弱）+ 赛希（2重击晶体法术增幅+寒伤加深）+ 诀（阵诀 意 复制寒冷附着+寒冷脆弱）",
    mainControlOp: "伊冯",
    buildSquad: (r) => [
      createOperatorLoadout("伊冯", r?.["伊冯"], "main_dps"),
      createOperatorLoadout("汤汤", r?.["汤汤"], "sub_dps"),
      createOperatorLoadout("赛希", r?.["赛希"], "support"),
      createOperatorLoadout("诀", r?.["诀"], "support"),
    ],
  },
  {
    id: "phys_lifeng_pograni",
    name: "管理员 物理",
    tag: "4破防碎甲 + 1400%结晶",
    description:
      "管理员主控（连携挂源石结晶+80能量大招1400%核爆）+ 陈千语（破防追击辅助）+ 黎风（物理脆弱+连击增幅）+ 骏卫（消破防挂碎甲物易伤+高额回技力）",
    mainControlOp: "管理员",
    buildSquad: (r) => [
      createOperatorLoadout("管理员", r?.["管理员"], "main_dps"),
      createOperatorLoadout("陈千语", r?.["陈千语"], "support"),
      createOperatorLoadout("黎风", r?.["黎风"], "sub_dps"),
      createOperatorLoadout("骏卫", r?.["骏卫"], "battery"),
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
    version: 8,
    presetId: defaultPreset.id,
    startMode: "cold",
    horizonSeconds: 0,
    chargeRounds: 0,
    tolerancePct: 0,
    mainControlOp: defaultPreset.mainControlOp,
    squad: defaultPreset.buildSquad(roster),
    target: {
      enemyId: defaultEnemy.id,
      level: 90,
      def: defaultEnemy.def,
      res: { ...defaultEnemy.res },
    },
    microTechs: { ...DEFAULT_MICRO_TECHS },
    customTimeline: null,
  };
}

export function sanitizeCombatState(
  raw: Partial<CombatPlannerState> | null | undefined,
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  const fallback = createDefaultCombatState(roster);
  if (!raw || typeof raw !== "object") return fallback;

  const migrateLegacyJueMainPreset =
    (raw.version ?? 1) < 8 && raw.presetId === "nature_jue_main";
  const jueMainPreset = migrateLegacyJueMainPreset
    ? COMBAT_SQUAD_PRESETS.find((p) => p.id === "nature_jue_main")
    : undefined;

  const squad = migrateLegacyJueMainPreset && jueMainPreset
    ? jueMainPreset.buildSquad(roster)
    : Array.isArray(raw.squad) && raw.squad.length === 4
      ? (raw.squad.map((slot, idx) => {
          if (!slot || !COMBAT_CATALOG.operators[slot.operatorName]) {
            return fallback.squad[idx];
          }
          const allowedRoles = allowedRolesForOperator(slot.operatorName);
          const roleWasInvalidUtilityDps = !allowedRoles.includes(slot.role);
          const sanitizedRole = roleWasInvalidUtilityDps
            ? recommendRoleForOperator(slot.operatorName)
            : slot.role;
          const base = createOperatorLoadout(
            slot.operatorName,
            roster?.[slot.operatorName],
            sanitizedRole
          );
          const rawPot = Math.max(
            0,
            Math.min(5, Math.round(Number(slot.potential ?? 0) || 0))
          ) as 0 | 1 | 2 | 3 | 4 | 5;
          const savedWpn = slot.weaponId
            ? COMBAT_CATALOG.weapons[slot.weaponId]
            : undefined;
          const isLegacyPresetStarterWpn =
            (raw.version ?? 1) < 3 &&
            typeof raw.presetId === "string" &&
            raw.presetId !== "custom" &&
            (!savedWpn || savedWpn.rarity <= 3);
          const isLegacyPresetEquipRefresh =
            (raw.version ?? 1) < 5 &&
            typeof raw.presetId === "string" &&
            raw.presetId !== "custom";
          const migrateUtilityGear =
            (raw.version ?? 1) < 6 && roleWasInvalidUtilityDps;
          const migrateLegacyJueDpsGear =
            (raw.version ?? 1) < 8 &&
            slot.operatorName === "诀" &&
            (sanitizedRole === "main_dps" || sanitizedRole === "sub_dps") &&
            (slot.weaponId === "wpn_funnel_0009" ||
              (Array.isArray(slot.equipIds) &&
                slot.equipIds.some(
                  (id) =>
                    typeof id === "string" &&
                    (id.includes("suit_atb01") || id.includes("suit_usp"))
                )));
          return {
            ...base,
            ...slot,
            role: sanitizedRole,
            weaponId:
              !savedWpn ||
              isLegacyPresetStarterWpn ||
              migrateUtilityGear ||
              migrateLegacyJueDpsGear
                ? base.weaponId
                : slot.weaponId,
            equipIds:
              isLegacyPresetEquipRefresh ||
              migrateUtilityGear ||
              migrateLegacyJueDpsGear
                ? base.equipIds
                : slot.equipIds,
            battleRule: migrateUtilityGear ? base.battleRule : slot.battleRule,
            ultRule: migrateUtilityGear ? base.ultRule : slot.ultRule,
            potential: rawPot,
            level: Math.max(1, Math.min(90, Number(slot.level) || 90)),
            elite: Math.max(0, Math.min(4, Number(slot.elite) ?? 4)),
            weaponLevel: Math.max(
              1,
              Math.min(90, Number(slot.weaponLevel) || 90)
            ),
            equipForge: Math.max(
              0,
              Math.min(3, Number(slot.equipForge) ?? 3)
            ) as 0 | 1 | 2 | 3,
          };
        }) as CombatPlannerState["squad"])
      : fallback.squad;

  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === raw.target?.enemyId) ??
    COMBAT_CATALOG.enemies[0];

  const isV2Plus = typeof raw.version === "number" && raw.version >= 2;
  const rawMicro: Partial<CombatMicroTechConfig> = isV2Plus
    ? (raw.microTechs ?? {})
    : {};
  const microTechs: CombatMicroTechConfig = {
    liinoToggleCharge:
      typeof rawMicro.liinoToggleCharge === "boolean"
        ? rawMicro.liinoToggleCharge
        : DEFAULT_MICRO_TECHS.liinoToggleCharge,
    juePrisonPullAndDetonate:
      typeof rawMicro.juePrisonPullAndDetonate === "boolean"
        ? rawMicro.juePrisonPullAndDetonate
        : DEFAULT_MICRO_TECHS.juePrisonPullAndDetonate,
    tangPlungeDetonate:
      typeof rawMicro.tangPlungeDetonate === "boolean"
        ? rawMicro.tangPlungeDetonate
        : DEFAULT_MICRO_TECHS.tangPlungeDetonate,
    jsspsiInkSoulDetonate:
      typeof rawMicro.jsspsiInkSoulDetonate === "boolean"
        ? rawMicro.jsspsiInkSoulDetonate
        : DEFAULT_MICRO_TECHS.jsspsiInkSoulDetonate,
    sweetpieFieldPickup:
      typeof rawMicro.sweetpieFieldPickup === "boolean"
        ? rawMicro.sweetpieFieldPickup
        : DEFAULT_MICRO_TECHS.sweetpieFieldPickup,
    earlyBombAndDerivedTech:
      typeof rawMicro.earlyBombAndDerivedTech === "boolean"
        ? rawMicro.earlyBombAndDerivedTech
        : DEFAULT_MICRO_TECHS.earlyBombAndDerivedTech,
  };

  const rawHorizon = Number(raw.horizonSeconds);
  const horizonSeconds = rawHorizon === 24 || rawHorizon === 45 ? rawHorizon : 0;

  const rawRounds = Number(raw.chargeRounds ?? 0);
  const chargeRounds: 0 | 1 | 2 | 3 =
    rawRounds === 1 || rawRounds === 2 || rawRounds === 3 ? rawRounds : 0;

  const rawTolerance = Number(raw.tolerancePct ?? 0);
  const tolerancePct = Number.isFinite(rawTolerance)
    ? Math.max(0, Math.min(25, Math.round(rawTolerance * 10) / 10))
    : 0;

  const rawMainCtrl =
    (raw.version ?? 1) < 5 &&
    raw.presetId === "cryst_jsspsi_lastrite" &&
    raw.mainControlOp === "别礼"
      ? "祀"
      : typeof raw.mainControlOp === "string"
        ? raw.mainControlOp
        : undefined;
  const mainControlOp = resolveMainControlOp(squad, rawMainCtrl);

  const clampRes = (val: unknown, defVal: number) =>
    Math.max(-80, Math.min(90, Number(val ?? defVal)));

  return {
    version: 8,
    presetId:
      typeof raw.presetId === "string" ? raw.presetId : fallback.presetId,
    startMode: raw.startMode === "hot" ? "hot" : "cold",
    horizonSeconds,
    chargeRounds,
    tolerancePct,
    mainControlOp,
    squad,
    target: {
      enemyId: enemy.id,
      level: Math.max(1, Math.min(90, Number(raw.target?.level) || 90)),
      def: Math.max(0, Math.min(2000, Number(raw.target?.def ?? enemy.def))),
      res: {
        Physical: clampRes(raw.target?.res?.Physical, enemy.res.Physical),
        Fire: clampRes(raw.target?.res?.Fire, enemy.res.Fire),
        Pulse: clampRes(raw.target?.res?.Pulse, enemy.res.Pulse),
        Cryst: clampRes(raw.target?.res?.Cryst, enemy.res.Cryst),
        Natural: clampRes(raw.target?.res?.Natural, enemy.res.Natural),
      },
    },
    microTechs,
    customTimeline: Array.isArray(raw.customTimeline)
      ? raw.customTimeline.filter((step) => step && step.kind !== "finisher")
      : null,
  };
}

export function loadCombatState(
  roster?: Record<string, OperatorProfileEntry>
): CombatPlannerState {
  try {
    const raw = localStorage.getItem(COMBAT_STORAGE_KEY);
    if (!raw) return createDefaultCombatState(roster);
    return sanitizeCombatState(JSON.parse(raw), roster);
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
