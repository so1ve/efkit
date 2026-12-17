import {
  COMBAT_CATALOG,
  computeOperatorPanelStats,
  ELEMENT_LABELS,
  EQUIP_BY_ID,
  EQUIPS_BY_PART,
  getSkillBlackboard,
  getSkillCooldown,
  pickEquipSetForSuit,
  PURE_UTILITY_SUIT_OPERATORS,
  recommendGearForRole,
  RESISTANCE_GRADES,
  resolveMainControlOp,
  resolvePrimaryCarryLoadout,
  weaponRanksFromRefine,
  type AttrKey,
  type CombatElement,
  type CombatMicroTechConfig,
  type CombatPlannerState,
  type CombatT4Equip,
  type EnemyTargetConfig,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
  type RotationStepSpec,
  type StartMode,
  type TimelineActionKind,
} from "./combat-data";

export type RotationAxis = "charge" | "burst";
export type RotationPhase = "charge" | "ready" | "setup" | "burst";

export const AXIS_LABELS: Record<RotationAxis, string> = {
  charge: "充能轴",
  burst: "爆发轴",
};

export const PHASE_LABELS: Record<RotationPhase, string> = {
  charge: "1 蓄能循环",
  ready: "2 恰好满能",
  setup: "3 爆发铺垫",
  burst: "4 爆发倾泻",
};

export interface DamageMultiplierBreakdown {
  hitLabel: string;
  element: CombatElement;
  isReaction: boolean;
  panelAtk: number;
  runtimeAtk: number;
  atkFormulaNote: string;
  skillMultiplier: number;
  levelCoeff: number;
  artsIntensityMult: number;
  critMult: number;
  dmgBonusMult: number;
  dmgBonusSources: string[];
  ampMult: number;
  ampSources: string[];
  vulnMult: number;
  vulnSources: string[];
  staggerMult: number;
  defMult: number;
  resMult: number;
  baseRes: number;
  effectiveRes: number;
  resSources: string[];
  expectedDamage: number;
}

export interface SimulatedTimelineStep {
  index: number;
  specId: string;
  timeStart: number;
  timeEnd: number;
  axis: RotationAxis;
  phase: RotationPhase;
  roundKey: string;
  roundLabel: string;
  orbHint?: string;
  operatorName: string;
  /** Secondary operator credited when a main-DPS action detonates an ally's field effect (e.g. 主控下落引爆汤汤巨浪 / 重击触发诀集束打击) */
  creditedFollowUpOperator?: string;
  creditedFollowUpDamage?: number;
  kind: TimelineActionKind;
  actionLabel: string;
  triggerSource: string;
  microTechTag?: string;
  spBefore: number;
  spAfter: number;
  spDeltaNote: string;
  ultPctAfter: Record<string, number>;
  enemyBadges: string[];
  directDamage: number;
  reactionDamage: number;
  totalDamage: number;
  cumulativeDamage: number;
  warning?: string;
  primaryBreakdown: DamageMultiplierBreakdown | null;
  reactionBreakdown: DamageMultiplierBreakdown | null;
}

export interface OperatorDamageContribution {
  operatorName: string;
  element: CombatElement;
  panelAtk: number;
  ultChargeEff: number;
  artsIntensity: number;
  attackAndFinisherDmg: number;
  battleSkillDmg: number;
  comboSkillDmg: number;
  ultSkillDmg: number;
  reactionDmg: number;
  totalDamage: number;
  sharePct: number;
  personalDps: number;
  casts: {
    attack: number;
    battle: number;
    combo: number;
    ult: number;
    reactions: number;
  };
}

export interface ResistanceTierEval {
  grade: string;
  label: string;
  resValue: number;
  totalDamage: number;
  dps: number;
  relativeToDPct: number;
  shredGainPct: number;
}

export interface AxisSegmentSummary {
  axis: RotationAxis;
  stepCount: number;
  startTime: number;
  endTime: number;
  durationSeconds: number;
  totalDamage: number;
  dps: number;
  damageSharePct: number;
}

export interface RotationRoundSummary {
  roundKey: string;
  roundLabel: string;
  axis: RotationAxis;
  stepCount: number;
  startTime: number;
  endTime: number;
  durationSeconds: number;
  totalDamage: number;
  milestoneNote?: string;
}

export interface SingleModeSimulationResult {
  mode: StartMode;
  durationSeconds: number;
  totalDamage: number;
  dps: number;
  directDamageTotal: number;
  reactionDamageTotal: number;
  enemyMaxHp: number;
  hpCutPct: number;
  estimatedTtkSeconds: number;
  spConsumedTotal: number;
  spRecoveredTotal: number;
  comboTriggerCount: number;
  reactionTriggerCount: number;
  microTechCount: number;
  chargeAxis: AxisSegmentSummary;
  burstAxis: AxisSegmentSummary;
  rounds: RotationRoundSummary[];
  /** Timestamp where first Charge Axis transitions into Burst Axis (0 for Hot Start) */
  burstTransitionTime: number | null;
  ultReadyTimeByOp: Record<string, number | null>;
  ultOverflowPctByOp: Record<string, number>;
  /** Unscaled base Ultimate Energy earned during Charge Axis per operator */
  baseUspInChargeByOp: Record<string, number>;
  /** Exact Charge Efficiency Threshold (1.0 = 100%, 1.15 = 115%) required to fill Ultimate in the active Charge Axis */
  requiredChargeEffByOp: Record<string, number>;
  steps: SimulatedTimelineStep[];
  byOperator: OperatorDamageContribution[];
}

export interface FullCombatEvaluation {
  primary: SingleModeSimulationResult;
  alternate: SingleModeSimulationResult;
  coldResult: SingleModeSimulationResult;
  hotResult: SingleModeSimulationResult;
  /** Baseline DPS with all micro-techs disabled (for instant quantification of micro-tech gain) */
  noMicroTechDps: number;
  microTechGainPct: number;
  panelByOp: Record<string, OperatorPanelStats>;
  autoTimeline: RotationStepSpec[];
  resistanceMatrix: ResistanceTierEval[];
}

/* --- Internal Discrete-Event Combat Runtime State --- */

interface TimedEffect {
  id: string;
  label: string;
  expiresAt: number;
  value: number;
  element?: CombatElement | "Spell" | "All";
  owner?: string;
  normalAttackOnly?: boolean;
}

interface SimRuntime {
  t: number;
  sp: number; // 0..300 (3 bars)
  spConsumed: number;
  spRecovered: number;
  comboTriggers: number;
  reactionTriggers: number;
  microTechTriggers: number;

  // Per-operator state
  ultEnergy: Record<string, number>;
  ultMax: Record<string, number>;
  baseUspInCharge: Record<string, number>;
  ultReadyAt: Record<string, number | null>;
  ultOverflowPct: Record<string, number>;
  comboReadyAt: Record<string, number>;
  ultCdReadyAt: Record<string, number>;

  // Operator-specific mechanic counters & micro-tech states
  sweetpieHotNature: number; // 小刻 热切天性 0..3
  sweetpieWeaponsHeld: number; // 小刻 手中武器数 0..3
  sweetpieWeaponsOnField: number; // 场地掉落武器数 0..3
  sweetpieFoodOnField: number; // 野餐点心/蜜饼掉落数
  sweetpieHoneyCdUntil: number; // 天赋 来块蜜饼吧 20s CD

  laevatMolten: number; // 莱万汀 熔火 0..4
  laevatUltUntil: number; // 莱万汀 黄昏持续 (强化期间自身不可获终结能量)
  laevatIgnoreFireUntil: number;

  typhoeaRev: number; // 提弗洛斯 启示 0..8
  typhoeaArrows: number; // 提弗洛斯 猎矢 0..4

  avywenLances: number; // 艾维文娜 雷枪数
  avywenStrongLance: boolean;

  zhuangSwords: number; // 庄方宜 青霆剑 0..9
  zhuangFirstBattleCastDone: boolean; // 庄方宜 1潜 和合四象: 进战首次战技额外+1柄青霆剑(无视单次上限)
  zhuangUltUntil: number; // 天理合真状态
  zhuangFreeBattleReady: boolean;

  tangVortex: number; // 汤汤 涡流 0..2
  tangGraphicUntil: number; // 汤汤 古老图形演化截止时间 (> t 时可下落提前引爆!)
  tangNaturalWavePending: boolean;

  pograniOaths: number; // 骏卫 铁誓 0..5
  mifuStage: 1 | 2 | 3; // 弭弗 清波三艺段数 (1断云, 2追形, 3开天)
  mingheEnhanced: boolean; // 明河 奔霆就绪
  endminCrystal: boolean; // 管理员 源石结晶附着

  juePrisonUntil: number; // 诀 囹圄状态截止时间 (> t 时阵诀 智战技可提前引爆!)
  jueArrayUntil: number; // 诀 破晦阵持续时间
  jueClusterHits: number; // 破晦阵已触发集束打击次数 0..2
  jueP2Ready: boolean; // 二段终结技 破晦诀明 解锁状态

  liinoSingingUntil: number; // 梨诺 演唱姿态
  liinoHighSongUntil: number; // 梨诺 高歌姿态 (期间无法获得终结能量，可0技力提前中止)
  liinoToggleCdUntil: number; // 梨诺 姿态中止后短暂战技冷却 (~2.5s)
  liinoRefundReadyUntil: number; // 梨诺 一等星的鼓舞: 下次电/自干员战技返10技力
  liinoYaoyeStacks: number; // 曜夜的首演 医疗叠攻层数 0..4

  jsspsiInkUntil: number; // 祀 笔意持续截止
  jsspsiInkRate: number; // 笔意伤害记录比例 (13%)
  jsspsiInkRecordedPool: number; // 笔意累计记录待爆真伤池
  jsspsiSettledTrueDamage: number; // 自然到期自动爆开的笔意真伤累计（未挂靠单步followUp时兜底计入祀总伤）
  jsspsiStage: "normal" | "qimo" | "shoubi"; // 河山共影 -> 起墨(15) -> 收笔(0)
  jsspsiSoulActive: boolean;

  boundaBombUntil: number; // 萤石 自制炸弹黏附截止 (> t 时终结技可提前引爆 +30%!)
  boundaSlowUntil: number; // 萤石 缓速状态 (落井下石天赋 +20% 增伤)

  camilleHuntReadyUntil: number; // 卡缪 终结技后 0技力追猎替换战技
  camilleBloodStacks: number; // 卡缪 血涌苏生层数 0..5

  miminoUnitUntil: number; // 米米诺 便携式守备单元黏附截止
  lifengComboBuff: boolean; // 黎风/卡缪 连击Buff
  lastriteInfusionUntil: number; // 别礼 塞什卡的秘传: 主控下次重击生成幻影追击+寒冷附着
  xaihiCrystalCharges: number; // 赛希 支援晶体剩余重击触发次数 0..2
  yvonneInstantHeavy: boolean; // 伊冯 科技连击: 冰冰弹冻结后下次普攻直接施放+50%重击
  lastAppliedSpellElem: Exclude<CombatElement, "Physical"> | null; // 阵诀 意触发连携快照属性
  yuzhongNextComboBonus: Record<string, number>; // 玉中身: 定身/终结技后下次连携+40%~70%
  hongyuanNextSkillBonus: Record<string, number>; // 宏愿: 源石结晶/冻结后下次战技或终结技物伤+57.6%~100.8%

  // Weapon / Suit per-operator stacks & timed buffs
  selfAtkBuffs: TimedEffect[];
  teamAtkBuffs: TimedEffect[];
  selfDmgBuffs: TimedEffect[];
  teamDmgBuffs: TimedEffect[];
  teamAmpBuffs: TimedEffect[];
  enemyVulnDebuffs: TimedEffect[];
  enemyResShreds: TimedEffect[];
  selfArtsIntBuffs: TimedEffect[];
  selfCritRateBuffs: TimedEffect[];
  selfCritDmgBuffs: TimedEffect[];
  nextComboStacks: Record<string, number>; // 50式应龙
  nextBattleStacks: Record<string, number>; // 碾骨
  disasterSuitUsed: Record<string, boolean>; // 天灾防护首战技返50技力
  windStacks: Record<string, number>; // 寒夜幽影 身形如风层数

  // Enemy status
  poiseCurrent: number;
  poiseMax: number;
  staggerUntil: number;
  finisherAvailable: boolean;
  immobilizeUntil: number;
  armorBreakStacks: number; // 破防 0..4
  fractureUntil: number;
  fractureBonus: number;
  inflictElem: CombatElement | null;
  inflictStacks: number; // 0..4
  lastConsumedStacks: number;
  burningUntil: number;
  burningBonus: number;
  conductUntil: number;
  conductLevel: number;
  conductBonus: number;
  frozenUntil: number;
  corruptUntil: number;
  corruptResShred: number;

  // Recent event flags for combo triggers in the immediately following window
  recentEvents: Set<string>;
  /** Skip UI breakdown strings/arrays during batch gear/rotation optimization */
  fastScoreOnly?: boolean;
}

const EMPTY_ULT_PCT: Record<string, number> = {};
const EMPTY_BADGES: string[] = [];

// Official Endfield SP bar natural recovery: 1 bar (100 SP) per 8.0s = 12.5 SP/s (300 SP full in 24s)
const SP_NATURAL_REGEN_PER_SEC = 12.5;

function artsAnomalyEnhance(em: number): number {
  if (em <= 0) return 0;
  return (2 * em) / (em + 300);
}

function activeEffects(list: TimedEffect[], now: number): TimedEffect[] {
  return list.filter((e) => e.expiresAt > now);
}

function upsertTimedEffect(
  list: TimedEffect[],
  eff: TimedEffect
): TimedEffect[] {
  const filtered = list.filter((e) => e.id !== eff.id);
  filtered.push(eff);
  return filtered;
}

function getRuntimeArtsIntensity(
  rt: SimRuntime,
  panel: OperatorPanelStats
): number {
  let em = panel.artsIntensity;
  for (const b of activeEffects(rt.selfArtsIntBuffs, rt.t)) {
    if (b.owner === panel.operatorName) em += b.value;
  }
  return em;
}

function triggerChangxiSuitIfEquipped(
  rt: SimRuntime,
  panel: OperatorPanelStats
) {
  if (panel.activeSuit?.id === "suit_usp02") {
    rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
      id: "team:changxi",
      label: "长息全队增伤",
      element: "All",
      value: panel.activeSuit.bb.dmg_up ?? 0.16,
      expiresAt: rt.t + (panel.activeSuit.bb.duration ?? 15),
    });
  }
}

function computeDamageBreakdown(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  opts: {
    hitLabel: string;
    element: CombatElement;
    skillMult: number;
    skillKind: "attack" | "battle" | "combo" | "ult" | "reaction";
    isReaction?: boolean;
    extraCritDmg?: number;
    extraDmgBonus?: number;
    extraDmgBonusLabel?: string;
    consumeComboBuff?: boolean;
  }
): DamageMultiplierBreakdown {
  const now = rt.t;
  const fast = Boolean(rt.fastScoreOnly);
  const opName = panel.operatorName;
  const hitElem = opts.element;
  const isSpell = hitElem !== "Physical";
  const isReaction = Boolean(opts.isReaction);

  // 1. Runtime ATK
  let runtimeAtkPct = panel.permanentAtkPct;
  for (const b of activeEffects(rt.selfAtkBuffs, now)) {
    if (b.owner === opName) runtimeAtkPct += b.value;
  }
  for (const b of activeEffects(rt.teamAtkBuffs, now)) {
    runtimeAtkPct += b.value;
  }
  const runtimeAtk =
    (panel.baseAtkTotal * (1 + runtimeAtkPct) + panel.flatAtk) *
    (1 + panel.abilityAtkScalar);
  const atkFormulaNote = fast
    ? ""
    : `白值(${panel.baseOpAtk}+${panel.baseWeaponAtk}) × (1+${(
        runtimeAtkPct * 100
      ).toFixed(1)}%) × 能力区(1+${(panel.abilityAtkScalar * 100).toFixed(1)}%)`;

  // 2. Level coeff & Originium Arts Intensity (for reactions / arts burst / physical anomaly)
  const em = getRuntimeArtsIntensity(rt, panel);
  const levelCoeff = isReaction
    ? isSpell
      ? 1 + (loadout.level - 1) / 196
      : 1 + (loadout.level - 1) / 392
    : 1.0;
  const artsIntensityMult = isReaction ? 1 + em / 100 : 1.0;

  // 3. Crit expectation
  let cRate = panel.critRate;
  let cDmg = panel.critDmg + (opts.extraCritDmg ?? 0);
  for (const b of activeEffects(rt.selfCritRateBuffs, now)) {
    if (b.owner === opName) cRate += b.value;
  }
  for (const b of activeEffects(rt.selfCritDmgBuffs, now)) {
    if (b.owner === opName) cDmg += b.value;
  }
  cRate = Math.max(0, Math.min(1, cRate));
  const critMult = 1 + cRate * cDmg;

  // 4. Additive Damage Bonus Zone
  let dmgBonus = 0;
  const dmgBonusSources: string[] = [];
  const addBonus = (val: number, label: string) => {
    if (Math.abs(val) < 1e-4) return;
    dmgBonus += val;
    if (!fast) dmgBonusSources.push(`${label} +${(val * 100).toFixed(1)}%`);
  };

  addBonus(panel.elemDmgBonus[hitElem], `${ELEMENT_LABELS[hitElem]}增伤`);
  if (isSpell) addBonus(panel.spellDmgBonus, "常驻法术增伤");
  addBonus(panel.allDmgBonus, "全类型增伤");
  if (opts.extraDmgBonus && opts.extraDmgBonusLabel) {
    addBonus(opts.extraDmgBonus, opts.extraDmgBonusLabel);
  }
  if (opName === "萤石" && rt.boundaSlowUntil > now) {
    addBonus(0.2, "落井下石缓速增伤");
  }
  if (opName === "陈千语" && (loadout.potential ?? 0) >= 1) {
    addBonus(0.1, "1潜半血斩杀均摊");
  }

  if (!isReaction) {
    if (opts.skillKind === "attack") {
      addBonus(panel.normalAttackDmgBonus, "普攻增伤");
    } else {
      addBonus(panel.allSkillDmgBonus, "全技能增伤");
      if (opts.skillKind === "battle") {
        addBonus(panel.battleSkillDmgBonus, "战技增伤");
      } else if (opts.skillKind === "combo") {
        addBonus(panel.comboSkillDmgBonus, "连携技增伤");
      } else if (opts.skillKind === "ult") {
        addBonus(panel.ultSkillDmgBonus, "终结技增伤");
      }
    }
  }

  for (const b of activeEffects(rt.selfDmgBuffs, now)) {
    if (b.owner !== opName) continue;
    if (b.normalAttackOnly && (isReaction || opts.skillKind !== "attack")) {
      continue;
    }
    const matchElem =
      !b.element ||
      b.element === "All" ||
      (b.element === "Spell" && isSpell) ||
      b.element === hitElem;
    if (matchElem) addBonus(b.value, b.label);
  }
  for (const b of activeEffects(rt.teamDmgBuffs, now)) {
    const matchElem =
      !b.element ||
      b.element === "All" ||
      (b.element === "Spell" && isSpell) ||
      b.element === hitElem;
    if (matchElem) addBonus(b.value, b.label);
  }

  if (opts.skillKind === "combo" && (rt.nextComboStacks[opName] ?? 0) > 0) {
    const st = rt.nextComboStacks[opName];
    addBonus(0.2 * st, `应龙之锐(${st}层)`);
    rt.nextComboStacks[opName] = 0;
  }
  if (opts.skillKind === "battle" && (rt.nextBattleStacks[opName] ?? 0) > 0) {
    const st = rt.nextBattleStacks[opName];
    addBonus(0.3 * st, `碾骨重压(${st}层)`);
    rt.nextBattleStacks[opName] = 0;
  }
  if (opts.skillKind === "combo" && (rt.yuzhongNextComboBonus[opName] ?? 0) > 0) {
    addBonus(rt.yuzhongNextComboBonus[opName], "玉中身落墨连携");
    rt.yuzhongNextComboBonus[opName] = 0;
  }
  if (
    (opts.skillKind === "battle" || opts.skillKind === "ult") &&
    hitElem === "Physical" &&
    (rt.hongyuanNextSkillBonus[opName] ?? 0) > 0
  ) {
    addBonus(rt.hongyuanNextSkillBonus[opName], "宏愿结晶物伤");
    rt.hongyuanNextSkillBonus[opName] = 0;
  }
  if (
    opts.consumeComboBuff &&
    rt.lifengComboBuff &&
    (opts.skillKind === "battle" || opts.skillKind === "ult")
  ) {
    addBonus(opts.skillKind === "battle" ? 0.3 : 0.2, "连击加成");
    rt.lifengComboBuff = false;
  }

  const dmgBonusMult = 1 + dmgBonus;

  // 5. Amplification Zone (增幅区)
  let amp = 0;
  const ampSources: string[] = [];
  for (const b of activeEffects(rt.teamAmpBuffs, now)) {
    if (b.owner && b.owner !== opName && b.id.startsWith("self_")) continue;
    const match =
      !b.element ||
      b.element === "All" ||
      (b.element === "Spell" && isSpell) ||
      b.element === hitElem;
    if (match) {
      amp += b.value;
      if (!fast) ampSources.push(`${b.label} +${(b.value * 100).toFixed(1)}%`);
    }
  }
  const ampMult = 1 + amp;

  // 6. Vulnerability & Status Damage-Taken Zone (脆弱与异常易伤区)
  let vuln = 0;
  let crystSpecificVuln = 0;
  const vulnSources: string[] = [];
  for (const b of activeEffects(rt.enemyVulnDebuffs, now)) {
    const match =
      !b.element ||
      b.element === "All" ||
      (b.element === "Spell" && isSpell) ||
      b.element === hitElem;
    if (match) {
      vuln += b.value;
      if (b.element === "Cryst") crystSpecificVuln += b.value;
      if (!fast) vulnSources.push(`${b.label} +${(b.value * 100).toFixed(1)}%`);
    }
  }
  // 别礼 天赋2 低温脆性: 终结技临终别礼造成伤害时，目标寒冷脆弱效果视为原本的 1.5 倍!
  if (
    opName === "别礼" &&
    opts.skillKind === "ult" &&
    hitElem === "Cryst" &&
    crystSpecificVuln > 0
  ) {
    const extraBrittle = crystSpecificVuln * 0.5;
    vuln += extraBrittle;
    if (!fast) {
      vulnSources.push(`低温脆性(寒脆×1.5) +${(extraBrittle * 100).toFixed(1)}%`);
    }
  }

  let statusTaken = 0;
  if (hitElem === "Physical" && rt.fractureUntil > now) {
    statusTaken += rt.fractureBonus;
    if (!fast) vulnSources.push(`碎甲易伤 +${(rt.fractureBonus * 100).toFixed(1)}%`);
  }
  if (isSpell && rt.conductUntil > now) {
    statusTaken += rt.conductBonus;
    if (!fast) vulnSources.push(`导电法术易伤 +${(rt.conductBonus * 100).toFixed(1)}%`);
  }
  if (hitElem === "Fire" && rt.burningUntil > now) {
    statusTaken += rt.burningBonus;
    if (!fast) vulnSources.push(`燃烧火伤加深 +${(rt.burningBonus * 100).toFixed(1)}%`);
  }
  const vulnMult = (1 + vuln) * (1 + statusTaken);

  // 7. Stagger / Broken Zone (失衡易伤区)
  const isStaggered = rt.staggerUntil > now;
  const staggerMult = isStaggered ? 1.3 + panel.brokenDmgBonus : 1.0;

  // 8. Defense Zone (100 / (100 + DEF))
  const effDef = Math.max(0, target.def);
  const defMult = 100 / (100 + effDef);

  // 9. Resistance Zone (1 - min(90, R_eff)/100)
  const baseRes = target.res[hitElem] ?? 0;
  let shred = 0;
  const resSources: string[] = [];
  if (rt.corruptUntil > now && rt.corruptResShred > 0) {
    shred += rt.corruptResShred;
    resSources.push(`腐蚀减全抗 -${rt.corruptResShred}`);
  }
  if (
    opName === "莱万汀" &&
    hitElem === "Fire" &&
    rt.laevatIgnoreFireUntil > now
  ) {
    shred += 20;
    resSources.push("灼心天赋无视火抗 -20");
  }
  if (
    opName === "庄方宜" &&
    hitElem === "Pulse" &&
    (loadout.potential ?? 0) >= 5 &&
    rt.zhuangUltUntil > now
  ) {
    shred += 15;
    resSources.push("风云之变(5潜)无视电抗 -15");
  }
  for (const s of activeEffects(rt.enemyResShreds, now)) {
    if (!s.element || s.element === "All" || s.element === hitElem) {
      shred += s.value;
      resSources.push(`${s.label} -${s.value}`);
    }
  }
  const effectiveRes = Math.min(
    COMBAT_CATALOG.battleConst.maxResistance,
    baseRes - shred
  );
  const resMult = Math.max(0.1, 1 - effectiveRes / 100);

  const expectedDamage =
    runtimeAtk *
    opts.skillMult *
    levelCoeff *
    artsIntensityMult *
    critMult *
    dmgBonusMult *
    ampMult *
    vulnMult *
    staggerMult *
    defMult *
    resMult;

  // Record 祀 笔意 damage pool (13% of all damage taken by the target while 笔意 is active!)
  if (rt.jsspsiInkUntil > now && rt.jsspsiInkRate > 0) {
    rt.jsspsiInkRecordedPool += expectedDamage * rt.jsspsiInkRate;
  }

  if (fast) {
    return { expectedDamage } as DamageMultiplierBreakdown;
  }

  return {
    hitLabel: opts.hitLabel,
    element: hitElem,
    isReaction,
    panelAtk: Math.round(panel.panelAtk),
    runtimeAtk: Math.round(runtimeAtk),
    atkFormulaNote,
    skillMultiplier: opts.skillMult,
    levelCoeff,
    artsIntensityMult,
    critMult,
    dmgBonusMult,
    dmgBonusSources,
    ampMult,
    ampSources,
    vulnMult,
    vulnSources,
    staggerMult,
    defMult,
    resMult,
    baseRes,
    effectiveRes,
    resSources,
    expectedDamage,
  };
}

/* --- Weapon & Suit Runtime Trigger Hooks --- */

