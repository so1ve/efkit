import {
  COMBAT_CATALOG,
  ELEMENT_LABELS,
  type CombatElement,
  type EnemyTargetConfig,
  type StartMode,
  type TimelineActionKind,
} from "./catalog";
import {
  resolvePrimaryCarryLoadout,
  type CombatPlannerState,
} from "./loadout";
import {
  compileOperatorSkillSpec,
  type OperatorCombatLoadout,
  type OperatorPanelStats,
} from "./panel";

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

export interface StepRuntimeDiagnostics {
  /** Passive wait duration (seconds) due to insufficient SP before battle skill cast */
  forcedSpWaitSec?: number;
  /** SP deficit right before battle skill cast */
  spDeficit?: number;
  /** SP lost above the 300 cap during this step */
  spOverflow?: number;
  /** Remaining combo cooldown if combo was forced while cooling down */
  comboCdRemainingSec?: number;
  /** Exact missing combo trigger condition if combo was forced without trigger */
  missingComboReason?: string;
  /** Ultimate energy percentage (0..100) right before casting ultimate_skill */
  ultPctBeforeCast?: number;
  /** Ultimate energy deficit (points) if ultimate_skill was cast below max */
  ultEnergyDeficit?: number;
  /** Remaining Ultimate cooldown if ultimate_skill was forced while cooling down */
  ultCdRemainingSec?: number;
  /** Missing prerequisite for derived/micro actions */
  missingDerivedReason?: string;
  /** Suboptimal reaction/stack usage explanation */
  suboptimalReactionReason?: string;
  /** Squad buffer allies whose Ultimates were already 100% ready when primary carry fired Burst Ultimate */
  unfiredReadyBufferUlts?: string[];
}

export interface OperatorMechanismBadge {
  operatorName: string;
  label: string;
  valueText: string;
  stacks?: number;
  maxStacks?: number;
  remainSec?: number;
  totalSec?: number;
  icon: string;
  element: CombatElement;
  isPrimaryGauge?: boolean;
}

export interface JueP2HudState {
  active: boolean;
  clusterHits: 0 | 1 | 2;
  p2Ready: boolean;
  windowRemainSec: number;
  windowTotalSec: number;
}

export interface ActiveBuffChip {
  id: string;
  label: string;
  icon: string;
  stackText?: string;
  remainSec: number;
  totalSec: number;
  accent: string;
}

export interface StepHudSnapshot {
  poisePct: number;
  mechanisms: OperatorMechanismBadge[];
  activeUltDurations: Record<
    string,
    { remainSec: number; totalSec: number; label: string }
  >;
  battleSkillOverride: Record<
    string,
    { icon: string; label: string; highlight: boolean }
  >;
  jueP2?: JueP2HudState;
  hudBuffChips: ActiveBuffChip[];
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
  /** Secondary operator credited when a main-DPS action detonates an ally's field effect */
  creditedFollowUpOperator?: string;
  creditedFollowUpDamage?: number;
  kind: TimelineActionKind;
  actionLabel: string;
  triggerSource: string;
  microTechTag?: string;
  spBefore: number;
  spAfter: number;
  spDeltaNote: string;
  /** Exact wait duration (0.1s ceil) required from the end of this step to reach Jsspsi's 20s Ink natural settlement */
  inkRemainingSec?: number;
  ultPctAfter: Record<string, number>;
  enemyBadges: string[];
  hudState?: StepHudSnapshot;
  directDamage: number;
  reactionDamage: number;
  totalDamage: number;
  cumulativeDamage: number;
  warning?: string;
  diag?: StepRuntimeDiagnostics;
  primaryBreakdown: DamageMultiplierBreakdown | null;
  reactionBreakdown: DamageMultiplierBreakdown | null;
}

export interface TimedEffect {
  id: string;
  label: string;
  expiresAt: number;
  value: number;
  element?: CombatElement | "Spell" | "All";
  owner?: string;
  normalAttackOnly?: boolean;
}

export type UspSourceKind = "sp_convert" | "battle" | "combo" | "refund";

export interface RuntimeChargeSourceLedger {
  netSpSpent: number;
  spConvert: number;
  battleExtra: number;
  combo: number;
  refund: number;
}

export interface SimRuntime {
  t: number;
  sp: number; // 0..300 (3 bars)
  spConsumed: number;
  spRecovered: number;
  stepSpOverflow: number;
  stepCrossElemWiped: {
    prevElem: CombatElement;
    prevStacks: number;
    newElem: CombatElement;
  } | null;
  comboTriggers: number;
  reactionTriggers: number;
  microTechTriggers: number;

  // Per-operator state
  ultEnergy: Record<string, number>;
  ultMax: Record<string, number>;
  baseUspInCharge: Record<string, number>;
  baseUspSourcesInCharge: Record<string, RuntimeChargeSourceLedger>;
  ultReadyAt: Record<string, number | null>;
  ultOverflowPct: Record<string, number>;
  comboReadyAt: Record<string, number>;
  ultCdReadyAt: Record<string, number>;

  // Operator-specific mechanic counters & micro-tech states
  sweetpieHotNature: number;
  sweetpieWeaponsHeld: number;
  sweetpieWeaponsOnField: number;
  sweetpieFoodOnField: number;
  sweetpieHoneyCdUntil: number;

  laevatMolten: number;
  laevatUltUntil: number;
  laevatIgnoreFireUntil: number;
  laevatIgnoreFireVal: number;

  typhoeaRev: number;
  typhoeaArrows: number;
  typhoeaUltRainCharges: number;

  avywenLances: number;
  avywenStrongLance: boolean;

  zhuangSwords: number;
  zhuangFirstBattleCastDone: boolean;
  zhuangUltUntil: number;
  zhuangFreeBattleReady: boolean;

  tangVortex: number;
  tangGraphicUntil: number;
  tangNaturalWavePending: boolean;

  pograniOaths: number;
  pograniSpBank: number;
  mifuStage: 1 | 2 | 3;
  mifuStageUntil: number;
  mingheEnhancedUntil: number;
  mingheYinleiStacks: number;
  mingheYinleiUntil: number;
  mingheOmniConductUntil: number;
  endminCrystal: boolean;

  rossiCombo2Until: number;
  rossiClawMarkUntil: number;
  rossiClawTickedUntil: number;

  juePrisonUntil: number;
  jueArrayUntil: number;
  jueClusterHits: number;
  jueP2Ready: boolean;
  jueP2WindowUntil: number;

  liinoSingingUntil: number;
  liinoHighSongUntil: number;
  liinoToggleCdUntil: number;
  liinoRefundReadyUntil: number;
  liinoYaoyeStacks: number;

  jsspsiInkUntil: number;
  jsspsiInkRate: number;
  jsspsiInkRecordedPool: number;
  jsspsiSettledTrueDamage: number;
  jsspsiStage: "normal" | "qimo" | "shoubi";
  jsspsiSoulActive: boolean;

  boundaBombUntil: number;
  boundaSlowUntil: number;

  camilleHuntReadyUntil: number;
  camilleBloodStacks: number;

  miminoUnitUntil: number;
  purrcheCounterUntil: number;
  dapanPrepCharges: number;
  dapanPrepUntil: number;
  chenSlashStacks: number;
  chenSlashUntil: number;
  antalLastTrigger: "spell" | "phys" | null;
  lifengComboBuff: boolean;
  lastriteInfusionUntil: number;
  xaihiCrystalCharges: number;
  yvonneInstantHeavy: boolean;
  yvonneUltUntil: number;
  yvonneUltStacks: number;
  yvonneUltStage: number;
  lastAppliedSpellElem: Exclude<CombatElement, "Physical"> | null;
  yuzhongNextComboBonus: Record<string, number>;
  hongyuanNextSkillBonus: Record<string, number>;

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
  nextComboStacks: Record<string, number>;
  nextBattleStacks: Record<string, number>;
  disasterSuitUsed: Record<string, boolean>;
  windStacks: Record<string, number>;

  // Enemy status
  poiseCurrent: number;
  poiseMax: number;
  staggerUntil: number;
  finisherAvailable: boolean;
  immobilizeUntil: number;
  armorBreakStacks: number;
  fractureUntil: number;
  fractureBonus: number;
  inflictElem: CombatElement | null;
  inflictStacks: number;
  lastConsumedStacks: number;
  burningUntil: number;
  burningBonus: number;
  conductUntil: number;
  conductLevel: number;
  conductBonus: number;
  frozenUntil: number;
  corruptUntil: number;
  corruptResShred: number;

  recentEvents: Set<string>;
}

// Official Endfield SP bar natural recovery: 1 bar (100 SP) per 8.0s = 12.5 SP/s
export const SP_NATURAL_REGEN_PER_SEC = 12.5;

function artsAnomalyEnhance(em: number): number {
  if (em <= 0) return 0;
  return (2 * em) / (em + 300);
}

export function activeEffects(list: TimedEffect[], now: number): TimedEffect[] {
  return list.filter((e) => e.expiresAt > now);
}

export function upsertTimedEffect(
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

export function triggerChangxiSuitIfEquipped(
  rt: SimRuntime,
  panel: OperatorPanelStats
): void {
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

export function computeDamageBreakdown(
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
  const opName = panel.operatorName;
  const hitElem = opts.element;
  const isSpell = hitElem !== "Physical";
  const isReaction = Boolean(opts.isReaction);

  // 1. Runtime ATK
  let runtimeAtkPct = panel.permanentAtkPct;
  if (
    opName === "伊冯" &&
    rt.yvonneUltUntil > now &&
    (loadout.potential ?? 0) >= 5
  ) {
    runtimeAtkPct += 0.1;
  }
  for (const b of activeEffects(rt.selfAtkBuffs, now)) {
    if (b.owner === opName) runtimeAtkPct += b.value;
  }
  for (const b of activeEffects(rt.teamAtkBuffs, now)) {
    runtimeAtkPct += b.value;
  }
  const runtimeAtk =
    (panel.baseAtkTotal * (1 + runtimeAtkPct) + panel.flatAtk) *
    (1 + panel.abilityAtkScalar);
  const atkFormulaNote = `白值(${panel.baseOpAtk}+${panel.baseWeaponAtk}) × (1+${(
    runtimeAtkPct * 100
  ).toFixed(1)}%) × 能力区(1+${(panel.abilityAtkScalar * 100).toFixed(1)}%)`;

  // 2. Level coeff & Originium Arts Intensity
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
  if (opName === "伊冯") {
    const elite = loadout.elite ?? 4;
    const baseColdCrit =
      (elite >= 3 ? 0.2 : elite >= 2 ? 0.1 : 0) +
      ((loadout.potential ?? 0) >= 3 ? 0.1 : 0);
    if (baseColdCrit > 0) {
      if (rt.frozenUntil > now) {
        cDmg += baseColdCrit * 2;
      } else if (rt.inflictElem === "Cryst" && rt.inflictStacks > 0) {
        cDmg += baseColdCrit;
      }
    }
    if (rt.yvonneUltUntil > now) {
      cRate += 0.06 * rt.yvonneUltStacks;
      if (rt.yvonneUltStacks >= 10) {
        cDmg += 0.3;
      }
      if ((loadout.potential ?? 0) >= 5) {
        cDmg += 0.3;
      }
    }
  }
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
    dmgBonusSources.push(`${label} +${(val * 100).toFixed(1)}%`);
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
      if (opName === "伊冯" && rt.yvonneUltUntil > now && rt.yvonneUltStacks > 0) {
        addBonus(0.03 * rt.yvonneUltStacks, `小嘀嗒强化(${rt.yvonneUltStacks}层)`);
      }
    } else if (opts.skillKind !== "reaction") {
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

  // 5. Amplification Zone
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
      ampSources.push(`${b.label} +${(b.value * 100).toFixed(1)}%`);
    }
  }
  const ampMult = 1 + amp;

  // 6. Vulnerability & Status Damage-Taken Zone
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
      vulnSources.push(`${b.label} +${(b.value * 100).toFixed(1)}%`);
    }
  }
  if (
    opName === "别礼" &&
    opts.skillKind === "ult" &&
    hitElem === "Cryst" &&
    crystSpecificVuln > 0
  ) {
    const extraBrittle = crystSpecificVuln * 0.5;
    vuln += extraBrittle;
    vulnSources.push(`低温脆性(寒冷脆弱×1.5) +${(extraBrittle * 100).toFixed(1)}%`);
  }

  let statusTaken = 0;
  if (hitElem === "Physical" && rt.endminCrystal) {
    vuln += 0.2;
    vulnSources.push("现实静滞结晶物理易伤 +20.0%");
  }
  if (hitElem === "Physical" && rt.fractureUntil > now) {
    statusTaken += rt.fractureBonus;
    vulnSources.push(`碎甲易伤 +${(rt.fractureBonus * 100).toFixed(1)}%`);
  }
  if (
    rt.conductUntil > now &&
    (isSpell || rt.mingheOmniConductUntil > now)
  ) {
    statusTaken += rt.conductBonus;
    vulnSources.push(
      rt.mingheOmniConductUntil > now && !isSpell
        ? `掣电导电全类型易伤 +${(rt.conductBonus * 100).toFixed(1)}%`
        : `导电法术易伤 +${(rt.conductBonus * 100).toFixed(1)}%`
    );
  }
  if (hitElem === "Fire" && rt.burningUntil > now) {
    statusTaken += rt.burningBonus;
    vulnSources.push(`燃烧火伤加深 +${(rt.burningBonus * 100).toFixed(1)}%`);
  }
  const vulnMult = (1 + vuln) * (1 + statusTaken);

  // 7. Stagger / Broken Zone
  const staggerMult = rt.staggerUntil > now ? 1.3 + panel.brokenDmgBonus : 1.0;

  // 8. Defense Zone
  const defMult = 100 / (100 + Math.max(0, target.def));

  // 9. Resistance Zone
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
    const ignoreVal = rt.laevatIgnoreFireVal || 20;
    shred += ignoreVal;
    resSources.push(`灼心天赋无视火抗 -${ignoreVal}`);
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

  if (rt.jsspsiInkUntil > now && rt.jsspsiInkRate > 0) {
    rt.jsspsiInkRecordedPool += expectedDamage * rt.jsspsiInkRate;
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

export function applyWeaponAndSuitProcsOnCast(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  kind: "battle" | "combo" | "ult"
): void {
  const opName = panel.operatorName;
  const now = rt.t;
  const wbb = panel.weaponSkillBb;
  const wid = panel.weaponSkillId;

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
    if (kind === "battle" && wbb.pulse_dmg_up2) {
      const prev = activeEffects(rt.selfDmgBuffs, now).find(
        (b) => b.id === `${opName}:guzhou_b`
      );
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: `${opName}:guzhou_b`,
        owner: opName,
        label: "孤舟战技电伤",
        element: "Pulse",
        value: Math.min(
          wbb.pulse_dmg_up2 * 2,
          (prev?.value ?? 0) + wbb.pulse_dmg_up2
        ),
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
    if (wbb.phy_dmg_up) {
      rt.hongyuanNextSkillBonus[opName] = wbb.phy_dmg_up;
    }
  } else if (wid === "sk_wpn_funnel_0011" && kind === "combo") {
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

export function applyArtsBurstWeaponProcs(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  isNaturalBurst: boolean
): void {
  const opName = panel.operatorName;
  const now = rt.t;
  const wid = panel.weaponSkillId;
  const wbb = panel.weaponSkillBb;

  if (wid === "sk_wpn_lance_0017" && wbb.spell_dmg_up) {
    rt.teamDmgBuffs = upsertTimedEffect(rt.teamDmgBuffs, {
      id: "team:sweetdeal_spell",
      label: "甜美交易全队法伤",
      element: "Spell",
      value: wbb.spell_dmg_up,
      expiresAt: now + (wbb.duration_spell ?? 15),
    });
  } else if (wid === "sk_wpn_lance_0018" && isNaturalBurst && wbb.nature_dmg_up2) {
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: `${opName}:meteor_nat`,
      owner: opName,
      label: "突击流星自然爆发",
      element: "Natural",
      value: wbb.nature_dmg_up2,
      expiresAt: now + (wbb.duration_nature ?? 20),
    });
  } else if (wid === "sk_wpn_funnel_0019" && (rt.windStacks[opName] ?? 0) > 0) {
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
    rt.enemyVulnDebuffs = upsertTimedEffect(rt.enemyVulnDebuffs, {
      id: "vuln:baopodanyuan",
      label: "爆破单元法易伤",
      element: "Spell",
      value: wbb.spell_damage_taken_up,
      expiresAt: now + (wbb.duration ?? 15),
    });
  }
}

export function triggerForcedAnomaly(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  anomaly: "burning" | "conduct" | "frozen" | "corrupt" | "natural_burst",
  durationSec = 10,
  enhancedRate = 1.0,
  extraLevels = 0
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
      rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
        id: `${opName}:xianguan`,
        owner: opName,
        label: "险关源石技艺",
        value: Math.min(48, (prev?.value ?? 0) + 16),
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
    if (opName === "狼卫" && (loadout.elite ?? 4) >= 1) {
      rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
        id: "狼卫:fang_fire",
        owner: "狼卫",
        label: "灼热獠牙火伤",
        element: "Fire",
        value: (loadout.elite ?? 4) >= 2 ? 0.3 : 0.2,
        expiresAt: now + 10,
      });
    }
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
      skillMult: 2.2 * enhancedRate,
      skillKind: "reaction",
      isReaction: true,
    });
  }

  if (anomaly === "conduct") {
    const stepLv = Math.max(1, 1 + extraLevels);
    rt.conductLevel =
      rt.conductUntil > now
        ? Math.min(4, rt.conductLevel + stepLv)
        : Math.min(4, stepLv);
    const effDur =
      opName === "明河"
        ? durationSec + ((loadout.elite ?? 4) >= 2 ? 6 : (loadout.elite ?? 4) >= 1 ? 4 : 0)
        : durationSec;
    rt.conductUntil = Math.max(rt.conductUntil, now + effDur);
    rt.conductBonus = (0.12 + 0.04 * (rt.conductLevel - 1)) * (1 + enh);
    rt.recentEvents.add("conduct");
    if (opName === "明河" && (loadout.elite ?? 4) >= 1) {
      rt.mingheOmniConductUntil = Math.max(
        rt.mingheOmniConductUntil,
        rt.conductUntil
      );
      const prevYinlei = rt.mingheYinleiUntil > now ? rt.mingheYinleiStacks : 0;
      rt.mingheYinleiStacks = Math.min(12, prevYinlei + rt.conductLevel);
      rt.mingheYinleiUntil = now + 60;
    }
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

export function applyArtsInfliction(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  elem: Exclude<CombatElement, "Physical">
): DamageMultiplierBreakdown | null {
  const now = rt.t;
  const opName = panel.operatorName;
  rt.lastAppliedSpellElem = elem;
  rt.antalLastTrigger = "spell";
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

  const prevElem = rt.inflictElem;
  if (rt.inflictStacks >= 2) {
    rt.stepCrossElemWiped = {
      prevElem,
      prevStacks: rt.inflictStacks,
      newElem: elem,
    };
  }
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

export function applyPhysicalAnomaly(
  rt: SimRuntime,
  panel: OperatorPanelStats,
  loadout: OperatorCombatLoadout,
  target: EnemyTargetConfig,
  kind: "stack" | "crush" | "fracture",
  appliedControl = false,
  squad?: readonly OperatorCombatLoadout[],
  panels?: Record<string, OperatorPanelStats>
): DamageMultiplierBreakdown | null {
  const now = rt.t;
  const opName = panel.operatorName;
  const em = getRuntimeArtsIntensity(rt, panel);
  const enh = artsAnomalyEnhance(em);
  rt.antalLastTrigger = "phys";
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

  let extraReactionDmg = 0;
  let extraReactionNote = "";

  if (rt.endminCrystal) {
    rt.endminCrystal = false;
    rt.recentEvents.add("consume");
    rt.recentEvents.add("originium_consumed");
    rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
      id: "管理员:originium_atk",
      owner: "管理员",
      label: "本质瓦解攻刃",
      value: 0.3,
      expiresAt: now + 15,
    });
    if (opName !== "管理员" && squad && panels?.["管理员"]) {
      const endminLo = squad.find((s) => s.operatorName === "管理员");
      if (endminLo) {
        const crystalBrk = computeDamageBreakdown(
          rt,
          panels["管理员"],
          endminLo,
          target,
          {
            hitLabel: "锁闭序列击碎源石结晶",
            element: "Physical",
            skillMult: endminLo.skillLevels[2] >= 12 ? 4.0 : 3.2,
            skillKind: "combo",
          }
        );
        extraReactionDmg += crystalBrk.expectedDamage;
        extraReactionNote += " + 击碎源石结晶";
      }
    }
  }

  if (rt.pograniOaths > 0 && opName !== "骏卫") {
    rt.pograniOaths -= 1;
    const isFinalOath = rt.pograniOaths === 0;
    const oathSp = isFinalOath ? 40 : 10;
    const pogPanel = panels?.["骏卫"];
    const pogLoadout = squad?.find((s) => s.operatorName === "骏卫");
    addSp(rt, oathSp, pogPanel ?? panel);
    if (pogLoadout && pogPanel) {
      recordPograniSpRecovery(rt, oathSp, pogLoadout);
      const oathBrk = computeDamageBreakdown(rt, pogPanel, pogLoadout, target, {
        hitLabel: isFinalOath ? "铁誓决胜合击" : "铁誓盾卫袭扰",
        element: "Physical",
        skillMult: isFinalOath ? 4.5 : 1.0,
        skillKind: "ult",
      });
      extraReactionDmg += oathBrk.expectedDamage;
      extraReactionNote += isFinalOath ? " + 铁誓决胜" : " + 铁誓袭扰";
      if ((pogLoadout.elite ?? 4) >= 3) {
        rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
          id: `${opName}:pograni_tactic_atk`,
          owner: opName,
          label: "战术教导士气",
          value: 0.08,
          expiresAt: now + 10,
        });
        rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
          id: `${opName}:pograni_tactic_em`,
          owner: opName,
          label: "战术教导技艺",
          value: 8,
          expiresAt: now + 10,
        });
      }
    }
  }

  // Official Endfield rule: when an un-broken enemy (0 Armor Break stacks) first
  // receives ANY Physical Anomaly (Airborne / Knockdown / Crush / Fracture), it does
  // not trigger Crush/Fracture consumption; instead it directly enters 1 stack of
  // Armor Break (破防).
  if (kind === "stack" || rt.armorBreakStacks <= 0) {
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
    if (extraReactionDmg > 0) {
      if (shatterDmg) {
        return {
          ...shatterDmg,
          hitLabel: shatterDmg.hitLabel + extraReactionNote,
          expectedDamage: shatterDmg.expectedDamage + extraReactionDmg,
        };
      }
      return {
        hitLabel: `触发破防${extraReactionNote}`,
        element: "Physical",
        isReaction: true,
        panelAtk: Math.round(panel.panelAtk),
        runtimeAtk: Math.round(panel.panelAtk),
        atkFormulaNote: "破防联动追加结算",
        skillMultiplier: 1.0,
        levelCoeff: 1.0,
        artsIntensityMult: 1.0,
        critMult: 1.0,
        dmgBonusMult: 1.0,
        dmgBonusSources: [],
        ampMult: 1.0,
        ampSources: [],
        vulnMult: 1.0,
        vulnSources: [],
        staggerMult: 1.0,
        defMult: 1.0,
        resMult: 1.0,
        baseRes: target.res.Physical ?? 0,
        effectiveRes: target.res.Physical ?? 0,
        resSources: [],
        expectedDamage: extraReactionDmg,
      };
    }
    return shatterDmg;
  }

  const consumed = rt.armorBreakStacks;
  rt.armorBreakStacks = 0;
  rt.recentEvents.add("consume_noguard");
  rt.recentEvents.add("consume");
  rt.reactionTriggers += 1;

  if (opName === "大潘" && (loadout.elite ?? 4) >= 1) {
    const stepVal = (loadout.elite ?? 4) >= 2 ? 0.06 : 0.04;
    rt.selfDmgBuffs = upsertTimedEffect(rt.selfDmgBuffs, {
      id: "大潘:gouqian",
      owner: "大潘",
      label: `勾芡(${consumed}层)`,
      element: "Physical",
      value: stepVal * Math.min(4, consumed),
      expiresAt: now + 10,
    });
  }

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
    const fracBrk = computeDamageBreakdown(rt, panel, loadout, target, {
      hitLabel: `碎甲 (${consumed}层破防 → +${(rt.fractureBonus * 100).toFixed(1)}%物易伤)${extraReactionNote}`,
      element: "Physical",
      skillMult: 0.5 * (1 + consumed),
      skillKind: "reaction",
      isReaction: true,
    });
    return extraReactionDmg > 0
      ? { ...fracBrk, expectedDamage: fracBrk.expectedDamage + extraReactionDmg }
      : fracBrk;
  }

  let crushAmp = 1.0;
  let yinleiDetDmg = 0;
  let yinleiDetNote = "";
  if (rt.mingheYinleiStacks > 0 && rt.mingheYinleiUntil > now) {
    const yinleiCnt = rt.mingheYinleiStacks;
    rt.mingheYinleiStacks = 0;
    rt.mingheYinleiUntil = 0;
    const mingheLo =
      opName === "明河"
        ? loadout
        : squad?.find((s) => s.operatorName === "明河");
    const minghePanel =
      opName === "明河" ? panel : panels?.["明河"];
    const minghePot = mingheLo?.potential ?? 0;
    const mingheElite = mingheLo?.elite ?? 4;
    crushAmp = 1 + (minghePot >= 1 ? 0.4 : mingheElite >= 1 ? 0.2 : 0);
    if (mingheLo && minghePanel) {
      const perStackMult = mingheElite >= 2 ? 3.3 : mingheElite >= 1 ? 2.2 : 0;
      const emRate =
        (mingheElite >= 3 ? 0.006 : mingheElite >= 2 ? 0.004 : 0) *
        (minghePot >= 5 ? 1.2 : 1.0);
      const mingheEm = getRuntimeArtsIntensity(rt, minghePanel);
      const yinleiMult = yinleiCnt * perStackMult * (1 + mingheEm * emRate);
      if (yinleiMult > 0) {
        const yinleiBrk = computeDamageBreakdown(
          rt,
          minghePanel,
          mingheLo,
          target,
          {
            hitLabel: `掣电横天引爆 (${yinleiCnt}层殷雷)`,
            element: "Pulse",
            skillMult: yinleiMult,
            skillKind: "reaction",
            isReaction: false,
          }
        );
        yinleiDetDmg = yinleiBrk.expectedDamage;
        yinleiDetNote = ` + 引爆${yinleiCnt}层殷雷`;
      }
    }
  }

  const crushMult =
    1.5 * (1 + consumed) * (opName === "大潘" ? 1.2 : 1.0) * crushAmp;
  rt.recentEvents.add("crush");
  const crushBrk = computeDamageBreakdown(rt, panel, loadout, target, {
    hitLabel: `猛击 (${consumed}层破防${crushAmp > 1 ? `×${crushAmp.toFixed(1)}` : ""}爆发)${yinleiDetNote}${extraReactionNote}`,
    element: "Physical",
    skillMult: crushMult,
    skillKind: "reaction",
    isReaction: true,
  });
  return yinleiDetDmg + extraReactionDmg > 0
    ? {
        ...crushBrk,
        expectedDamage:
          crushBrk.expectedDamage + yinleiDetDmg + extraReactionDmg,
      }
    : crushBrk;
}