function applyWeaponAndSuitProcsOnCast(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  kind: "battle" | "combo" | "ult"
) {
  const opName = panel.operatorName;
  const now = rt.t;
  const wbb = panel.weaponSkillBb;
  const wid = panel.weaponSkillId;

  // J.E.T. (sk_wpn_lance_0011): 战技 +spell_dmg_up2 (15s), 连携 +spell_dmg_up3 (15s)
  if (wid === "sk_wpn_lance_0011") {
    if (kind === "battle" && wbb.spell_dmg_up2) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:jet_battle`,
        owner: opName,
        label: "J.E.T.战技太空物理",
        element: "Spell",
        value: wbb.spell_dmg_up2,
        expiresAt: now + (wbb.duration ?? 15),
      });
    }
    if (kind === "combo" && wbb.spell_dmg_up3) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:jet_combo`,
        owner: opName,
        label: "J.E.T.连携太空物理",
        element: "Spell",
        value: wbb.spell_dmg_up3,
        expiresAt: now + (wbb.duration2 ?? 15),
      });
    }
  } else if (wid === "sk_wpn_lance_0014") {
    // 曜夜的首演 (医疗 闪耀帷幕): 梨诺战技/连携/终结治疗队友叠加 4层 攻刃!
    if (wbb.atk_up) {
      rt.liinoYaoyeStacks = Math.min(
        wbb.max_stack ?? 4,
        rt.liinoYaoyeStacks + 1
      );
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:yaoye_atk",
        label: `曜夜首演(${rt.liinoYaoyeStacks}层)`,
        value: wbb.atk_up * rt.liinoYaoyeStacks,
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
  } else if (wid === "sk_wpn_lance_0016" && kind === "combo") {
    // 黄金时代: 连携治疗全队法术伤害+14%
    if (wbb.spell_dmg_up) {
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:golden_age_spell",
        label: "黄金时代全队法伤",
        element: "Spell",
        value: wbb.spell_dmg_up,
        expiresAt: now + (wbb.duration2 ?? 20),
      });
    }
  } else if (wid === "sk_wpn_funnel_0019" && kind === "battle") {
    // 寒夜幽影 (提弗洛斯专武): 施放战技后 +源石技艺强度 & 获得4层身形如风
    if (wbb.phy_spell_up) {
      rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
        id: `${opName}:hanyeyouying_em`,
        owner: opName,
        label: "寒夜幽影源石技艺",
        value: wbb.phy_spell_up,
        expiresAt: now + (wbb.wind_duration ?? 15),
      });
    }
    rt.windStacks[opName] = wbb.wind_grant ?? 4;
  } else if (wid === "sk_wpn_funnel_0016") {
    // 四二式 肃阵 (诀专武)
    const isWisd = panel.activeStance !== "阵诀 意";
    if (isWisd) {
      if (wbb.spell_dmg_up && (kind === "battle" || kind === "ult")) {
        rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
          id: `${opName}:suzhen_spell`,
          owner: opName,
          label: "四二式肃阵法伤",
          element: "Spell",
          value: wbb.spell_dmg_up,
          expiresAt: now + (wbb.duration ?? 20),
        });
      }
      if (wbb.atk_up2 && kind === "combo") {
        rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
          id: `${opName}:suzhen_atk`,
          owner: opName,
          label: "四二式肃阵攻刃",
          value: wbb.atk_up2,
          expiresAt: now + (wbb.duration2 ?? 20),
        });
      }
    } else if (kind === "combo" || kind === "ult") {
      if (wbb.spell_dmg_taken_up2) {
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:suzhen_will",
          label: "四二式肃阵法易伤",
          element: "Spell",
          value: (wbb.spell_dmg_taken_up ?? 0.1) + wbb.spell_dmg_taken_up2,
          expiresAt: now + (wbb.duration4 ?? 25),
        });
      }
    }
  } else if (wid === "sk_wpn_funnel_0018" && kind === "combo") {
    // 联结点: 连携施加法术脆弱/附着时 自身+队友攻刃
    if (wbb.atk_up) {
      rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
        id: `${opName}:lianjiedian_self`,
        owner: opName,
        label: "联结点自身攻刃",
        value: wbb.atk_up * 2,
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
    if (wbb.atk_up2) {
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:lianjiedian",
        label: "联结点全队攻刃",
        value: wbb.atk_up2 * 2,
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
  } else if (wid === "sk_wpn_funnel_0009") {
    // 遗忘: 终结技+法伤 / 连携技+法伤 独立
    if (kind === "ult" && wbb.spell_dmg_up) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:yiwang_ult`,
        owner: opName,
        label: "遗忘终结法伤",
        element: "Spell",
        value: wbb.spell_dmg_up,
        expiresAt: now + (wbb.duration ?? 15),
      });
    }
    if (kind === "combo" && wbb.spell_dmg_up2) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:yiwang_combo`,
        owner: opName,
        label: "遗忘连携法伤",
        element: "Spell",
        value: wbb.spell_dmg_up2,
        expiresAt: now + (wbb.duration2 ?? 15),
      });
    }
  } else if (wid === "sk_wpn_claym_0018") {
    // 玉中身 (祀 6★专武): 定身使敌人受全伤+dmg_taken_up (30s)，定身或终结技后下次连携+combo_dmg_up!
    if (kind === "battle" && wbb.dmg_taken_up) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:yuzhong_all",
        label: "玉中身定身易伤",
        element: "All",
        value: wbb.dmg_taken_up,
        expiresAt: now + (wbb.duration ?? 30),
      });
    }
    if ((kind === "battle" || kind === "ult") && wbb.combo_dmg_up) {
      rt.yuzhongNextComboBonus[opName] = wbb.combo_dmg_up;
    }
  } else if (wid === "sk_wpn_claym_0013") {
    // 赫拉芬格 (别礼 6★专武): 战技+寒伤 / 连携+寒伤 两层独立!
    if (kind === "battle" && wbb.cryst_dmg_up) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:helafenge_b`,
        owner: opName,
        label: "赫拉芬格战技寒伤",
        element: "Cryst",
        value: wbb.cryst_dmg_up,
        expiresAt: now + (wbb.duration ?? 15),
      });
    }
    if (kind === "combo" && wbb.cryst_dmg_up2) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:helafenge_c`,
        owner: opName,
        label: "赫拉芬格连携寒伤",
        element: "Cryst",
        value: wbb.cryst_dmg_up2,
        expiresAt: now + (wbb.duration2 ?? 15),
      });
    }
  } else if (wid === "sk_wpn_pistol_0011") {
    // 落草 (汤汤 6★专武 迸发 荡寇仇): 战技或终结技挂寒冷附着获寒伤+cryst_dmg_up2 (20s)；挂法脆使敌人受法伤+spell_damage_taken_up (20s)!
    if ((kind === "battle" || kind === "ult") && wbb.cryst_dmg_up2) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:luocao_cryst`,
        owner: opName,
        label: "落草技能寒伤",
        element: "Cryst",
        value: wbb.cryst_dmg_up2,
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
    if (
      (kind === "battle" || kind === "ult") &&
      wbb.spell_damage_taken_up &&
      (rt.tangVortex > 0 || kind === "ult")
    ) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:luocao_spell",
        label: "落草荡寇法易伤",
        element: "Spell",
        value: wbb.spell_damage_taken_up,
        expiresAt: now + (wbb.duration2 ?? 20),
      });
    }
  } else if (wid === "sk_wpn_funnel_0015") {
    // 孤舟 (庄方宜 6★专武): 战技消异常叠电伤 + 终结技后高额战技电伤
    if (kind === "battle" && wbb.pulse_dmg_up2) {
      const prev = activeEffects(rt.selfDmgBuffs, now).find(
        (b) => b.id === `${opName}:guzhou_b`
      );
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:guzhou_b`,
        owner: opName,
        label: "孤舟战技电伤",
        element: "Pulse",
        value: Math.min(wbb.pulse_dmg_up2 * 2, (prev?.value ?? 0) + wbb.pulse_dmg_up2),
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
    if (kind === "ult" && wbb.pulse_dmg_up3) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:guzhou_u`,
        owner: opName,
        label: "孤舟天理电伤",
        element: "Pulse",
        value: wbb.pulse_dmg_up3,
        expiresAt: now + (wbb.duration2 ?? 25),
      });
    }
  } else if (wid === "sk_wpn_sword_0006" && kind === "ult") {
    // 熔铸火焰 (莱万汀 6★专武): 终结技后普通攻击伤害 +120%~210% (仅对普通攻击生效，绝不加成战技/连携/异常反应)!
    if (wbb.normal_atk_up) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:rongzhu_atk`,
        owner: opName,
        label: "熔铸火焰魔剑普攻",
        element: "Fire",
        value: wbb.normal_atk_up,
        expiresAt: now + (wbb.duration ?? 20),
        normalAttackOnly: true,
      });
    }
  } else if (wid === "sk_wpn_sword_0021" && kind === "combo") {
    // 宏愿 (管理员 6★专武): 施加源石结晶后下次战技/终结技物伤+57.6%~100.8%
    if (wbb.phy_dmg_up) {
      rt.hongyuanNextSkillBonus[opName] = wbb.phy_dmg_up;
    }
  } else if (wid === "sk_wpn_funnel_0011" && kind === "combo") {
    // 使命必达 (洁尔佩塔 6★专武): 连携击飞后全队法伤+spell_dmg_up
    if (wbb.spell_dmg_up) {
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:shimingbida",
        label: "使命必达全队法伤",
        element: "Spell",
        value: wbb.spell_dmg_up + (wbb.spell_dmg_up2 ?? 0),
        expiresAt: now + (wbb.duration ?? 15),
      });
    }
  } else if (wid === "sk_wpn_funnel_0013" && kind === "battle") {
    // 沧溟星梦 (艾尔黛拉 6★专武): 消耗腐蚀后目标受法伤+spell_dmg_taken_up
    if (wbb.spell_dmg_taken_up && rt.corruptUntil > now) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:cangming_spell",
        label: "沧溟星梦法易伤",
        element: "Spell",
        value: wbb.spell_dmg_taken_up,
        expiresAt: now + (wbb.duration ?? 25),
      });
    }
  } else if (
    wid === "sk_wpn_pistol_0013" &&
    (kind === "battle" || kind === "combo" || kind === "ult")
  ) {
    // 明日之星 (狼卫/萤石/米米诺辅助推荐): 施加破防/法术附着 全队物理与法术伤害+dmg_up (20s)
    if (wbb.dmg_up) {
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:mingrizhixing",
        label: "明日之星全队增伤",
        element: "All",
        value: wbb.dmg_up,
        expiresAt: now + (wbb.duration ?? 20),
      });
    }
  } else if (wid === "sk_wpn_sword_0020" && kind === "battle") {
    // 逐鳞3.0 (阿列什辅助推荐): 战技施加冻结使目标受寒伤+cryst_dmg_up (15s)
    if (wbb.cryst_dmg_up && rt.inflictElem === "Cryst" && rt.inflictStacks > 0) {
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:zhulin_cryst",
        label: "逐鳞冻结寒易伤",
        element: "Cryst",
        value: wbb.cryst_dmg_up,
        expiresAt: now + (wbb.duration ?? 15),
      });
    }
  } else if (wbb.atk_up && wbb.atk_up < 2 && kind === "combo") {
    rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
      id: `${opName}:wpn_combo_atk`,
      owner: opName,
      label: "武器连携攻刃",
      value: wbb.atk_up,
      expiresAt: now + (wbb.duration ?? 15),
    });
  } else if (wbb.phy_dmg_up2 && (kind === "battle" || kind === "combo")) {
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:wpn_phy_stack`,
      owner: opName,
      label: "武器技能物伤",
      element: "Physical",
      value: wbb.phy_dmg_up2 * 2,
      expiresAt: now + (wbb.duration ?? 15),
    });
  } else if (wbb.cryst_dmg_up && kind === "battle") {
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:wpn_cryst`,
      owner: opName,
      label: "武器战技寒伤",
      element: "Cryst",
      value: wbb.cryst_dmg_up,
      expiresAt: now + (wbb.duration ?? 15),
    });
  }

  // Suit procs on cast
  const suit = panel.activeSuit;
  if (suit) {
    if (suit.id === "suit_atk01" && suit.bb.atk_up) {
      rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
        id: `${opName}:aboli_${kind}`,
        owner: opName,
        label: `阿伯莉(${kind === "battle" ? "战" : kind === "combo" ? "连" : "终"})`,
        value: suit.bb.atk_up,
        expiresAt: now + (suit.bb.duration ?? 15),
      });
    }
    if (suit.id === "suit_combo_cd01" && kind === "combo" && suit.bb.spell_up) {
      const prev = activeEffects(rt.selfDmgBuffs, now).find(
        (b) => b.id === `${opName}:qingbo`
      );
      const nextVal = Math.min(
        suit.bb.spell_up * (suit.bb.max_stack ?? 2),
        (prev?.value ?? 0) + suit.bb.spell_up
      );
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:qingbo`,
        owner: opName,
        label: "清波连携增伤",
        element: "All",
        value: nextVal,
        expiresAt: now + (suit.bb.duration ?? 15),
      });
    }
    if (suit.id === "suit_attri01" && kind === "combo") {
      rt.nextBattleStacks[opName] = Math.min(
        2,
        (rt.nextBattleStacks[opName] ?? 0) + 1
      );
    }
  }
}

function applyArtsBurstWeaponProcs(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  isNaturalBurst: boolean
) {
  const opName = panel.operatorName;
  const now = rt.t;
  const wid = panel.weaponSkillId;
  const wbb = panel.weaponSkillBb;

  if (wid === "sk_wpn_lance_0017" && wbb.spell_dmg_up) {
    // 甜美交易: 造成法术爆发时全队法伤+spell_dmg_up
    rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
      id: "team:sweetdeal_spell",
      label: "甜美交易全队法伤",
      element: "Spell",
      value: wbb.spell_dmg_up,
      expiresAt: now + (wbb.duration_spell ?? 15),
    });
  } else if (wid === "sk_wpn_lance_0018" && isNaturalBurst && wbb.nature_dmg_up2) {
    // 突击流星: 造成自然爆发时自然伤害+nature_dmg_up2
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:meteor_nat`,
      owner: opName,
      label: "突击流星自然爆发",
      element: "Natural",
      value: wbb.nature_dmg_up2,
      expiresAt: now + (wbb.duration_nature ?? 20),
    });
  } else if (wid === "sk_wpn_funnel_0019" && (rt.windStacks[opName] ?? 0) > 0) {
    // 寒夜幽影: 消耗1层身形如风叠法伤 (最多4层)
    rt.windStacks[opName] -= 1;
    const prev = activeEffects(rt.selfDmgBuffs, now).find(
      (b) => b.id === `${opName}:hanyeyouying_spell`
    );
    const step = wbb.spell_dmg_up2 ?? 0.08;
    const maxVal = step * (wbb.spell_dmg_max_stack ?? 4);
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:hanyeyouying_spell`,
      owner: opName,
      label: "寒夜幽影身形叠层",
      element: "Spell",
      value: Math.min(maxVal, (prev?.value ?? 0) + step),
      expiresAt: now + (wbb.spell_dmg_duration ?? 30),
    });
  } else if (wid === "sk_wpn_funnel_0020" && wbb.nature_dmg_up) {
    // 苦难的尽头: 法术爆发叠4层自然伤害
    const step = wbb.nature_dmg_up;
    const maxBase = step * (wbb.max_stack ?? 4);
    const prev = activeEffects(rt.selfDmgBuffs, now).find(
      (b) => b.id === `${opName}:kunanjintou`
    );
    const curBase = Math.min(maxBase, (prev?.value ?? 0) + step);
    const extra = curBase >= maxBase - 1e-4 ? (wbb.nature_dmg_up2 ?? 0.12) : 0;
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:kunanjintou`,
      owner: opName,
      label: "苦难尽头自然叠层",
      element: "Natural",
      value: curBase + extra,
      expiresAt: now + (wbb.duration ?? 25),
    });
  } else if (wid === "sk_wpn_funnel_0008" && wbb.spell_damage_taken_up) {
    // 爆破单元: 造成法术爆发使敌人受法伤增加
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:baopodanyuan",
      label: "爆破单元法易伤",
      element: "Spell",
      value: wbb.spell_damage_taken_up,
      expiresAt: now + (wbb.duration ?? 15),
    });
  }
}

/* --- Elemental Infliction, Burst & Anomaly Helpers --- */

function triggerForcedAnomaly(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  anomaly: "burning" | "conduct" | "frozen" | "corrupt" | "natural_burst",
  durationSec = 10,
  enhancedRate = 1.0
): DamageMultiplierBreakdown | null {
  const now = rt.t;
  const opName = panel.operatorName;
  const em = getRuntimeArtsIntensity(rt, panel);
  const enh = artsAnomalyEnhance(em);
  const suit = panel.activeSuit;
  rt.reactionTriggers += 1;

  if (anomaly === "natural_burst") {
    rt.recentEvents.add("spellburst");
    rt.recentEvents.add("naturalburst");
    rt.typhoeaRev = Math.min(8, rt.typhoeaRev + 1);
    applyArtsBurstWeaponProcs(rt, panel, true);
    if (suit?.id === "suit_spellburst") {
      const prev = activeEffects(rt.selfArtsIntBuffs, now).find(
        (b) => b.id === `${opName}:xianguan`
      );
      const nextVal = Math.min(48, (prev?.value ?? 0) + 16);
      rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
        id: `${opName}:xianguan`,
        owner: opName,
        label: "险关源石技艺",
        value: nextVal,
        expiresAt: now + 20,
      });
    }
    const mult =
      opName === "提弗洛斯" && rt.typhoeaArrows > 0
        ? 1.6 * 1.3 * enhancedRate
        : 1.6 * enhancedRate;
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: "自然爆发",
      element: "Natural",
      skillMult: mult,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  rt.recentEvents.add("spellstatus");
  if (anomaly === "burning") {
    rt.burningUntil = Math.max(rt.burningUntil, now + durationSec);
    rt.burningBonus = 0.12 * (1 + enh);
    rt.recentEvents.add("burning");
    if (suit?.id === "suit_fire_natr01") {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:donghuo_fire`,
        owner: opName,
        label: "动火套灼热爆发",
        element: "Fire",
        value: suit.bb.fire_dmg_up ?? 0.5,
        expiresAt: now + 10,
      });
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:donghuo_nat`,
        owner: opName,
        label: "动火套自然增伤",
        element: "Natural",
        value: suit.bb.nature_dmg_up ?? 0.5,
        expiresAt: now + 10,
      });
    }
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: "燃烧异常结算",
      element: "Fire",
      skillMult: 2.2,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  if (anomaly === "conduct") {
    rt.conductLevel =
      rt.conductUntil > now ? Math.min(4, rt.conductLevel + 1) : 1;
    rt.conductUntil = Math.max(rt.conductUntil, now + durationSec);
    rt.conductBonus = (0.12 + 0.04 * (rt.conductLevel - 1)) * (1 + enh);
    rt.recentEvents.add("conduct");
    if (opName === "佩丽卡" && (loadout.potential ?? 0) >= 3) {
      const prev = activeEffects(rt.selfAtkBuffs, now).find(
        (b) => b.id === "佩丽卡:p3_atk"
      );
      rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
        id: "佩丽卡:p3_atk",
        owner: "佩丽卡",
        label: "监督重任(3潜)攻刃",
        value: Math.min(0.4, (prev?.value ?? 0) + 0.2),
        expiresAt: now + 5,
      });
    }
    if (suit?.id === "suit_pulse_cryst01") {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:maichong_pulse`,
        owner: opName,
        label: "脉冲套电磁增伤",
        element: "Pulse",
        value: suit.bb.pulse_dmg_up ?? 0.5,
        expiresAt: now + 10,
      });
    }
    if (panel.weaponSkillId === "sk_wpn_funnel_0004" && panel.weaponSkillBb.dmg_up) {
      // 迷失荒野 (佩丽卡辅助推荐): 施加导电时，全队获得物理和电磁伤害+12.8%~22.4%，持续15秒
      const dur = panel.weaponSkillBb.duration ?? 15;
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:mishihuangye_phy",
        label: "迷失荒野全队物伤",
        element: "Physical",
        value: panel.weaponSkillBb.dmg_up,
        expiresAt: now + dur,
      });
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:mishihuangye_pulse",
        label: "迷失荒野全队电伤",
        element: "Pulse",
        value: panel.weaponSkillBb.dmg_up,
        expiresAt: now + dur,
      });
    }
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: "导电异常",
      element: "Pulse",
      skillMult: 1.4,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  if (anomaly === "frozen") {
    rt.frozenUntil = Math.max(rt.frozenUntil, now + 6);
    rt.recentEvents.add("frozen");
    rt.recentEvents.add("cc_control");
    if (suit?.id === "suit_pulse_cryst01") {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:maichong_cryst`,
        owner: opName,
        label: "脉冲套寒冷增伤",
        element: "Cryst",
        value: suit.bb.cryst_dmg_up ?? 0.5,
        expiresAt: now + 10,
      });
    }
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: "冻结异常",
      element: "Cryst",
      skillMult: 1.5,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  // corrupt (腐蚀: 降低全属性抗性; 诀 厉兵天赋: 持续+10s 且 最大减抗×1.1!)
  const extraDur = opName === "诀" ? 10 : 0;
  const shredMult = opName === "诀" ? 1.1 : 1.0;
  rt.corruptUntil = Math.max(rt.corruptUntil, now + durationSec + extraDur);
  rt.corruptResShred = Math.max(
    rt.corruptResShred,
    Math.round(12 * (1 + enh) * shredMult)
  );
  rt.recentEvents.add("corrupt");
  if (suit?.id === "suit_fire_natr01") {
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:donghuo_nat`,
      owner: opName,
      label: "动火套自然增伤",
      element: "Natural",
      value: suit.bb.nature_dmg_up ?? 0.5,
      expiresAt: now + 10,
    });
  }
  return computeDamageBreakdown(rt, panel, loadout, target, {
    hitLabel: `腐蚀减抗 (-${rt.corruptResShred}全抗)`,
    element: "Natural",
    skillMult: 1.4,
    skillKind: "reaction",
    isReaction: true,
  });
}

function applyArtsInfliction(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  elem: Exclude<CombatElement, "Physical">
): DamageMultiplierBreakdown | null {
  const now = rt.t;
  const opName = panel.operatorName;
  rt.lastAppliedSpellElem = elem;
  rt.recentEvents.add("spellinflict");
  if (elem === "Fire") rt.recentEvents.add("fireinflict");
  if (elem === "Pulse") rt.recentEvents.add("pulseinflict");
  if (elem === "Cryst") rt.recentEvents.add("crystinflict");
  if (elem === "Natural") rt.recentEvents.add("naturalinflict");

  if (!rt.inflictElem || rt.inflictStacks <= 0) {
    rt.inflictElem = elem;
    rt.inflictStacks = 1;
    return null;
  }

  if (rt.inflictElem === elem) {
    rt.inflictStacks = Math.min(4, rt.inflictStacks + 1);
    rt.reactionTriggers += 1;
    rt.recentEvents.add("spellburst");
    if (elem === "Natural") {
      rt.recentEvents.add("naturalburst");
      rt.typhoeaRev = Math.min(8, rt.typhoeaRev + 1);
    }
    applyArtsBurstWeaponProcs(rt, panel, elem === "Natural");
    if (panel.activeSuit?.id === "suit_burst01" && rt.inflictStacks >= 2) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:chaoyong`,
        owner: opName,
        label: "潮涌2层附着法伤",
        element: "Spell",
        value: panel.activeSuit.bb.spell_dmg_up ?? 0.35,
        expiresAt: now + 15,
      });
    }
    if (
      panel.activeSuit?.id === "suit_spellburst" &&
      (elem === "Natural" || elem === "Cryst")
    ) {
      const prev = activeEffects(rt.selfArtsIntBuffs, now).find(
        (b) => b.id === `${opName}:xianguan`
      );
      rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
        id: `${opName}:xianguan`,
        owner: opName,
        label: "险关源石技艺",
        value: Math.min(48, (prev?.value ?? 0) + 16),
        expiresAt: now + 20,
      });
    }
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${ELEMENT_LABELS[elem]}法术爆发`,
      element: elem,
      skillMult: 1.6,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  // Cross-element Arts Anomaly Reaction
  const prevElem = rt.inflictElem;
  rt.lastConsumedStacks = rt.inflictStacks;
  rt.inflictElem = null;
  rt.inflictStacks = 0;
  rt.recentEvents.add("consume");
  if (prevElem === "Fire") rt.recentEvents.add("fire_consumed");
  if (prevElem === "Cryst") rt.recentEvents.add("cryst_consumed");
  if (elem === "Fire") {
    return triggerForcedAnomaly(rt, panel, loadout, target, "burning", 10);
  }
  if (elem === "Pulse") {
    return triggerForcedAnomaly(rt, panel, loadout, target, "conduct", 10);
  }
  if (elem === "Cryst") {
    return triggerForcedAnomaly(rt, panel, loadout, target, "frozen", 6);
  }
  return triggerForcedAnomaly(rt, panel, loadout, target, "corrupt", 12);
}

function applyPhysicalAnomaly(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  kind: "stack" | "crush" | "fracture",
  appliedControl = false
): DamageMultiplierBreakdown | null {
  const now = rt.t;
  const opName = panel.operatorName;
  const em = getRuntimeArtsIntensity(rt, panel);
  const enh = artsAnomalyEnhance(em);
  rt.recentEvents.add("physicalstatus");
  if (appliedControl) rt.recentEvents.add("cc_control");

  let shatterDmg: DamageMultiplierBreakdown | null = null;
  if (rt.frozenUntil > now) {
    rt.frozenUntil = 0;
    rt.recentEvents.add("consume");
    rt.reactionTriggers += 1;
    shatterDmg = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: "碎冰物理反应",
      element: "Physical",
      skillMult: 2.4,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  if (rt.endminCrystal) {
    rt.endminCrystal = false;
    rt.recentEvents.add("consume");
    rt.recentEvents.add("originium_consumed");
  }

  if (kind === "stack") {
    rt.armorBreakStacks = Math.min(4, rt.armorBreakStacks + 1);
    rt.recentEvents.add("noguard");
    if (panel.activeSuit?.id === "suit_poise01") {
      const bonus =
        0.08 * rt.armorBreakStacks + (rt.armorBreakStacks >= 4 ? 0.16 : 0);
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:qingchaoyu`,
        owner: opName,
        label: `轻超域(${rt.armorBreakStacks}破防)`,
        element: "Physical",
        value: bonus,
        expiresAt: now + 15,
      });
    }
    return shatterDmg;
  }

  const consumed = Math.max(1, rt.armorBreakStacks);
  rt.armorBreakStacks = 0;
  rt.recentEvents.add("consume_noguard");
  rt.recentEvents.add("consume");
  rt.reactionTriggers += 1;

  if (panel.activeSuit?.id === "suit_crush_fracture") {
    const hasSpecial =
      rt.staggerUntil > now ||
      rt.endminCrystal ||
      activeEffects(rt.enemyVulnDebuffs, now).some(
        (b) => b.element === "Physical" || b.element === "All"
      );
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:jiufeng`,
      owner: opName,
      label: `旧锋(${consumed}层破防${hasSpecial ? "×1.5" : ""})`,
      element: "Physical",
      value: 0.06 * consumed * (hasSpecial ? 1.5 : 1.0),
      expiresAt: now + 20,
    });
  }

  if (kind === "fracture") {
    rt.fractureUntil = now + 15;
    rt.fractureBonus = (0.12 + 0.04 * (consumed - 1)) * (1 + enh);
    rt.recentEvents.add("fracture");
    return computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `碎甲 (${consumed}层破防 → +${(rt.fractureBonus * 100).toFixed(1)}%物易伤)`,
      element: "Physical",
      skillMult: 0.5 * (1 + consumed),
      skillKind: "reaction",
      isReaction: true,
    });
  }

  const crushMult = 1.5 * (1 + consumed) * (opName === "大潘" ? 1.2 : 1.0);
  rt.recentEvents.add("crush");
  return computeDamageBreakdown(rt, panel, loadout, target, {
    hitLabel: `猛击 (${consumed}层破防爆发)`,
    element: "Physical",
    skillMult: crushMult,
    skillKind: "reaction",
    isReaction: true,
  });
}

function addSp(
  rt: SimRuntime,
  amount: number,
  sourcePanel?: OperatorPanelStats
) {
  if (amount <= 0) return;
  rt.sp = Math.min(300, rt.sp + amount);
  rt.spRecovered += amount;
  if (sourcePanel?.activeSuit?.id === "suit_atb01") {
    rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
      id: "team:tuohuang",
      label: "拓荒回技力全队增伤",
      element: "All",
      value: sourcePanel.activeSuit.bb.dmg_up ?? 0.16,
      expiresAt: rt.t + 15,
    });
  }
  if (sourcePanel) {
    const wid = sourcePanel.weaponSkillId;
    const wbb = sourcePanel.weaponSkillBb;
    if (wid === "sk_wpn_lance_0017" && wbb.atk_up) {
      // 甜美交易: 恢复技力后全队攻刃 (至多3层)
      const prev = activeEffects(rt.teamAtkBuffs, rt.t).find(
        (b) => b.id === "team:sweetdeal_atk"
      );
      const step = wbb.atk_up;
      const maxVal = step * (wbb.max_stack ?? 3);
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:sweetdeal_atk",
        label: "甜美交易全队攻刃",
        value: Math.min(maxVal, (prev?.value ?? 0) + step),
        expiresAt: rt.t + (wbb.duration ?? 30),
      });
    } else if (wid === "sk_wpn_lance_0018" && wbb.spell_dmg_up) {
      // 突击流星: 恢复技力后全队法伤
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:meteor_spell",
        label: "突击流星全队法伤",
        element: "Spell",
        value: wbb.spell_dmg_up,
        expiresAt: rt.t + (wbb.duration_spell ?? 20),
      });
    } else if (wid === "sk_wpn_lance_0015" && wbb.atk_up) {
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:duhong_atk",
        label: "镀红祝福全队攻刃",
        value: wbb.atk_up,
        expiresAt: rt.t + (wbb.duration ?? 20),
      });
    } else if (wid === "sk_wpn_sword_0012" && wbb.atk_up2) {
      // 热熔切割器 (秋栗等先锋推荐): 回技力全队攻击力+atk_up2 (至多2层)
      const prev = activeEffects(rt.teamAtkBuffs, rt.t).find(
        (b) => b.id === "team:rerong_atk"
      );
      const step = wbb.atk_up2;
      const maxVal = step * (wbb.max_stack ?? 2);
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:rerong_atk",
        label: "热熔切割全队攻刃",
        value: Math.min(maxVal, (prev?.value ?? 0) + step),
        expiresAt: rt.t + (wbb.duration ?? 20),
      });
    } else if (wid === "sk_wpn_sword_0016" && wbb.phy_dmg_up2) {
      // 不知归 (骏卫专武): 恢复技力叠自身与队友物伤
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${sourcePanel.operatorName}:buzhigui_self`,
        owner: sourcePanel.operatorName,
        label: "不知归物伤",
        element: "Physical",
        value: wbb.phy_dmg_up2 * 3,
        expiresAt: rt.t + (wbb.duration ?? 30),
      });
      if (wbb.phy_dmg_up3) {
        rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
          id: "team:buzhigui",
          label: "不知归队友物伤",
          element: "Physical",
          value: wbb.phy_dmg_up3 * 3,
          expiresAt: rt.t + (wbb.duration ?? 30),
        });
      }
    }
  }
}

function isInEnhancementUltLock(rt: SimRuntime, opName: string): boolean {
  // Official rule: 部分干员的终结技会让自己进入强化状态，此期间不再能获得终结技能量!
  if (opName === "梨诺" && rt.liinoHighSongUntil > rt.t) return true;
  if (opName === "莱万汀" && rt.laevatUltUntil > rt.t) return true;
  if (opName === "庄方宜" && rt.zhuangUltUntil > rt.t) return true;
  return false;
}

function addUltEnergy(
  rt: SimRuntime,
  opName: string,
  baseUsp: number,
  panel: OperatorPanelStats,
  inChargeAxis = true,
  isPrimaryCarry = false
) {
  if (baseUsp <= 0) return;
  if (isInEnhancementUltLock(rt, opName)) return;
  const cur = rt.ultEnergy[opName] ?? 0;
  const cap = rt.ultMax[opName] ?? 100;
  if (
    (rt.ultCdReadyAt[opName] ?? 0) === 0 &&
    (!isPrimaryCarry || inChargeAxis || cur < cap - 1e-6)
  ) {
    rt.baseUspInCharge[opName] = (rt.baseUspInCharge[opName] ?? 0) + baseUsp;
  }
  const gain = baseUsp * panel.ultChargeEff;
  const rawNext = cur + gain;
  rt.ultEnergy[opName] = Math.min(cap, rawNext);
  if (cur < cap && rt.ultEnergy[opName] >= cap && rt.ultReadyAt[opName] == null) {
    rt.ultReadyAt[opName] = rt.t;
    rt.ultOverflowPct[opName] =
      Math.round(((rawNext - cap) / cap) * 1000) / 10;
  }
}

function distributeTeamSpUltCharge(
  rt: SimRuntime,
  netSpSpent: number,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  triggeredBattleCast = true,
  inChargeAxis = true
) {
  if (netSpSpent > 0) {
    const primaryCarryName = resolvePrimaryCarryLoadout(squad).operatorName;
    const baseTeamUsp = (netSpSpent / 100) * 6.5;
    for (const s of squad) {
      const nm = s.operatorName;
      const p = panels[nm];
      if (!nm || !p) continue;
      if (nm === "别礼") continue;
      addUltEnergy(
        rt,
        nm,
        baseTeamUsp,
        p,
        inChargeAxis,
        nm === primaryCarryName
      );
    }
  }
  if (triggeredBattleCast) {
    // 50式应龙: 任意干员施放战技叠 1 层应龙之锐 (梨诺25技力开关战技同样触发!)
    for (const s of squad) {
      const p = panels[s.operatorName];
      if (p?.activeSuit?.id === "suit_atk02") {
        rt.nextComboStacks[s.operatorName] = Math.min(
          3,
          (rt.nextComboStacks[s.operatorName] ?? 0) + 1
        );
      }
    }
  }
}

function addPoiseDamage(
  rt: SimRuntime,
  rawPoise: number,
  panel: OperatorPanelStats,
  squadHasSweetpie: boolean
) {
  if (rawPoise <= 0 || rt.staggerUntil > rt.t) return;
  const effPoise = rawPoise * (1 + panel.poiseBonus);
  rt.poiseCurrent += effPoise;
  if (rt.poiseCurrent >= rt.poiseMax) {
    rt.poiseCurrent = 0;
    rt.staggerUntil = rt.t + 8.0;
    rt.finisherAvailable = true;
    rt.recentEvents.add("poiseknot");
    if (squadHasSweetpie && rt.sweetpieHoneyCdUntil <= rt.t) {
      // 小刻天赋2 来块蜜饼吧！: 敌人失衡掉落1个野餐蜜饼 (20s CD)
      rt.sweetpieFoodOnField += 1;
      rt.sweetpieHoneyCdUntil = rt.t + 20.0;
    }
  }
}

/* --- Check & Settle Jue's 破晦阵 Cluster Strike on Main-DPS Heavy Strike / Finisher --- */

function tryTriggerJueClusterStrike(
  rt: SimRuntime,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  target: EnemyTargetConfig
): { damage: number; unlockedP2: boolean } | null {
  if (rt.jueArrayUntil <= rt.t || rt.jueClusterHits >= 2) return null;
  const jueLoadout = squad.find((s) => s.operatorName === "诀");
  const juePanel = panels["诀"];
  const jueOp = COMBAT_CATALOG.operators["诀"];
  if (!jueLoadout || !juePanel || !jueOp) return null;

  const lv = jueLoadout.skillLevels[3];
  const bb = getSkillBlackboard(
    jueOp.skills.ultimate,
    0,
    lv,
    "诀",
    jueLoadout.potential,
    "ultimate"
  );
  const mult = bb.display_atk_scale_laser ?? (bb.atk_scale_laser ?? 0.45) * 8;
  rt.jueClusterHits += 1;
  if ((jueLoadout.potential ?? 0) >= 5 && (rt.comboReadyAt["诀"] ?? 0) > rt.t) {
    rt.comboReadyAt["诀"] = rt.t + (rt.comboReadyAt["诀"] - rt.t) * 0.7;
  }
  const unlockedP2 = rt.jueClusterHits >= 2;
  if (unlockedP2) {
    rt.jueP2Ready = true;
  }

  if (juePanel.activeStance === "阵诀 意") {
    const vul = Math.min(0.128, juePanel.will * 0.0002);
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:jue_ult_cryst",
      label: "破晦阵寒冷脆弱",
      element: "Cryst",
      value: vul,
      expiresAt: rt.t + 10,
    });
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:jue_ult_nat",
      label: "破晦阵自然脆弱",
      element: "Natural",
      value: vul,
      expiresAt: rt.t + 10,
    });
  }

  const brk = computeDamageBreakdown(rt, juePanel, jueLoadout, target, {
    hitLabel: `诀 破晦阵集束打击 (${rt.jueClusterHits}/2)`,
    element: "Natural",
    skillMult: mult,
    skillKind: "ult",
  });
  return { damage: brk.expectedDamage, unlockedP2 };
}

/* --- Combo Trigger Legality Evaluator --- */