export function recordPograniSpRecovery(
  rt: SimRuntime,
  spAmount: number,
  loadout: OperatorCombatLoadout
): void {
  if (spAmount <= 0 || (loadout.elite ?? 4) < 1) return;
  const threshold = (loadout.potential ?? 0) >= 3 ? 60 : 80;
  const maxStacks = (loadout.potential ?? 0) >= 3 ? 5 : 3;
  rt.pograniSpBank += spAmount;
  const gained = Math.floor(rt.pograniSpBank / threshold);
  if (gained <= 0) return;
  rt.pograniSpBank -= gained * threshold;
  const prev = activeEffects(rt.selfAtkBuffs, rt.t).find(
    (b) => b.id === "骏卫:morale_atk"
  );
  const stepAtk = (loadout.elite ?? 4) >= 2 ? 0.08 : 0.05;
  const stepEm = (loadout.elite ?? 4) >= 2 ? 8 : 5;
  const prevStacks = prev ? Math.round(prev.value / stepAtk) : 0;
  const nextStacks = Math.min(maxStacks, prevStacks + gained);
  rt.selfAtkBuffs = upsertTimedEffect(rt.selfAtkBuffs, {
    id: "骏卫:morale_atk",
    owner: "骏卫",
    label: `士气激昂(${nextStacks}层)`,
    value: stepAtk * nextStacks,
    expiresAt: rt.t + 20,
  });
  rt.selfArtsIntBuffs = upsertTimedEffect(rt.selfArtsIntBuffs, {
    id: "骏卫:morale_em",
    owner: "骏卫",
    label: `士气激昂技艺(${nextStacks}层)`,
    value: stepEm * nextStacks,
    expiresAt: rt.t + 20,
  });
}

export function addSp(
  rt: SimRuntime,
  amount: number,
  sourcePanel?: OperatorPanelStats
): void {
  if (amount <= 0) return;
  if (rt.sp + amount > 300) {
    rt.stepSpOverflow += rt.sp + amount - 300;
  }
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
  if (opName === "梨诺" && rt.liinoHighSongUntil > rt.t) return true;
  if (opName === "莱万汀" && rt.laevatUltUntil > rt.t) return true;
  if (opName === "庄方宜" && rt.zhuangUltUntil > rt.t) return true;
  if (opName === "伊冯" && rt.yvonneUltUntil > rt.t) return true;
  return false;
}

export function addUltEnergy(
  rt: SimRuntime,
  opName: string,
  baseUsp: number,
  panel: OperatorPanelStats,
  inChargeAxis = true,
  isPrimaryCarry = false,
  source: UspSourceKind = "battle"
): void {
  if (baseUsp <= 0 || isInEnhancementUltLock(rt, opName)) return;
  const cur = rt.ultEnergy[opName] ?? 0;
  const cap = rt.ultMax[opName] ?? 100;
  if (
    (rt.ultCdReadyAt[opName] ?? 0) === 0 &&
    (!isPrimaryCarry || inChargeAxis || cur < cap - 1e-6)
  ) {
    rt.baseUspInCharge[opName] = (rt.baseUspInCharge[opName] ?? 0) + baseUsp;
    const ledger = (rt.baseUspSourcesInCharge[opName] ??= {
      netSpSpent: 0,
      spConvert: 0,
      battleExtra: 0,
      combo: 0,
      refund: 0,
    });
    if (source === "sp_convert") ledger.spConvert += baseUsp;
    else if (source === "combo") ledger.combo += baseUsp;
    else if (source === "refund") ledger.refund += baseUsp;
    else ledger.battleExtra += baseUsp;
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

export function distributeTeamSpUltCharge(
  rt: SimRuntime,
  netSpSpent: number,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  triggeredBattleCast = true,
  inChargeAxis = true
): void {
  if (netSpSpent > 0) {
    const primaryCarryName = resolvePrimaryCarryLoadout(squad).operatorName;
    const baseTeamUsp = (netSpSpent / 100) * 6.5;
    for (const s of squad) {
      const nm = s.operatorName;
      const p = panels[nm];
      if (!nm || !p || nm === "别礼") continue;
      const cur = rt.ultEnergy[nm] ?? 0;
      const cap = rt.ultMax[nm] ?? 100;
      const isPrimary = nm === primaryCarryName;
      if (
        !isInEnhancementUltLock(rt, nm) &&
        (rt.ultCdReadyAt[nm] ?? 0) === 0 &&
        (!isPrimary || inChargeAxis || cur < cap - 1e-6)
      ) {
        const ledger = (rt.baseUspSourcesInCharge[nm] ??= {
          netSpSpent: 0,
          spConvert: 0,
          battleExtra: 0,
          combo: 0,
          refund: 0,
        });
        ledger.netSpSpent += netSpSpent;
      }
      addUltEnergy(
        rt,
        nm,
        baseTeamUsp,
        p,
        inChargeAxis,
        isPrimary,
        "sp_convert"
      );
    }
  }
  if (triggeredBattleCast) {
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

export function addPoiseDamage(
  rt: SimRuntime,
  rawPoise: number,
  panel: OperatorPanelStats,
  squadHasSweetpie: boolean
): void {
  if (rawPoise <= 0 || rt.staggerUntil > rt.t) return;
  const effPoise = rawPoise * (1 + panel.poiseBonus);
  rt.poiseCurrent += effPoise;
  if (rt.poiseCurrent >= rt.poiseMax) {
    rt.poiseCurrent = 0;
    rt.staggerUntil = rt.t + 8.0;
    rt.finisherAvailable = true;
    rt.recentEvents.add("poiseknot");
    if (squadHasSweetpie && rt.sweetpieHoneyCdUntil <= rt.t) {
      rt.sweetpieFoodOnField += 1;
      rt.sweetpieHoneyCdUntil = rt.t + 20.0;
    }
  }
}

export function tryTriggerJueClusterStrike(
  rt: SimRuntime,
  squad: readonly OperatorCombatLoadout[],
  panels: Record<string, OperatorPanelStats>,
  target: EnemyTargetConfig
): { damage: number; unlockedP2: boolean } | null {
  if (rt.jueArrayUntil <= rt.t || rt.jueClusterHits >= 2) return null;
  const jueLoadout = squad.find((s) => s.operatorName === "诀");
  const juePanel = panels["诀"];
  if (!jueLoadout || !juePanel) return null;

  const jueSkills = compileOperatorSkillSpec(jueLoadout, juePanel);
  rt.jueClusterHits += 1;
  if ((jueLoadout.potential ?? 0) >= 5 && (rt.comboReadyAt["诀"] ?? 0) > rt.t) {
    rt.comboReadyAt["诀"] = rt.t + (rt.comboReadyAt["诀"] - rt.t) * 0.7;
  }
  const unlockedP2 = rt.jueClusterHits >= 2;
  if (unlockedP2) {
    rt.jueP2Ready = true;
    rt.jueP2WindowUntil = rt.t + 15.0;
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
    skillMult: jueSkills.jue_cluster_mult,
    skillKind: "ult",
  });
  return { damage: brk.expectedDamage, unlockedP2 };
}

export function checkComboTriggerReady(
  rt: SimRuntime,
  opName: string,
  panels: Record<string, OperatorPanelStats>
): string | null {
  if (opName === "洛茜" && rt.rossiCombo2Until > rt.t + 0.01) {
    return "燎影时刻二段精准衔接";
  }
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
        ? "2层寒冷/自然附着触发"
        : null;
    case "陈千语":
    case "明河":
      return ev.has("noguard") || rt.armorBreakStacks >= 1
        ? "破防状态触发"
        : null;
    case "弭弗":
      return rt.armorBreakStacks >= 3 ? "3层破防触发" : null;
    case "大潘":
      return rt.armorBreakStacks >= 4 ? "4层破防触发加料猛击" : null;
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
        ? "寒冷/灼热附着消耗触发墨龙"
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

export function describeMissingComboCondition(
  rt: SimRuntime,
  opName: string,
  panels: Record<string, OperatorPanelStats>
): string {
  switch (opName) {
    case "别礼":
      return `别礼「噬冬」需目标带有 ≥3 层寒冷附着（当前 ${
        rt.inflictElem === "Cryst" ? rt.inflictStacks : 0
      } 层）`;
    case "祀":
      return "祀「成竹在胸」需紧接在寒冷/灼热附着被消耗或吸收之后触发";
    case "汤汤":
      return "汤汤「河水，助我！」需刚施加寒冷附着或触发法术爆发";
    case "诀": {
      const stance = panels["诀"]?.activeStance ?? "阵诀 智";
      return stance === "阵诀 意"
        ? "诀（阵诀 意）连携需刚施加任意法术附着"
        : "诀（阵诀 智）连携需刚施加自然附着，或叠至 ≥2 层法术附着";
    }
    case "庄方宜":
    case "艾维文娜":
      return `${opName}连携需主控重击命中且目标处于电磁附着或导电状态`;
    case "佩丽卡":
      return "佩丽卡「闪链」需紧接在主控普攻重击（终结一击）之后触发";
    case "弧光":
      return "弧光「鸣雷」需刚触发或消耗导电状态";
    case "莱万汀":
      return "莱万汀「沸腾」需目标处于燃烧或腐蚀状态";
    case "卡缪":
      return "卡缪连携需刚消耗或吸收灼热附着";
    case "伊冯":
      return "伊冯连携需主控重击命中处于冻结状态的目标";
    case "埃特拉":
      return "埃特拉连携需目标处于冻结状态";
    case "赛希":
      return "赛希连携需先开启战技支援晶体并由主控完成 2 次重击耗尽晶体";
    case "洁尔佩塔":
      return "洁尔佩塔连携需刚触发法术异常状态";
    case "梨诺":
      return rt.liinoSingingUntil <= rt.t && rt.liinoHighSongUntil <= rt.t
        ? "梨诺连携需先开启战技/终结技进入演唱或高歌姿态"
        : "梨诺连携需在演唱姿态下触发法术异常或附着消耗";
    case "小刻":
      return rt.sweetpieWeaponsHeld <= 0
        ? "小刻手中武器已投空，需先拾取场地武器后再触发连携"
        : "小刻连携需刚施加自然附着或触发法术爆发";
    case "提弗洛斯":
      return `提弗洛斯连携需攒满 8 点启示（当前 ${rt.typhoeaRev}/8）`;
    case "骏卫":
      return "骏卫连携需刚通过猛击或碎甲消耗敌方破防层数";
    case "黎风":
      return "黎风连携需主控重击命中处于碎甲或物理脆弱状态的目标";
    case "陈千语":
    case "明河":
      return `${opName}连携需目标带有 ≥1 层破防状态`;
    case "弭弗":
      return `弭弗连携需目标叠至 ≥3 层破防状态（当前 ${rt.armorBreakStacks} 层）`;
    case "大潘":
      return `大潘「加料！」需目标叠满 4 层破防状态（当前 ${rt.armorBreakStacks} 层）`;
    case "洛茜":
      return `洛茜「燎影时刻」需目标同时带有破防与法术附着（当前破防 ${rt.armorBreakStacks} 层 / 附着 ${rt.inflictStacks} 层）`;
    case "管理员":
      return "管理员「锁闭序列」需紧接在友方连携技命中之后触发";
    case "狼卫":
      return "狼卫连携需刚施加任意法术附着";
    case "萤石":
      return "萤石连携需目标带有 ≥2 层寒冷或自然附着";
    case "米米诺":
      return "米米诺连携需目标黏附守备单元且受到定身/冻结控制";
    default:
      return `${opName}连携需满足前置重击或异常状态触发条件`;
  }
}

export function initRuntime(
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
    stepSpOverflow: 0,
    stepCrossElemWiped: null,
    comboTriggers: 0,
    reactionTriggers: 0,
    microTechTriggers: 0,
    ultEnergy,
    ultMax,
    baseUspInCharge,
    baseUspSourcesInCharge: {},
    ultReadyAt,
    ultOverflowPct,
    comboReadyAt,
    ultCdReadyAt,
    sweetpieHotNature: 0,
    sweetpieWeaponsHeld: 3,
    sweetpieWeaponsOnField: 0,
    sweetpieFoodOnField: 0,
    sweetpieHoneyCdUntil: 0,
    laevatMolten: 0,
    laevatUltUntil: 0,
    laevatIgnoreFireUntil: 0,
    laevatIgnoreFireVal: 20,
    typhoeaRev: 4,
    typhoeaArrows: 0,
    typhoeaUltRainCharges: 0,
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
    pograniSpBank: 0,
    mifuStage: 1,
    mifuStageUntil: 0,
    mingheEnhancedUntil: 0,
    mingheYinleiStacks: 0,
    mingheYinleiUntil: 0,
    mingheOmniConductUntil: 0,
    endminCrystal: false,
    rossiCombo2Until: 0,
    rossiClawMarkUntil: 0,
    rossiClawTickedUntil: 0,
    juePrisonUntil: 0,
    jueArrayUntil: 0,
    jueClusterHits: 0,
    jueP2Ready: false,
    jueP2WindowUntil: 0,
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
    purrcheCounterUntil: 0,
    dapanPrepCharges: 0,
    dapanPrepUntil: 0,
    chenSlashStacks: 0,
    chenSlashUntil: 0,
    antalLastTrigger: null,
    lifengComboBuff: false,
    lastriteInfusionUntil: 0,
    xaihiCrystalCharges: 0,
    yvonneInstantHeavy: false,
    yvonneUltUntil: 0,
    yvonneUltStacks: 0,
    yvonneUltStage: 0,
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
}

export function cloneSimRuntime(rt: SimRuntime): SimRuntime {
  const baseUspSourcesInCharge: Record<string, RuntimeChargeSourceLedger> = {};
  for (const [k, v] of Object.entries(rt.baseUspSourcesInCharge)) {
    baseUspSourcesInCharge[k] = { ...v };
  }
  return {
    ...rt,
    stepCrossElemWiped: rt.stepCrossElemWiped
      ? { ...rt.stepCrossElemWiped }
      : null,
    ultEnergy: { ...rt.ultEnergy },
    ultMax: { ...rt.ultMax },
    baseUspInCharge: { ...rt.baseUspInCharge },
    baseUspSourcesInCharge,
    ultReadyAt: { ...rt.ultReadyAt },
    ultOverflowPct: { ...rt.ultOverflowPct },
    comboReadyAt: { ...rt.comboReadyAt },
    ultCdReadyAt: { ...rt.ultCdReadyAt },
    yuzhongNextComboBonus: { ...rt.yuzhongNextComboBonus },
    hongyuanNextSkillBonus: { ...rt.hongyuanNextSkillBonus },
    selfAtkBuffs: [...rt.selfAtkBuffs],
    teamAtkBuffs: [...rt.teamAtkBuffs],
    selfDmgBuffs: [...rt.selfDmgBuffs],
    teamDmgBuffs: [...rt.teamDmgBuffs],
    teamAmpBuffs: [...rt.teamAmpBuffs],
    enemyVulnDebuffs: [...rt.enemyVulnDebuffs],
    enemyResShreds: [...rt.enemyResShreds],
    selfArtsIntBuffs: [...rt.selfArtsIntBuffs],
    selfCritRateBuffs: [...rt.selfCritRateBuffs],
    selfCritDmgBuffs: [...rt.selfCritDmgBuffs],
    nextComboStacks: { ...rt.nextComboStacks },
    nextBattleStacks: { ...rt.nextBattleStacks },
    disasterSuitUsed: { ...rt.disasterSuitUsed },
    windStacks: { ...rt.windStacks },
    recentEvents: new Set(rt.recentEvents),
  };
}

export function settleExpiredJsspsiInk(rt: SimRuntime, force = false): number {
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

export function advanceTime(rt: SimRuntime, dt: number): void {
  if (dt <= 0) return;
  const comboSpeedForZhuang = rt.zhuangUltUntil > rt.t ? 4 : 1;
  if (comboSpeedForZhuang > 1 && rt.comboReadyAt["庄方宜"] > rt.t) {
    rt.comboReadyAt["庄方宜"] = Math.max(
      rt.t,
      rt.comboReadyAt["庄方宜"] - dt * (comboSpeedForZhuang - 1)
    );
  }
  rt.t = Math.round((rt.t + dt) * 100) / 100;
  if (rt.mifuStage > 1 && rt.mifuStageUntil > 0 && rt.t >= rt.mifuStageUntil) {
    rt.mifuStage = 1;
    rt.mifuStageUntil = 0;
  }
  if (rt.yvonneUltUntil > 0 && rt.t >= rt.yvonneUltUntil) {
    rt.yvonneUltUntil = 0;
    rt.yvonneUltStacks = 0;
    rt.yvonneUltStage = 0;
  }
  const regen = dt * SP_NATURAL_REGEN_PER_SEC;
  if (rt.sp + regen > 300) {
    rt.stepSpOverflow += rt.sp + regen - 300;
  }
  rt.sp = Math.min(300, rt.sp + regen);
  rt.spRecovered += regen;
}

export function collectEnemyBadges(rt: SimRuntime): string[] {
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
  if (rt.mingheYinleiStacks > 0 && rt.mingheYinleiUntil > rt.t) {
    out.push(`殷雷 ${rt.mingheYinleiStacks}/12层`);
  }
  if (rt.rossiClawMarkUntil > rt.t) {
    out.push("爪印斫痕 (流血+物/火易伤)");
  }
  for (const v of activeEffects(rt.enemyVulnDebuffs, rt.t)) {
    out.push(`${v.label} +${(v.value * 100).toFixed(0)}%`);
  }
  return out;
}

function formatCompactPool(dmg: number): string {
  if (dmg >= 10000) {
    return `${(dmg / 10000).toFixed(dmg >= 100000 ? 0 : 1)}万`;
  }
  if (dmg >= 1000) {
    return `${(dmg / 1000).toFixed(1)}k`;
  }
  return String(Math.max(0, Math.round(dmg)));
}

const HUD_ELEM_ACCENT: Record<CombatElement, string> = {
  Physical: "#cbd5e1",
  Fire: "#ff5e36",
  Pulse: "#facc15",
  Cryst: "#25d0e4",
  Natural: "#9be13b",
};

/**
 * Captures every active operator personal mechanism gauge, transformed skill icon,
 * active Ultimate duration, 诀 Phase-2 cluster/window state, and HUD buff chips
 * directly from `SimRuntime` at the end of a step.
 */
export function snapshotStepHudState(
  rt: SimRuntime,
  squad: readonly OperatorCombatLoadout[],
  mainControlOp?: string
): StepHudSnapshot {
  const now = rt.t;
  const mechanisms: OperatorMechanismBadge[] = [];
  const activeUltDurations: StepHudSnapshot["activeUltDurations"] = {};
  const battleSkillOverride: StepHudSnapshot["battleSkillOverride"] = {};
  const hudBuffChips: ActiveBuffChip[] = [];

  const poisePct =
    rt.staggerUntil > now
      ? 100
      : Math.max(
          0,
          Math.min(100, (rt.poiseCurrent / Math.max(1, rt.poiseMax)) * 100)
        );

  let jueP2: JueP2HudState | undefined;
  if (squad.some((s) => s.operatorName === "诀")) {
    if (rt.jueP2Ready && rt.jueP2WindowUntil > now) {
      jueP2 = {
        active: true,
        clusterHits: 2,
        p2Ready: true,
        windowRemainSec: Math.max(0, rt.jueP2WindowUntil - now),
        windowTotalSec: 15,
      };
    } else if (rt.jueArrayUntil > now) {
      const hits = Math.min(2, Math.max(0, rt.jueClusterHits)) as 0 | 1 | 2;
      jueP2 = {
        active: true,
        clusterHits: hits,
        p2Ready: hits >= 2,
        windowRemainSec: Math.max(0, rt.jueArrayUntil - now),
        windowTotalSec: 20,
      };
    }
  }

  for (const slot of squad) {
    const nm = slot.operatorName;
    const op = COMBAT_CATALOG.operators[nm];
    if (!op) continue;
    const battleIcon = op.skills.battle.icon;
    const subBattleIcon =
      op.skills.battle.subSkills.find((s) => s.icon)?.icon ?? battleIcon;
    const comboIcon = op.skills.combo.icon;
    const ultIcon = op.skills.ultimate.icon;

    switch (nm) {
      case "祀": {
        if (rt.jsspsiInkUntil > now) {
          const rem = rt.jsspsiInkUntil - now;
          mechanisms.push({
            operatorName: nm,
            label: rt.jsspsiSoulActive ? "墨魂笔意" : "笔意真伤",
            valueText: formatCompactPool(rt.jsspsiInkRecordedPool),
            remainSec: rem,
            totalSec: 20,
            icon: battleIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
          if (rt.jsspsiStage === "qimo" || rt.jsspsiStage === "shoubi") {
            battleSkillOverride[nm] = {
              icon: subBattleIcon,
              label: rt.jsspsiStage === "shoubi" ? "收笔" : "起墨",
              highlight: true,
            };
          }
        }
        const inkAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:jsspsi_cryst"
        );
        if (inkAmp) {
          activeUltDurations[nm] = {
            remainSec: inkAmp.expiresAt - now,
            totalSec: 12,
            label: "墨龙增幅",
          };
        }
        break;
      }
      case "莱万汀": {
        if (rt.laevatMolten > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "熔火",
            valueText: `${rt.laevatMolten}/4`,
            stacks: rt.laevatMolten,
            maxStacks: 4,
            icon: battleIcon,
            element: "Fire",
            isPrimaryGauge: true,
          });
        }
        if (rt.laevatMolten >= 4 || rt.laevatUltUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: rt.laevatMolten >= 4 ? "满熔火焚灭" : "魔剑焚灭",
            highlight: true,
          };
        }
        if (rt.laevatUltUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.laevatUltUntil - now,
            totalSec: 15,
            label: "黄昏魔剑",
          };
        }
        if (rt.laevatIgnoreFireUntil > now) {
          hudBuffChips.push({
            id: "laevat-ignore-res",
            label: "灼心无视20火抗",
            icon: battleIcon,
            remainSec: rt.laevatIgnoreFireUntil - now,
            totalSec: 20,
            accent: "#ff5e36",
          });
        }
        break;
      }
      case "庄方宜": {
        if (rt.zhuangSwords > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "青霆剑",
            valueText: `${rt.zhuangSwords}柄`,
            stacks: rt.zhuangSwords,
            maxStacks: 9,
            icon: battleIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        if (rt.zhuangFreeBattleReady) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "免耗3剑惊霆",
            highlight: true,
          };
        }
        if (rt.zhuangUltUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.zhuangUltUntil - now,
            totalSec: 15,
            label: "天理合真",
          };
        }
        break;
      }
      case "提弗洛斯": {
        mechanisms.push({
          operatorName: nm,
          label: "启示",
          valueText: `${rt.typhoeaRev}/8`,
          stacks: rt.typhoeaRev,
          maxStacks: 8,
          icon: comboIcon,
          element: "Natural",
          isPrimaryGauge: true,
        });
        if (rt.typhoeaArrows > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "猎矢",
            valueText: `${rt.typhoeaArrows}矢`,
            stacks: rt.typhoeaArrows,
            maxStacks: 4,
            icon: battleIcon,
            element: "Natural",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "汤汤": {
        if (rt.tangVortex > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "涡流",
            valueText: `${rt.tangVortex}/2`,
            stacks: rt.tangVortex,
            maxStacks: 2,
            icon: comboIcon,
            element: "Cryst",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        if (rt.tangGraphicUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.tangGraphicUntil - now,
            totalSec: 4,
            label: "古老图形",
          };
        }
        break;
      }
      case "别礼": {
        if (rt.lastriteInfusionUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "低温灌注",
            valueText: "灌注",
            remainSec: rt.lastriteInfusionUntil - now,
            totalSec: 15,
            icon: battleIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "小刻": {
        if (rt.sweetpieHotNature > 0 || nm === mainControlOp) {
          mechanisms.push({
            operatorName: nm,
            label: "热切天性",
            valueText: `${rt.sweetpieHotNature}/3`,
            stacks: rt.sweetpieHotNature,
            maxStacks: 3,
            icon: battleIcon,
            element: "Natural",
            isPrimaryGauge: true,
          });
        }
        mechanisms.push({
          operatorName: nm,
          label: "武器库",
          valueText: `${rt.sweetpieWeaponsHeld}/3`,
          stacks: rt.sweetpieWeaponsHeld,
          maxStacks: 3,
          icon: comboIcon,
          element: "Natural",
          isPrimaryGauge: nm === mainControlOp,
        });
        break;
      }
      case "骏卫": {
        if (rt.pograniOaths > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "铁誓",
            valueText: `${rt.pograniOaths}/5`,
            stacks: rt.pograniOaths,
            maxStacks: 5,
            icon: ultIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "艾维文娜": {
        if (rt.avywenLances > 0 || rt.avywenStrongLance) {
          mechanisms.push({
            operatorName: nm,
            label: rt.avywenStrongLance ? "强雷枪" : "雷枪",
            valueText: rt.avywenStrongLance
              ? `${rt.avywenLances}+强`
              : `${rt.avywenLances}支`,
            stacks: rt.avywenLances,
            maxStacks: 6,
            icon: comboIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "卡缪": {
        if (rt.camilleBloodStacks > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "血涌",
            valueText: `${rt.camilleBloodStacks}/5`,
            stacks: rt.camilleBloodStacks,
            maxStacks: 5,
            icon: comboIcon,
            element: "Fire",
            isPrimaryGauge: true,
          });
        }
        if (rt.camilleHuntReadyUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "追猎",
            highlight: true,
          };
          activeUltDurations[nm] = {
            remainSec: rt.camilleHuntReadyUntil - now,
            totalSec: 12,
            label: "追猎窗口",
          };
        }
        break;
      }
      case "弭弗": {
        const curStage =
          rt.mifuStage > 1 && rt.mifuStageUntil > now ? rt.mifuStage : 1;
        if (curStage > 1 || nm === mainControlOp) {
          const stName =
            curStage === 3 ? "开天" : curStage === 2 ? "追形" : "断云";
          const stIcon =
            curStage === 3
              ? (op.skills.battle.subSkills[2]?.icon ??
                "/images/skills/icon_skill_mifu_03.png")
              : curStage === 2
                ? (op.skills.battle.subSkills[1]?.icon ??
                  "/images/skills/icon_skill_mifu_02.png")
                : battleIcon;
          mechanisms.push({
            operatorName: nm,
            label: "清波三艺",
            valueText: stName,
            stacks: curStage,
            maxStacks: 3,
            ...(curStage > 1
              ? { remainSec: rt.mifuStageUntil - now, totalSec: 12 }
              : {}),
            icon: stIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
          if (curStage > 1) {
            battleSkillOverride[nm] = {
              icon: stIcon,
              label: stName,
              highlight: true,
            };
          }
        }
        break;
      }
      case "明河": {
        if (rt.mingheYinleiStacks > 0 && rt.mingheYinleiUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "殷雷",
            valueText: `${rt.mingheYinleiStacks}/12`,
            stacks: rt.mingheYinleiStacks,
            maxStacks: 12,
            icon: ultIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
        }
        if (rt.mingheEnhancedUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "奔霆就绪",
            valueText: "奔霆",
            remainSec: rt.mingheEnhancedUntil - now,
            totalSec: 15,
            icon: subBattleIcon,
            element: "Pulse",
            isPrimaryGauge: true,
          });
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "奔霆",
            highlight: true,
          };
        }
        break;
      }
      case "洛茜": {
        if (rt.rossiCombo2Until > now) {
          mechanisms.push({
            operatorName: nm,
            label: "燎影二段",
            valueText: "二段",
            remainSec: rt.rossiCombo2Until - now,
            totalSec: 4.5,
            icon: comboIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        if (rt.rossiClawMarkUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "爪印斫痕",
            valueText: "斫痕",
            remainSec: rt.rossiClawMarkUntil - now,
            totalSec: 25,
            icon: battleIcon,
            element: "Fire",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        break;
      }
      case "噗切娜": {
        if (rt.purrcheCounterUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "头槌反击",
            highlight: true,
          };
        }
        break;
      }
      case "梨诺": {
        if (rt.liinoHighSongUntil > now) {
          activeUltDurations[nm] = {
            remainSec: rt.liinoHighSongUntil - now,
            totalSec: 15,
            label: "高歌姿态",
          };
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "姿态中止",
            highlight: true,
          };
        } else if (rt.liinoSingingUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "演唱姿态",
            valueText: "演唱",
            remainSec: Math.min(30, rt.liinoSingingUntil - now),
            totalSec: 30,
            icon: battleIcon,
            element: "Pulse",
            isPrimaryGauge: nm === mainControlOp,
          });
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "姿态中止",
            highlight: false,
          };
        }
        break;
      }
      case "伊冯": {
        if (rt.yvonneUltUntil > now) {
          mechanisms.push({
            operatorName: nm,
            label: "小嘀嗒叠暴",
            valueText: `${rt.yvonneUltStacks}/10`,
            stacks: rt.yvonneUltStacks,
            maxStacks: 10,
            remainSec: rt.yvonneUltUntil - now,
            totalSec: 7,
            icon: ultIcon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
          activeUltDurations[nm] = {
            remainSec: rt.yvonneUltUntil - now,
            totalSec: 7,
            label: "冷冻射手",
          };
        } else if (rt.yvonneInstantHeavy) {
          mechanisms.push({
            operatorName: nm,
            label: "科技连击",
            valueText: "瞬重",
            stacks: 1,
            maxStacks: 1,
            icon: op.skills.attack.icon,
            element: "Cryst",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "赛希": {
        if (rt.xaihiCrystalCharges > 0) {
          mechanisms.push({
            operatorName: nm,
            label: "支援晶体",
            valueText: `${rt.xaihiCrystalCharges}/2`,
            stacks: rt.xaihiCrystalCharges,
            maxStacks: 2,
            icon: battleIcon,
            element: "Cryst",
          });
        }
        const seraphAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:seraph_ult"
        );
        if (seraphAmp) {
          activeUltDurations[nm] = {
            remainSec: seraphAmp.expiresAt - now,
            totalSec: 12,
            label: "栈溢出",
          };
        }
        break;
      }
      case "安塔尔": {
        const antalAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:antal_ult"
        );
        if (antalAmp) {
          activeUltDurations[nm] = {
            remainSec: antalAmp.expiresAt - now,
            totalSec: 12,
            label: "超频时刻",
          };
        }
        break;
      }
      case "洁尔佩塔": {
        const agVul = activeEffects(rt.enemyVulnDebuffs, now).find(
          (b) => b.id === "vuln:aglina_ult"
        );
        if (agVul) {
          activeUltDurations[nm] = {
            remainSec: agVul.expiresAt - now,
            totalSec: 8,
            label: "重力场",
          };
        }
        break;
      }
      case "米米诺": {
        if (rt.miminoUnitUntil > now) {
          battleSkillOverride[nm] = {
            icon: subBattleIcon,
            label: "区域肃清",
            highlight: true,
          };
        }
        const miminoAmp = activeEffects(rt.teamAmpBuffs, now).find(
          (b) => b.id === "amp:mimino_phy"
        );
        if (miminoAmp) {
          activeUltDurations[nm] = {
            remainSec: miminoAmp.expiresAt - now,
            totalSec: 15,
            label: "守备增幅",
          };
        }
        break;
      }
      case "管理员": {
        if (rt.endminCrystal) {
          mechanisms.push({
            operatorName: nm,
            label: "源石结晶",
            valueText: "结晶",
            stacks: 1,
            maxStacks: 1,
            icon: comboIcon,
            element: "Physical",
            isPrimaryGauge: true,
          });
        }
        break;
      }
      case "诀": {
        if (jueP2?.active) {
          mechanisms.push({
            operatorName: nm,
            label: jueP2.p2Ready ? "破晦诀明" : "破晦集束",
            valueText: jueP2.p2Ready ? "二段" : `${jueP2.clusterHits}/2`,
            stacks: jueP2.clusterHits,
            maxStacks: 2,
            remainSec: jueP2.windowRemainSec,
            totalSec: jueP2.windowTotalSec,
            icon:
              op.skills.ultimate.subSkills.find((s) => s.icon)?.icon ?? ultIcon,
            element: "Natural",
            isPrimaryGauge: nm === mainControlOp,
          });
        }
        break;
      }
    }
  }

  // Team / Main-Control 连击 & Suit / Amp / Self Buff Chips Underneath Cyan HP Bar
  if (rt.lifengComboBuff) {
    hudBuffChips.push({
      id: "combo-enhance",
      label: "连击（下次战技+30% / 终结+20%）",
      icon: "/images/status/icon_term_ba_combo.png",
      remainSec: 15,
      totalSec: 15,
      accent: "#ebe028",
    });
  }

  const mainOp = mainControlOp ?? squad[0]?.operatorName ?? "";
  for (const slot of squad) {
    const nm = slot.operatorName;
    const op = COMBAT_CATALOG.operators[nm];
    if (!op) continue;
    const yinglong = rt.nextComboStacks[nm] ?? 0;
    if (yinglong > 0 && (nm === mainOp || hudBuffChips.length < 5)) {
      hudBuffChips.push({
        id: `yinglong-${nm}`,
        label: `${nm} 应龙之锐 (${yinglong}层)`,
        icon: op.skills.combo.icon,
        stackText: String(yinglong),
        remainSec: 15,
        totalSec: 15,
        accent: HUD_ELEM_ACCENT[op.element],
      });
    }
    const bonecrush = rt.nextBattleStacks[nm] ?? 0;
    if (bonecrush > 0) {
      hudBuffChips.push({
        id: `bonecrush-${nm}`,
        label: `${nm} 碾骨重压 (${bonecrush}层)`,
        icon: op.skills.battle.icon,
        stackText: String(bonecrush),
        remainSec: 15,
        totalSec: 15,
        accent: "#e3c19a",
      });
    }
  }

  for (const amp of activeEffects(rt.teamAmpBuffs, now)) {
    const ownerOp = amp.owner ? COMBAT_CATALOG.operators[amp.owner] : undefined;
    hudBuffChips.push({
      id: amp.id,
      label: `${amp.label} +${Math.round(amp.value * 100)}%`,
      icon: ownerOp?.skills.ultimate.icon ?? "/images/status/icon_term_ba_combo.png",
      remainSec: amp.expiresAt - now,
      totalSec: 12,
      accent:
        amp.element && amp.element !== "All" && amp.element !== "Spell"
          ? HUD_ELEM_ACCENT[amp.element]
          : "#38bdf8",
    });
  }

  for (const td of activeEffects(rt.teamDmgBuffs, now)) {
    if (hudBuffChips.length >= 7) break;
    const stackMatch = /\((\d+)层\)/.exec(td.label);
    hudBuffChips.push({
      id: td.id,
      label: `${td.label} +${Math.round(td.value * 100)}%`,
      icon: "/images/status/icon_term_ba_combo.png",
      stackText: stackMatch ? stackMatch[1] : undefined,
      remainSec: td.expiresAt - now,
      totalSec: 15,
      accent: "#ebe028",
    });
  }

  for (const sb of [
    ...activeEffects(rt.selfAtkBuffs, now),
    ...activeEffects(rt.selfDmgBuffs, now),
  ]) {
    if (hudBuffChips.length >= 8) break;
    if (sb.owner !== mainOp) continue;
    const ownerOp = COMBAT_CATALOG.operators[mainOp];
    const stackMatch = /\((\d+)层\)/.exec(sb.label);
    hudBuffChips.push({
      id: sb.id,
      label: `${sb.label} +${Math.round(sb.value * 100)}%`,
      icon: ownerOp?.skills.battle.icon ?? "/images/status/icon_term_ba_combo.png",
      stackText: stackMatch ? stackMatch[1] : undefined,
      remainSec: sb.expiresAt - now,
      totalSec: 15,
      accent: ownerOp ? HUD_ELEM_ACCENT[ownerOp.element] : "#cbd5e1",
    });
  }

  return {
    poisePct,
    mechanisms,
    activeUltDurations,
    battleSkillOverride,
    ...(jueP2 ? { jueP2 } : {}),
    hudBuffChips: hudBuffChips.slice(0, 7),
  };
}