function checkComboTriggerReady(
  rt: SimRuntime,
  opName: string,
  panels: Record<string, OperatorPanelStats>
): string | null {
  if ((rt.comboReadyAt[opName] ?? 0) > rt.t + 0.01) return null;
  const ev = rt.recentEvents;

  switch (opName) {
    case "管理员":
      return ev.has("other_combo") ? "友方连携伤害触发" : null;
    case "小刻":
      if (rt.sweetpieWeaponsHeld <= 0) return null;
      if (ev.has("naturalinflict")) return "自然附着触发";
      if (ev.has("spellburst")) return "法术爆发触发";
      return null;
    case "提弗洛斯":
      return rt.typhoeaRev >= 8 ? "8点启示已满触发箭阵" : null;
    case "诀": {
      const stance = panels["诀"]?.activeStance ?? "阵诀 智";
      if (ev.has("naturalinflict")) return `自然附着触发（${stance}）`;
      if (stance === "阵诀 意" && ev.has("spellinflict")) {
        return "任意法术附着触发（阵诀 意拉球）";
      }
      if (ev.has("spellinflict") && rt.inflictStacks >= 2) {
        return "2层法术附着触发（阵诀 智）";
      }
      return null;
    }
    case "莱万汀":
      if (ev.has("burning") || rt.burningUntil > rt.t) return "燃烧状态触发";
      if (ev.has("corrupt") || rt.corruptUntil > rt.t) return "腐蚀状态触发";
      return null;
    case "洁尔佩塔":
      return ev.has("spellstatus") ? "法术异常触发重力聚怪" : null;
    case "梨诺":
      if (rt.liinoSingingUntil <= rt.t && rt.liinoHighSongUntil <= rt.t) {
        return null;
      }
      return ev.has("spellstatus") || ev.has("consume")
        ? "演唱期间法术异常触发"
        : null;
    case "佩丽卡":
      return ev.has("lastcombo") ? "主控重击触发" : null;
    case "艾尔黛拉":
      return ev.has("lastcombo") &&
        rt.armorBreakStacks === 0 &&
        rt.inflictStacks === 0
        ? "无破防/无附着目标受重击触发"
        : null;
    case "赛希":
      return ev.has("xaihi_crystal_empty")
        ? "主控2次重击耗尽支援晶体触发"
        : null;
    case "艾维文娜":
    case "庄方宜":
      return ev.has("lastcombo") &&
        (rt.inflictElem === "Pulse" ||
          rt.conductUntil > rt.t ||
          ev.has("pulseinflict"))
        ? "电磁/导电目标受重击触发"
        : null;
    case "弧光":
      return ev.has("conduct") || ev.has("conduct_consumed")
        ? "导电触发/消耗"
        : null;
    case "汤汤":
      return ev.has("crystinflict") || ev.has("spellburst")
        ? "寒冷附着/法术爆发触发"
        : null;
    case "伊冯":
      return ev.has("lastcombo") && (rt.frozenUntil > rt.t || ev.has("frozen"))
        ? "冻结目标受重击触发"
        : null;
    case "埃特拉":
      return ev.has("frozen") || rt.frozenUntil > rt.t ? "冻结触发" : null;
    case "别礼":
      return rt.inflictElem === "Cryst" && rt.inflictStacks >= 3
        ? `叠满${rt.inflictStacks}层寒冷附着触发噬冬`
        : null;
    case "萤石":
      return (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
        rt.inflictStacks >= 2
        ? "2层寒/自附着触发"
        : null;
    case "陈千语":
    case "明河":
      return ev.has("noguard") || rt.armorBreakStacks >= 1
        ? "破防状态触发"
        : null;
    case "弭弗":
      return rt.armorBreakStacks >= 3 ? "3层破防触发" : null;
    case "大潘":
      return rt.armorBreakStacks >= 3 ? "高层破防触发加料猛击" : null;
    case "骏卫":
      return ev.has("consume_noguard") ? "猛击/碎甲消耗破防触发" : null;
    case "黎风":
      return ev.has("lastcombo") &&
        (rt.fractureUntil > rt.t ||
          activeEffects(rt.enemyVulnDebuffs, rt.t).some(
            (b) => b.element === "Physical" || b.element === "All"
          ))
        ? "物理脆弱/碎甲受重击触发"
        : null;
    case "洛茜":
      return rt.armorBreakStacks >= 1 && rt.inflictStacks >= 1
        ? "破防+法术附着共存触发"
        : null;
    case "卡缪":
      return ev.has("fire_consumed") ? "灼热附着消耗/吸收触发" : null;
    case "祀":
      return ev.has("cryst_consumed") || ev.has("fire_consumed")
        ? "寒/火附着消耗触发墨龙"
        : null;
    case "阿列什":
      return ev.has("consume") ? "异常/结晶消耗触发垂钓" : null;
    case "狼卫":
      return ev.has("spellinflict") ? "法术附着触发" : null;
    case "安塔尔":
      return ev.has("spellinflict") || ev.has("physicalstatus")
        ? "聚焦目标附着/异常触发"
        : null;
    case "米米诺":
      return rt.miminoUnitUntil > rt.t &&
        (ev.has("cc_control") ||
          rt.frozenUntil > rt.t ||
          rt.immobilizeUntil > rt.t)
        ? "黏附守备单元受控触发击落"
        : null;
    case "秋栗":
      return ev.has("poiseknot") || rt.staggerUntil > rt.t
        ? "失衡节点触发"
        : null;
    default:
      return ev.has("lastcombo") ? "战斗交互触发" : null;
  }
}

/* --- Runtime Initialization & Time Advancement --- */

function initRuntime(
  state: CombatPlannerState,
  panels: Record<string, OperatorPanelStats>,
  mode: StartMode
): SimRuntime {
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const ultEnergy: Record<string, number> = {};
  const ultMax: Record<string, number> = {};
  const baseUspInCharge: Record<string, number> = {};
  const ultReadyAt: Record<string, number | null> = {};
  const ultOverflowPct: Record<string, number> = {};
  const comboReadyAt: Record<string, number> = {};
  const ultCdReadyAt: Record<string, number> = {};

  const teamDmgBuffs: TimedEffect[] = [];
  const selfArtsIntBuffs: TimedEffect[] = [];
  for (const s of state.squad) {
    const p = panels[s.operatorName];
    if (p?.weaponSkillId === "sk_wpn_sword_0026" && p.weaponSkillBb.dmg_up) {
      // 遥望 (陈千语/噗切娜辅助推荐): 进战全队获得憧憬 (全伤+8%~14%, 源石技艺+16~28, 持续20s)
      const dur = p.weaponSkillBb.duration ?? 20;
      teamDmgBuffs.push({
        id: "team:yaowang_dmg",
        label: "遥望憧憬全队增伤",
        element: "All",
        value: p.weaponSkillBb.dmg_up,
        expiresAt: dur,
      });
      if (p.weaponSkillBb.phy_spell_up) {
        for (const ally of state.squad) {
          if (!ally.operatorName) continue;
          selfArtsIntBuffs.push({
            id: `${ally.operatorName}:yaowang_em`,
            owner: ally.operatorName,
            label: "遥望憧憬源石技艺",
            value: p.weaponSkillBb.phy_spell_up,
            expiresAt: dur,
          });
        }
      }
      break;
    }
  }

  for (const s of state.squad) {
    const op = COMBAT_CATALOG.operators[s.operatorName];
    if (!op) continue;
    const cost =
      panels[op.name]?.effectiveUltCost ??
      Math.max(60, op.skills.ultimate.ultCost || 100);
    ultMax[op.name] = cost;
    baseUspInCharge[op.name] = 0;
    ultEnergy[op.name] = mode === "hot" ? cost : 0;
    ultReadyAt[op.name] = mode === "hot" ? 0 : null;
    ultOverflowPct[op.name] = 0;
    comboReadyAt[op.name] = 0;
    ultCdReadyAt[op.name] = 0;
  }

  return {
    t: 0,
    sp: mode === "hot" ? 300 : 200,
    spConsumed: 0,
    spRecovered: 0,
    comboTriggers: 0,
    reactionTriggers: 0,
    microTechTriggers: 0,
    ultEnergy,
    ultMax,
    baseUspInCharge,
    ultReadyAt,
    ultOverflowPct,
    comboReadyAt,
    ultCdReadyAt,
    sweetpieHotNature: 0,
    sweetpieWeaponsHeld: 3, // 无底武器库: 初始拥有3把武器
    sweetpieWeaponsOnField: 0,
    sweetpieFoodOnField: 0,
    sweetpieHoneyCdUntil: 0,
    laevatMolten: 0,
    laevatUltUntil: 0,
    laevatIgnoreFireUntil: 0,
    typhoeaRev: 4, // 猎物清点: 进战获得4点启示
    typhoeaArrows: 0,
    avywenLances: 0,
    avywenStrongLance: false,
    zhuangSwords: 0,
    zhuangFirstBattleCastDone: false,
    zhuangUltUntil: 0,
    zhuangFreeBattleReady: false,
    tangVortex: 0,
    tangGraphicUntil: 0,
    tangNaturalWavePending: false,
    pograniOaths: 0,
    mifuStage: 1,
    mingheEnhanced: false,
    endminCrystal: false,
    juePrisonUntil: 0,
    jueArrayUntil: 0,
    jueClusterHits: 0,
    jueP2Ready: false,
    liinoSingingUntil: 0,
    liinoHighSongUntil: 0,
    liinoToggleCdUntil: 0,
    liinoRefundReadyUntil: 0,
    liinoYaoyeStacks: 0,
    jsspsiInkUntil: 0,
    jsspsiInkRate: 0,
    jsspsiInkRecordedPool: 0,
    jsspsiSettledTrueDamage: 0,
    jsspsiStage: "normal",
    jsspsiSoulActive: false,
    boundaBombUntil: 0,
    boundaSlowUntil: 0,
    camilleHuntReadyUntil: 0,
    camilleBloodStacks: 0,
    miminoUnitUntil: 0,
    lifengComboBuff: false,
    lastriteInfusionUntil: 0,
    xaihiCrystalCharges: 0,
    yvonneInstantHeavy: false,
    lastAppliedSpellElem: null,
    yuzhongNextComboBonus: {},
    hongyuanNextSkillBonus: {},
    selfAtkBuffs: [],
    teamAtkBuffs: [],
    selfDmgBuffs: [],
    teamDmgBuffs,
    teamAmpBuffs: [],
    enemyVulnDebuffs: [],
    enemyResShreds: [],
    selfArtsIntBuffs,
    selfCritRateBuffs: [],
    selfCritDmgBuffs: [],
    nextComboStacks: {},
    nextBattleStacks: {},
    disasterSuitUsed: {},
    windStacks: {},
    poiseCurrent: 0,
    poiseMax: enemy.poise || 65,
    staggerUntil: 0,
    finisherAvailable: false,
    immobilizeUntil: 0,
    armorBreakStacks: 0,
    fractureUntil: 0,
    fractureBonus: 0,
    inflictElem: null,
    inflictStacks: 0,
    lastConsumedStacks: 1,
    burningUntil: 0,
    burningBonus: 0,
    conductUntil: 0,
    conductLevel: 0,
    conductBonus: 0,
    frozenUntil: 0,
    corruptUntil: 0,
    corruptResShred: 0,
    recentEvents: new Set<string>(),
  };
  void panels;
}

function settleExpiredJsspsiInk(rt: SimRuntime, force = false): number {
  if (
    rt.jsspsiInkUntil > 0 &&
    (force || rt.t >= rt.jsspsiInkUntil - 1e-6)
  ) {
    const dmg = rt.jsspsiInkRecordedPool;
    rt.jsspsiInkRecordedPool = 0;
    rt.jsspsiInkUntil = 0;
    rt.jsspsiStage = "normal";
    rt.jsspsiSoulActive = false;
    return dmg;
  }
  return 0;
}

function advanceTime(rt: SimRuntime, dt: number) {
  if (dt <= 0) return;
  const comboSpeedForZhuang = rt.zhuangUltUntil > rt.t ? 4 : 1;
  if (comboSpeedForZhuang > 1 && rt.comboReadyAt["庄方宜"] > rt.t) {
    rt.comboReadyAt["庄方宜"] = Math.max(
      rt.t,
      rt.comboReadyAt["庄方宜"] - dt * (comboSpeedForZhuang - 1)
    );
  }
  rt.t = Math.round((rt.t + dt) * 100) / 100;
  const regen = dt * SP_NATURAL_REGEN_PER_SEC;
  rt.sp = Math.min(300, rt.sp + regen);
  rt.spRecovered += regen;
}

function collectEnemyBadges(rt: SimRuntime): string[] {
  const out: string[] = [];
  if (rt.staggerUntil > rt.t) out.push("失衡易伤 +30%");
  if (rt.armorBreakStacks > 0) out.push(`破防 ${rt.armorBreakStacks}层`);
  if (rt.inflictElem && rt.inflictStacks > 0) {
    out.push(`${ELEMENT_LABELS[rt.inflictElem]}附着 ${rt.inflictStacks}层`);
  }
  if (rt.corruptUntil > rt.t) out.push(`腐蚀 -${rt.corruptResShred}全抗`);
  if (rt.burningUntil > rt.t) out.push("燃烧");
  if (rt.conductUntil > rt.t) out.push(`导电 Lv.${rt.conductLevel}`);
  if (rt.frozenUntil > rt.t) out.push("冻结");
  if (rt.fractureUntil > rt.t) {
    out.push(`碎甲 +${(rt.fractureBonus * 100).toFixed(0)}%物易伤`);
  }
  if (rt.juePrisonUntil > rt.t) out.push("囹圄 (可提前引爆)");
  if (rt.tangGraphicUntil > rt.t) out.push("古老图形 (可下落爆浪)");
  if (rt.jsspsiInkUntil > rt.t) {
    out.push(
      `笔意真伤池 ${Math.round(rt.jsspsiInkRecordedPool / 1000)}k${
        rt.jsspsiSoulActive ? " (墨魂已拉出)" : ""
      }`
    );
  }
  if (rt.zhuangSwords > 0) out.push(`青霆剑 ${rt.zhuangSwords}/9柄`);
  if (rt.laevatMolten > 0) out.push(`熔火 ${rt.laevatMolten}/4层`);
  if (rt.tangVortex > 0) out.push(`涡流 ${rt.tangVortex}/2`);
  if (rt.boundaBombUntil > rt.t) out.push("自制炸弹黏附");
  if (rt.miminoUnitUntil > rt.t) out.push("守备单元黏附");
  if (rt.endminCrystal) out.push("源石结晶");
  for (const v of activeEffects(rt.enemyVulnDebuffs, rt.t)) {
    out.push(`${v.label} +${(v.value * 100).toFixed(0)}%`);
  }
  return out;
}

/* --- Execute One Discrete Action Step --- */

function executeStepOnRuntime(
  rt: SimRuntime,
  spec: RotationStepSpec,
  phase: RotationPhase,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  target: EnemyTargetConfig,
  microTechs: CombatMicroTechConfig,
  enemyBreakAtb: number,
  stepIndex: number,
  prevCumulative: number,
  preferredMainControlOp?: string,
  roundKey = phase === "setup" || phase === "burst" ? "burst" : "charge-1",
  roundLabel = phase === "setup" || phase === "burst" ? "爆发轴" : "充能第 1 轮"
): SimulatedTimelineStep {
  const inChargeAxis = phase !== "setup" && phase !== "burst";
  const loadout =
    squad.find((s) => s.operatorName === spec.operatorName) ?? squad[0];
  const opName = loadout.operatorName;
  const op = COMBAT_CATALOG.operators[opName];
  const panel = panels[opName];
  const squadHasSweetpie = squad.some((s) => s.operatorName === "小刻");

  const isPrimaryCarryOp =
    opName === resolvePrimaryCarryLoadout(squad).operatorName;
  const timeStart = rt.t;
  const spBefore = rt.sp;

  // Settle Tangtang natural 4s wave expiration if it wasn't early-detonated by plunging attack!
  let creditedFollowUpOperator: string | undefined;
  let creditedFollowUpDamage = 0;
  if (
    rt.tangNaturalWavePending &&
    rt.tangGraphicUntil > 0 &&
    rt.t >= rt.tangGraphicUntil &&
    spec.kind !== "plunging_attack"
  ) {
    rt.tangNaturalWavePending = false;
    rt.tangGraphicUntil = 0;
    const tangLoadout = squad.find((s) => s.operatorName === "汤汤");
    const tangPanel = panels["汤汤"];
    const tangOp = COMBAT_CATALOG.operators["汤汤"];
    if (tangLoadout && tangPanel && tangOp) {
      const bb = getSkillBlackboard(
        tangOp.skills.ultimate,
        0,
        tangLoadout.skillLevels[3],
        "汤汤",
        tangLoadout.potential,
        "ultimate"
      );
      const naturalWave = computeDamageBreakdown(
        rt,
        tangPanel,
        tangLoadout,
        target,
        {
          hitLabel: "汤汤 古老图形自然演化巨浪 (400%)",
          element: "Cryst",
          skillMult: bb.atk_scale_2 ?? 4.0,
          skillKind: "ult",
        }
      );
      creditedFollowUpOperator = "汤汤";
      creditedFollowUpDamage += naturalWave.expectedDamage;
    }
  }

  // Settle 祀 笔意 natural 20s expiration fixed true damage if already expired at step start
  if (spec.kind !== "stance_cancel") {
    const expiredInk = settleExpiredJsspsiInk(rt, false);
    if (expiredInk > 0) {
      if (!creditedFollowUpOperator || creditedFollowUpOperator === "祀") {
        creditedFollowUpOperator = "祀";
        creditedFollowUpDamage += expiredInk;
      } else {
        rt.jsspsiSettledTrueDamage += expiredInk;
      }
    }
  }

  if (!op || !panel || spec.kind === "wait_sp") {
    const waitDur = Math.max(0.4, spec.waitSeconds ?? 1.5);
    const hadInkBeforeWait = rt.jsspsiInkUntil > rt.t;
    advanceTime(rt, waitDur);
    rt.recentEvents.clear();
    const expiredDuringWait = settleExpiredJsspsiInk(rt, false);
    if (expiredDuringWait > 0) {
      if (!creditedFollowUpOperator || creditedFollowUpOperator === "祀") {
        creditedFollowUpOperator = "祀";
        creditedFollowUpDamage += expiredDuringWait;
      } else {
        rt.jsspsiSettledTrueDamage += expiredDuringWait;
      }
    }
    const ultPctAfter: Record<string, number> = rt.fastScoreOnly
      ? EMPTY_ULT_PCT
      : {};
    if (!rt.fastScoreOnly) {
      for (const s of squad) {
        const nm = s.operatorName;
        const cap = Math.max(1, rt.ultMax[nm] ?? 100);
        const cur = rt.ultEnergy[nm] ?? 0;
        ultPctAfter[nm] = Math.min(
          100,
          Math.floor((cur / cap + 1e-9) * 1000) / 10
        );
      }
    }
    const waitGain = Math.round(rt.sp - spBefore);
    return {
      index: stepIndex,
      specId: spec.id,
      timeStart,
      timeEnd: rt.t,
      axis: phase === "setup" || phase === "burst" ? "burst" : "charge",
      phase,
      roundKey,
      roundLabel,
      orbHint:
        hadInkBeforeWait && rt.jsspsiInkUntil === 0
          ? "笔意结算"
          : `+${waitGain}技力`,
      operatorName: opName,
      kind: "wait_sp",
      actionLabel:
        hadInkBeforeWait && rt.jsspsiInkUntil === 0
          ? `走位回技 + 笔意到期爆发 (${waitDur.toFixed(1)}s)`
          : `走位回技 (${waitDur.toFixed(1)}s)`,
      triggerSource: "实战走位回转",
      spBefore: Math.round(spBefore),
      spAfter: Math.round(rt.sp),
      spDeltaNote: `+${waitGain} 自然回转`,
      ultPctAfter,
      enemyBadges: rt.fastScoreOnly ? EMPTY_BADGES : collectEnemyBadges(rt),
      directDamage: creditedFollowUpDamage,
      reactionDamage: 0,
      totalDamage: creditedFollowUpDamage,
      cumulativeDamage: prevCumulative + creditedFollowUpDamage,
      ...(creditedFollowUpOperator
        ? { creditedFollowUpOperator, creditedFollowUpDamage }
        : {}),
      primaryBreakdown: null,
      reactionBreakdown: null,
    };
  }

  let duration = 1.0;
  let actionLabel = "";
  let triggerSource = "主动施放";
  let microTechTag: string | undefined;
  let orbHint: string | undefined;
  let warning: string | undefined;
  let spDeltaNote = "0";
  let primaryBreakdown: DamageMultiplierBreakdown | null = null;
  let reactionBreakdown: DamageMultiplierBreakdown | null = null;

  // Clear transient combo events only on primary non-derived on-field actions (derived sub-casts like 祀 起墨 or 卡缪 追猎 preserve unconsumed combo windows!)
  const isDerivedSubBattle =
    spec.kind === "battle_skill" &&
    ((opName === "卡缪" &&
      rt.camilleHuntReadyUntil > rt.t &&
      microTechs.earlyBombAndDerivedTech) ||
      (opName === "祀" &&
        rt.jsspsiStage === "qimo" &&
        rt.jsspsiInkUntil > rt.t &&
        microTechs.jsspsiInkSoulDetonate));
  if (
    spec.kind === "attack_chain" ||
    (spec.kind === "battle_skill" && !isDerivedSubBattle)
  ) {
    rt.recentEvents.clear();
  }

  /* === 1. 梨诺 穿插开关战技 (`liino_toggle`: 姿态中止 0技力 → 闪耀焦点 25技力) === */
  if (spec.kind === "liino_toggle") {
    duration = 0.25; // Off-field simultaneous weave during main-DPS movement/attack gap!
    rt.microTechTriggers += 1;
    const rawCost = 25;
    if (rt.sp < rawCost) {
      advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
    }
    const wasHighSong = rt.liinoHighSongUntil > rt.t;
    rt.liinoHighSongUntil = 0; // 姿态中止 ends High Song if active, unlocking Liino's own Ult charge!
    rt.sp = Math.max(0, rt.sp - rawCost);
    rt.spConsumed += rawCost;

    const lv = loadout.skillLevels[1];
    const bb = getSkillBlackboard(op.skills.battle, 0, lv);
    const mult = bb.display_atk_scale ?? 2.4;
    rt.liinoSingingUntil = rt.t + 60;
    rt.liinoToggleCdUntil = rt.t + 3.2;

    actionLabel = wasHighSong
      ? "姿态中止关高歌 → 重开闪耀焦点 (0+25技力)"
      : "穿插开关闪耀焦点 (0技力中止 + 25技力重开)";
    triggerSource = "后台零帧穿插";
    microTechTag = wasHighSong
      ? "提前关高歌解锁充能"
      : "开关梨诺战技刷充能";

    rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
      id: "team:liino_atk",
      label: "演唱姿态攻刃",
      value: bb.atk_up ?? 0.1,
      expiresAt: rt.t + 60,
    });
    // 偶像领域天赋提供 -20% 庇护 -> 触发长息 3件套!
    triggerChangxiSuitIfEquipped(rt, panel);
    applyWeaponAndSuitProcsOnCast(rt, panel, "battle");

    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: "Pulse",
      skillMult: mult,
      skillKind: "battle",
    });

    distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
    advanceTime(rt, duration);
    addPoiseDamage(rt, bb.display_poise ?? 3, panel, squadHasSweetpie);
    spDeltaNote = "-25 穿插充能";
    orbHint = "-25充能";
  } else if (spec.kind === "stance_cancel") {
    /* === 2. 姿态中止 / 收笔 / 区域肃清 提前引爆 (`stance_cancel`) === */
    rt.microTechTriggers += 1;
    if (opName === "梨诺") {
      duration = 0.2;
      const wasHigh = rt.liinoHighSongUntil > rt.t;
      rt.liinoSingingUntil = 0;
      rt.liinoHighSongUntil = 0;
      rt.liinoToggleCdUntil = rt.t + 2.0;
      actionLabel = wasHigh
        ? "姿态中止（提前结束高歌姿态解锁充能）"
        : "姿态中止（0技力关闭演唱姿态）";
      triggerSource = "后台姿态切换";
      microTechTag = "0技力姿态中止";
      advanceTime(rt, duration);
      spDeltaNote = "0 (不耗技力)";
    } else if (opName === "祀") {
      duration = 0.45;
      const recorded = rt.jsspsiInkRecordedPool;
      rt.jsspsiInkRecordedPool = 0;
      rt.jsspsiInkUntil = 0;
      rt.jsspsiSoulActive = false;
      rt.jsspsiStage = "normal";
      actionLabel = "收笔（0技力使墨魂归位提前引爆笔意真伤）";
      triggerSource = "爆发收尾提前结算";
      microTechTag = "收笔0技力提前引爆笔意";
      // Recorded fixed true damage (ignores enemy DEF & RES, 1:1 recorded damage!)
      const eqMult = recorded > 0 ? recorded / Math.max(1, panel.panelAtk) : 2.5;
      primaryBreakdown = {
        hitLabel: "祀 收笔提前引爆笔意（13%记录固定真伤）",
        element: "Cryst",
        isReaction: false,
        panelAtk: Math.round(panel.panelAtk),
        runtimeAtk: Math.round(panel.panelAtk),
        atkFormulaNote: "笔意记录区间内目标承受总伤 × 13% 固定真伤直接结算",
        skillMultiplier: Math.round(eqMult * 100) / 100,
        levelCoeff: 1,
        artsIntensityMult: 1,
        critMult: 1,
        dmgBonusMult: 1,
        dmgBonusSources: ["固定真伤（无视防御与抗性）"],
        ampMult: 1,
        ampSources: [],
        vulnMult: 1,
        vulnSources: [],
        staggerMult: 1,
        defMult: 1,
        resMult: 1,
        baseRes: target.res.Cryst,
        effectiveRes: 0,
        resSources: ["固定真伤无视抗性"],
        expectedDamage: Math.max(recorded, panel.panelAtk * 1.5),
      };
      advanceTime(rt, duration);
      addPoiseDamage(rt, 5, panel, squadHasSweetpie);
      spDeltaNote = "0 (不耗技力)";
    } else if (opName === "米米诺") {
      duration = 0.65;
      const rawCost = 50;
      if (rt.sp < rawCost) {
        advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
      }
      rt.sp = Math.max(0, rt.sp - rawCost);
      rt.spConsumed += rawCost;
      rt.miminoUnitUntil = 0;
      const lv = loadout.skillLevels[1];
      const bb = getSkillBlackboard(op.skills.battle, 1, lv);
      actionLabel = "区域肃清（50技力提前引爆守备单元+破防）";
      triggerSource = "手动提前引爆";
      microTechTag = "区域肃清提前引爆";
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:mimino_phy",
        label: "临时守备区物理增幅",
        element: "Physical",
        value: bb.physical_enhance ?? 0.07,
        expiresAt: rt.t + 15,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack"
      );
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: "米米诺 区域肃清提前引爆",
        element: "Physical",
        skillMult: bb.atk_scale ?? 1.0,
        skillKind: "battle",
      });
      distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
      advanceTime(rt, duration);
      addPoiseDamage(rt, bb.poise ?? 10, panel, squadHasSweetpie);
      spDeltaNote = "-50 肃清引爆";
      orbHint = "肃清引爆";
    } else {
      duration = 0.3;
      actionLabel = `${opName} 姿态收尾`;
      advanceTime(rt, duration);
    }
  } else if (spec.kind === "plunging_attack") {
    /* === 3. 下落攻击 (`plunging_attack` — 主控在汤汤古老图形中提前引爆 700% 巨浪 + 呼风唤浪水龙卷 + 1层寒冷附着!) === */
    duration = 0.85;
    const plungeSub = op.skills.attack.subSkills.find((s) =>
      s.id.includes("plunging")
    );
    const lvIdx = Math.max(0, Math.min(11, loadout.skillLevels[0] - 1));
    const plungeMult =
      plungeSub?.levels[lvIdx]?.display_atk_scale ??
      plungeSub?.levels[lvIdx]?.atk_scale ??
      1.8;
    const atkElem: CombatElement = op.skills.attack.desc.includes("物理伤害")
      ? "Physical"
      : op.element;

    if (rt.tangGraphicUntil > rt.t) {
      rt.microTechTriggers += 1;
      rt.tangGraphicUntil = 0;
      rt.tangNaturalWavePending = false;
      actionLabel = "下落攻击（提前引爆汤汤古老图形巨浪）";
      triggerSource = "古老图形内穿插下落";
      microTechTag = "汤汤下落提前爆浪 (+1层寒冷附着)";

      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} 下落攻击`,
        element: atkElem,
        skillMult: plungeMult,
        skillKind: "attack",
      });

      const tangLoadout = squad.find((s) => s.operatorName === "汤汤");
      const tangPanel = panels["汤汤"];
      const tangOp = COMBAT_CATALOG.operators["汤汤"];
      if (tangLoadout && tangPanel && tangOp) {
        const ubb = getSkillBlackboard(
          tangOp.skills.ultimate,
          0,
          tangLoadout.skillLevels[3],
          "汤汤",
          tangLoadout.potential,
          "ultimate"
        );
        const bbb = getSkillBlackboard(
          tangOp.skills.battle,
          0,
          tangLoadout.skillLevels[1],
          "汤汤",
          tangLoadout.potential,
          "battle"
        );
        const vCnt = rt.tangVortex;
        rt.tangVortex = 0;

        // 700% enhanced giant wave (atk_scale_3 = 7.0 vs natural 4.0) + 呼风唤浪 (+60% dmg water tornados, P5额外+80% = ×2.4)!
        const waveMult = ubb.atk_scale_3 ?? 7.0;
        const tornadoEnhance = (tangLoadout.potential ?? 0) >= 5 ? 2.4 : 1.6;
        const tornadoMult =
          (1 + vCnt) * (bbb.display_atk_scale2 ?? 3.0) * tornadoEnhance;
        if (vCnt >= 1) {
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:tangtang",
            label: "呼风唤浪多龙卷法脆",
            element: "Spell",
            value:
              vCnt >= 2
                ? (bbb.rate_spellvulnerable_02 ?? 0.1) + 0.05
                : (bbb.rate_spellvulnerable ?? 0.05) + 0.05,
            expiresAt: rt.t + 15,
          });
          if (
            tangPanel.weaponSkillId === "sk_wpn_pistol_0011" &&
            tangPanel.weaponSkillBb.spell_damage_taken_up
          ) {
            rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
              id: "vuln:luocao_spell",
              label: "落草荡寇法易伤",
              element: "Spell",
              value: tangPanel.weaponSkillBb.spell_damage_taken_up,
              expiresAt: rt.t + (tangPanel.weaponSkillBb.duration2 ?? 20),
            });
          }
        }
        // 呼风唤浪生成的水龙卷效果同战技踏潮卷浪 -> 必定对敌人施加 1 层寒冷附着!
        reactionBreakdown = applyArtsInfliction(
          rt,
          tangPanel,
          tangLoadout,
          target,
          "Cryst"
        );
        const tangWaveBrk = computeDamageBreakdown(
          rt,
          tangPanel,
          tangLoadout,
          target,
          {
            hitLabel: `汤汤 提前引爆巨浪(700%) + 呼风唤浪(${1 + vCnt}道水龙卷)`,
            element: "Cryst",
            skillMult: waveMult + tornadoMult,
            skillKind: "ult",
          }
        );
        creditedFollowUpOperator = "汤汤";
        creditedFollowUpDamage += tangWaveBrk.expectedDamage;
        addPoiseDamage(rt, ubb.poise3 ?? 20, tangPanel, squadHasSweetpie);
        orbHint = "爆浪+1冰";
      }
    } else {
      actionLabel = "下落攻击";
      triggerSource = "空中下落";
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} 下落攻击`,
        element: atkElem,
        skillMult: plungeMult,
        skillKind: "attack",
      });
    }
    advanceTime(rt, duration);
    spDeltaNote = "0 (下落引爆)";
  } else if (spec.kind === "ultimate_p2") {
    /* === 4. 二段终结技 (`ultimate_p2` — 诀 `破晦诀明` 1440% 零耗能结算) === */
    duration = 0.95;
    rt.microTechTriggers += 1;
    const lv = loadout.skillLevels[3];
    const bb2 = getSkillBlackboard(
      op.skills.ultimate,
      1,
      lv,
      opName,
      loadout.potential,
      "ultimate"
    );
    const isWisd = panel.activeStance !== "阵诀 意";
    if (!rt.jueP2Ready && opName === "诀") {
      warning = "破晦阵尚未触发满 2 次集束打击";
    }
    rt.jueP2Ready = false;
    rt.jueArrayUntil = 0;

    const mult = isWisd
      ? (bb2.atk_scale ?? 14.4)
      : (bb2.atk_scale_will ?? 3.6);
    actionLabel = isWisd
      ? "破晦诀明（阵诀 智 1440% 二段终结爆发）"
      : "破晦诀明（阵诀 意 二段终结刷脆弱）";
    triggerSource = "2次集束打击解锁";
    microTechTag = "二段破晦诀明结算";

    if (!isWisd) {
      const vul = Math.min(0.128, panel.will * 0.0002);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_cryst",
        label: "破晦诀明寒冷脆弱",
        element: "Cryst",
        value: vul,
        expiresAt: rt.t + 10,
      });
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_ult_nat",
        label: "破晦诀明自然脆弱",
        element: "Natural",
        value: vul,
        expiresAt: rt.t + 10,
      });
    }
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} ${actionLabel}`,
      element: "Natural",
      skillMult: mult,
      skillKind: "ult",
    });
    advanceTime(rt, duration);
    addPoiseDamage(rt, bb2.poise ?? 10, panel, squadHasSweetpie);
    spDeltaNote = "0 (二段免能量)";
  } else if (spec.kind === "field_pickup") {
    /* === 5. 场地拾武 / 蜜饼点心拾取 (`field_pickup` — 小刻走位顺路回收武器与点心回技力) === */
    duration = 0.2;
    rt.microTechTriggers += 1;
    let pickedWeapons = 0;
    let pickedFood = 0;
    let spGain = 0;

    if (rt.sweetpieWeaponsOnField > 0) {
      pickedWeapons = rt.sweetpieWeaponsOnField;
      rt.sweetpieWeaponsHeld = Math.min(
        3,
        rt.sweetpieWeaponsHeld + pickedWeapons
      );
      rt.sweetpieHotNature = Math.min(3, rt.sweetpieHotNature + pickedWeapons);
      rt.sweetpieWeaponsOnField = 0;
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_spell",
        label: `无底武器库法伤(${rt.sweetpieHotNature}层)`,
        element: "Spell",
        value: 0.015 * rt.sweetpieHotNature,
        expiresAt: rt.t + 15,
      });
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:sweetpie_talent_nat",
        label: `无底武器库自然伤(${rt.sweetpieHotNature}层)`,
        element: "Natural",
        value: 0.015 * rt.sweetpieHotNature,
        expiresAt: rt.t + 15,
      });
    }
    if (rt.sweetpieFoodOnField > 0) {
      pickedFood = rt.sweetpieFoodOnField;
      rt.sweetpieFoodOnField = 0;
      spGain += pickedFood * 10;
    }

    const sweetPanel = panels["小刻"] ?? panel;
    if (spGain > 0) addSp(rt, spGain, sweetPanel);
    actionLabel =
      pickedWeapons > 0 && pickedFood > 0
        ? `顺路拾回 ${pickedWeapons} 把武器 + ${pickedFood} 份点心蜜饼`
        : pickedFood > 0
          ? `顺路拾取 ${pickedFood} 份野餐点心/蜜饼`
          : `顺路触碰回收 ${Math.max(1, pickedWeapons)} 把掉落武器`;
    triggerSource = "走位零帧拾取";
    microTechTag = "顺路拾武/蜜饼回转";
    advanceTime(rt, duration);
    spDeltaNote = spGain > 0 ? `+${spGain} 蜜饼点心` : "叠热切天性+无底库";
  } else if (spec.kind === "finisher") {
    /* === 6. 失衡处决 (`finisher`) === */
    duration = 1.2;
    actionLabel = "失衡处决";
    triggerSource = rt.staggerUntil > rt.t ? "敌方失衡触发" : "强制处决";
    if (!rt.finisherAvailable && rt.staggerUntil <= rt.t) {
      warning = "当前时间点敌人尚未进入失衡状态";
    }
    rt.finisherAvailable = false;
    const pwrSub = op.skills.attack.subSkills.find((s) =>
      s.id.includes("power")
    );
    const mult =
      pwrSub?.levels[Math.max(0, loadout.skillLevels[0] - 1)]?.atk_scale ?? 9.0;
    const atkElem: CombatElement = op.skills.attack.desc.includes("物理伤害")
      ? "Physical"
      : op.element;
    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `${opName} 失衡处决`,
      element: atkElem,
      skillMult: mult,
      skillKind: "attack",
    });

    const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
    if (cluster) {
      creditedFollowUpOperator = "诀";
      creditedFollowUpDamage += cluster.damage;
      actionLabel += cluster.unlockedP2
        ? "（联动破晦阵集束2/2 → 解锁破晦诀明）"
        : "（联动破晦阵集束1/2）";
    }

    advanceTime(rt, duration);
    addSp(rt, enemyBreakAtb, panel);
    spDeltaNote = `+${enemyBreakAtb} 处决回技力`;
    orbHint = `+${enemyBreakAtb}技力`;
    rt.recentEvents.add("lastcombo");
  } else if (spec.kind === "attack_chain") {
    /* === 7. 普攻连段 + 重击 (`attack_chain` — 实战主控驻场驱动) === */
    const inLaevatUlt = opName === "莱万汀" && rt.laevatUltUntil > rt.t;
    const inZhuangUlt = opName === "庄方宜" && rt.zhuangUltUntil > rt.t;
    const isYvonneQuickHeavy = opName === "伊冯" && rt.yvonneInstantHeavy;
    if (isYvonneQuickHeavy) {
      rt.yvonneInstantHeavy = false;
    }
    duration = isYvonneQuickHeavy
      ? 0.9
      : inLaevatUlt
        ? 1.85
        : 2.1;
    actionLabel = isYvonneQuickHeavy
      ? "科技连击（冻结后瞬发强化重击 +50%）"
      : inLaevatUlt
        ? "魔剑强化普攻连段 + 重击"
        : inZhuangUlt
          ? "天理合真强化普攻 + 重击"
          : `${op.skills.attack.name}（主控普攻+重击）`;
    triggerSource = "实战主控驻场";

    const lvIdx = Math.max(0, Math.min(11, loadout.skillLevels[0] - 1));
    let totalMult = 0;
    let poise = 17;
    let atbGain = 19;

    if (inLaevatUlt) {
      const p5Mult = (loadout.potential ?? 0) >= 5 ? 1.2 : 1.0;
      totalMult = (1.46 + 1.82 + 2.6 + 4.56) * p5Mult;
      poise = 24;
      atbGain = 22;
      orbHint = "魔剑+1火";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
    } else if (inZhuangUlt) {
      totalMult = 1.5 + 2.1 + 3.0;
      poise = 18;
      atbGain = 20;
    } else {
      for (const sub of op.skills.attack.subSkills) {
        if (sub.id.includes("power") || sub.id.includes("plunging")) continue;
        const bb = sub.levels[lvIdx] ?? {};
        totalMult += bb.display_atk_scale ?? bb.atk_scale ?? 0;
        if (bb.poise || bb.attack_poise) poise = bb.poise ?? bb.attack_poise;
        if (bb.atb) atbGain = bb.atb;
      }
      if (isYvonneQuickHeavy) {
        totalMult = Math.max(2.2, totalMult * 0.75);
      }
    }

    const atkElem: CombatElement =
      inLaevatUlt || !op.skills.attack.desc.includes("物理伤害")
        ? op.element
        : "Physical";

    primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: actionLabel,
      element: atkElem,
      skillMult: totalMult || 3.2,
      skillKind: "attack",
      ...(isYvonneQuickHeavy
        ? { extraDmgBonus: 0.5, extraDmgBonusLabel: "科技连击重击" }
        : {}),
    });

    // 1) 别礼 塞什卡的秘传 低温灌注触发: 主控本次重击生成别礼幻影追击 (320%寒伤 + 1层寒冷附着)!
    if (rt.lastriteInfusionUntil > rt.t) {
      rt.lastriteInfusionUntil = 0;
      const lrLoadout = squad.find((s) => s.operatorName === "别礼");
      const lrPanel = panels["别礼"];
      const lrOp = COMBAT_CATALOG.operators["别礼"];
      if (lrLoadout && lrPanel && lrOp) {
        const lrBb = getSkillBlackboard(
          lrOp.skills.battle,
          0,
          lrLoadout.skillLevels[1],
          "别礼",
          lrLoadout.potential,
          "battle"
        );
        if ((lrLoadout.potential ?? 0) >= 1) {
          poise += 5;
        }
        // 赫拉芬格: 装备者通过战技施加寒冷附着时刷新战技寒伤 (15s)!
        if (
          lrPanel.weaponSkillId === "sk_wpn_claym_0013" &&
          lrPanel.weaponSkillBb.cryst_dmg_up
        ) {
          rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
            id: "别礼:helafenge_b",
            owner: "别礼",
            label: "赫拉芬格战技寒伤",
            element: "Cryst",
            value: lrPanel.weaponSkillBb.cryst_dmg_up,
            expiresAt: rt.t + (lrPanel.weaponSkillBb.duration ?? 15),
          });
        }
        const lrRxn = applyArtsInfliction(
          rt,
          lrPanel,
          lrLoadout,
          target,
          "Cryst"
        );
        if (!reactionBreakdown) reactionBreakdown = lrRxn;
        const phantomBrk = computeDamageBreakdown(
          rt,
          lrPanel,
          lrLoadout,
          target,
          {
            hitLabel: "别礼 低温灌注幻影追击",
            element: "Cryst",
            skillMult: (lrBb.atk_scale ?? 3.2) + ((lrLoadout.potential ?? 0) >= 1 ? 0.2 : 0),
            skillKind: "battle",
          }
        );
        creditedFollowUpOperator = "别礼";
        creditedFollowUpDamage += phantomBrk.expectedDamage;
        actionLabel += " + 别礼幻影追击(+1层寒)";
        orbHint =
          rt.inflictElem === "Cryst"
            ? `${rt.inflictStacks}层冰`
            : "幻影+1冰";
      }
    }

    // 2) 赛希 支援晶体: 主控重击触发法术增幅，2次耗尽触发赛希压力测试连携!
    if (rt.xaihiCrystalCharges > 0) {
      rt.xaihiCrystalCharges -= 1;
      const xhLoadout = squad.find((s) => s.operatorName === "赛希");
      const xhOp = COMBAT_CATALOG.operators["赛希"];
      const xhBb = xhOp
        ? getSkillBlackboard(
            xhOp.skills.battle,
            0,
            xhLoadout?.skillLevels[1] ?? 12
          )
        : {};
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:seraph_spell",
        label: "支援晶体法术增幅",
        element: "Spell",
        value: xhBb.atk_up ?? 0.15,
        expiresAt: rt.t + 20,
      });
      if (rt.xaihiCrystalCharges === 0) {
        rt.recentEvents.add("xaihi_crystal_empty");
        if (!orbHint) orbHint = "晶体2/2";
      } else if (!orbHint) {
        orbHint = "晶体1/2";
      }
    }

    // 3) 莱万汀 灼心天赋: 主控重击吸收灼热附着转熔火，满4层无视20火抗
    if (
      squad.some((s) => s.operatorName === "莱万汀") &&
      rt.inflictElem === "Fire" &&
      rt.inflictStacks > 0
    ) {
      rt.lastConsumedStacks = rt.inflictStacks;
      rt.laevatMolten = Math.min(4, rt.laevatMolten + rt.inflictStacks);
      if (rt.laevatMolten >= 4) {
        rt.laevatIgnoreFireUntil = rt.t + 20;
      }
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
      rt.recentEvents.add("fire_consumed");
      actionLabel += `（灼心吸火→熔火${rt.laevatMolten}/4）`;
      orbHint = `熔火${rt.laevatMolten}/4`;
    }

    // 4) 诀 破晦阵: 主控重击触发集束打击!
    const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
    if (cluster) {
      if (!creditedFollowUpOperator) {
        creditedFollowUpOperator = "诀";
      }
      creditedFollowUpDamage += cluster.damage;
      actionLabel += cluster.unlockedP2
        ? " + 破晦阵集束(2/2解锁二段)"
        : " + 破晦阵集束(1/2)";
      if (!orbHint) {
        orbHint = cluster.unlockedP2 ? "集束2/2" : "集束1/2";
      }
    }

    advanceTime(rt, duration);
    addSp(rt, atbGain, panel);
    addPoiseDamage(rt, poise, panel, squadHasSweetpie);
    rt.recentEvents.add("lastcombo");
    if (
      !orbHint &&
      squad.some(
        (s) =>
          s.operatorName &&
          Boolean(checkComboTriggerReady(rt, s.operatorName, panels))
      )
    ) {
      orbHint = "触发连携";
    }
    if (isYvonneQuickHeavy && !orbHint) {
      orbHint = "速冻触发";
    }
    spDeltaNote = `+${atbGain} 重击`;
  } else if (spec.kind === "battle_skill") {
    /* === 8. 战技及多段替换战技 (`battle_skill`) === */
    // Special derived skill #1: 卡缪 终结技后下一次战技替换为 0技力「追猎」(视为连携技!)
    if (
      opName === "卡缪" &&
      rt.camilleHuntReadyUntil > rt.t &&
      microTechs.earlyBombAndDerivedTech
    ) {
      duration = 0.65;
      rt.camilleHuntReadyUntil = 0;
      rt.microTechTriggers += 1;
      rt.comboTriggers += 1;
      const lv = loadout.skillLevels[2];
      const bb2 = getSkillBlackboard(
        op.skills.combo,
        1,
        lv,
        opName,
        loadout.potential,
        "combo"
      );
      const p3Mult = (loadout.potential ?? 0) >= 3 ? 1.3 : 1.0;
      const mult = (bb2.display_atk_scale_2 ?? 5.0) * p3Mult;
      const spGain = Math.round(((bb2.atb ?? 20) + (bb2.atb_ex ?? 20)) * 10) / 10;
      const uspGain = bb2.usp ?? 10;
      actionLabel = `追猎（终结派生 0技力连携穿梭 + 回${spGain}技力）`;
      triggerSource = "猩红坠雨派生替换";
      microTechTag = `0技力派生追猎 (回${spGain}技力)`;
      orbHint = `+${Math.round(spGain)}技力`;

      rt.lifengComboBuff = true;
      rt.camilleBloodStacks = Math.min(5, rt.camilleBloodStacks + 2);
      const bloodPerStack = (loadout.potential ?? 0) >= 5 ? 0.1 : 0.04;
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: "卡缪:blood_fire",
        owner: "卡缪",
        label: `血涌苏生(${rt.camilleBloodStacks}层)`,
        element: "Fire",
        value: bloodPerStack * rt.camilleBloodStacks,
        expiresAt: rt.t + 40,
      });
      rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
        id: "team:camille_blood",
        label: "血涌苏生队友火伤",
        element: "Fire",
        value: 0.01 * rt.camilleBloodStacks,
        expiresAt: rt.t + 40,
      });

      applyWeaponAndSuitProcsOnCast(rt, panel, "combo");
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} ${actionLabel}`,
        element: "Fire",
        skillMult: mult,
        skillKind: "combo",
      });
      addUltEnergy(rt, opName, uspGain, panel, inChargeAxis, isPrimaryCarryOp);
      advanceTime(rt, duration);
      addSp(rt, spGain, panel);
      addPoiseDamage(rt, bb2.display_poise_ex ?? 20, panel, squadHasSweetpie);
      rt.recentEvents.add("other_combo");
      spDeltaNote = `+${spGain} 追猎免技力`;
    } else if (
      opName === "祀" &&
      rt.jsspsiStage === "qimo" &&
      rt.jsspsiInkUntil > rt.t &&
      microTechs.jsspsiInkSoulDetonate
    ) {
      // Special derived skill #2: 祀 15技力「起墨」拉出墨魂!
      duration = 0.45;
      rt.microTechTriggers += 1;
      const rawCost = 15;
      if (rt.sp < rawCost) {
        advanceTime(rt, (rawCost - rt.sp) / SP_NATURAL_REGEN_PER_SEC);
      }
      rt.sp = Math.max(0, rt.sp - rawCost);
      rt.spConsumed += rawCost;
      rt.jsspsiSoulActive = true;
      rt.jsspsiStage = "shoubi";
      actionLabel = "起墨（15技力拉出墨魂传导伤害与异常）";
      triggerSource = "河山共影二段派生";
      microTechTag = "起墨15技力拉出墨魂";
      orbHint = "-15起墨";

      applyWeaponAndSuitProcsOnCast(rt, panel, "battle");
      distributeTeamSpUltCharge(rt, rawCost, squad, panels, true, inChargeAxis);
      advanceTime(rt, duration);
      spDeltaNote = "-15 起墨拉魂";
    } else {
      duration = 1.1;
      const lv = loadout.skillLevels[1];
      const bb = getSkillBlackboard(
        op.skills.battle,
        0,
        lv,
        opName,
        loadout.potential,
        "battle"
      );
      let rawCost = op.skills.battle.spCost || 100;
      if (opName === "梨诺") rawCost = 25;
      if (opName === "弭弗" && rt.mifuStage > 1) rawCost = 50;
      if (opName === "庄方宜" && rt.zhuangUltUntil > rt.t && rt.zhuangFreeBattleReady) {
        rawCost = 0;
        rt.zhuangFreeBattleReady = false;
      }

      if (rt.sp < rawCost) {
        const deficit = rawCost - rt.sp;
        const waitT = Math.min(4.0, deficit / SP_NATURAL_REGEN_PER_SEC);
        advanceTime(rt, waitT);
        if (rt.sp < rawCost - 0.5) {
          warning = `技力不足（需 ${rawCost}，当前 ${Math.round(rt.sp)}）`;
        }
      }

      rt.sp = Math.max(0, rt.sp - rawCost);
      rt.spConsumed += rawCost;
      let refundSp = 0;
      let recoverSp = 0;
      let extraSelfUsp = 0;
      let extraDmgBonus = 0;
      let extraDmgBonusLabel: string | undefined;
      let mult =
        bb.atk_scale_display ??
        bb.display_atk_scale ??
        (bb.atk_scale ?? 0) + (bb.atk_scale2 ?? 0) + (bb.atk_scale_1 ?? 0);
      let hitElem: CombatElement = op.skills.battle.desc.includes("物理伤害")
        ? "Physical"
        : op.element;
      actionLabel = op.skills.battle.name;

      // 天灾防护首战技返还 50 技力
      if (
        panel.activeSuit?.id === "suit_usp01" &&
        !rt.disasterSuitUsed[opName] &&
        rawCost >= 50
      ) {
        rt.disasterSuitUsed[opName] = true;
        refundSp += 50;
      }

      // 梨诺 天赋2 一等星的鼓舞: 电磁或自然属性干员下次战技返还 10 技力!
      if (
        rt.liinoRefundReadyUntil > rt.t &&
        rawCost >= 25 &&
        (op.element === "Pulse" || op.element === "Natural") &&
        opName !== "梨诺"
      ) {
        rt.liinoRefundReadyUntil = 0;
        refundSp += 10;
      }

      applyWeaponAndSuitProcsOnCast(rt, panel, "battle");

      if (opName === "小刻") {
        // 回收场地全部已投出武器 -> 获得对应层数热切天性与无底武器库!
        if (rt.sweetpieWeaponsOnField > 0) {
          rt.sweetpieHotNature = Math.min(
            3,
            rt.sweetpieHotNature + rt.sweetpieWeaponsOnField
          );
          rt.sweetpieWeaponsOnField = 0;
        }
        rt.sweetpieWeaponsHeld = 3;
        const wCnt = Math.min(3, rt.sweetpieHotNature);
        mult =
          (bb.atk_scale_display ?? 3.0) +
          (bb.atk_scale_per_weapon ?? 1.0) * wCnt;
        actionLabel =
          wCnt >= 3
            ? `“很重地打”（满3层热切天性 600% + 强制燃烧）`
            : `“很重地打”（消耗 ${wCnt} 层热切天性）`;
        if (wCnt > 0) {
          const hasP1 = (loadout.potential ?? 0) >= 1;
          const dur = hasP1 ? 25 : 15;
          rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
            id: "team:sweetpie_talent_spell",
            label: `无底武器库法伤(${wCnt}层)`,
            element: "Spell",
            value: (hasP1 ? 0.035 : 0.015) * wCnt,
            expiresAt: rt.t + dur,
          });
          rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
            id: "team:sweetpie_talent_nat",
            label: `无底武器库自然伤(${wCnt}层)`,
            element: "Natural",
            value: (hasP1 ? 0.035 : 0.015) * wCnt,
            expiresAt: rt.t + dur,
          });
        }
        orbHint = wCnt >= 3 ? "3武燃烧" : `${wCnt}层热切`;
        rt.sweetpieHotNature = 0;
        hitElem = "Natural";
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          "Natural"
        );
        if (wCnt >= 3) {
          microTechTag = "3武回收强制燃烧点亮动火套";
          rt.microTechTriggers += 1;
          const burnBrk = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "burning",
            bb.duration_burning ?? 5
          );
          if (!reactionBreakdown) reactionBreakdown = burnBrk;
        }
      } else if (opName === "莱万汀") {
        const inUlt = rt.laevatUltUntil > rt.t;
        if (inUlt) {
          // 官方机制: 施放战技焚灭期间，终结技黄昏的持续时间不会减少!
          rt.laevatUltUntil += duration;
        }
        const bbUlt = inUlt
          ? getSkillBlackboard(
              op.skills.battle,
              1,
              lv,
              opName,
              loadout.potential,
              "battle"
            )
          : bb;
        const hadFourMolten = rt.laevatMolten >= 4;
        if (hadFourMolten) {
          rt.laevatIgnoreFireUntil = rt.t + 20;
          const p1Scale = (loadout.potential ?? 0) >= 1 ? 1.2 : 1.0;
          if (!inUlt && (loadout.potential ?? 0) >= 1) {
            refundSp += 20;
          }
          const basePart = inUlt
            ? (bbUlt.atk_scale ?? 3.3) + (bbUlt.atk_scale_2 ?? 3.7)
            : (bb.atk_scale ?? 1.4) + (bb.atk_scale_2 ?? 0.14) * 10;
          const extraPart =
            (inUlt ? (bbUlt.atk_scale_3 ?? 9.0) : (bb.atk_scale_3 ?? 7.7)) *
            p1Scale;
          mult = basePart + extraPart;
          actionLabel = inUlt
            ? "黄昏强化焚灭（4层熔火核爆）"
            : "焚灭（4层熔火引爆+燃烧+回100能量）";
          orbHint = "4层熔火";
          rt.laevatMolten = 0;
          if (!inUlt) extraSelfUsp += bb.extra_usp ?? 100;
          reactionBreakdown = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "burning",
            bbUlt.duration ?? 5
          );
        } else {
          rt.laevatMolten = Math.min(4, rt.laevatMolten + 1);
          if (rt.laevatMolten >= 4) rt.laevatIgnoreFireUntil = rt.t + 20;
          mult = inUlt
            ? (bbUlt.atk_scale ?? 3.3) + (bbUlt.atk_scale_2 ?? 3.7)
            : (bb.atk_scale ?? 1.4) + (bb.atk_scale_2 ?? 0.14) * 10;
          actionLabel = `焚灭（叠熔火 ${rt.laevatMolten}/4）`;
          orbHint = `熔火${rt.laevatMolten}/4`;
        }
      } else if (opName === "提弗洛斯") {
        duration = 2.4;
        actionLabel = "风矢穿林（浮空5连射+强化自然爆发）";
        const f1 = getSkillBlackboard(op.skills.battle, 3, lv);
        const f5 = getSkillBlackboard(op.skills.battle, 7, lv);
        mult =
          0.5 + (f1.atk_scale_base ?? 0.65) * 4 + (f5.atk_scale_base ?? 1.0);
        recoverSp += f5.atb ?? 23;
        let consumedNat = false;
        extraSelfUsp += f5.usp_recover ?? 12;
        if (rt.inflictElem === "Natural" && rt.inflictStacks > 0) {
          const consumed = Math.min(4, rt.inflictStacks);
          rt.inflictStacks -= consumed;
          if (rt.inflictStacks <= 0) rt.inflictElem = null;
          rt.typhoeaRev = Math.min(8, rt.typhoeaRev + consumed);
          extraSelfUsp += consumed * (f1.usp_recover ?? 12);
          consumedNat = true;
        }
        const bursts = Math.min(3, Math.max(1, rt.typhoeaArrows + 1));
        rt.typhoeaArrows = Math.max(0, rt.typhoeaArrows - (bursts - 1));
        for (let b = 0; b < bursts; b++) {
          const brk = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "natural_burst",
            10,
            consumedNat ? (f1.enchence_burst_damage_rate ?? 1.3) : 1.0
          );
          if (!reactionBreakdown) reactionBreakdown = brk;
        }
        // 第五次空中普通攻击同时视为重击! -> 可直接触发诀破晦阵集束打击!
        const cluster = tryTriggerJueClusterStrike(rt, squad, panels, target);
        if (cluster) {
          creditedFollowUpOperator = "诀";
          creditedFollowUpDamage += cluster.damage;
          actionLabel += cluster.unlockedP2
            ? " + 破晦阵集束(2/2解锁二段)"
            : " + 破晦阵集束(1/2)";
        }
        rt.recentEvents.add("lastcombo");
      } else if (opName === "诀") {
        const isWisd = panel.activeStance !== "阵诀 意";
        const cbb = getSkillBlackboard(
          op.skills.combo,
          0,
          loadout.skillLevels[2],
          opName,
          loadout.potential,
          "combo"
        );
        mult = isWisd ? (bb.atk_scale_wisd ?? 5.0) : (bb.atk_scale_will ?? 3.0);
        if (
          isWisd &&
          rt.juePrisonUntil > rt.t &&
          microTechs.juePrisonPullAndDetonate
        ) {
          rt.microTechTriggers += 1;
          rt.juePrisonUntil = 0;
          refundSp += cbb.atb_return_wisd ?? 30;
          // Early detonation triggers the 120% clone explosion + 500% delayed multi-hit laser + refreshes Vuln!
          mult +=
            (cbb.atk_scale_boom ?? 1.2) +
            (cbb.display_atk_scale_laser_wisd ?? 5.0);
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:jue_nc",
            label: "诀(阵诀 智)引爆双脆弱",
            element: "All",
            value: cbb.rate_pre ?? 0.04,
            expiresAt: rt.t + 6,
          });
          actionLabel = "摧玉网格（阵诀 智 提前引爆囹圄 +500%激光/返30技力）";
          microTechTag = "提前引爆囹圄 (返30技力)";
        } else if (!isWisd && microTechs.juePrisonPullAndDetonate) {
          actionLabel = "摧玉网格（阵诀 意 牵引拉球聚怪+挂自然附着）";
          microTechTag = "阵诀 意拉球聚怪";
        }
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          "Natural"
        );
      } else if (opName === "庄方宜") {
        const inUlt = rt.zhuangUltUntil > rt.t;
        const sbb = inUlt
          ? getSkillBlackboard(
              op.skills.battle,
              1,
              lv,
              opName,
              loadout.potential,
              "battle"
            )
          : bb;
        const hadConduct = rt.conductUntil > rt.t;
        const isFirstBattle = !rt.zhuangFirstBattleCastDone && rawCost > 0;
        if (rawCost > 0) {
          rt.zhuangFirstBattleCastDone = true;
        }
        // P1 和合四象: 进入战斗后首次施放战技额外生成 1 柄青霆剑，无视单次战技生成数量限制!
        const p1ExtraSword =
          isFirstBattle && (loadout.potential ?? 0) >= 1 ? 1 : 0;
        const baseGen =
          rawCost === 0
            ? 3
            : hadConduct
              ? Math.min(3, rt.conductLevel + 1)
              : rt.zhuangSwords < 3
                ? 1
                : 0;
        const gen = baseGen + p1ExtraSword;
        if (hadConduct && rawCost > 0) {
          rt.conductUntil = 0;
          rt.recentEvents.add("consume");
          rt.recentEvents.add("conduct_consumed");
          // P3 一感一应: 战技惊霆诀消耗导电后返还 10 点技力!
          if ((bb.atb_return ?? 0) > 0) {
            refundSp += bb.atb_return;
          }
        }
        rt.zhuangSwords = Math.min(9, rt.zhuangSwords + gen);
        orbHint = `${rt.zhuangSwords}柄剑`;
        // 天赋1 天地造化: 施放惊霆诀自身获得 18% + 2%×雷击数 电磁增幅 (5s)!
        rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
          id: "self_zhuang_amp",
          owner: "庄方宜",
          label: `天地造化电磁增幅(${rt.zhuangSwords}剑)`,
          element: "Pulse",
          value: 0.18 + 0.02 * rt.zhuangSwords,
          expiresAt: rt.t + 5,
        });
        const conductMult = hadConduct
          ? 1 + (sbb.atk_up_per_conduct ?? 0.09) * Math.max(1, rt.conductLevel)
          : 1.0;
        const perHit = (sbb.atk_scale ?? 0.45) * conductMult;
        const finalRate = sbb.final_rate ?? 6.0;
        mult = perHit * Math.max(1, rt.zhuangSwords - 1) + perHit * finalRate;
        actionLabel =
          rawCost === 0
            ? `天理惊霆诀（0技力免费生3剑 → ${rt.zhuangSwords}剑齐发）`
            : inUlt
              ? `天理惊霆诀（${rt.zhuangSwords}剑齐发）`
              : `惊霆诀（+${gen}剑 → ${rt.zhuangSwords}柄青霆剑）`;
        if (rawCost === 0) {
          microTechTag = "天理0技力免费3剑";
          rt.microTechTriggers += 1;
        }
        if (!inUlt) {
          extraSelfUsp += Math.min(54, rt.zhuangSwords * (bb.usp_extra ?? 6));
        } else {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Pulse"
          );
        }
      } else if (opName === "艾维文娜") {
        const lances = Math.max(1, rt.avywenLances);
        mult =
          (bb.atk_scale ?? 1.5) +
          lances * (bb.atk_scale_lance ?? 1.68) +
          (rt.avywenStrongLance ? (bb.atk_scale_lance_ult ?? 4.32) : 0);
        actionLabel = `雷枪 截回（召回 ${lances} 雷枪${
          rt.avywenStrongLance ? "+强雷枪" : ""
        }）`;
        if (rt.avywenStrongLance) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Pulse"
          );
        }
        rt.avywenLances = 0;
        rt.avywenStrongLance = false;
      } else if (opName === "伊冯") {
        if (
          (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
          rt.inflictStacks > 0
        ) {
          const layers = rt.inflictStacks;
          rt.lastConsumedStacks = layers;
          const wasCryst = rt.inflictElem === "Cryst";
          rt.inflictElem = null;
          rt.inflictStacks = 0;
          rt.recentEvents.add("consume");
          if (wasCryst) rt.recentEvents.add("cryst_consumed");
          rt.yvonneInstantHeavy = true;
          mult =
            (bb.atk_scale ?? 2.5) +
            (bb.atk_scale2 ?? 1.5) +
            layers * (bb.atk_scale_layer ?? 2.0);
          extraSelfUsp += (bb.usp_base ?? 10) + layers * (bb.usp_layer ?? 30);
          actionLabel = `冰冰弹 β型（消${layers}层附着强制冻结 + 解锁科技连击瞬重击）`;
          orbHint = `消${layers}冰冻结`;
          reactionBreakdown = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "frozen",
            6
          );
        } else {
          mult = bb.atk_scale ?? 2.5;
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Cryst"
          );
        }
      } else if (opName === "汤汤") {
        const vCnt = rt.tangVortex;
        rt.tangVortex = 0;
        const p3Scale = (loadout.potential ?? 0) >= 3 ? 1.1 : 1.0;
        mult =
          ((bb.display_atk_scale1 ?? 1.8) +
            (1 + vCnt) * (bb.display_atk_scale2 ?? 3.0)) *
          p3Scale;
        if (vCnt > 0) {
          refundSp +=
            vCnt >= 2
              ? (bb.atb_return_02 ?? 40) + ((loadout.potential ?? 0) >= 1 ? 10 : 0)
              : (bb.atb_return ?? 20);
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:tangtang",
            label: "汤汤水龙卷法脆",
            element: "Spell",
            value:
              vCnt >= 2
                ? (bb.rate_spellvulnerable_02 ?? 0.1) + 0.05
                : (bb.rate_spellvulnerable ?? 0.05) + 0.05,
            expiresAt: rt.t + 15,
          });
          triggerChangxiSuitIfEquipped(rt, panel);
          actionLabel = `踏潮卷浪！（卷 ${vCnt} 涡流返 ${refundSp} 技力+法脆）`;
        }
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          "Cryst"
        );
        orbHint =
          rt.inflictElem === "Cryst"
            ? `${rt.inflictStacks}层冰`
            : vCnt > 0
              ? `返${refundSp}技`
              : "+1层冰";
      } else if (opName === "艾尔黛拉") {
        mult = bb.atk_scale ?? 3.2;
        if (rt.corruptUntil > rt.t) {
          rt.corruptUntil = 0;
          rt.recentEvents.add("consume");
          const vulVal = bb.rate_vul_base ?? 0.2;
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:ardelia_all",
            label: "多利双脆弱",
            element: "All",
            value: vulVal,
            expiresAt: rt.t + 30,
          });
          triggerChangxiSuitIfEquipped(rt, panel);
          actionLabel = "奔腾的多利（消腐蚀挂物理/法术双脆弱）";
        }
      } else if (opName === "洁尔佩塔") {
        mult =
          (bb.display_atk_scale_pull ?? 2.19) +
          (bb.atk_scale_explosion ?? 1.3);
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          "Natural"
        );
      } else if (opName === "安塔尔") {
        mult = bb.atk_scale ?? 2.0;
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:antal_pf",
          label: "聚焦脆弱",
          element: "All",
          value: bb.rate ?? 0.1,
          expiresAt: rt.t + 60,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
      } else if (opName === "赛希") {
        mult = 0;
        duration = 0.7;
        rt.xaihiCrystalCharges = 2;
        actionLabel = "分布式拒绝服务（环绕主控2次重击晶体 → 满血转法术增幅）";
        rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
          id: "amp:seraph_spell",
          label: "支援晶体法术增幅",
          element: "Spell",
          value: bb.atk_up ?? 0.15,
          expiresAt: rt.t + 25,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
      } else if (opName === "梨诺") {
        mult = bb.display_atk_scale ?? 2.4;
        rt.liinoSingingUntil = rt.t + 60;
        rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
          id: "team:liino_atk",
          label: "演唱姿态攻刃",
          value: bb.atk_up ?? 0.1,
          expiresAt: rt.t + 60,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
      } else if (opName === "祀") {
        mult = bb.display_atk_scale ?? 1.0;
        rt.jsspsiInkUntil = rt.t + (bb.duration ?? 20);
        rt.jsspsiInkRate = bb.ink_damage_rate ?? 0.13;
        rt.jsspsiInkRecordedPool = 0;
        rt.jsspsiStage = "qimo";
        rt.jsspsiSoulActive = false;
        rt.immobilizeUntil = Math.max(rt.immobilizeUntil, rt.t + 1.5);
        rt.recentEvents.add("cc_control");
        const slot1Elem =
          COMBAT_CATALOG.operators[squad[0]?.operatorName]?.element === "Fire"
            ? "Fire"
            : "Cryst";
        actionLabel = `河山共影（挂笔意${Math.round(rt.jsspsiInkRate * 100)}%记录+定身+${ELEMENT_LABELS[slot1Elem]}附着）`;
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          slot1Elem
        );
        orbHint =
          rt.inflictElem && rt.inflictStacks > 0
            ? `${rt.inflictStacks}层${ELEMENT_LABELS[rt.inflictElem].slice(0, 1)}`
            : `笔意+${ELEMENT_LABELS[slot1Elem].slice(0, 1)}`;
      } else if (opName === "萤石") {
        rt.boundaSlowUntil = rt.t + 6;
        if (microTechs.earlyBombAndDerivedTech) {
          // 黏附自制炸弹 (3s延迟，可由终结技巅峰闹剧提前引爆并获 +30% 爆炸增伤!)
          rt.boundaBombUntil = rt.t + (bb.duration ?? 3.0) + 1.5;
          mult = 0.4; // 踢出黏附动作初击，主爆炸 420% 待提前引爆或延迟爆炸
          actionLabel = "小惊喜（黏附自制炸弹+缓速，待大招提前引爆+30%）";
          microTechTag = "挂黏附炸弹待大招引爆";
        } else {
          mult = bb.atk_scale ?? 4.2;
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Natural"
          );
        }
      } else if (opName === "别礼") {
        // 塞什卡的秘传: 低温灌注主控武器(返30技力 + 自充16能量); 若主控为别礼不中断普攻 (0.35s 零卡手穿插)!
        // 接下来的 1 次主控重击生成别礼幻影追击(320%寒伤 + 1层寒冷附着)
        const mainCtrl = resolveMainControlOp(squad, preferredMainControlOp);
        duration = mainCtrl === "别礼" ? 0.35 : 0.75;
        mult = 0;
        refundSp += bb.atb ?? 30;
        extraSelfUsp += bb.usp ?? 16;
        rt.lastriteInfusionUntil = rt.t + (bb.duration ?? 15);
        actionLabel = `塞什卡的秘传（低温灌注主控武器+返${Math.round(bb.atb ?? 30)}技力，下次重击幻影挂寒）`;
        orbHint = "低温灌注";
        if (mainCtrl === "别礼") {
          microTechTag = "主控不中断普攻穿插灌注";
          rt.microTechTriggers += 1;
        }
      } else if (opName === "阿列什") {
        mult = bb.atk_scale ?? 4.5;
        hitElem = "Physical";
        if (rt.inflictElem === "Cryst" && rt.inflictStacks > 0) {
          const l = rt.inflictStacks;
          rt.lastConsumedStacks = l;
          rt.inflictElem = null;
          rt.inflictStacks = 0;
          rt.recentEvents.add("consume");
          rt.recentEvents.add("cryst_consumed");
          recoverSp += [0, 15, 25, 35, 45][Math.min(4, l)];
          reactionBreakdown = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "frozen",
            6
          );
        }
      } else if (opName === "弧光") {
        if (rt.conductUntil > rt.t) {
          rt.conductUntil = 0;
          rt.recentEvents.add("consume");
          rt.recentEvents.add("conduct_consumed");
          mult = (bb.atk_scale ?? 1.01) + (bb.atk_scale2 ?? 4.05);
          hitElem = "Pulse";
          recoverSp += bb.atb ?? 40;
        } else {
          mult = bb.atk_scale ?? 1.01;
          hitElem = "Physical";
        }
      } else if (opName === "狼卫") {
        if (rt.burningUntil > rt.t || rt.conductUntil > rt.t) {
          rt.burningUntil = 0;
          rt.conductUntil = 0;
          rt.recentEvents.add("consume");
          mult = (bb.display_atk_scale ?? 2.3) + (bb.atk_scale_plus ?? 8.5);
          actionLabel = "灼热弹痕（消异常追加高倍射击）";
        } else {
          mult = bb.display_atk_scale ?? 2.3;
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Fire"
          );
        }
      } else if (opName === "骏卫") {
        mult = (bb.atk_scale ?? 1.92) + (bb.atk_scale2 ?? 2.38);
        if ((bb.atb_return ?? 0) > 0) {
          refundSp += bb.atb_return;
        }
        const layers = Math.max(1, rt.armorBreakStacks);
        recoverSp += [0, 5, 15, 25, 35][Math.min(4, layers)];
        orbHint = `${layers}破防碎甲`;
        reactionBreakdown = applyPhysicalAnomaly(
          rt,
          panel,
          loadout,
          target,
          "fracture"
        );
      } else if (opName === "管理员") {
        mult = bb.atk_scale ?? 3.5;
        if (rt.endminCrystal) {
          mult += 4.0;
          if ((loadout.potential ?? 0) >= 1) {
            refundSp += 50;
          }
          actionLabel = "构成序列（猛击+引爆源石结晶 +400%）";
          orbHint = "爆结晶猛击";
        }
        reactionBreakdown = applyPhysicalAnomaly(
          rt,
          panel,
          loadout,
          target,
          "crush"
        );
      } else if (opName === "黎风") {
        mult = (bb.atk_scale ?? 0.86) * 2 + (bb.atk_scale2 ?? 2.68);
        if (rt.armorBreakStacks === 0) {
          rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
            id: "vuln:lifeng",
            label: "荡浊身物脆",
            element: "Physical",
            value: bb.phy_resist_down ?? 0.12,
            expiresAt: rt.t + 12,
          });
        }
        reactionBreakdown = applyPhysicalAnomaly(
          rt,
          panel,
          loadout,
          target,
          "stack",
          true
        );
      } else if (opName === "弭弗") {
        if (rt.mifuStage === 1) {
          mult = 1.5;
          refundSp += 50;
          actionLabel = "清波 断云（拉取聚怪+返50技力）";
          rt.mifuStage = 2;
        } else if (rt.mifuStage === 2) {
          mult = 2.0;
          const canOpenSky = rt.armorBreakStacks >= 3;
          actionLabel = "清波 追形（50技力猛击破防）";
          reactionBreakdown = applyPhysicalAnomaly(
            rt,
            panel,
            loadout,
            target,
            "crush"
          );
          rt.mifuStage = canOpenSky ? 3 : 1;
        } else {
          // 天赋 冷面无情: 物理脆弱或失衡下倍率 ×1.2!
          const hasVulnOrStagger =
            rt.staggerUntil > rt.t ||
            rt.fractureUntil > rt.t ||
            activeEffects(rt.enemyVulnDebuffs, rt.t).some(
              (b) => b.element === "Physical" || b.element === "All"
            );
          mult = 6.0 * (hasVulnOrStagger ? 1.2 : 1.0);
          actionLabel = hasVulnOrStagger
            ? "清波 开天（冷面无情 720% 猛击终式）"
            : "清波 开天（600% 猛击终式）";
          microTechTag = "清波三艺终式开天";
          rt.microTechTriggers += 1;
          rt.mifuStage = 1;
        }
      } else if (opName === "明河") {
        if (rt.mingheEnhanced) {
          const bb2 = getSkillBlackboard(op.skills.battle, 1, lv);
          mult = bb2.display_atk_scale ?? 7.0;
          hitElem = "Pulse";
          actionLabel = "奔霆（强化冲刺导电+破防）";
          rt.mingheEnhanced = false;
          if (rt.inflictElem === "Pulse") {
            rt.inflictElem = null;
            rt.inflictStacks = 0;
            rt.recentEvents.add("consume");
            rt.armorBreakStacks = Math.min(4, rt.armorBreakStacks + 1);
          }
          reactionBreakdown = triggerForcedAnomaly(
            rt,
            panel,
            loadout,
            target,
            "conduct",
            10
          );
        } else {
          mult = bb.display_atk_scale ?? 3.5;
          hitElem = "Physical";
          reactionBreakdown = applyPhysicalAnomaly(
            rt,
            panel,
            loadout,
            target,
            "stack"
          );
        }
      } else if (opName === "洛茜") {
        const hasBrk = rt.armorBreakStacks > 0;
        mult =
          (bb.atk_scale_1 ?? 1.92) + (hasBrk ? (bb.atk_scale_3 ?? 2.88) : 0);
        extraSelfUsp += (bb.usp_1 ?? 15) + (hasBrk ? (bb.usp_2 ?? 10) : 0);
        reactionBreakdown = applyPhysicalAnomaly(
          rt,
          panel,
          loadout,
          target,
          "stack"
        );
      } else if (opName === "米米诺") {
        // 区域标记: 100技力返50技力，黏附便携式守备单元!
        mult = bb.atk_scale ?? 1.0;
        refundSp += 50;
        rt.miminoUnitUntil = rt.t + 15;
        actionLabel = "区域标记（黏附守备单元+返50技力，待连携强化引爆）";
      } else {
        if (op.skills.battle.tags.includes("return")) {
          refundSp += bb.atb_return_base ?? bb.atb_return_1 ?? 30;
        }
        if (
          op.skills.battle.tags.includes("airborne") ||
          op.skills.battle.tags.includes("knockdown") ||
          op.skills.battle.tags.includes("noguard")
        ) {
          reactionBreakdown = applyPhysicalAnomaly(
            rt,
            panel,
            loadout,
            target,
            "stack",
            op.skills.battle.tags.includes("airborne") ||
              op.skills.battle.tags.includes("knockdown")
          );
        } else if (op.skills.battle.tags.includes("fireinflict")) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Fire"
          );
          if (opName === "卡缪") {
            rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
              id: "vuln:camille_fire",
              label: "衔火血翼火脆",
              element: "Fire",
              value: bb.vulnerable_scale ?? 0.07,
              expiresAt: rt.t + 45,
            });
            triggerChangxiSuitIfEquipped(rt, panel);
          }
        } else if (op.skills.battle.tags.includes("pulseinflict")) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Pulse"
          );
        } else if (op.skills.battle.tags.includes("crystinflict")) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Cryst"
          );
        } else if (op.skills.battle.tags.includes("naturalinflict")) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            "Natural"
          );
        }
      }

      if (mult > 0) {
        primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
          hitLabel: `${opName} ${actionLabel}`,
          element: hitElem,
          skillMult: mult,
          skillKind: "battle",
          extraDmgBonus,
          extraDmgBonusLabel,
          consumeComboBuff: true,
        });
      }

      const netSpForCharge = Math.max(0, rawCost - refundSp);
      distributeTeamSpUltCharge(
        rt,
        netSpForCharge,
        squad,
        panels,
        true,
        inChargeAxis
      );
      if (extraSelfUsp > 0) {
        addUltEnergy(
          rt,
          opName,
          extraSelfUsp,
          panel,
          inChargeAxis,
          isPrimaryCarryOp
        );
      }

      advanceTime(rt, duration);
      if (refundSp > 0) rt.sp = Math.min(300, rt.sp + refundSp);
      if (recoverSp > 0) addSp(rt, recoverSp, panel);
      addPoiseDamage(rt, bb.poise ?? 10, panel, squadHasSweetpie);

      spDeltaNote =
        refundSp + recoverSp > 0
          ? `-${rawCost} / 返+${refundSp + recoverSp}`
          : rawCost === 0
            ? "0 (免技力)"
            : `-${rawCost}`;
    }
  } else if (spec.kind === "combo_skill") {
    /* === 9. 连携技 (`combo_skill`) === */
    duration = 0.55;
    const lv = loadout.skillLevels[2];
    const bb = getSkillBlackboard(
      op.skills.combo,
      0,
      lv,
      opName,
      loadout.potential,
      "combo"
    );
    const trig = checkComboTriggerReady(rt, opName, panels);
    if (trig) {
      triggerSource = trig;
    } else {
      triggerSource = "手动强制插入";
      if ((rt.comboReadyAt[opName] ?? 0) > rt.t + 0.05) {
        warning = `连携冷却剩余 ${(rt.comboReadyAt[opName] - rt.t).toFixed(1)}s`;
      } else {
        warning = "当前未满足连携触发条件";
      }
    }

    let baseCd = Math.max(
      1.5,
      getSkillCooldown(op.skills.combo, lv) + panel.potentialComboCdDelta
    );
    // 诀 天赋1 筹谋: 阵诀 智形态下连携技冷却时间 -6s (18s -> 12s)!
    if (opName === "诀" && panel.activeStance !== "阵诀 意") {
      baseCd = Math.max(6, baseCd - 6);
    }
    const effCd = Math.max(1.5, baseCd * (1 - panel.comboCdReduction));
    rt.comboReadyAt[opName] = rt.t + effCd;
    rt.comboTriggers += 1;

    applyWeaponAndSuitProcsOnCast(rt, panel, "combo");

    let mult =
      bb.display_atk_scale ??
      bb.atk_scale_display ??
      (bb.atk_scale ?? 0) + (bb.atk_scale2 ?? 0) + (bb.atk_scale_boom ?? 0);
    let hitElem: CombatElement = op.skills.combo.desc.includes("物理伤害")
      ? "Physical"
      : op.element;
    let uspGain = bb.usp ?? 10;
    let spGain = bb.atb ?? 0;
    actionLabel = op.skills.combo.name;

    if (opName === "小刻") {
      rt.sweetpieWeaponsHeld = Math.max(0, rt.sweetpieWeaponsHeld - 1);
      rt.sweetpieWeaponsOnField = Math.min(3, rt.sweetpieWeaponsOnField + 1);
      // If auto-pickup is off, throwing still counts toward recallable count on Battle Skill
      if (!microTechs.sweetpieFieldPickup) {
        rt.sweetpieHotNature = Math.min(3, rt.sweetpieHotNature + 1);
        rt.sweetpieWeaponsHeld = Math.max(1, rt.sweetpieWeaponsHeld);
        rt.sweetpieWeaponsOnField = 0;
      }
      mult = bb.atk_scale ?? 0.7;
      spGain = bb.atb ?? 12;
      uspGain = bb.usp ?? 5;
      actionLabel = `“很快地砸”（投出武器 + 回12技力 + 强制自然爆发）`;
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "natural_burst"
      );
    } else if (opName === "提弗洛斯") {
      const arrowsGain = Math.max(1, Math.floor(rt.typhoeaRev / 2));
      rt.typhoeaArrows = Math.min(4, rt.typhoeaArrows + arrowsGain);
      rt.typhoeaRev = 0;
      mult = (bb.atk_scale ?? 2.0) + (bb.atk_scale_persistent ?? 1.0) * 3;
      actionLabel = `野棘丛生（转 ${arrowsGain} 猎矢+箭阵提升自然爆发）`;
    } else if (opName === "诀") {
      const isWill = panel.activeStance === "阵诀 意";
      hitElem = "Natural";
      rt.juePrisonUntil =
        rt.t + (isWill ? (bb.duration_will ?? 6) : (bb.duration ?? 4));
      const vulVal = isWill
        ? (bb.rate_pre ?? 0.04) +
          Math.min(
            bb.max_spell_vul_will ?? 0.08,
            panel.will * (bb.spell_vul_per_will ?? 0.000125)
          )
        : (bb.rate_pre ?? 0.04);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_nc_cryst",
        label: `诀(${panel.activeStance})寒冷脆弱`,
        element: "Cryst",
        value: vulVal,
        expiresAt: rt.t + 8,
      });
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:jue_nc_nat",
        label: `诀(${panel.activeStance})自然脆弱`,
        element: "Natural",
        value: vulVal,
        expiresAt: rt.t + 8,
      });
      triggerChangxiSuitIfEquipped(rt, panel);

      if (isWill) {
        // 阵诀 意: 拉球牵引敌人 + 再次施加触发时的法术附着(快照机制!) + 囹圄爆炸
        mult = (bb.atk_scale_touch ?? 0.8) + (bb.atk_scale_boom ?? 1.2);
        const elemToApply = (rt.inflictElem ??
          rt.lastAppliedSpellElem ??
          "Natural") as Exclude<CombatElement, "Physical">;
        actionLabel = `应龙四式（阵诀 意 拉球聚怪 + 复制${ELEMENT_LABELS[elemToApply]}附着 + 寒/自脆弱）`;
        if (microTechs.juePrisonPullAndDetonate) {
          microTechTag = "阵诀 意拉球+复制同色附着";
          rt.microTechTriggers += 1;
        }
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          elemToApply
        );
        orbHint =
          rt.inflictElem && rt.inflictStacks > 0
            ? `${rt.inflictStacks}层${ELEMENT_LABELS[rt.inflictElem].slice(0, 1)}`
            : `复制${ELEMENT_LABELS[elemToApply].slice(0, 1)}`;
      } else {
        // 阵诀 智: 若后续战技提前引爆，分身120%爆炸+500%激光在战技步结算；若未开提前引爆则连携步计入200%
        mult = microTechs.juePrisonPullAndDetonate
          ? (bb.atk_scale_touch ?? 0.8)
          : (bb.atk_scale_touch ?? 0.8) + (bb.atk_scale_boom ?? 1.2);
        actionLabel = microTechs.juePrisonPullAndDetonate
          ? "应龙四式（阵诀 智 设4分身挂囹圄，待战技提前引爆）"
          : "应龙四式（阵诀 智 囹圄自然爆炸）";
      }
    } else if (opName === "梨诺") {
      mult = bb.display_atk_scale ?? 3.6;
      uspGain = bb.usp ?? 20;
      // 天赋2 一等星的鼓舞: 下次电磁/自然属性干员施放战技返还 10 技力!
      rt.liinoRefundReadyUntil = rt.t + 30;
      actionLabel = "悦心音调（+20终结能量 + 下次电/自战技返10技力）";
    } else if (opName === "祀") {
      const baseLayers = Math.max(1, Math.min(4, rt.lastConsumedStacks));
      const effLayers = Math.min(
        5,
        baseLayers + ((loadout.potential ?? 0) >= 5 ? 1 : 0)
      );
      // 官方倍率: 基础伤害倍率 750% (10段×40% + 350%，P5×1.15) + 每消耗或吸收1层提高倍率 100% (P5×1.15)!
      const baseMult = (bb.atk_scale ?? 0.4) * 10 + (bb.atk_scale2 ?? 3.5);
      mult = baseMult + (bb.atk_scale2_1 ?? 1.0) * effLayers;
      if ((bb.potential2_base ?? 0) > 0) {
        rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
          id: "祀:p2_atk",
          owner: "祀",
          label: "成竹(2潜)攻刃",
          value:
            (bb.potential2_base ?? 0.08) +
            (bb.potential2_enhance ?? 0.03) * effLayers,
          expiresAt: rt.t + (bb.potential2_duration ?? 10),
        });
      }
      actionLabel = `成竹在胸（墨龙 ${Math.round(mult * 100)}% 倍率）`;
      orbHint = `${Math.round(mult * 100)}%墨龙`;
    } else if (opName === "米米诺") {
      mult = bb.display_atk_scale ?? 3.2;
      if (rt.miminoUnitUntil > rt.t && microTechs.earlyBombAndDerivedTech) {
        rt.miminoUnitUntil = 0;
        rt.microTechTriggers += 1;
        const bbb = getSkillBlackboard(
          op.skills.battle,
          0,
          loadout.skillLevels[1]
        );
        mult += bbb.atk_scale2 ?? 2.0;
        rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
          id: "amp:mimino_phy",
          label: "武装守备区物理增幅",
          element: "Physical",
          value: bbb.physical_enhance2 ?? 0.1,
          expiresAt: rt.t + 15,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
        reactionBreakdown = applyPhysicalAnomaly(
          rt,
          panel,
          loadout,
          target,
          "stack"
        );
        actionLabel = "逐次集中射击（强化击落引爆守备单元+破防+10%物增幅）";
        microTechTag = "连携强化引爆守备单元";
      }
    } else if (opName === "弭弗") {
      mult = bb.atk_scale ?? 3.2;
      rt.mifuStage = 2; // 连携后战技直接替换为追形!
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:mifu_phy",
        label: "拳出无悔物脆",
        element: "Physical",
        value: bb.rate ?? 0.12,
        expiresAt: rt.t + 10,
      });
      actionLabel = "拳出无悔（挂物脆 + 战技直跳追形）";
    } else if (opName === "卡缪") {
      const p3Scale = (loadout.potential ?? 0) >= 3 ? 1.3 : 1.0;
      mult = (bb.display_atk_scale ?? 3.0) * p3Scale;
      spGain = Math.round((bb.atb ?? 20) * 10) / 10;
      orbHint = `+${Math.round(spGain)}技力`;
      if (
        activeEffects(rt.enemyVulnDebuffs, rt.t).some(
          (b) => b.id === "vuln:camille_fire"
        )
      ) {
        mult += 1.0 * p3Scale; // 衔火血翼盘桓爆裂额外灼热伤害 + 追罪之人连击&回血!
        rt.lifengComboBuff = true;
        rt.camilleBloodStacks = Math.min(5, rt.camilleBloodStacks + 2);
        const bloodPerStack = (loadout.potential ?? 0) >= 5 ? 0.1 : 0.04;
        rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
          id: "卡缪:blood_fire",
          owner: "卡缪",
          label: `血涌苏生(${rt.camilleBloodStacks}层)`,
          element: "Fire",
          value: bloodPerStack * rt.camilleBloodStacks,
          expiresAt: rt.t + 40,
        });
      }
    } else if (opName === "莱万汀") {
      if (rt.laevatUltUntil > rt.t) {
        // 官方机制: 施放连携技沸腾期间，终结技黄昏的持续时间不会减少!
        rt.laevatUltUntil += duration;
      }
      rt.laevatMolten = Math.min(4, rt.laevatMolten + 1);
      if (rt.laevatMolten >= 4) rt.laevatIgnoreFireUntil = rt.t + 20;
      mult = bb.atk_scale ?? 5.4;
      uspGain = bb.usp_1_display ?? 25;
      actionLabel = `沸腾（熔火 ${rt.laevatMolten}/4）`;
    } else if (opName === "管理员") {
      mult = bb.atk_scale ?? 1.0;
      rt.endminCrystal = true;
      actionLabel = "锁闭序列（附着源石结晶）";
    } else if (opName === "洁尔佩塔") {
      mult = bb.atk_scale ?? 3.15;
      hitElem = "Natural";
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        true
      );
    } else if (opName === "佩丽卡") {
      mult = bb.atk_scale ?? 1.8;
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "conduct",
        bb.duration ?? 5
      );
      orbHint = `导电Lv.${rt.conductLevel}`;
    } else if (opName === "艾尔黛拉") {
      mult = (bb.atk_scale ?? 1.0) + (bb.atk_scale_boom ?? 2.5);
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "corrupt",
        7
      );
    } else if (opName === "艾维文娜") {
      mult = bb.atk_scale ?? 3.8;
      rt.avywenLances = Math.min(6, rt.avywenLances + 3);
    } else if (opName === "庄方宜") {
      const inUlt = rt.zhuangUltUntil > rt.t;
      mult = inUlt ? 5.4 : (bb.atk_scale ?? 3.6);
      if (rt.inflictElem === "Pulse" && rt.inflictStacks > 0) {
        uspGain += rt.inflictStacks * (bb.usp_extra ?? 10);
        rt.inflictElem = null;
        rt.inflictStacks = 0;
        rt.recentEvents.add("consume");
      }
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "conduct",
        10
      );
      orbHint = `导电Lv.${rt.conductLevel}`;
    } else if (opName === "汤汤") {
      mult = bb.atk_scale ?? 2.4;
      rt.tangVortex = Math.min(2, rt.tangVortex + 1);
      actionLabel = `河水，助我！（生成涡流 ${rt.tangVortex}/2）`;
      orbHint = `涡流${rt.tangVortex}/2`;
    } else if (opName === "伊冯") {
      mult = (bb.atk_scale_tick ?? 1.0) * 4 + (bb.atk_scale_boom ?? 2.0);
      uspGain = (bb.usp ?? 10) + (bb.usp_extra ?? 10);
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "frozen",
        6
      );
    } else if (opName === "赛希") {
      mult = bb.atk_scale ?? 2.4;
      hitElem = "Cryst";
      if (rt.inflictElem === "Cryst" || rt.frozenUntil > rt.t) {
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:xaihi_cryst",
          label: "启动进程寒冷易伤",
          element: "Cryst",
          value: 0.1,
          expiresAt: rt.t + 5,
        });
      }
      actionLabel = "压力测试（投出耗尽晶体 + 施加寒冷附着 + 寒伤加深）";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Cryst"
      );
    } else if (opName === "别礼") {
      const layers = Math.max(3, rt.inflictStacks || 3);
      rt.lastConsumedStacks = layers;
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
      rt.recentEvents.add("cryst_consumed");
      // 天赋1 低温症: 消耗法术附着后施加 层数×4% 寒冷脆弱 (15s)!
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:lastrite_hypo",
        label: `低温症寒冷脆弱(${layers}层)`,
        element: "Cryst",
        value: 0.04 * layers,
        expiresAt: rt.t + 15,
      });
      // 官方倍率: 冰刺160% + 斩击基础160% + 消耗每层附着额外240% (4层冰=1280%，3层冰=1040%，P3×1.15)!
      mult =
        (bb.atk_scale ?? 1.6) +
        (bb.atk_scale2 ?? 1.6) +
        (bb.atk_scale3 ?? 2.4) * layers;
      // Official in-game energy: 3层=55, 4层=70 (配合塞什卡16能 → 单轮86能，0潜240能三轮 3×86=258 零充能词条自然满能!)
      uspGain = (bb.usp_base ?? 40) + Math.max(0, layers - 2) * (bb.usp ?? 15);
      actionLabel = `噬冬（斩碎${layers}层寒冷附着 + 回${Math.round(uspGain)}能量 + ${layers * 4}%寒脆）`;
      orbHint = `${layers}层冰`;
    } else if (opName === "弧光") {
      mult = bb.display_atk_scale ?? 3.5;
      spGain = bb.atb ?? 10;
      uspGain = bb.usp ?? 5;
      actionLabel = "鸣雷（导电触发瞬斩 + 回10技力）";
      orbHint = "+10技力";
    } else if (opName === "大潘") {
      mult = bb.atk_scale ?? 6.5;
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "crush"
      );
    } else if (opName === "骏卫") {
      mult =
        (bb.atk_scale ?? 0.95) +
        (bb.atk_scale2 ?? 1.22) +
        (bb.atk_scale4 ?? 2.97);
      spGain = Math.round((bb.atb4 ?? 23) * (bb.atb_ratio ?? 1));
      if (rt.pograniOaths > 0) {
        rt.pograniOaths -= 1;
        mult += rt.pograniOaths === 0 ? 4.5 : 1.0;
        spGain += rt.pograniOaths === 0 ? 40 : 10;
      }
      orbHint = `+${spGain}技力`;
    } else if (opName === "黎风") {
      mult = (bb.atk_scale ?? 1.05) + (bb.atk_scale2 ?? 3.75);
      rt.lifengComboBuff = true;
    } else if (opName === "洛茜") {
      const layers = Math.max(1, rt.inflictStacks);
      rt.lastConsumedStacks = layers;
      rt.inflictElem = null;
      rt.inflictStacks = 0;
      rt.recentEvents.add("consume");
      mult = 1.5 + 3.0 + 0.6 * layers;
      uspGain = 20;
      rt.armorBreakStacks = Math.min(4, rt.armorBreakStacks + 1);
      rt.selfCritRateBuffs = upsertTimedEffect(rt.selfCritRateBuffs, {
        id: "洛茜:crit",
        owner: "洛茜",
        label: "燎影暴击",
        value: 0.25,
        expiresAt: rt.t + 15,
      });
    } else if (opName === "明河") {
      mult = bb.display_atk_scale ?? 3.6;
      hitElem = "Pulse";
      rt.mingheEnhanced = true;
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Pulse"
      );
    } else if (opName === "埃特拉") {
      mult =
        (bb.atk_scale ?? 3.6) +
        (rt.frozenUntil > rt.t ? (bb.atk_scale2 ?? 6.3) : 0);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:whiten",
        label: "失真物脆",
        element: "Physical",
        value: bb.rate ?? 0.15,
        expiresAt: rt.t + 6,
      });
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack"
      );
    } else if (opName === "陈千语") {
      mult = bb.atk_scale ?? 2.7;
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        true
      );
    } else if (opName === "狼卫") {
      mult = bb.atk_scale ?? 1.35;
      actionLabel = "爆裂手雷 β型（后台0技力补灼热附着）";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
      orbHint =
        rt.inflictElem === "Fire" && rt.inflictStacks > 0
          ? `${rt.inflictStacks}层灼`
          : "挂火";
    } else if (opName === "萤石") {
      mult = bb.atk_scale ?? 3.8;
      spGain = bb.atb ?? 10;
      const elemToApply = rt.inflictElem === "Cryst" ? "Cryst" : "Natural";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        elemToApply
      );
    } else if (opName === "安塔尔") {
      mult = bb.atk_scale ?? 3.4;
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Pulse"
      );
    }

    if (mult > 0) {
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} ${actionLabel}`,
        element: hitElem,
        skillMult: mult,
        skillKind: "combo",
      });
    }

    addUltEnergy(rt, opName, uspGain, panel, inChargeAxis, isPrimaryCarryOp);
    advanceTime(rt, duration);
    if (spGain > 0) addSp(rt, spGain, panel);
    addPoiseDamage(rt, bb.poise ?? 8, panel, squadHasSweetpie);
    rt.recentEvents.add("other_combo");
    spDeltaNote = spGain > 0 ? `+${spGain} 连携回技力` : "0 (免技力)";
  } else if (spec.kind === "ultimate_skill") {
    /* === 10. 终结技 (`ultimate_skill`) === */
    duration = 1.4;
    const lv = loadout.skillLevels[3];
    const bb = getSkillBlackboard(
      op.skills.ultimate,
      0,
      lv,
      opName,
      loadout.potential,
      "ultimate"
    );
    const ultCost = rt.ultMax[opName] ?? (op.skills.ultimate.ultCost || 100);
    if ((rt.ultEnergy[opName] ?? 0) < ultCost - 0.5) {
      warning = `终结能量未满（${Math.round(rt.ultEnergy[opName] ?? 0)} / ${ultCost}）`;
    }
    rt.ultEnergy[opName] = 0;
    rt.ultCdReadyAt[opName] = rt.t + (op.skills.ultimate.cd || 15);
    applyWeaponAndSuitProcsOnCast(rt, panel, "ult");

    let mult =
      bb.display_atk_scale ??
      (bb.atk_scale ?? 0) +
        (bb.atk_scale_1 ?? 0) +
        (bb.atk_scale_2 ?? 0) +
        (bb.atk_scale_3 ?? 0) +
        (bb.atk_scale1 ?? 0) +
        (bb.atk_scale2 ?? 0) +
        (bb.atk_scale3 ?? 0) +
        (bb.atk_scale4 ?? 0);
    let hitElem: CombatElement = op.skills.ultimate.desc.includes("物理伤害")
      ? "Physical"
      : op.element;
    let spGain = bb.atb ?? 0;
    let extraCritDmg = 0;
    actionLabel = op.skills.ultimate.name;

    if (opName === "小刻") {
      mult =
        (bb.atk_scale ?? 1.6) +
        (bb.atk_scale_2 ?? 2.0) +
        (bb.atk_scale_3 ?? 2.4);
      spGain = bb.atb ?? 30;
      if (microTechs.sweetpieFieldPickup) {
        rt.sweetpieFoodOnField += 2;
      } else {
        spGain += (bb.atb_food ?? 10) * 2;
      }
      hitElem = "Natural";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Natural"
      );
    } else if (opName === "提弗洛斯") {
      rt.typhoeaArrows = Math.min(
        4,
        rt.typhoeaArrows + (bb.arrow_num_given ?? 2)
      );
      mult =
        (bb.atk_scale_main ?? 3.0) +
        (bb.atk_scale_center ?? 2.0) * 4 +
        (bb.atk_scale_center ?? 2.0) * 1.5;
      actionLabel = "冰山呼告（终结+获2猎矢+5轮强化箭雨）";
    } else if (opName === "莱万汀") {
      // 官方机制: 黄昏为纯形态召唤技能（无施放直伤，开启15s烈焰魔剑强化普攻与强化焚灭）
      rt.laevatUltUntil = rt.t + (bb.duration ?? 15);
      mult = 0;
      actionLabel = "黄昏（召唤烈焰魔剑形态）";
    } else if (opName === "管理员") {
      mult = bb.atk_scale ?? 8.0;
      if (rt.endminCrystal) {
        rt.endminCrystal = false;
        rt.recentEvents.add("consume");
        mult += bb.originum_ult_break_scale ?? 6.0;
        if ((loadout.potential ?? 0) >= 3) {
          rt.ultEnergy["管理员"] = Math.min(
            rt.ultMax["管理员"] ?? 80,
            (rt.ultEnergy["管理员"] ?? 0) + 15
          );
        }
        actionLabel = "轰击序列（引爆源石结晶 1400% 核爆）";
        microTechTag = "终结技引爆源石结晶";
        orbHint = "1400%结晶";
        rt.microTechTriggers += 1;
      }
    } else if (opName === "洁尔佩塔") {
      mult = bb.atk_scale ?? 7.5;
      const vul =
        (bb.spell_vulnerable_rate ?? 0.3) +
        rt.armorBreakStacks * (bb.spell_vulnerable_perstack ?? 0.1);
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:aglina_ult",
        label: "重力场法术脆弱",
        element: "Spell",
        value: vul,
        expiresAt: rt.t + 8,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Natural"
      );
    } else if (opName === "诀") {
      const isWisd = panel.activeStance !== "阵诀 意";
      mult = bb.atk_scale ?? 1.8; // 一段生成破晦阵伤害 180%; 后续2次重击触发 2×360% 集束打击并解锁 1440% 破晦诀明!
      rt.jueArrayUntil = rt.t + (bb.duration ?? 20);
      rt.jueClusterHits = 0;
      rt.jueP2Ready = false;
      if (isWisd) {
        rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
          id: "self_jue_amp",
          owner: "诀",
          label: "阵诀 智法术增幅",
          element: "Spell",
          value: 0.24,
          expiresAt: rt.t + 15,
        });
        // 阵诀 智 破晦阵强制施加腐蚀 (15s + 厉兵10s = 25s)!
        reactionBreakdown = triggerForcedAnomaly(
          rt,
          panel,
          loadout,
          target,
          "corrupt",
          bb.duration2 ?? 15
        );
        actionLabel = "破晦（设破晦阵+强制25s腐蚀+24%法术增幅，待2重击开二段）";
      } else {
        const vul = Math.min(0.128, panel.will * 0.0002);
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:jue_ult_cryst",
          label: "阵诀 意破晦寒脆",
          element: "Cryst",
          value: vul,
          expiresAt: rt.t + 10,
        });
        rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
          id: "vuln:jue_ult_nat",
          label: "阵诀 意破晦自脆",
          element: "Natural",
          value: vul,
          expiresAt: rt.t + 10,
        });
        triggerChangxiSuitIfEquipped(rt, panel);
        const copyElem = (rt.inflictElem ?? rt.lastAppliedSpellElem) as
          | Exclude<CombatElement, "Physical">
          | null;
        if (copyElem) {
          reactionBreakdown = applyArtsInfliction(
            rt,
            panel,
            loadout,
            target,
            copyElem
          );
        }
        actionLabel = copyElem
          ? `破晦（阵诀 意 设破晦阵+复制${ELEMENT_LABELS[copyElem]}附着+双脆弱）`
          : "破晦（阵诀 意 设破晦阵+寒/自脆弱）";
      }
      if (!microTechs.juePrisonPullAndDetonate) {
        // When micro-tech split is off, fold the 2 cluster strikes into Ult directly
        mult += (bb.display_atk_scale_laser ?? 3.6) * 2;
        rt.jueArrayUntil = 0;
      }
    } else if (opName === "汤汤") {
      // 大当家盯着呢！: 释放古老图形持续伤害 320% + 定身; 巨浪留给主控下落攻击提前引爆(700%+水龙卷+1层寒附着) 或 4秒自然演化(400%)!
      mult = bb.display_atk_scale ?? 3.2;
      rt.immobilizeUntil = Math.max(rt.immobilizeUntil, rt.t + 3.0);
      rt.recentEvents.add("cc_control");
      if (microTechs.tangPlungeDetonate) {
        rt.tangGraphicUntil = rt.t + (bb.display_duration ?? 4.0);
        rt.tangNaturalWavePending = true;
        actionLabel = "大当家盯着呢！（展开古老图形+定身，待主控下落提前爆浪）";
      } else {
        mult += bb.atk_scale_2 ?? 4.0;
        actionLabel = "大当家盯着呢！（古老图形自然演化 400% 巨浪）";
      }
    } else if (opName === "萤石") {
      mult =
        (bb.atk_scale1 ?? 2.5) +
        (bb.atk_scale2 ?? 2.5) +
        (bb.atk_scale3 ?? 2.5) +
        (bb.atk_scale4 ?? 2.5);
      if (rt.boundaBombUntil > rt.t) {
        rt.boundaBombUntil = 0;
        rt.microTechTriggers += 1;
        const bbb = getSkillBlackboard(
          op.skills.battle,
          0,
          loadout.skillLevels[1]
        );
        const detMult = (bbb.atk_scale ?? 4.2) * (1 + (bb.boom_up ?? 0.3));
        mult += detMult;
        actionLabel = "巅峰闹剧（4段射击 + 提前引爆自制炸弹 +30% 爆炸增伤）";
        microTechTag = "大招提前引爆黏附炸弹 (+30%)";
        reactionBreakdown = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          "Natural"
        );
      }
      if (
        (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
        rt.inflictStacks >= 2
      ) {
        const extraBrk = applyArtsInfliction(
          rt,
          panel,
          loadout,
          target,
          rt.inflictElem
        );
        if (!reactionBreakdown) reactionBreakdown = extraBrk;
      }
    } else if (opName === "卡缪") {
      mult = bb.display_atk_scale ?? 6.0;
      spGain = bb.atb ?? 40;
      rt.camilleHuntReadyUntil = rt.t + (bb.duration ?? 15);
      actionLabel = "猩红坠雨（+40技力 + 解锁0技力追猎连携）";
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
    } else if (opName === "弭弗") {
      mult = bb.display_atk_scale ?? 8.0;
      rt.mifuStage = 2;
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        true
      );
    } else if (opName === "赛希") {
      mult = 0;
      const ampVal = Math.min(
        bb.wisd_max ?? 0.36,
        (bb.atk_up ?? 0.24) + panel.wisd * (bb.wisd_up ?? 0.0003)
      );
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:seraph_ult",
        label: "栈溢出寒/自增幅",
        element: "All",
        value: ampVal,
        expiresAt: rt.t + 12,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
    } else if (opName === "梨诺") {
      mult = (bb.atk_scale_2 ?? 6.4) + (bb.display_atk_scale ?? 3.2);
      const ampVal = Math.min(
        0.32,
        0.12 + panel.will * (bb.will_up ?? 0.0004)
      );
      rt.liinoHighSongUntil = rt.t + (bb.ultmusic_duration ?? 15);
      rt.teamAtkBuffs = upsertTimedEffect(rt.teamAtkBuffs, {
        id: "team:liino_atk",
        label: "高歌姿态攻刃",
        value: bb.atk_up ?? 0.1,
        expiresAt: rt.t + 15,
      });
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:liino_ult",
        label: "高歌电/自增幅",
        element: "All",
        value: ampVal,
        expiresAt: rt.t + 15,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "conduct",
        10
      );
    } else if (opName === "安塔尔") {
      mult = 0;
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:antal_ult",
        label: "超频电/火增幅",
        element: "All",
        value: bb.rate ?? 0.2,
        expiresAt: rt.t + 12,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
    } else if (opName === "祀") {
      mult = (bb.atk_scale ?? 0.4) * 8 + (bb.atk_scale_2 ?? 1.8);
      const ampVal = bb.enhance_final ?? 0.36;
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:jsspsi_cryst",
        label: "墨龙寒冷增幅",
        element: "Cryst",
        value: ampVal,
        expiresAt: rt.t + 12,
      });
      rt.teamAmpBuffs = upsertTimedEffect(rt.teamAmpBuffs, {
        id: "amp:jsspsi_fire",
        label: "墨龙灼热增幅",
        element: "Fire",
        value: ampVal,
        expiresAt: rt.t + 12,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      // 天赋1 代理人的眷顾: 小队01号位干员连携技剩余冷却时间 -20秒!
      const slot1Name = squad[0]?.operatorName;
      if (slot1Name && (rt.comboReadyAt[slot1Name] ?? 0) > rt.t) {
        rt.comboReadyAt[slot1Name] = Math.max(
          rt.t,
          rt.comboReadyAt[slot1Name] - 20
        );
        actionLabel = `谁都不许扫兴（+36%寒火增幅 + 刷新01号位${slot1Name}连携CD）`;
      } else if (slot1Name) {
        actionLabel = `谁都不许扫兴（+36%寒火增幅 / 01号位${slot1Name}连携已就绪）`;
      }
    } else if (opName === "别礼") {
      mult = (bb.atk_scale ?? 4.0) * 2 + (bb.atk_scale2 ?? 8.0);
      addUltEnergy(rt, "别礼", bb.usp ?? 10, panel, false);
      actionLabel = "临终别礼（三段冰镰斩击 + 低温脆性1.5倍寒脆放大）";
      orbHint = "寒脆×1.5";
    } else if (opName === "庄方宜") {
      mult = 0;
      rt.zhuangUltUntil = rt.t + (bb.duration ?? 25);
      rt.zhuangFreeBattleReady = true;
      actionLabel = "万钧风雷（进入天理合真 + 解锁0技力免费3剑战技）";
      orbHint = `${rt.zhuangSwords}剑天理`;
    } else if (opName === "弧光") {
      mult = (bb.atk_scale1 ?? 3.5) + (bb.atk_scale2 ?? 5.5);
      // 轰雷掣电: 冲刺施加电磁附着，引爆留下电弧消耗电磁附着并强制施加导电!
      applyArtsInfliction(rt, panel, loadout, target, "Pulse");
      if (rt.inflictElem === "Pulse") {
        rt.inflictElem = null;
        rt.inflictStacks = 0;
        rt.recentEvents.add("consume");
      }
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "conduct",
        10
      );
      actionLabel = "轰雷掣电（冲刺挂电+引爆电弧强制导电）";
      orbHint = `导电Lv.${rt.conductLevel}`;
    } else if (opName === "艾维文娜") {
      mult = bb.atk_scale ?? 9.5;
      rt.avywenStrongLance = true;
      rt.enemyResShreds = upsertTimedEffect(rt.enemyResShreds, {
        id: "res:avywen_pulse",
        label: "强雷枪减电抗",
        element: "Pulse",
        value: 20,
        expiresAt: rt.t + 8,
      });
    } else if (opName === "伊冯") {
      duration = 2.6;
      const hasFrz = rt.frozenUntil > rt.t;
      if (hasFrz) {
        rt.frozenUntil = 0;
        rt.recentEvents.add("consume");
      }
      mult =
        4.0 +
        (bb.atk_scale2 ?? 3.0) +
        (hasFrz ? (bb.atk_scale_extra ?? 6.0) : 0);
      extraCritDmg = 0.4;
      actionLabel = hasFrz ? "冷冻射手（碎冰终结爆发）" : "冷冻射手";
      rt.recentEvents.add("lastcombo");
    } else if (opName === "黎风") {
      const hasCombo = rt.lifengComboBuff;
      mult =
        (bb.atk_scale1 ?? 4.0) +
        (bb.atk_scale2 ?? 4.0) +
        (hasCombo ? (bb.atk_scale3 ?? 6.0) : 0);
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        true
      );
    } else if (opName === "骏卫") {
      mult = (bb.atk_scale_rush ?? 3.0) + 2.0;
      rt.pograniOaths = 5;
      spGain += 20;
    } else if (opName === "陈千语") {
      mult = (bb.atk_scale1 ?? 0.81) * 6 + (bb.atk_scale2 ?? 10.23);
    } else if (opName === "洛茜") {
      mult =
        (bb.display_atk_scale_1_max ?? 6.0) +
        (bb.atk_scale_2 ?? 2.5) +
        (bb.atk_scale_3 ?? 7.5);
      extraCritDmg = bb.atk_scale_crit_fire ?? 0.3;
      reactionBreakdown = applyArtsInfliction(
        rt,
        panel,
        loadout,
        target,
        "Fire"
      );
    } else if (opName === "秋栗") {
      mult = 0;
      spGain = bb.atb_display ?? 80;
    } else if (opName === "米米诺") {
      mult = bb.display_atk_scale ?? 13.2;
      const vul = Math.min(
        bb.will_max ?? 0.22,
        (bb.vulnerable_physical ?? 0.1) + panel.will * (bb.will_up ?? 0.0002)
      );
      rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
        id: "vuln:mimino_ult",
        label: "转管铳物脆",
        element: "Physical",
        value: vul,
        expiresAt: rt.t + 12,
      });
      triggerChangxiSuitIfEquipped(rt, panel);
      reactionBreakdown = applyPhysicalAnomaly(
        rt,
        panel,
        loadout,
        target,
        "stack",
        true
      );
    } else if (opName === "狼卫") {
      mult = bb.display_atk_scale ?? 3.6;
      actionLabel = "狼之怒（强制施加燃烧）";
      orbHint = "强制燃烧";
      reactionBreakdown = triggerForcedAnomaly(
        rt,
        panel,
        loadout,
        target,
        "burning",
        5
      );
    }

    if (mult > 0) {
      primaryBreakdown = computeDamageBreakdown(rt, panel, loadout, target, {
        hitLabel: `${opName} ${actionLabel}`,
        element: hitElem,
        skillMult: mult,
        skillKind: "ult",
        extraCritDmg,
        consumeComboBuff: true,
      });
    }

    advanceTime(rt, duration);
    if (spGain > 0) addSp(rt, spGain, panel);
    addPoiseDamage(rt, bb.poise ?? 20, panel, squadHasSweetpie);
    spDeltaNote = spGain > 0 ? `+${spGain} 终结回技力` : `耗 ${ultCost} 能量`;
  }

  const directDamage =
    (primaryBreakdown?.expectedDamage ?? 0) + creditedFollowUpDamage;
  const reactionDamage = reactionBreakdown?.expectedDamage ?? 0;
  const totalDamage = directDamage + reactionDamage;
  const cumulativeDamage = prevCumulative + totalDamage;

  const ultPctAfter: Record<string, number> = rt.fastScoreOnly
    ? EMPTY_ULT_PCT
    : {};
  if (!rt.fastScoreOnly) {
    for (const s of squad) {
      const nm = s.operatorName;
      const cap = Math.max(1, rt.ultMax[nm] ?? 100);
      const cur = rt.ultEnergy[nm] ?? 0;
      ultPctAfter[nm] = Math.min(100, Math.floor((cur / cap + 1e-9) * 1000) / 10);
    }
  }

  return {
    index: stepIndex,
    specId: spec.id,
    timeStart,
    timeEnd: rt.t,
    axis: phase === "setup" || phase === "burst" ? "burst" : "charge",
    phase,
    roundKey,
    roundLabel,
    ...(orbHint ? { orbHint } : {}),
    operatorName: opName,
    ...(creditedFollowUpOperator && creditedFollowUpDamage > 0
      ? { creditedFollowUpOperator, creditedFollowUpDamage }
      : {}),
    kind: spec.kind,
    actionLabel,
    triggerSource,
    ...(microTechTag ? { microTechTag } : {}),
    spBefore: Math.round(spBefore),
    spAfter: Math.round(rt.sp),
    spDeltaNote,
    ultPctAfter,
    enemyBadges: rt.fastScoreOnly ? EMPTY_BADGES : collectEnemyBadges(rt),
    directDamage,
    reactionDamage,
    totalDamage,
    cumulativeDamage,
    ...(warning ? { warning } : {}),
    primaryBreakdown,
    reactionBreakdown,
  };
}

/* --- Reaction-Contract-Aware 4-Phase Auto-Rotation Planner (`蓄能 → 恰好满能 → 前置铺垫 → 爆发倾泻`) --- */

type TeamReactionContract =
  | "cryst_stack" // 别礼 3层寒冷噬冬体系 (严禁异色污染寒冷叠层)
  | "cryst_freeze" // 伊冯 冻结碎冰体系 (叠寒→冰冰弹冻结→重击速冻仔→冷冻射手)
  | "fire_molten" // 莱万汀 熔火吸火体系 (挂火→重击灼心吸火→4熔火焚灭→燃烧沸腾)
  | "pulse_conduct" // 庄方宜 电磁导电青霆剑体系 (挂电→重击一息万变导电→惊霆诀)
  | "natural_burst" // 提弗洛斯/智诀/小刻 自然爆发与腐蚀体系
  | "physical_break" // 管理员/黎风/骏卫/陈千语 叠破防→碎甲/猛击体系
  | "general";

function detectTeamContract(
  squad: readonly OperatorCombatLoadout[],
  primaryCarryName: string,
  panels: Record<string, OperatorPanelStats>
): TeamReactionContract {
  const names = new Set(squad.map((s) => s.operatorName));
  if (primaryCarryName === "别礼" || (names.has("别礼") && !names.has("伊冯"))) {
    return "cryst_stack";
  }
  if (primaryCarryName === "伊冯" || names.has("伊冯")) {
    return "cryst_freeze";
  }
  if (primaryCarryName === "莱万汀" || names.has("莱万汀")) {
    return "fire_molten";
  }
  if (primaryCarryName === "庄方宜" || names.has("庄方宜")) {
    return "pulse_conduct";
  }
  if (
    primaryCarryName === "提弗洛斯" ||
    (primaryCarryName === "诀" && panels["诀"]?.activeStance !== "阵诀 意")
  ) {
    return "natural_burst";
  }
  const primaryOp = COMBAT_CATALOG.operators[primaryCarryName];
  if (primaryOp?.element === "Physical") {
    return "physical_break";
  }
  return "general";
}

function comboOrderPriority(
  opName: string,
  panels: Record<string, OperatorPanelStats>
): number {
  // Non-consuming stack builders & vortex/SP generators fire FIRST before stack consumers (汤汤河水助我先落涡流先进12s冷却 -> 意诀复制附着 -> 随后别礼噬冬消4冰 -> 祀墨龙收尾)!
  if (opName === "汤汤") return 102;
  if (opName === "诀" && panels["诀"]?.activeStance === "阵诀 意") return 100;
  if (opName === "小刻") return 94;
  if (opName === "弧光") return 93;
  if (opName === "陈千语" || opName === "明河") return 92;
  if (opName === "赛希") return 91;
  if (opName === "梨诺") return 90;
  if (opName === "管理员") return 89;
  if (opName === "米米诺") return 88;
  if (opName === "黎风") return 87;
  if (opName === "卡缪") return 86;
  if (opName === "骏卫") return 85;
  if (opName === "祀") return 84;
  if (opName === "提弗洛斯") return 82;
  if (opName === "诀") return 80;
  if (opName === "莱万汀") return 78;
  if (opName === "伊冯") return 76;
  if (opName === "艾维文娜") return 75;
  // 佩丽卡 闪链 先挂导电Lv.1，庄方宜 一息万变 同拍消电附着升至导电Lv.2 (单发惊霆诀 +3剑; P1首战技直接 3+1=4剑，第2轮 2+3=+5剑 → 4+5=9柄满剑!)
  if (opName === "佩丽卡") return 74;
  if (opName === "庄方宜") return 65;
  if (opName === "别礼") return 62;
  if (opName === "大潘" || opName === "弭弗" || opName === "洛茜") return 60;
  return 70;
}

export interface PlannedStepMeta {
  spec: RotationStepSpec;
  phase: RotationPhase;
  roundKey: string;
  roundLabel: string;
  simStep?: SimulatedTimelineStep;
}

export function planAutoRotation(
  state: CombatPlannerState,
  panels: Record<string, OperatorPanelStats>,
  mode: StartMode,
  overrideMicroTechs?: CombatMicroTechConfig,
  fastScoreOnly = false,
  outRuntimeRef?: { rt?: SimRuntime }
): PlannedStepMeta[] {
  const micro = overrideMicroTechs ?? state.microTechs;
  const rt = initRuntime(state, panels, mode);
  rt.fastScoreOnly = fastScoreOnly;
  if (outRuntimeRef) outRuntimeRef.rt = rt;
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === state.target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const activeSquad = state.squad.filter(
    (s) => s.operatorName && COMBAT_CATALOG.operators[s.operatorName]
  );
  if (activeSquad.length === 0) return [];

  // Primary Carry governs Ultimate charge cycle completion; Main Control Driver governs on-field attacks/heavy strikes/plunges!
  const primaryCarry = resolvePrimaryCarryLoadout(activeSquad);
  const configuredDriverName = resolveMainControlOp(
    activeSquad,
    state.mainControlOp
  );
  const contract = detectTeamContract(
    activeSquad,
    primaryCarry.operatorName,
    panels
  );

  const dpsLoadouts = activeSquad.filter(
    (s) => s.role === "main_dps" || s.role === "sub_dps"
  );
  const supportLoadouts = activeSquad.filter(
    (s) => s.role === "support" || s.role === "battery"
  );

  const slot1Op = COMBAT_CATALOG.operators[activeSquad[0]?.operatorName];
  const jsspsiBattleElem: Exclude<CombatElement, "Physical"> =
    slot1Op?.element === "Fire" ? "Fire" : "Cryst";

  const hasLiino = activeSquad.some((s) => s.operatorName === "梨诺");
  const hasJue = activeSquad.some((s) => s.operatorName === "诀");
  const isJueWill = hasJue && panels["诀"]?.activeStance === "阵诀 意";
  const hasJsspsi = activeSquad.some((s) => s.operatorName === "祀");
  const hasSweetpie = activeSquad.some((s) => s.operatorName === "小刻");
  const hasCamille = activeSquad.some((s) => s.operatorName === "卡缪");
  const hasBounda = activeSquad.some((s) => s.operatorName === "萤石");
  const hasTang = activeSquad.some((s) => s.operatorName === "汤汤");
  const hasLastRite = activeSquad.some((s) => s.operatorName === "别礼");
  const hasLaevat = activeSquad.some((s) => s.operatorName === "莱万汀");
  const hasZhuang = activeSquad.some((s) => s.operatorName === "庄方宜");
  const hasPerlica = activeSquad.some((s) => s.operatorName === "佩丽卡");
  const hasArclight = activeSquad.some((s) => s.operatorName === "弧光");
  const hasYvonne = activeSquad.some((s) => s.operatorName === "伊冯");

  const getCurrentDriver = (): string => {
    // 莱万汀 黄昏 / 庄方宜 天理合真 强化期间强制/常驻切为主控站场!
    if (hasLaevat && rt.laevatUltUntil > rt.t) return "莱万汀";
    if (hasZhuang && rt.zhuangUltUntil > rt.t) return "庄方宜";
    if (hasYvonne && rt.yvonneInstantHeavy) return "伊冯";
    return configuredDriverName;
  };

  const planned: PlannedStepMeta[] = [];
  let stepSeq = 0;
  let burstCycleArmed = mode === "hot";
  let primaryUltFiredInBurst = false;
  let jsspsiInkSetupInBurst = false;
  let completedBursts = 0;
  let alignWaitSince: number | null = null;

  let currentChargeRound = 1;
  let completedChargeRounds = 0;
  let roundMilestonePending = false;
  let stepsInCurrentRound = 0;
  let roundStartTime = 0;

  const targetChargeRounds = mode === "hot" ? 0 : (state.chargeRounds ?? 0);
  const singleCycleAuto = state.horizonSeconds <= 0;
  const maxTimeLimit = singleCycleAuto ? 88 : state.horizonSeconds;

  const pushAndExec = (
    operatorName: string,
    kind: TimelineActionKind,
    phase: RotationPhase,
    waitSeconds?: number
  ) => {
    const isBurstPhase = phase === "setup" || phase === "burst";
    const roundKey = isBurstPhase ? "burst" : `charge-${currentChargeRound}`;
    const roundLabel = isBurstPhase
      ? "爆发轴"
      : `充能第 ${currentChargeRound} 轮`;
    const spec: RotationStepSpec = {
      id: `auto-${++stepSeq}`,
      operatorName,
      kind,
      ...(waitSeconds != null ? { waitSeconds } : {}),
    };
    const prevSwords = rt.zhuangSwords;
    const prevMolten = rt.laevatMolten;
    const prevCum =
      planned.length > 0
        ? (planned[planned.length - 1].simStep?.cumulativeDamage ?? 0)
        : 0;
    const simStep = executeStepOnRuntime(
      rt,
      spec,
      phase,
      activeSquad,
      panels,
      state.target,
      micro,
      enemy.breakAtb || 100,
      planned.length,
      prevCum,
      configuredDriverName,
      roundKey,
      roundLabel
    );
    planned.push({ spec, phase, roundKey, roundLabel, simStep });

    if (!isBurstPhase) {
      stepsInCurrentRound += 1;
      // Detect natural completion of one repeatable Charge Round milestone (non-rigid, driven by kit cycle physics!)
      if (contract === "cryst_stack") {
        if (operatorName === "别礼" && kind === "combo_skill") {
          roundMilestonePending = true;
        }
      } else if (contract === "fire_molten") {
        if (
          operatorName === "莱万汀" &&
          kind === "battle_skill" &&
          prevMolten >= 4 &&
          rt.laevatMolten === 0
        ) {
          roundMilestonePending = true;
        }
      } else if (contract === "pulse_conduct") {
        // 庄方宜: 第1轮叠满首波 4柄青霆剑(连携进入CD)记为第1轮收束；第2轮 2+3=+5剑 叠满 9柄青霆剑记为第2轮收束!
        if (
          operatorName === "庄方宜" &&
          kind === "battle_skill" &&
          rt.zhuangSwords > prevSwords
        ) {
          const combosCooling =
            (!hasPerlica || (rt.comboReadyAt["佩丽卡"] ?? 0) > rt.t + 2) &&
            (rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 2;
          if (
            (currentChargeRound === 1 &&
              rt.zhuangSwords >= 4 &&
              combosCooling) ||
            rt.zhuangSwords >= 9
          ) {
            roundMilestonePending = true;
          }
        }
      } else if (contract === "cryst_freeze") {
        if (operatorName === "伊冯" && kind === "combo_skill") {
          roundMilestonePending = true;
        }
      } else if (
        stepsInCurrentRound >= 6 &&
        rt.t - roundStartTime >= 7.5 &&
        ((operatorName === "提弗洛斯" && kind === "battle_skill") ||
          (operatorName === "诀" && kind === "battle_skill") ||
          (operatorName === "小刻" && kind === "battle_skill") ||
          (operatorName === "骏卫" && kind === "combo_skill") ||
          (operatorName === "管理员" && kind === "battle_skill") ||
          stepsInCurrentRound >= 9)
      ) {
        roundMilestonePending = true;
      }
    }
  };

  const isUltReady = (opName: string) =>
    (rt.ultEnergy[opName] ?? 0) >= (rt.ultMax[opName] ?? 100) - 1e-6 &&
    (rt.ultCdReadyAt[opName] ?? 0) <= rt.t;

  // Marginal-gain check before prematurely firing a stack-consuming / conduct-overlapping Combo Skill
  const shouldHoldComboForMarginalGain = (opName: string): boolean => {
    // 1) 别礼 噬冬: 3层寒冷 = 85能+12%寒脆+650%祀墨龙; 4层寒冷 = 100能+16%寒脆+750%祀墨龙!
    //    若下一拍就能低成本补上第4层寒冷(武器已有低温灌注 / 汤汤图形待下落 / 技力>=100且有挂冰战技可用)，暂缓1拍攒满4层冰再斩!
    if (
      opName === "别礼" &&
      !burstCycleArmed &&
      rt.inflictElem === "Cryst" &&
      rt.inflictStacks === 3
    ) {
      if (rt.lastriteInfusionUntil > rt.t) return true;
      if (micro.tangPlungeDetonate && rt.tangGraphicUntil > rt.t) return true;
      if (rt.sp >= 85) {
        const canTangCast = hasTang;
        const canLastRiteInfuse = rt.lastriteInfusionUntil <= rt.t;
        const canJsspsiCast =
          hasJsspsi &&
          jsspsiBattleElem === "Cryst" &&
          rt.jsspsiInkUntil <= rt.t;
        const canOtherCrystCast = activeSquad.some(
          (s) =>
            !["别礼", "汤汤", "祀"].includes(s.operatorName) &&
            COMBAT_CATALOG.operators[s.operatorName]?.skills.battle.tags.includes(
              "crystinflict"
            )
        );
        if (
          canTangCast ||
          canLastRiteInfuse ||
          canJsspsiCast ||
          canOtherCrystCast
        ) {
          return true;
        }
      }
    }

    return false;
  };

  while (rt.t < maxTimeLimit && planned.length < 80) {
    if (singleCycleAuto && completedBursts >= 1 && !burstCycleArmed) {
      break;
    }
    const driver = getCurrentDriver();

    // 0a. Micro-Tech Priority #1: 汤汤 古老图形已展开 -> 实战主控立刻穿插下落攻击提前引爆 700% 巨浪 + 水龙卷 + 1层寒冷附着!
    // (爆发轴若意诀大招/连携已就绪且古老图形剩余时间充裕，先放意诀大招/连携叠冰，再下落爆浪凑齐高层满冰!)
    const holdPlungeForJueCryoStack =
      burstCycleArmed &&
      contract === "cryst_stack" &&
      hasJue &&
      isJueWill &&
      rt.tangGraphicUntil > rt.t + 1.45 &&
      (isUltReady("诀") || Boolean(checkComboTriggerReady(rt, "诀", panels)));
    if (
      micro.tangPlungeDetonate &&
      rt.tangGraphicUntil > rt.t &&
      !holdPlungeForJueCryoStack
    ) {
      pushAndExec(
        driver,
        "plunging_attack",
        burstCycleArmed ? "burst" : "charge"
      );
      continue;
    }

    // 0b. Micro-Tech Priority #2: 诀 破晦阵已触发满 2 次集束打击 -> 立刻零耗能施放二段「破晦诀明」!
    if (hasJue && micro.juePrisonPullAndDetonate && rt.jueP2Ready) {
      pushAndExec("诀", "ultimate_p2", "burst");
      continue;
    }

    // 0c. Micro-Tech Priority #3: 卡缪 终结技派生 0 技力「追猎」就绪 -> 立刻施放白嫖 500% 连携伤 + 40 技力!
    if (
      hasCamille &&
      micro.earlyBombAndDerivedTech &&
      rt.camilleHuntReadyUntil > rt.t
    ) {
      pushAndExec(
        "卡缪",
        "battle_skill",
        burstCycleArmed ? "burst" : "charge"
      );
      continue;
    }

    // 0d. Micro-Tech Priority #4: 祀 河山共影后穿插 15 技力「起墨」拉出墨魂!
    if (
      hasJsspsi &&
      micro.jsspsiInkSoulDetonate &&
      rt.jsspsiStage === "qimo" &&
      rt.jsspsiInkUntil > rt.t &&
      rt.sp >= 15
    ) {
      pushAndExec(
        "祀",
        "battle_skill",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }

    // (Stagger Finishers `处决` are intentionally NOT scheduled into planned rotations because enemy stagger bars and break phases vary drastically per monster/boss)

    // 2. Immediately chain triggered off-cooldown Combo Skills (honoring marginal-gain stack holding)!
    const readyCombos = activeSquad
      .filter(
        (slot) =>
          checkComboTriggerReady(rt, slot.operatorName, panels) &&
          !shouldHoldComboForMarginalGain(slot.operatorName)
      )
      .sort(
        (a, b) =>
          comboOrderPriority(b.operatorName, panels) -
          comboOrderPriority(a.operatorName, panels)
      );
    if (readyCombos.length > 0) {
      const ph: RotationPhase = burstCycleArmed ? "setup" : "charge";
      pushAndExec(readyCombos[0].operatorName, "combo_skill", ph);
      continue;
    }

    // Check Core Carry Ultimate Readiness BEFORE opening a new Charge Round so a completed round transitions cleanly into Burst Axis!
    const carryReadyNow = isUltReady(primaryCarry.operatorName);
    const nextCompletedRounds =
      completedChargeRounds + (roundMilestonePending ? 1 : 0);
    const roundsSatisfiedNow =
      targetChargeRounds <= 0 || nextCompletedRounds >= targetChargeRounds;
    const zhuangSwordsSatisfiedNow =
      !(
        contract === "pulse_conduct" &&
        primaryCarry.operatorName === "庄方宜" &&
        (hasPerlica || hasArclight) &&
        targetChargeRounds === 0
      ) ||
      rt.zhuangSwords >= 9 ||
      rt.t >= 38;

    const crystRoundClean =
      contract !== "cryst_stack" ||
      roundMilestonePending ||
      rt.inflictElem !== "Cryst" ||
      rt.t >= 48;

    if (
      carryReadyNow &&
      roundsSatisfiedNow &&
      zhuangSwordsSatisfiedNow &&
      crystRoundClean &&
      !burstCycleArmed
    ) {
      // In cryst_stack with Tangtang, opening 爆发轴 with 汤汤战技(+1冰)+汤汤连携(涡流) naturally tops off allies already >=82% Ult!
      const crystBurstSetupWillTopOff =
        contract === "cryst_stack" &&
        hasTang &&
        activeSquad.every((s) => {
          if (
            s.operatorName === primaryCarry.operatorName ||
            s.ultRule !== "align_burst"
          ) {
            return true;
          }
          const pct =
            (rt.ultEnergy[s.operatorName] ?? 0) /
            (rt.ultMax[s.operatorName] ?? 100);
          return pct >= 0.82;
        });
      const nearlyReadyPartner = crystBurstSetupWillTopOff
        ? undefined
        : activeSquad.find((s) => {
            if (s.operatorName === primaryCarry.operatorName) return false;
            if (s.ultRule !== "align_burst") return false;
            const pct =
              (rt.ultEnergy[s.operatorName] ?? 0) /
              (rt.ultMax[s.operatorName] ?? 100);
            return pct >= 0.78 && pct < 1.0;
          });
      if (nearlyReadyPartner && alignWaitSince == null) {
        alignWaitSince = rt.t;
      }
      const shouldWaitBriefly =
        nearlyReadyPartner &&
        alignWaitSince != null &&
        rt.t - alignWaitSince < 3.6;

      if (!shouldWaitBriefly) {
        // In cryst_stack, finish any pre-Burst SP/vortex-CD recovery via 走位回技 at the tail of the final Charge Round so 爆发轴 starts cleanly at 汤汤战技(+1冰) with zero waiting or filler Heavy Strikes!
        if (
          contract === "cryst_stack" &&
          hasTang &&
          !rt.inflictElem &&
          rt.t + 6 < maxTimeLimit
        ) {
          const spWait = Math.max(
            0,
            (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC
          );
          const rawTangRem =
            rt.tangVortex === 0
              ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 1.05)
              : 0;
          const tangCdWait = rawTangRem <= 3.5 ? rawTangRem : 0;
          const preBurstWait = Math.max(spWait, tangCdWait);
          if (preBurstWait > 0.2) {
            pushAndExec(driver, "wait_sp", "ready", preBurstWait + 0.05);
            continue;
          }
        }

        roundMilestonePending = false;
        if (
          planned.length > 0 &&
          planned[planned.length - 1].phase === "charge"
        ) {
          planned[planned.length - 1].phase = "ready";
        }
        burstCycleArmed = true;
        primaryUltFiredInBurst = false;
        jsspsiInkSetupInBurst = false;
      }
    }

    // Finalize Charge Round boundary once all follow-up combos of that round's milestone have settled:
    // In cryst_stack, NEVER stand idle waiting for 祀's 20s 笔意 to expire — immediately cycle 别礼 + 汤汤 inside that active 20s 笔意 true-damage recording window!
    if (!burstCycleArmed && roundMilestonePending && !carryReadyNow) {
      if (contract === "cryst_stack") {
        const lastriteCdRem = hasLastRite
          ? Math.max(0, (rt.comboReadyAt["别礼"] ?? 0) - rt.t - 2.5)
          : 0;
        const tangCdRem = hasTang
          ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 2.5)
          : 0;
        const targetNextRoundSp =
          hasJsspsi &&
          jsspsiBattleElem === "Cryst" &&
          rt.jsspsiInkUntil <= rt.t + 1.5
            ? 175
            : 100;
        const spRem = Math.max(
          0,
          (targetNextRoundSp - rt.sp) / SP_NATURAL_REGEN_PER_SEC
        );
        const waitNextRound = Math.max(lastriteCdRem, tangCdRem, spRem);
        if (waitNextRound > 0.25 && rt.t + waitNextRound < maxTimeLimit - 4) {
          pushAndExec(driver, "wait_sp", "charge", waitNextRound + 0.12);
          continue;
        }
      }

      roundMilestonePending = false;
      completedChargeRounds += 1;
      currentChargeRound += 1;
      stepsInCurrentRound = 0;
      roundStartTime = rt.t;
    }

    // 2b. Micro-Tech: 小刻 顺路零帧拾取掉落武器/蜜饼点心!
    if (
      hasSweetpie &&
      micro.sweetpieFieldPickup &&
      (rt.sweetpieFoodOnField > 0 ||
        (rt.sweetpieWeaponsOnField >= 2 && rt.sweetpieHotNature < 3) ||
        (rt.sweetpieWeaponsHeld === 0 && rt.sweetpieWeaponsOnField > 0))
    ) {
      pushAndExec(
        "小刻",
        "field_pickup",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }

    // 2c. Micro-Tech: 诀 阵诀 智 囹圄已挂上且技力>=100 -> 立刻施放战技「摧玉网格」提前引爆囹圄 (+620%爆炸激光+返30技力)!
    if (
      hasJue &&
      !isJueWill &&
      micro.juePrisonPullAndDetonate &&
      rt.juePrisonUntil > rt.t + 0.3 &&
      rt.sp >= 100
    ) {
      pushAndExec(
        "诀",
        "battle_skill",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }

    // 2d. Tactical Heavy-Strike Weaves (before spending another 100 SP!):
    // - 别礼 低温灌注已挂在主控武器上 -> 立刻由实战主控打出重击触发别礼幻影追击(+1层寒)并回技力!
    if (rt.lastriteInfusionUntil > rt.t) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }
    // - 伊冯 科技连击已就绪 或 敌方已冻结且伊冯连携已转好 -> 立刻打出重击触发伊冯速冻仔(+20能量)!
    if (
      hasYvonne &&
      (rt.yvonneInstantHeavy ||
        (rt.frozenUntil > rt.t && (rt.comboReadyAt["伊冯"] ?? 0) <= rt.t))
    ) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }
    // - 莱万汀 场上已有 >=2 层灼热附着(或已3层熔火且场上>=1层灼热附着)且熔火未满4 -> 立刻主控重击触发「灼心」吸火叠熔火 (同时触发祀墨龙 & 卡缪回20技力)!
    if (
      contract === "fire_molten" &&
      hasLaevat &&
      rt.inflictElem === "Fire" &&
      (rt.inflictStacks >= 2 ||
        (rt.laevatMolten === 3 && rt.inflictStacks >= 1)) &&
      rt.laevatMolten < 4
    ) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }
    // - 庄方宜: 场上已有电磁附着且一息万变已冷却完毕，或敌方尚无导电而佩丽卡闪链已冷却完毕 -> 立刻主控重击触发连携导电!
    if (
      contract === "pulse_conduct" &&
      hasZhuang &&
      rt.conductUntil <= rt.t &&
      ((rt.inflictElem === "Pulse" &&
        rt.inflictStacks >= 1 &&
        (rt.comboReadyAt["庄方宜"] ?? 0) <= rt.t) ||
        (hasPerlica &&
          (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t &&
          (rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 1.5))
    ) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }
    // - 庄方宜 >=6柄剑且敌方已有导电 Lv.1 (例如弧光大招刚挂导电)，佩丽卡闪链已就绪 -> 补1次重击叠到导电 Lv.2 实现 6+3=9满剑!
    if (
      contract === "pulse_conduct" &&
      hasZhuang &&
      hasPerlica &&
      !burstCycleArmed &&
      rt.zhuangSwords >= 6 &&
      rt.zhuangSwords < 9 &&
      rt.conductUntil > rt.t &&
      rt.conductLevel === 1 &&
      (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t
    ) {
      pushAndExec(driver, "attack_chain", "charge");
      continue;
    }

    // - 赛希 支援晶体已环绕主控 -> 打出重击消耗晶体叠法术增幅并触发赛希压力测试连携!
    if (rt.xaihiCrystalCharges > 0) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }
    // - 黎风 物理脆弱/碎甲已生效且黎风连携已冷却完毕 -> 打出重击触发黎风连携!
    if (
      contract === "physical_break" &&
      activeSquad.some((s) => s.operatorName === "黎风") &&
      (rt.comboReadyAt["黎风"] ?? 0) <= rt.t &&
      (rt.fractureUntil > rt.t ||
        activeEffects(rt.enemyVulnDebuffs, rt.t).some(
          (b) => b.element === "Physical" || b.element === "All"
        ))
    ) {
      pushAndExec(
        driver,
        "attack_chain",
        burstCycleArmed ? "setup" : "charge"
      );
      continue;
    }

    // 2e. Micro-Tech: 梨诺 穿插开关战技「恰好充满」精准补能 (仅在用户主动开启该进阶开关且接近满能时触发)
    if (
      hasLiino &&
      micro.liinoToggleCharge &&
      !burstCycleArmed &&
      rt.sp >= 25 &&
      rt.liinoToggleCdUntil <= rt.t &&
      rt.t > 4.0
    ) {
      const mainCap = rt.ultMax[primaryCarry.operatorName] ?? 100;
      const mainCur = rt.ultEnergy[primaryCarry.operatorName] ?? 0;
      const mainPanel = panels[primaryCarry.operatorName];
      const oneToggleGain = 1.625 * (mainPanel?.ultChargeEff ?? 1);
      if (
        mainCur < mainCap &&
        mainCap - mainCur <= oneToggleGain * 2.5 &&
        primaryCarry.operatorName !== "别礼"
      ) {
        pushAndExec("梨诺", "liino_toggle", "ready");
        continue;
      }
    }

    // (Burst readiness already evaluated right after combo settlement above)

    // 4. Burst Axis (`3 爆发铺垫` -> `4 爆发倾泻`)
    if (burstCycleArmed) {
      // 4a. Ensure 祀 笔意 (13% true-dmg recording!) is active BEFORE dumping Ultimates — NEVER overwrite an active 笔意 pool and NEVER re-open after primary Ult!
      if (
        hasJsspsi &&
        !primaryUltFiredInBurst &&
        !jsspsiInkSetupInBurst &&
        rt.jsspsiInkUntil <= rt.t &&
        rt.sp >= 100 &&
        (contract !== "fire_molten" || jsspsiBattleElem === "Fire") &&
        (contract !== "cryst_stack" || jsspsiBattleElem === "Cryst")
      ) {
        jsspsiInkSetupInBurst = true;
        pushAndExec("祀", "battle_skill", "setup");
        continue;
      }

      // 4a2. 祀别汤诀 / 冰队爆发轴起手垫冰与尾能补齐: 若刚打完第3轮噬冬场上无冰，先由汤汤踏潮(+1冰+全队回能补满祀/汤大招)并触发汤汤连携备好涡流，再按满拐顺序倾泻终结技!
      const needBurstUltTopOff = (nm: string) =>
        !isUltReady(nm) && (rt.ultCdReadyAt[nm] ?? 0) <= rt.t;
      if (
        contract === "cryst_stack" &&
        !primaryUltFiredInBurst &&
        hasTang &&
        (!rt.inflictElem ||
          needBurstUltTopOff("汤汤") ||
          (hasJsspsi && needBurstUltTopOff("祀")))
      ) {
        let lastBurstTangBattleIdx = -1;
        for (let i = planned.length - 1; i >= 0; i--) {
          if (planned[i].roundKey !== "burst") break;
          if (
            planned[i].spec.operatorName === "汤汤" &&
            planned[i].spec.kind === "battle_skill"
          ) {
            lastBurstTangBattleIdx = i;
            break;
          }
        }
        if (lastBurstTangBattleIdx < 0) {
          const spWait = Math.max(
            0,
            (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC
          );
          const rawTangRem =
            rt.tangVortex === 0
              ? Math.max(0, (rt.comboReadyAt["汤汤"] ?? 0) - rt.t - 1.05)
              : 0;
          const tangComboWait = rawTangRem <= 3.5 ? rawTangRem : 0;
          const needWait = Math.max(spWait, tangComboWait);
          if (needWait > 0.15) {
            pushAndExec(driver, "wait_sp", "setup", needWait + 0.05);
            continue;
          }
          pushAndExec("汤汤", "battle_skill", "setup");
          continue;
        }
      }

      // 4b. Fire Support / Buffer Ultimates in optimal multiplier & duration order:
      // In cryst_stack: 祀(12s寒增幅+刷新01连携CD) -> 汤汤(古老图形) -> 诀(10s寒脆+长息16%+复制1冰) -> 主控下落爆浪(+1冰+法脆) -> 噬冬+墨龙 -> 别礼大招!
      if (
        contract === "cryst_stack" &&
        hasJsspsi &&
        supportLoadouts.some((s) => s.operatorName === "祀") &&
        isUltReady("祀")
      ) {
        pushAndExec("祀", "ultimate_skill", "setup");
        continue;
      }
      if (
        contract === "cryst_stack" &&
        hasTang &&
        primaryCarry.operatorName !== "汤汤" &&
        isUltReady("汤汤")
      ) {
        pushAndExec("汤汤", "ultimate_skill", "setup");
        continue;
      }

      const orderedSupports = [...supportLoadouts].sort((a, b) => {
        const prio = (nm: string) =>
          nm === "祀"
            ? 98
            : nm === "诀"
              ? 96
              : nm === "洁尔佩塔" || nm === "赛希" || nm === "梨诺"
                ? 90
                : 85;
        return prio(b.operatorName) - prio(a.operatorName);
      });
      const readySupportUlt = orderedSupports.find((s) =>
        isUltReady(s.operatorName)
      );
      if (readySupportUlt) {
        pushAndExec(
          readySupportUlt.operatorName,
          "ultimate_skill",
          "setup"
        );
        continue;
      }

      // 4c. If 汤汤 is sub_dps/support and Ult is ready BEFORE 别礼/伊冯 Ult, fire 汤汤 古老图形 -> 主控下落爆浪(+1层寒+水龙卷法脆) as burst setup!
      if (
        hasTang &&
        primaryCarry.operatorName !== "汤汤" &&
        isUltReady("汤汤")
      ) {
        pushAndExec("汤汤", "ultimate_skill", "setup");
        continue;
      }

      // 4d. Pre-burst Battle Skill setups:
      // - 伊冯: ensure target is Frozen right before 冷冻射手 (+600% shatter slash)!
      if (
        primaryCarry.operatorName === "伊冯" &&
        isUltReady("伊冯") &&
        rt.frozenUntil <= rt.t &&
        (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
        rt.inflictStacks >= 1 &&
        rt.sp >= 100
      ) {
        pushAndExec("伊冯", "battle_skill", "setup");
        continue;
      }
      // - 别礼: if 低温症寒脆 is missing and Cryo is at 2 stacks, top off 1 Cryo stack to trigger 噬冬 (+12~16%寒脆) right before 临终别礼!
      if (
        primaryCarry.operatorName === "别礼" &&
        isUltReady("别礼") &&
        rt.inflictElem === "Cryst" &&
        rt.inflictStacks === 2 &&
        (rt.comboReadyAt["别礼"] ?? 0) <= rt.t &&
        rt.sp >= 100 &&
        hasTang
      ) {
        pushAndExec("汤汤", "battle_skill", "setup");
        continue;
      }
      if (hasSweetpie && rt.sweetpieHotNature >= 3 && rt.sp >= 100) {
        pushAndExec("小刻", "battle_skill", "setup");
        continue;
      }
      if (
        hasBounda &&
        micro.earlyBombAndDerivedTech &&
        rt.boundaBombUntil <= rt.t &&
        isUltReady("萤石") &&
        rt.sp >= 100
      ) {
        pushAndExec("萤石", "battle_skill", "setup");
        continue;
      }
      if (
        activeSquad.some((s) => s.operatorName === "艾尔黛拉") &&
        rt.corruptUntil > rt.t &&
        rt.sp >= 100 &&
        !activeEffects(rt.enemyVulnDebuffs, rt.t).some((b) =>
          b.id.includes("ardelia")
        )
      ) {
        pushAndExec("艾尔黛拉", "battle_skill", "setup");
        continue;
      }

      // 4e. Fire Sub-DPS Ultimates then Primary Carry Ultimate!
      const readyDpsUlt = [
        ...dpsLoadouts.filter(
          (s) => s.operatorName !== primaryCarry.operatorName
        ),
        primaryCarry,
      ].find((s) => isUltReady(s.operatorName));
      if (readyDpsUlt) {
        if (readyDpsUlt.operatorName === primaryCarry.operatorName) {
          primaryUltFiredInBurst = true;
        }
        pushAndExec(readyDpsUlt.operatorName, "ultimate_skill", "burst");
        continue;
      }

      // 4f. Post-Ult Follow-Ups inside Burst Window:
      // - 庄方宜 天理合真: fire 0-SP free 3-sword 天理惊霆诀 + 1 enhanced volley!
      if (
        hasZhuang &&
        rt.zhuangUltUntil > rt.t &&
        (rt.zhuangFreeBattleReady || rt.sp >= 100)
      ) {
        const zhuangBurstCasts = planned.filter(
          (p) =>
            p.phase === "burst" &&
            p.spec.operatorName === "庄方宜" &&
            p.spec.kind === "battle_skill"
        ).length;
        if (rt.zhuangFreeBattleReady || zhuangBurstCasts < 2) {
          pushAndExec("庄方宜", "battle_skill", "burst");
          continue;
        }
      }
      // - 莱万汀 黄昏: weave enhanced魔剑普攻(+火附着/吸火) & 强化焚灭 (up to 4 follow-up steps)!
      if (hasLaevat && rt.laevatUltUntil > rt.t) {
        const laevatBurstSteps = planned.filter(
          (p) => p.phase === "burst" && p.spec.operatorName === "莱万汀"
        ).length;
        if (laevatBurstSteps < 5) {
          if (rt.sp >= 100 && (rt.laevatMolten >= 4 || laevatBurstSteps >= 4)) {
            pushAndExec("莱万汀", "battle_skill", "burst");
          } else {
            pushAndExec("莱万汀", "attack_chain", "burst");
          }
          continue;
        }
      }
      // - 提弗洛斯 冰山呼告后获2枚猎矢 -> 倾泻一轮强化 风矢穿林!
      if (
        primaryCarry.operatorName === "提弗洛斯" &&
        primaryUltFiredInBurst &&
        rt.typhoeaArrows >= 2 &&
        rt.sp >= 100
      ) {
        const typhoeaBurstCasts = planned.filter(
          (p) =>
            p.phase === "burst" &&
            p.spec.operatorName === "提弗洛斯" &&
            p.spec.kind === "battle_skill"
        ).length;
        if (typhoeaBurstCasts < 2) {
          pushAndExec("提弗洛斯", "battle_skill", "burst");
          continue;
        }
      }
      // - 诀 破晦阵: drive 2 Heavy Strikes to trigger 2×360% 集束打击 and unlock 二段「破晦诀明」!
      if (
        hasJue &&
        micro.juePrisonPullAndDetonate &&
        rt.jueArrayUntil > rt.t &&
        rt.jueClusterHits < 2
      ) {
        pushAndExec(driver, "attack_chain", "burst");
        continue;
      }

      // 4g. Micro-Tech Burst Finale Cleanup:
      // - 祀 收笔 (0技力提前引爆整轮爆发记录的 13% 固定真伤池)!
      if (
        hasJsspsi &&
        micro.jsspsiInkSoulDetonate &&
        rt.jsspsiSoulActive &&
        rt.jsspsiInkRecordedPool > 0
      ) {
        pushAndExec("祀", "stance_cancel", "burst");
        continue;
      }
      // - 梨诺 姿态中止提前关闭高歌姿态并重开演唱姿态，解锁下一轮大招充能!
      if (
        hasLiino &&
        micro.liinoToggleCharge &&
        rt.liinoHighSongUntil > rt.t + 2.5 &&
        rt.sp >= 25
      ) {
        pushAndExec("梨诺", "liino_toggle", "burst");
        continue;
      }

      burstCycleArmed = false;
      primaryUltFiredInBurst = false;
      jsspsiInkSetupInBurst = false;
      alignWaitSince = null;
      completedBursts += 1;
      if (singleCycleAuto) {
        break;
      }
    }

    // 5. ASAP Ultimates (for battery operators explicitly configured with ultRule === "asap")
    const asapUlt = activeSquad.find(
      (s) => s.ultRule === "asap" && isUltReady(s.operatorName)
    );
    if (asapUlt) {
      pushAndExec(asapUlt.operatorName, "ultimate_skill", "charge");
      continue;
    }

    // 6. Charge Axis (`1 蓄能循环`) — Reaction-Contract-Driven Skill Selection:
    // 6a. 梨诺 25技力开启演唱姿态 & 充能期富余技力穿插开关刷充能
    if (
      hasLiino &&
      rt.liinoSingingUntil <= rt.t &&
      rt.liinoHighSongUntil <= rt.t &&
      rt.sp >= 25
    ) {
      pushAndExec("梨诺", "battle_skill", "charge");
      continue;
    }
    if (
      hasLiino &&
      micro.liinoToggleCharge &&
      rt.liinoToggleCdUntil <= rt.t &&
      rt.sp >= 175 &&
      !hasLastRite
    ) {
      pushAndExec("梨诺", "liino_toggle", "charge");
      continue;
    }

    // 6b. Evaluate Battle Skill candidates strictly honoring the Squad's Reaction Contract (zero off-element stack pollution!)
    const mifuReady50 =
      activeSquad.some((s) => s.operatorName === "弭弗") &&
      rt.mifuStage > 1 &&
      rt.sp >= 50;

    if (rt.sp >= 100 || mifuReady50) {
      let chosenBattleOp: string | null = null;
      let bestScore = -1;

      for (const slot of activeSquad) {
        const nm = slot.operatorName;
        if (nm === "梨诺") continue;
        const neededSp = nm === "弭弗" && rt.mifuStage > 1 ? 50 : 100;
        if (rt.sp < neededSp) continue;

        const opMeta = COMBAT_CATALOG.operators[nm];
        if (!opMeta) continue;

        // STRICT ANTI-POLLUTION RULES:
        // 1) 阵诀 意 (意诀辅助): 在非自然队中绝不主动耗 100 技力放自然战技冲掉冰/火/电叠层；但在纯自然队缺自然附着时主动起手挂自然附着串联全队连携!
        if (nm === "诀" && isJueWill) {
          if (contract !== "natural_burst" && contract !== "general") {
            continue;
          }
          const needNatureKickstart =
            contract === "natural_burst" && !rt.inflictElem;
          if (!needNatureKickstart && slot.battleRule === "conserve" && rt.sp < 260) {
            continue;
          }
        } else if (slot.battleRule === "conserve" && rt.sp < 240) {
          continue;
        }

        // 2) 祀: 实机河山共影施放后 20s 笔意存续期内战技键锁定为「起墨 / 收笔」，严禁在笔意未结算前重复施放河山共影!
        const curRoundKey = `charge-${currentChargeRound}`;
        if (nm === "祀" && rt.jsspsiInkUntil > rt.t) {
          continue;
        }
        //    若在纯别礼冰队但 01号位误放了火干员导致祀挂火，或纯莱万汀火队 01号位非火导致祀挂冰，压低祀战技优先级避免冲掉主C叠层
        if (
          nm === "祀" &&
          ((contract === "cryst_stack" && jsspsiBattleElem !== "Cryst") ||
            (contract === "fire_molten" &&
              jsspsiBattleElem !== "Fire" &&
              rt.inflictElem === "Fire"))
        ) {
          continue;
        }

        // 3) 别礼冰队严禁异色战技冲掉正在累积的寒冷附着!
        if (contract === "cryst_stack" && rt.inflictElem === "Cryst") {
          const appliesNonCryst =
            nm === "祀"
              ? jsspsiBattleElem !== "Cryst"
              : opMeta.skills.battle.tags.includes("fireinflict") ||
                opMeta.skills.battle.tags.includes("pulseinflict") ||
                opMeta.skills.battle.tags.includes("naturalinflict") ||
                nm === "诀";
          if (appliesNonCryst) continue;
        }

        // 4) 伊冯冻结期严禁物理破防战技提前「碎冰」抢走速冻仔重击!
        if (
          contract === "cryst_freeze" &&
          rt.frozenUntil > rt.t &&
          (opMeta.skills.battle.tags.includes("noguard") ||
            opMeta.skills.battle.tags.includes("crush") ||
            opMeta.skills.battle.tags.includes("fracture"))
        ) {
          continue;
        }

        // 5) 攒满层规则 (小刻3把武器 / 莱万汀4层熔火)
        if (
          nm === "小刻" &&
          slot.battleRule === "max_stack" &&
          rt.sweetpieHotNature + rt.sweetpieWeaponsOnField < 3
        ) {
          continue;
        }
        if (
          nm === "莱万汀" &&
          slot.battleRule === "max_stack" &&
          rt.laevatMolten < 4 &&
          rt.sp < 255
        ) {
          continue;
        }
        // 狼卫作为辅助/在熔火火队中严禁在燃烧或导电期间施放战技吃掉异常状态!
        if (
          nm === "狼卫" &&
          (contract === "fire_molten" ||
            slot.role === "support" ||
            slot.role === "battery") &&
          (rt.burningUntil > rt.t || rt.conductUntil > rt.t)
        ) {
          continue;
        }

        let score = -1;

        // === Contract-Specific Tactical Priorities ===
        if (contract === "cryst_stack") {
          // 祀别汤诀 / 别礼冰队黄金循环: 祀挂笔意+1寒(意诀复制→2寒,汤汤涡流) -> 别礼塞什卡灌注(返30技)+重击幻影(→3寒) -> 汤汤踏潮卷涡流返技力挂法脆(→4层满冰!) -> 别礼噬冬(+100能+16%寒脆) -> 祀750%墨龙!
          const hasTangVuln = activeEffects(rt.enemyVulnDebuffs, rt.t).some(
            (b) => b.id === "vuln:tangtang"
          );
          const lastriteBattleInRound = planned.filter(
            (p) =>
              p.roundKey === curRoundKey &&
              p.spec.operatorName === "别礼" &&
              p.spec.kind === "battle_skill"
          ).length;
          if (
            nm === "汤汤" &&
            rt.inflictElem === "Cryst" &&
            rt.inflictStacks === 3
          ) {
            score = 98; // 3层寒时最高优先补齐第 4 层寒冷附着触发满层噬冬!
          } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t) {
            score = 97;
          } else if (
            nm === "别礼" &&
            rt.lastriteInfusionUntil <= rt.t &&
            (lastriteBattleInRound === 0 ||
              (rt.inflictElem === "Cryst" &&
                rt.inflictStacks === 2 &&
                rt.tangVortex === 0 &&
                rt.jsspsiInkUntil > rt.t + 1.5)) &&
            (!rt.inflictElem ||
              (rt.inflictElem === "Cryst" && rt.inflictStacks <= 2)) &&
            (rt.ultEnergy["别礼"] ?? 0) < (rt.ultMax["别礼"] ?? 240)
          ) {
            score = 95; // 每轮首开塞什卡(返30技力)+重击幻影(+19技力+1寒)；若祀笔意仍在持续且2层寒无涡流，低技力补第2次塞什卡叠上3层寒并自充16能量!
          } else if (
            nm === "汤汤" &&
            (rt.tangVortex >= 1 ||
              !rt.inflictElem ||
              (rt.inflictElem === "Cryst" && rt.inflictStacks < 4) ||
              !hasTangVuln)
          ) {
            score = 94;
          } else if (
            nm === "赛希" &&
            rt.xaihiCrystalCharges === 0 &&
            !activeEffects(rt.teamAmpBuffs, rt.t).some(
              (b) => b.id === "amp:seraph_spell"
            )
          ) {
            score = 88;
          } else if (
            nm === "别礼" &&
            rt.lastriteInfusionUntil <= rt.t &&
            (!hasTang || rt.sp >= 190) &&
            ((rt.ultEnergy["别礼"] ?? 0) < (rt.ultMax["别礼"] ?? 240) ||
              (rt.inflictElem === "Cryst" && rt.inflictStacks < 4))
          ) {
            score = 84;
          }
        } else if (contract === "cryst_freeze") {
          // 伊冯冰队: 先叠 >=2~3层寒冷 -> 伊冯冰冰弹消层强制冻结(+70~100能+科技连击重击→速冻仔)!
          if (
            nm === "伊冯" &&
            (rt.inflictElem === "Cryst" || rt.inflictElem === "Natural") &&
            rt.inflictStacks >= 2
          ) {
            score = 96;
          } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t + 2.5) {
            score = 92;
          } else if (
            nm === "赛希" &&
            rt.xaihiCrystalCharges === 0 &&
            !activeEffects(rt.teamAmpBuffs, rt.t).some(
              (b) => b.id === "amp:seraph_spell"
            )
          ) {
            score = 90;
          } else if (
            nm === "汤汤" &&
            (rt.tangVortex >= 1 ||
              !rt.inflictElem ||
              (rt.inflictElem === "Cryst" && rt.inflictStacks < 3))
          ) {
            score = 89;
          } else if (nm === "阿列什" && rt.inflictElem === "Cryst" && !hasYvonne) {
            score = 84;
          } else if (
            nm === "伊冯" &&
            rt.inflictElem === "Cryst" &&
            rt.inflictStacks >= 1 &&
            rt.sp >= 180
          ) {
            score = 83;
          } else if (nm === "伊冯" && !rt.inflictElem && rt.sp >= 210) {
            score = 75;
          }
        } else if (contract === "fire_molten") {
          // 莱万汀火队: 满4熔火立即焚灭(+100能+强制燃烧→沸腾+25能); 否则由祀(01火)/卡缪/狼卫挂火(→意诀复制2火/狼卫0技力连携补2火→主控重击灼心吸火)!
          if (nm === "莱万汀" && rt.laevatMolten >= 4) score = 98;
          else if (
            nm === "小刻" &&
            rt.sweetpieHotNature + rt.sweetpieWeaponsOnField >= 3
          ) {
            score = 95;
          } else if (
            nm === "祀" &&
            jsspsiBattleElem === "Fire" &&
            rt.jsspsiInkUntil <= rt.t + 2.5
          ) {
            score = 93;
          } else if (
            nm === "卡缪" &&
            (!rt.inflictElem ||
              !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
                (b) => b.id === "vuln:camille_fire"
              ))
          ) {
            score = 90;
          } else if (
            nm === "狼卫" &&
            rt.burningUntil <= rt.t &&
            rt.conductUntil <= rt.t &&
            (!rt.inflictElem ||
              (rt.inflictElem === "Fire" &&
                rt.inflictStacks < 2 &&
                rt.sp >= 190 &&
                slot.battleRule !== "conserve"))
          ) {
            score = !rt.inflictElem
              ? slot.battleRule === "conserve" && hasCamille
                ? 78
                : 89
              : 84;
          } else if (nm === "卡缪" && rt.inflictElem === "Fire" && rt.inflictStacks < 2) {
            score = 86;
          } else if (
            nm === "艾尔黛拉" &&
            rt.corruptUntil > rt.t &&
            !activeEffects(rt.enemyVulnDebuffs, rt.t).some((b) =>
              b.id.includes("ardelia")
            )
          ) {
            score = 88;
          } else if (
            nm === "莱万汀" &&
            rt.laevatMolten === 3 &&
            !rt.inflictElem &&
            rt.sp >= 255
          ) {
            score = 85; // 技力即将溢出且场上无火时才用焚灭补第4层熔火
          }
        } else if (contract === "pulse_conduct") {
          // 庄方宜电队: 导电一律留给庄方宜惊霆诀叠青霆剑 (第1轮 4柄剑 + 第2轮 2+3=5柄剑 → 4+5=9柄满剑，绝不让弧光战技抢吃导电!)
          const zhuangPot =
            activeSquad.find((s) => s.operatorName === "庄方宜")?.potential ?? 0;
          if (
            nm === "庄方宜" &&
            rt.conductUntil > rt.t &&
            (rt.zhuangSwords < 9 ||
              (rt.ultEnergy["庄方宜"] ?? 0) < (rt.ultMax["庄方宜"] ?? 240))
          ) {
            // 若已达 >=6柄剑且当前仅导电 Lv.1 而佩丽卡闪链已冷却好，先让主控重击触发闪链升至导电 Lv.2 一次拿满 +3剑!
            const waitPerlicaLv2 =
              hasPerlica &&
              rt.zhuangSwords >= 6 &&
              rt.zhuangSwords < 9 &&
              rt.conductLevel === 1 &&
              (rt.comboReadyAt["佩丽卡"] ?? 0) <= rt.t + 0.5;
            score = waitPerlicaLv2 ? -1 : 96;
          } else if (
            nm === "庄方宜" &&
            zhuangPot === 0 &&
            rt.zhuangSwords === 0 &&
            rt.conductUntil <= rt.t &&
            !rt.inflictElem
          ) {
            // 0潜庄方宜起手无导电先立 1柄剑，配合首轮庄佩双连携导电Lv.2(+3剑)凑齐第1轮 4柄剑 (1+3=4; 1潜及以上首战技自带+1剑无需此步)!
            score = 94;
          } else if (
            nm === "庄方宜" &&
            rt.conductUntil <= rt.t &&
            rt.zhuangSwords >= 3 &&
            rt.zhuangSwords < 9
          ) {
            // >=3柄剑且无导电时放惊霆诀产剑数为 0，留技力给佩丽卡挂电与后续导电惊霆诀!
            continue;
          } else if (
            nm === "弧光" &&
            rt.conductUntil > rt.t &&
            (!hasZhuang || (rt.zhuangSwords >= 9 && isUltReady("庄方宜")))
          ) {
            score = 92;
          } else if (nm === "弧光" && hasZhuang && rt.conductUntil <= rt.t) {
            continue;
          } else if (nm === "明河" && rt.mingheEnhanced) {
            score = 91;
          } else if (nm === "艾维文娜" && rt.avywenLances >= 3) {
            score = 89;
          } else if (
            (nm === "佩丽卡" || opMeta.skills.battle.tags.includes("pulseinflict")) &&
            rt.conductUntil <= rt.t &&
            (rt.inflictElem !== "Pulse" ||
              ((rt.comboReadyAt["庄方宜"] ?? 0) > rt.t + 3 && rt.sp >= 160))
          ) {
            score = 90;
          } else if (
            nm === "庄方宜" &&
            rt.zhuangSwords >= 9 &&
            !isUltReady("庄方宜") &&
            rt.sp >= 160
          ) {
            score = 84; // 9柄满剑期若差最后一截能量，放惊霆诀单发直回 54+6.5 终结能量!
          }
        } else if (contract === "physical_break") {
          // 物理破防队: 黎风起手挂物脆+破防(→陈千语连携+管理员挂结晶) -> 叠至3~4破防后骏卫碎甲回35技力(+盈月邀击回23技力) / 管理员构成序列猛击!
          if (nm === "弭弗" && rt.mifuStage > 1) score = 94;
          else if (nm === "米米诺" && rt.miminoUnitUntil <= rt.t) score = 91;
          else if (
            nm === "黎风" &&
            (rt.armorBreakStacks === 0 ||
              !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
                (b) => b.id === "vuln:lifeng"
              ))
          ) {
            score = 92;
          } else if (
            nm === "骏卫" &&
            rt.armorBreakStacks >= 3 &&
            rt.fractureUntil <= rt.t + 2
          ) {
            score = 93;
          } else if (nm === "陈千语" && rt.armorBreakStacks < 3) {
            score = 86;
          } else if (nm === "黎风" && rt.armorBreakStacks < 3) {
            score = 84;
          } else if (
            nm === "管理员" &&
            rt.armorBreakStacks >= 3 &&
            (!isUltReady("管理员") || !rt.endminCrystal)
          ) {
            score = 88;
          } else if (nm === "骏卫" && rt.armorBreakStacks >= 2) {
            score = 82;
          } else if (nm === "洛茜") {
            score = 83;
          }
        }

        // === General / Natural Burst & Fallback Scoring ===
        if (score < 0) {
          if (
            nm === "小刻" &&
            rt.sweetpieHotNature + rt.sweetpieWeaponsOnField >= 3
          ) {
            score = 95;
          } else if (nm === "诀" && !isJueWill && (!rt.inflictElem || rt.juePrisonUntil > rt.t)) {
            score = 91;
          } else if (
            nm === "洁尔佩塔" &&
            (!rt.inflictElem ||
              (contract === "natural_burst" &&
                rt.inflictElem === "Natural" &&
                rt.inflictStacks < 2))
          ) {
            score = 88;
          } else if (
            nm === "提弗洛斯" &&
            (rt.inflictElem === "Natural" || rt.typhoeaArrows > 0)
          ) {
            score = rt.inflictElem === "Natural" ? 90 : 81;
          } else if (
            nm === "萤石" &&
            rt.boundaBombUntil <= rt.t &&
            contract === "natural_burst"
          ) {
            score = 83;
          } else if (nm === "祀" && rt.jsspsiInkUntil <= rt.t + 2.5) {
            score = 86;
          } else if (
            nm === "安塔尔" &&
            !activeEffects(rt.enemyVulnDebuffs, rt.t).some(
              (b) => b.id === "vuln:antal_pf"
            )
          ) {
            score = 84;
          } else if (nm === "诀" && isJueWill && contract === "natural_burst" && !rt.inflictElem) {
            // In a Nature team where nobody else applied Nature Infliction yet (e.g. Typhoea + Sweetpie + Will-Jue + Liino), Will-Jue opens with 1 Nature Infliction to kickstart the chain!
            score = 87;
          } else if (nm === primaryCarry.operatorName) {
            score = 62;
          } else if (slot.role === "sub_dps") {
            score = 54;
          }
        }

        if (score > bestScore) {
          bestScore = score;
          chosenBattleOp = nm;
        }
      }

      if (chosenBattleOp && (bestScore >= 72 || (bestScore >= 50 && rt.sp >= 210))) {
        pushAndExec(chosenBattleOp, "battle_skill", "charge");
        continue;
      }
    }

    // 6c. End-of-horizon cleanup for fixed time window mode
    if (
      hasJsspsi &&
      micro.jsspsiInkSoulDetonate &&
      rt.jsspsiSoulActive &&
      rt.jsspsiInkRecordedPool > 0 &&
      rt.t + 2.6 >= maxTimeLimit
    ) {
      pushAndExec("祀", "stance_cancel", "burst");
      continue;
    }

    // Wait for 汤汤 4th Cryo stack when 3 Cryo stacks are on enemy and SP is at 80..99 (< 2.0s natural regen to 100 SP, avoiding unnecessary stationary Heavy Strike!)
    if (
      contract === "cryst_stack" &&
      !burstCycleArmed &&
      hasLastRite &&
      hasTang &&
      rt.inflictElem === "Cryst" &&
      rt.inflictStacks === 3 &&
      (rt.comboReadyAt["别礼"] ?? 0) <= rt.t &&
      rt.lastriteInfusionUntil <= rt.t &&
      rt.sp >= 80 &&
      rt.sp < 100
    ) {
      pushAndExec(
        driver,
        "wait_sp",
        "charge",
        Math.max(0.4, (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.05)
      );
      continue;
    }

    // 7. Realistic On-Field Pacing (NEVER spam consecutive stationary Heavy Strikes against Bosses!):
    // Tactical Heavy-Strike triggers (低温灌注 / 灼心吸火 / 闪链一息万变导电 / 冻结速冻仔 / 支援晶体 / 破晦阵集束) were already executed in 2d / 4f.
    // When waiting purely for SP (<100) or skill/combo cooldowns, weave at most 1 normal attack combo if SP is very low (<72) and previous step wasn't already a Heavy Strike / 走位; otherwise use 走位回技 (`wait_sp`)!
    const prevPlanned = planned[planned.length - 1];
    const prevWasHeavyOrWait =
      prevPlanned?.spec.kind === "attack_chain" ||
      prevPlanned?.spec.kind === "wait_sp";

    if (
      contract !== "cryst_stack" &&
      !prevWasHeavyOrWait &&
      rt.sp < 72
    ) {
      pushAndExec(driver, "attack_chain", "charge");
      continue;
    }

    const spDeficitWait =
      rt.sp < 100 ? (100 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.08 : 0;
    let cdWait = 0;
    if (rt.sp >= 100) {
      const upcomingCds: number[] = [];
      for (const s of activeSquad) {
        const rem = (rt.comboReadyAt[s.operatorName] ?? 0) - rt.t;
        if (rem > 0.15 && rem <= 9.5) upcomingCds.push(rem);
      }
      if (hasJsspsi && rt.jsspsiInkUntil > rt.t) {
        const inkRem = rt.jsspsiInkUntil - rt.t;
        if (inkRem <= 12) upcomingCds.push(inkRem);
      }
      cdWait =
        upcomingCds.length > 0 ? Math.min(...upcomingCds) + 0.08 : 1.6;
    }
    const waitDur = Math.max(0.5, Math.min(12.0, Math.max(spDeficitWait, cdWait)));
    if (rt.t + 0.6 < maxTimeLimit) {
      pushAndExec(
        driver,
        "wait_sp",
        "charge",
        Math.min(waitDur, Math.max(0.5, maxTimeLimit - rt.t))
      );
    } else {
      break;
    }
  }

  return planned;
}

/* --- Simulate an Arbitrary (Auto or Custom) Timeline in One Start Mode --- */

export function simulateMode(
  state: CombatPlannerState,
  panels: Record<string, OperatorPanelStats>,
  timelineWithPhase: ReadonlyArray<{
    spec: RotationStepSpec;
    phase: RotationPhase;
    roundKey?: string;
    roundLabel?: string;
  }>,
  mode: StartMode,
  overrideTarget?: EnemyTargetConfig,
  overrideMicroTechs?: CombatMicroTechConfig
): SingleModeSimulationResult {
  const target = overrideTarget ?? state.target;
  const micro = overrideMicroTechs ?? state.microTechs;
  const enemy =
    COMBAT_CATALOG.enemies.find((e) => e.id === target.enemyId) ??
    COMBAT_CATALOG.enemies[0];
  const lvIdx = Math.max(0, Math.min(89, Math.round(target.level) - 1));
  const enemyMaxHp = enemy.hpByLevel[lvIdx] ?? 2_292_909;
  const rt = initRuntime({ ...state, target }, panels, mode);

  const steps: SimulatedTimelineStep[] = [];
  let cumDmg = 0;
  let directTotal = 0;
  let reactionTotal = 0;
  const targetRoundKey =
    mode === "cold" && state.chargeRounds > 0
      ? `charge-${state.chargeRounds}`
      : null;
  let baseUspAtTargetRound: Record<string, number> | null = null;
  let seenFirstBurstInTargetTrack = false;
  let firstBurstEndedInTargetTrack = false;

  const contribMap = new Map<string, OperatorDamageContribution>();
  for (const slot of state.squad) {
    const nm = slot.operatorName;
    const p = panels[nm];
    if (!nm || !p) continue;
    contribMap.set(nm, {
      operatorName: nm,
      element: p.element,
      panelAtk: Math.round(p.panelAtk),
      ultChargeEff: p.ultChargeEff,
      artsIntensity: p.artsIntensity,
      attackAndFinisherDmg: 0,
      battleSkillDmg: 0,
      comboSkillDmg: 0,
      ultSkillDmg: 0,
      reactionDmg: 0,
      totalDamage: 0,
      sharePct: 0,
      personalDps: 0,
      casts: { attack: 0, battle: 0, combo: 0, ult: 0, reactions: 0 },
    });
  }

  timelineWithPhase.forEach(({ spec, phase, roundKey, roundLabel }, idx) => {
    const effRoundKey =
      roundKey ?? (phase === "setup" || phase === "burst" ? "burst" : "charge-1");
    const effRoundLabel =
      roundLabel ??
      (phase === "setup" || phase === "burst" ? "爆发轴" : "充能第 1 轮");
    const simStep = executeStepOnRuntime(
      rt,
      spec,
      phase,
      state.squad,
      panels,
      target,
      micro,
      enemy.breakAtb || 100,
      idx,
      cumDmg,
      state.mainControlOp,
      effRoundKey,
      effRoundLabel
    );
    if (targetRoundKey && !firstBurstEndedInTargetTrack) {
      if (effRoundKey === targetRoundKey) {
        baseUspAtTargetRound = { ...rt.baseUspInCharge };
      } else if (baseUspAtTargetRound !== null && effRoundKey === "burst") {
        seenFirstBurstInTargetTrack = true;
        baseUspAtTargetRound = { ...rt.baseUspInCharge };
      } else if (seenFirstBurstInTargetTrack && effRoundKey !== "burst") {
        firstBurstEndedInTargetTrack = true;
      }
    }
    cumDmg = simStep.cumulativeDamage;
    directTotal += simStep.directDamage;
    reactionTotal += simStep.reactionDamage;
    steps.push(simStep);

    const followDmg = simStep.creditedFollowUpDamage ?? 0;
    const followOp = simStep.creditedFollowUpOperator;
    const selfDirect = Math.max(0, simStep.directDamage - followDmg);

    if (followOp && followDmg > 0) {
      const fc = contribMap.get(followOp);
      if (fc) {
        if (followOp === "别礼" || followOp === "祀") {
          fc.battleSkillDmg += followDmg;
        } else {
          fc.ultSkillDmg += followDmg;
        }
        fc.totalDamage += followDmg;
      }
    }

    const c = contribMap.get(simStep.operatorName);
    if (c) {
      if (
        simStep.kind === "attack_chain" ||
        simStep.kind === "plunging_attack" ||
        simStep.kind === "finisher"
      ) {
        c.attackAndFinisherDmg += selfDirect;
        c.casts.attack += 1;
      } else if (
        simStep.kind === "battle_skill" ||
        simStep.kind === "liino_toggle" ||
        simStep.kind === "stance_cancel"
      ) {
        c.battleSkillDmg += selfDirect;
        if (
          selfDirect > 0 ||
          (simStep.kind === "battle_skill" && simStep.operatorName === "别礼") ||
          (simStep.kind === "battle_skill" && simStep.operatorName === "赛希")
        ) {
          c.casts.battle += 1;
        }
      } else if (simStep.kind === "combo_skill") {
        c.comboSkillDmg += selfDirect;
        c.casts.combo += 1;
      } else if (
        simStep.kind === "ultimate_skill" ||
        simStep.kind === "ultimate_p2"
      ) {
        c.ultSkillDmg += selfDirect;
        c.casts.ult += 1;
      }
      // Credit reaction damage to Tangtang (on plunging_attack) or Last Rite (when phantom follow-up applied Cryo Infliction)!
      const reactOwner =
        simStep.kind === "plunging_attack" && followOp === "汤汤"
          ? contribMap.get("汤汤") ?? c
          : simStep.kind === "attack_chain" && followOp === "别礼"
            ? contribMap.get("别礼") ?? c
            : c;
      if (simStep.reactionDamage > 0) {
        reactOwner.reactionDmg += simStep.reactionDamage;
        reactOwner.casts.reactions += 1;
        if (reactOwner !== c) {
          reactOwner.totalDamage += simStep.reactionDamage;
        } else {
          c.totalDamage += simStep.reactionDamage;
        }
      }
      c.totalDamage += selfDirect;
    }
  });

  // Settle any remaining recorded 祀 笔意 fixed true damage at cycle completion (e.g. Round 3 笔意 covering the entire Burst Axis!)
  const remainingInkTrueDmg =
    settleExpiredJsspsiInk(rt, true) + rt.jsspsiSettledTrueDamage;
  rt.jsspsiSettledTrueDamage = 0;
  if (remainingInkTrueDmg > 0 && steps.length > 0) {
    const jsspsiContrib = contribMap.get("祀");
    if (jsspsiContrib) {
      jsspsiContrib.battleSkillDmg += remainingInkTrueDmg;
      jsspsiContrib.totalDamage += remainingInkTrueDmg;
    }
    directTotal += remainingInkTrueDmg;
    cumDmg += remainingInkTrueDmg;
    const lastStep = steps[steps.length - 1];
    lastStep.directDamage += remainingInkTrueDmg;
    lastStep.totalDamage += remainingInkTrueDmg;
    lastStep.cumulativeDamage += remainingInkTrueDmg;
    if (
      !lastStep.creditedFollowUpOperator ||
      lastStep.creditedFollowUpOperator === "祀"
    ) {
      lastStep.creditedFollowUpOperator = "祀";
      lastStep.creditedFollowUpDamage =
        (lastStep.creditedFollowUpDamage ?? 0) + remainingInkTrueDmg;
    }
    if (!lastStep.actionLabel.includes("笔意")) {
      lastStep.actionLabel += " + 笔意13%真伤到期结算";
    }
  }

  const durationSeconds = Math.max(1, rt.t);
  const dps = cumDmg / durationSeconds;
  const byOperator = [...contribMap.values()].map((c) => ({
    ...c,
    sharePct: cumDmg > 0 ? (c.totalDamage / cumDmg) * 100 : 0,
    personalDps: c.totalDamage / durationSeconds,
  }));

  const chargeSteps = steps.filter((s) => s.axis === "charge");
  const burstSteps = steps.filter((s) => s.axis === "burst");
  const buildAxisSummary = (
    axis: RotationAxis,
    segSteps: SimulatedTimelineStep[]
  ): AxisSegmentSummary => {
    if (segSteps.length === 0) {
      return {
        axis,
        stepCount: 0,
        startTime: 0,
        endTime: 0,
        durationSeconds: 0,
        totalDamage: 0,
        dps: 0,
        damageSharePct: 0,
      };
    }
    const startTime = segSteps[0].timeStart;
    const endTime = segSteps[segSteps.length - 1].timeEnd;
    let dur = 0;
    let dmg = 0;
    for (const s of segSteps) {
      dur += Math.max(0, s.timeEnd - s.timeStart);
      dmg += s.totalDamage;
    }
    const effDur = Math.max(0.5, Math.round(dur * 100) / 100);
    return {
      axis,
      stepCount: segSteps.length,
      startTime,
      endTime,
      durationSeconds: effDur,
      totalDamage: dmg,
      dps: dmg / effDur,
      damageSharePct: cumDmg > 0 ? (dmg / cumDmg) * 100 : 0,
    };
  };

  const chargeAxis = buildAxisSummary("charge", chargeSteps);
  const burstAxis = buildAxisSummary("burst", burstSteps);
  const firstBurstStep = steps.find((s) => s.axis === "burst");
  const burstTransitionTime = firstBurstStep ? firstBurstStep.timeStart : null;

  // Build contiguous Round Summaries (`充能第 1 轮` -> `充能第 2 轮` -> `爆发轴`)
  const rounds: RotationRoundSummary[] = [];
  for (const st of steps) {
    const last = rounds[rounds.length - 1];
    if (last && last.roundKey === st.roundKey) {
      last.stepCount += 1;
      last.endTime = st.timeEnd;
      last.durationSeconds = Math.max(
        0.3,
        Math.round((st.timeEnd - last.startTime) * 100) / 100
      );
      last.totalDamage += st.totalDamage;
      if (st.orbHint) {
        last.milestoneNote = st.orbHint;
      }
    } else {
      rounds.push({
        roundKey: st.roundKey,
        roundLabel: st.roundLabel,
        axis: st.axis,
        stepCount: 1,
        startTime: st.timeStart,
        endTime: st.timeEnd,
        durationSeconds: Math.max(
          0.3,
          Math.round((st.timeEnd - st.timeStart) * 100) / 100
        ),
        totalDamage: st.totalDamage,
        ...(st.orbHint ? { milestoneNote: st.orbHint } : {}),
      });
    }
  }

  // Exact 0.1%-ceiling Charge Threshold per operator (`effectiveUltCost / baseUspInCharge`)
  const baseUspSource = baseUspAtTargetRound ?? rt.baseUspInCharge;
  const baseUspInChargeByOp: Record<string, number> = {};
  const requiredChargeEffByOp: Record<string, number> = {};
  for (const slot of state.squad) {
    const nm = slot.operatorName;
    if (!nm) continue;
    const baseEarned = Math.round((baseUspSource[nm] ?? 0) * 100) / 100;
    baseUspInChargeByOp[nm] = baseEarned;
    if (mode === "hot") {
      requiredChargeEffByOp[nm] = 1.0;
    } else if (baseEarned > 0.5) {
      const cap = rt.ultMax[nm] ?? 100;
      const rawReq = cap / baseEarned;
      // Ceiling to 0.001 (0.1% display precision) so meeting displayed XX.X% NEVER falls 0.05 energy short!
      requiredChargeEffByOp[nm] = Math.max(
        1.0,
        Math.ceil((rawReq - 1e-9) * 1000) / 1000
      );
    } else {
      requiredChargeEffByOp[nm] = 1.0;
    }
  }

  return {
    mode,
    durationSeconds,
    totalDamage: cumDmg,
    dps,
    directDamageTotal: directTotal,
    reactionDamageTotal: reactionTotal,
    enemyMaxHp,
    hpCutPct: enemyMaxHp > 0 ? (cumDmg / enemyMaxHp) * 100 : 0,
    estimatedTtkSeconds: dps > 0 ? enemyMaxHp / dps : Infinity,
    spConsumedTotal: Math.round(rt.spConsumed),
    spRecoveredTotal: Math.round(rt.spRecovered),
    comboTriggerCount: rt.comboTriggers,
    reactionTriggerCount: rt.reactionTriggers,
    microTechCount: rt.microTechTriggers,
    chargeAxis,
    burstAxis,
    rounds,
    burstTransitionTime,
    ultReadyTimeByOp: { ...rt.ultReadyAt },
    ultOverflowPctByOp: { ...rt.ultOverflowPct },
    baseUspInChargeByOp,
    requiredChargeEffByOp,
    steps,
    byOperator,
  };
}

/* --- Master Entry Point: Evaluates Cold & Hot Starts + Micro-Tech Delta + Resistance Tier Matrix --- */

export function evaluateCombatSquad(
  state: CombatPlannerState
): FullCombatEvaluation {
  const activeLoadouts = state.squad.filter((s) =>
    Boolean(s.operatorName && COMBAT_CATALOG.operators[s.operatorName])
  );
  const panelByOp: Record<string, OperatorPanelStats> = {};
  for (const slot of state.squad) {
    const st = computeOperatorPanelStats(slot, activeLoadouts);
    if (st) panelByOp[slot.operatorName] = st;
  }

  const autoCold = planAutoRotation(state, panelByOp, "cold");
  const autoHot = planAutoRotation(state, panelByOp, "hot");
  const activeAuto = state.startMode === "hot" ? autoHot : autoCold;
  const autoTimeline = activeAuto.map((x) => x.spec);

  const mapCustomMeta = (spec: RotationStepSpec) => {
    const phase: RotationPhase =
      spec.phase ??
      (spec.kind === "ultimate_skill" || spec.kind === "ultimate_p2"
        ? "burst"
        : spec.kind === "plunging_attack"
          ? "setup"
          : "charge");
    const isBurst = phase === "setup" || phase === "burst";
    return {
      spec,
      phase,
      roundKey: spec.roundKey ?? (isBurst ? "burst" : "charge-1"),
      roundLabel: spec.roundLabel ?? (isBurst ? "爆发轴" : "充能第 1 轮"),
    };
  };

  const timelineForCold = state.customTimeline
    ? state.customTimeline.map(mapCustomMeta)
    : autoCold;
  const timelineForHot = state.customTimeline
    ? state.customTimeline.map(mapCustomMeta)
    : autoHot;

  const coldResult = simulateMode(state, panelByOp, timelineForCold, "cold");
  const hotResult = simulateMode(state, panelByOp, timelineForHot, "hot");
  const primary = state.startMode === "hot" ? hotResult : coldResult;
  const alternate = state.startMode === "hot" ? coldResult : hotResult;

  // Baseline comparison with all micro-techs disabled
  const allOffMicro: CombatMicroTechConfig = {
    liinoToggleCharge: false,
    juePrisonPullAndDetonate: false,
    tangPlungeDetonate: false,
    jsspsiInkSoulDetonate: false,
    sweetpieFieldPickup: false,
    earlyBombAndDerivedTech: false,
  };
  const noMicroPlan = planAutoRotation(
    state,
    panelByOp,
    state.startMode,
    allOffMicro
  );
  const noMicroSim = simulateMode(
    state,
    panelByOp,
    noMicroPlan,
    state.startMode,
    undefined,
    allOffMicro
  );
  const noMicroTechDps = noMicroSim.dps;
  const microTechGainPct =
    noMicroTechDps > 0
      ? ((primary.dps - noMicroTechDps) / noMicroTechDps) * 100
      : 0;

  // Evaluate Resistance Sensitivity Matrix across 弱点(-20) / D(0) / C(20) / B(35) / A(50) / S(70)
  const activeTimeline =
    state.startMode === "hot" ? timelineForHot : timelineForCold;
  const d0Sim = simulateMode(
    state,
    panelByOp,
    activeTimeline,
    state.startMode,
    {
      ...state.target,
      res: { Physical: 0, Fire: 0, Pulse: 0, Cryst: 0, Natural: 0 },
    }
  );
  const d0Dps = Math.max(1, d0Sim.dps);

  const resistanceMatrix: ResistanceTierEval[] = RESISTANCE_GRADES.map((g) => {
    const uniformRes: EnemyTargetConfig = {
      ...state.target,
      res: {
        Physical: g.value,
        Fire: g.value,
        Pulse: g.value,
        Cryst: g.value,
        Natural: g.value,
      },
    };
    const sim = simulateMode(
      state,
      panelByOp,
      activeTimeline,
      state.startMode,
      uniformRes
    );
    const rawUnshredRatio = Math.max(0.1, 1 - Math.min(90, g.value) / 100);
    const actualRatio = sim.dps / d0Dps;
    const shredGainPct =
      rawUnshredRatio > 0
        ? Math.max(
            0,
            ((actualRatio - rawUnshredRatio) / rawUnshredRatio) * 100
          )
        : 0;
    return {
      grade: g.grade,
      label: g.label,
      resValue: g.value,
      totalDamage: sim.totalDamage,
      dps: sim.dps,
      relativeToDPct: actualRatio * 100,
      shredGainPct,
    };
  });

  return {
    primary,
    alternate,
    coldResult,
    hotResult,
    noMicroTechDps,
    microTechGainPct,
    panelByOp,
    autoTimeline,
    resistanceMatrix,
  };
}

/* --- Optimal Gear Tuning Solver: Charge Threshold (0.1% Precision) + Maximum Squad Output --- */

const EQUIP_CANDIDATE_CACHE = new Map<
  string,
  Array<{
    equipIds: [string, string, string, string];
    panel: OperatorPanelStats;
  }>
>();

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
  if (cachedCands && cachedCands.some((c) => c.equipIds.join(",") === slot.equipIds.join(","))) {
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

  // Candidate 3-piece suits appropriate for the operator's role & element
  let suitPool: string[];
  if (isJueSupport) {
    suitPool = ["suit_usp02", "suit_usp01", "suit_atb01", "suit_will01"];
  } else if (PURE_UTILITY_SUIT_OPERATORS.has(slot.operatorName)) {
    suitPool = [
      "suit_usp02",
      "suit_atb01",
      "suit_usp01",
      "suit_combo_cd01",
    ];
  } else if (slot.role === "support" || slot.role === "battery") {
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
    suitPool = [
      "suit_crush_fracture",
      "suit_poise01",
      "suit_phy01",
      "suit_atk01",
      "suit_attri01",
      "suit_usp01",
    ];
  } else if (op.element === "Fire") {
    suitPool = [
      "suit_fire_natr01",
      "suit_burst01",
      "suit_atk01",
      "suit_attri01",
      "suit_usp01",
    ];
  } else if (op.element === "Cryst" || op.element === "Pulse") {
    suitPool = [
      "suit_burst01",
      "suit_pulse_cryst01",
      "suit_spellburst",
      "suit_atk01",
      "suit_atk02",
      "suit_attri01",
      "suit_usp01",
    ];
  } else {
    suitPool = [
      "suit_spellburst",
      "suit_fire_natr01",
      "suit_burst01",
      "suit_atk01",
      "suit_atk02",
      "suit_usp01",
    ];
  }

  const rawCombos: Array<[string, string, string, string]> = [
    [...slot.equipIds],
    recommendGearForRole(slot.operatorName, slot.role).equipIds,
  ];

  const subCap =
    op.subAttr === "str"
      ? "Str"
      : op.subAttr === "agi"
        ? "Agi"
        : op.subAttr === "wisd"
          ? "Wisd"
          : "Will";

  // Score an individual T4 piece for either pure-offense/utility (`wantCharge = false`) or charge (`wantCharge = true`)
  const scoreOffPiece = (e: CombatT4Equip, wantCharge: boolean): number => {
    let s = 0;
    for (const m of e.mods) {
      const v = m.values[3] ?? m.values[0] ?? 0;
      if (m.attr === attrCap) s += v * 1.45;
      else if (m.attr === subCap) s += v * 0.55;
      if (isJueSupport && m.attr === "Wisd") s -= v * 1.3;
      if (m.attr === "Main") s += v < 2 ? (isJueSupport ? -120 : v * 1680) : v * 1.45;
      if (m.attr === "Sub") s += v < 2 ? (isJueSupport ? v * 920 : v * 480) : v * 0.65;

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

    // Gather both 0-charge offense pieces AND charge-bearing pieces within this suit for exact 0/1/2/3/4 charge-piece stepping!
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

    // Pattern A: Suit Body + Suit Hand + Suit EDC + Any 4th EDC (offense OR charge; identical dual EDCs are legal in Endfield!)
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

    // Pattern B & C: All 2-Suit-EDC pairs (including identical dual EDCs like 碾骨面具贰型×2 / 长息加固板×2) combined with Off-Hand or Off-Body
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

  // Deduplicate & keep the best personal offense/utility build at EVERY distinct 0.1% Charge Step per 3-piece suit!
  const seen = new Set<string>();
  const bestBySuitAndChargeStep = new Map<
    string,
    {
      equipIds: [string, string, string, string];
      panel: OperatorPanelStats;
      utilityScore: number;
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
    if (!panel || !panel.activeSuit) continue;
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
    const utilityScore =
      panel.panelAtk * critFactor * bonusFactor * artsFactor +
      (isJueSupport ? Math.min(640, panel.will) * 12 + panel.will * 3 : 0);

    const chargeStep = Math.round(panel.ultChargeEff * 1000);
    const focusTag =
      chargeStep <= 1001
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
    const chargeStepKey = `${panel.activeSuit.id}@${chargeStep}@${focusTag}`;
    const prevBest = bestBySuitAndChargeStep.get(chargeStepKey);
    if (!prevBest || utilityScore > prevBest.utilityScore) {
      bestBySuitAndChargeStep.set(chargeStepKey, {
        equipIds: eqIds,
        panel,
        utilityScore,
      });
    }
  }

  const byChargeAsc = [...bestBySuitAndChargeStep.values()].sort(
    (a, b) =>
      a.panel.ultChargeEff - b.panel.ultChargeEff ||
      b.utilityScore - a.utilityScore
  );

  // Keep all distinct zero-charge (100.0%) focus archetypes; prune dominated higher-charge steps within the same suit
  const pruned: Array<{
    equipIds: [string, string, string, string];
    panel: OperatorPanelStats;
  }> = [];
  for (const cand of byChargeAsc) {
    if (cand.panel.ultChargeEff <= 1.001) {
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

/**
 * Automatically tunes all 4 squad members' equipment (and optionally sets 0+1 or 5+6 potentials/weapon refine)
 * so every operator meets their exact 0.1% Charge Efficiency Threshold while maximizing simulated squad output.
 */
export function optimizeSquadGearForThreshold(
  state: CombatPlannerState,
  opts?: {
    presetTier?: "0+1" | "5+6";
  }
): CombatPlannerState["squad"] {
  const workingSquad = state.squad.map((slot) => {
    if (!opts?.presetTier) {
      return { ...slot, equipForge: 3 as const };
    }
    const isMax = opts.presetTier === "5+6";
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

  const primaryCarryName = resolvePrimaryCarryLoadout(workingSquad).operatorName;

  // Optimize primary carry FIRST, then sub_dps, battery, and supports across 2 trimming passes
  const slotOrder = [0, 1, 2, 3].sort((a, b) => {
    const rank = (s: OperatorCombatLoadout) =>
      s.operatorName === primaryCarryName
        ? 0
        : s.role === "sub_dps"
          ? 1
          : s.role === "battery"
            ? 2
            : 3;
    return rank(workingSquad[a]) - rank(workingSquad[b]);
  });

  const panelCache = new Map<string, OperatorPanelStats>();
  const getCachedPanel = (slot: OperatorCombatLoadout): OperatorPanelStats | null => {
    const key = `${slot.operatorName}|${slot.equipIds.join(",")}`;
    const hit = panelCache.get(key);
    if (hit) return hit;
    const p = computeOperatorPanelStats(slot, workingSquad);
    if (p) panelCache.set(key, p);
    return p;
  };

  // Single-pass fast evaluator: reuses the exact runtime & steps produced by planAutoRotation (zero duplicate simulation, zero UI string allocations, memoized across seeds!)
  const squadScoreMemo = new Map<string, number>();
  const evalAndScoreSquadFast = (candSquad: CombatPlannerState["squad"]): number => {
    const squadKey = candSquad
      .map((s) => {
        const eq = s.equipIds;
        return eq[2] <= eq[3]
          ? `${eq[0]},${eq[1]},${eq[2]},${eq[3]}`
          : `${eq[0]},${eq[1]},${eq[3]},${eq[2]}`;
      })
      .join(";");
    const cachedScore = squadScoreMemo.get(squadKey);
    if (cachedScore !== undefined) return cachedScore;

    const panels: Record<string, OperatorPanelStats> = {};
    for (const s of candSquad) {
      const p = getCachedPanel(s);
      if (p) panels[s.operatorName] = p;
    }
    const testState: CombatPlannerState = {
      ...state,
      startMode: "cold",
      squad: candSquad,
      customTimeline: null,
    };

    const rtRef: { rt?: SimRuntime } = {};
    const planned = planAutoRotation(testState, panels, "cold", undefined, true, rtRef);
    const rt = rtRef.rt!;

    const targetRoundKey =
      state.chargeRounds > 0 ? `charge-${state.chargeRounds}` : null;
    let baseUspAtTargetRound: Record<string, number> | null = null;

    let cumDmg = 0;
    let burstDur = 0;
    let burstDmg = 0;
    const ultCastsByOp: Record<string, number> = {};

    for (const item of planned) {
      const st = item.simStep!;
      const effRoundKey =
        st.phase === "setup" || st.phase === "burst" ? "burst" : item.roundKey;
      if (targetRoundKey && effRoundKey === targetRoundKey) {
        baseUspAtTargetRound = { ...rt.baseUspInCharge };
      }
      cumDmg = st.cumulativeDamage;
      if (st.phase === "setup" || st.phase === "burst") {
        burstDur += Math.max(0, st.timeEnd - st.timeStart);
        burstDmg += st.totalDamage;
      }
      if (st.kind === "ultimate_skill" || st.kind === "ultimate_p2") {
        ultCastsByOp[st.operatorName] = (ultCastsByOp[st.operatorName] ?? 0) + 1;
      }
    }

    const remainingInkTrueDmg =
      settleExpiredJsspsiInk(rt, true) + rt.jsspsiSettledTrueDamage;
    rt.jsspsiSettledTrueDamage = 0;
    if (remainingInkTrueDmg > 0 && planned.length > 0) {
      cumDmg += remainingInkTrueDmg;
      const lastPh = planned[planned.length - 1].phase;
      if (lastPh === "setup" || lastPh === "burst") {
        burstDmg += remainingInkTrueDmg;
      }
    }

    const durationSeconds = Math.max(1, rt.t);
    const dps = cumDmg / durationSeconds;
    const effBurstDur = burstDur > 0 ? Math.max(0.5, Math.round(burstDur * 100) / 100) : 0;
    const burstDps = effBurstDur > 0 ? burstDmg / effBurstDur : 0;
    const baseUspSource =
      targetRoundKey && baseUspAtTargetRound
        ? rt.baseUspInCharge
        : rt.baseUspInCharge;

    const carryUltFired = (ultCastsByOp[primaryCarryName] ?? 0) > 0;
    let metThresholds = 0;
    let shortfallPenalty = 0;
    let excessChargePenalty = 0;
    let artsUtilityBonus = 0;
    const auraSuitCounts = new Map<string, number>();

    for (const member of candSquad) {
      const nm = member.operatorName;
      const p = panels[nm];
      if (!nm || !p) continue;

      const suitId = p.activeSuit?.id;
      if (suitId === "suit_usp02" || suitId === "suit_atb01") {
        auraSuitCounts.set(suitId, (auraSuitCounts.get(suitId) ?? 0) + 1);
      }

      const baseEarned = Math.round((baseUspSource[nm] ?? 0) * 100) / 100;
      const req =
        baseEarned > 0.5
          ? Math.max(
              1.0,
              Math.ceil(((rt.ultMax[nm] ?? 100) / baseEarned - 1e-9) * 1000) /
                1000
            )
          : 1.0;

      const memberUltCasts = ultCastsByOp[nm] ?? 0;
      if (p.ultChargeEff + 1e-6 >= req && memberUltCasts > 0) {
        metThresholds += 1;
        const excess = Math.max(0, p.ultChargeEff - req);
        excessChargePenalty += excess * 260000;
      } else {
        const gap = Math.max(0, req - p.ultChargeEff);
        const weight = nm === primaryCarryName ? 6e7 : 1.2e7;
        shortfallPenalty += gap * weight + (memberUltCasts === 0 ? 5e6 : 0);
      }

      artsUtilityBonus +=
        p.artsIntensity * 10 +
        p.panelAtk * 1.2 +
        (p.activeStance === "阵诀 意" ? Math.min(640, p.will) * 40 : 0);
    }

    let duplicateAuraSuitPenalty = 0;
    for (const cnt of auraSuitCounts.values()) {
      if (cnt > 1) {
        duplicateAuraSuitPenalty += (cnt - 1) * 220000;
      }
    }

    const score =
      (carryUltFired ? 1e9 : 0) +
      metThresholds * 2.5e7 -
      shortfallPenalty +
      dps * 140 +
      cumDmg * 0.85 +
      burstDmg * 0.12 +
      burstDps * 0 -
      excessChargePenalty -
      duplicateAuraSuitPenalty +
      artsUtilityBonus;

    squadScoreMemo.set(squadKey, score);
    return score;
  };

  const candidatesBySlot = workingSquad.map((slot) => {
    if (!slot.operatorName || !COMBAT_CATALOG.operators[slot.operatorName]) {
      return [];
    }
    const cands = buildEquipCandidatesForSlot(slot, workingSquad);
    for (const c of cands) {
      panelCache.set(`${slot.operatorName}|${c.equipIds.join(",")}`, c.panel);
    }
    return cands;
  });

  const runCoordinatePasses = (
    seedSquad: CombatPlannerState["squad"]
  ): { squad: CombatPlannerState["squad"]; score: number } => {
    const curSquad = seedSquad.map((s) => ({
      ...s,
      equipIds: [...s.equipIds] as [string, string, string, string],
    })) as CombatPlannerState["squad"];
    let curBestScore = -Infinity;

    for (let pass = 0; pass < 2; pass++) {
      let changedInPass = false;
      for (const sIdx of slotOrder) {
        const slot = curSquad[sIdx];
        const candidates = candidatesBySlot[sIdx];
        if (!slot.operatorName || candidates.length === 0) continue;

        let bestEquips = slot.equipIds;
        let bestObjective = -Infinity;

        for (const cand of candidates) {
          const trialSquad = [...curSquad] as CombatPlannerState["squad"];
          trialSquad[sIdx] = { ...slot, equipIds: cand.equipIds };
          const objective = evalAndScoreSquadFast(trialSquad);

          if (objective > bestObjective) {
            bestObjective = objective;
            bestEquips = cand.equipIds;
          }
        }

        if (bestEquips.join(",") !== slot.equipIds.join(",")) {
          changedInPass = true;
        }
        curSquad[sIdx] = { ...slot, equipIds: bestEquips };
        curBestScore = bestObjective;
      }
      if (!changedInPass) break;
    }

    curBestScore = evalAndScoreSquadFast(curSquad);

    // Zero-waste post-pass: strip any unneeded charge piece while preserving 3-piece suit!
    for (const sIdx of slotOrder) {
      if (!curSquad[sIdx].operatorName) continue;
      for (let eqPos = 0; eqPos < 4; eqPos++) {
        const curEq = EQUIP_BY_ID.get(curSquad[sIdx].equipIds[eqPos]);
        if (
          !curEq ||
          !curEq.mods.some((m) => m.attr === "UltimateSpGainScalar")
        ) {
          continue;
        }
        const opMeta = COMBAT_CATALOG.operators[curSquad[sIdx].operatorName];
        const mainCap =
          opMeta?.mainAttr === "str"
            ? "Str"
            : opMeta?.mainAttr === "agi"
              ? "Agi"
              : opMeta?.mainAttr === "wisd"
                ? "Wisd"
                : "Will";
        const partKey = (eqPos === 0 ? 0 : eqPos === 1 ? 1 : 2) as 0 | 1 | 2;
        const nonChargePool = EQUIPS_BY_PART[partKey].filter(
          (e) =>
            !e.mods.some((m) => m.attr === "UltimateSpGainScalar") &&
            !(
              e.mods.some((m) => m.attr === "DamageToBrokenUnitIncrease") &&
              !e.mods.some((m) => m.attr === mainCap || m.attr === "Main")
            )
        );
        let bestSwapIds = curSquad[sIdx].equipIds;
        let bestSwapScore = curBestScore;
        for (const altEq of nonChargePool) {
          const nextIds = [...curSquad[sIdx].equipIds] as [
            string,
            string,
            string,
            string,
          ];
          nextIds[eqPos] = altEq.id;
          const altPanel = getCachedPanel({
            ...curSquad[sIdx],
            equipIds: nextIds,
          });
          if (!altPanel || !altPanel.activeSuit) continue;
          const trialSquad = [...curSquad] as CombatPlannerState["squad"];
          trialSquad[sIdx] = { ...curSquad[sIdx], equipIds: nextIds };
          const sc = evalAndScoreSquadFast(trialSquad);
          if (sc > bestSwapScore) {
            bestSwapScore = sc;
            bestSwapIds = nextIds;
          }
        }
        if (bestSwapIds !== curSquad[sIdx].equipIds) {
          curSquad[sIdx] = { ...curSquad[sIdx], equipIds: bestSwapIds };
          curBestScore = bestSwapScore;
        }
      }
    }

    return { squad: curSquad, score: curBestScore };
  };

  // Seed A: Charge-headroom seed (discovers fast 1..2-round charge-assisted rotations when higher DPS)
  const chargeHeadroomSeed = workingSquad.map((slot, idx) => {
    const cands = candidatesBySlot[idx];
    if (cands.length === 0 || slot.operatorName === primaryCarryName) {
      return slot;
    }
    return { ...slot, equipIds: cands[cands.length - 1].equipIds };
  }) as CombatPlannerState["squad"];

  // Seed B: Zero-charge pure-offense seed (discovers natural 3-round 100.0%-charge full-offense builds like 祀3应龙+别礼3潮涌+汤汤3碾骨+诀3长息!)
  const zeroChargeOffenseSeed = workingSquad.map((slot, idx) => {
    const cands = candidatesBySlot[idx];
    if (cands.length === 0) return slot;
    const keepChargeSupport =
      slot.role === "battery" ||
      (slot.operatorName === "诀" && slot.role === "support");
    const pick = keepChargeSupport
      ? cands[Math.min(cands.length - 1, Math.floor(cands.length * 0.7))]
      : cands[0];
    return { ...slot, equipIds: pick.equipIds };
  }) as CombatPlannerState["squad"];

  const solvedA = runCoordinatePasses(chargeHeadroomSeed);
  const solvedB = runCoordinatePasses(zeroChargeOffenseSeed);
  const solvedC = runCoordinatePasses(workingSquad);
  return [solvedA, solvedB, solvedC].sort((x, y) => y.score - x.score)[0].squad;
}
