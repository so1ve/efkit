import type { OperatorId } from "../operators.gen";

export type CombatElement = "Physical" | "Fire" | "Pulse" | "Cryst" | "Natural";
export type AttrKey = "str" | "agi" | "wisd" | "will";

export type RoleIntent = "auto" | "primary_core" | "sub_core" | "pure_support";
export type ResolvedRole = "primary_core" | "sub_core" | "pure_support";
export type StanceId = "default" | "wisd" | "will";

export type ProgressionSource =
  | "roster"
  | "benchmark_01"
  | "benchmark_56"
  | "custom";

export type GearScope = "keep_weapons" | "weapons_and_equips" | "locked_only";

export type ScenarioMode = "sustained" | "hot_burst" | "timed";

export type TierKey = "easy" | "standard" | "limit";

export type DerivedMovePolicyMode =
  | "auto"
  | "prefer"
  | "once_per_round"
  | "forbid";

export type InstructionActionKind =
  | "battle"
  | "combo"
  | "ultimate"
  | "ultimate_p2"
  | "plunge"
  | "pickup"
  | "hold";

export type HoldKind = "max_stacks" | "pool_settle" | "custom_duration" | "end_takeover";

export type CueConditionKind =
  | "on_ready"
  | "after_final_strike"
  | "at_inflict_stacks"
  | "at_break_stacks"
  | "inside_field"
  | "after_p2_open"
  | "immediate";

export type SectionKind =
  | "opener"
  | "charge_loop"
  | "charge_tail"
  | "burst_payoff";

export type ChargeStatusKind = "surplus" | "tight" | "deficit" | "no_target";

export type AuditSeverity = "error" | "warn" | "info";

/**
 * Legacy DnD orb visual kind kept for unified drag-ghost colors in `src/lib/dnd.ts`.
 */
export type TimelineActionKind =
  | "attack_chain"
  | "plunging_attack"
  | "battle_skill"
  | "liino_toggle"
  | "stance_cancel"
  | "combo_skill"
  | "ultimate_skill"
  | "ultimate_p2"
  | "field_pickup"
  | "wait_sp";

export interface DerivedPolicyMeta {
  key: string;
  operatorId: string;
  operatorName: string;
  title: string;
  detail: string;
}

export interface DerivedPolicyEntry {
  key: string;
  mode: DerivedMovePolicyMode;
}

export type TargetCount = 1 | 2 | 3 | 4;

export interface EnemyTargetConfig {
  enemyId: string;
  level: number;
  def: number;
  poise?: number;
  res: Record<CombatElement, number>;
  targetCount?: TargetCount;
}

export interface SlotLoadoutState {
  operatorId?: OperatorId | "";
  operatorName: string;
  level: number;
  elite: number;
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  skillLevels: [number, number, number, number];
  weaponId: string;
  weaponLevel: number;
  weaponRanks: [number, number, number];
  equipIds: [string, string, string, string];
  equipForge: 0 | 1 | 2 | 3;
  roleIntent: RoleIntent;
  weaponLocked: boolean;
  equipLocked: [boolean, boolean, boolean, boolean];
  lockedSuitId?: string | null;
  extraAtkPct: number;
  extraElemDmg: number;
  extraCritRate: number;
  extraCritDmg: number;
  extraUltCharge: number;
  extraArtsIntensity: number;
}

/** Alias used by Stage Canvas & Skill Rings components */
export type OperatorCombatLoadout = SlotLoadoutState;

export interface GearStatContributionReport {
  key: string;
  order: number;
  label: string;
  isPercent: boolean;
  equipVal: number;
  suitVal: number;
  weaponVal: number;
}

export interface OperatorPanelReport {
  operatorId: string;
  operatorName: string;
  element: CombatElement;
  mainAttr: AttrKey;
  subAttr: AttrKey;
  baseOpAtk: number;
  baseWeaponAtk: number;
  baseAtkTotal: number;
  baseHp: number;
  hp: number;
  equipDef: number;
  def: number;
  baseAttrs: [number, number, number, number];
  strVal: number;
  agiVal: number;
  wisdVal: number;
  willVal: number;
  mainStatVal: number;
  subStatVal: number;
  abilityAtkScalar: number;
  permanentAtkPct: number;
  flatAtk: number;
  panelAtk: number;
  critRate: number;
  critDmg: number;
  ultChargeEff: number;
  effectiveUltCost: number;
  potentialComboCdDelta: number;
  artsIntensity: number;
  comboCdReduction: number;
  poiseBonus: number;
  brokenDmgBonus: number;
  healOutputBonus: number;
  healTakenBonus: number;
  dmgTakenReduction: number;
  physRes: number;
  spellRes: number;
  normalAttackDmgBonus: number;
  battleSkillDmgBonus: number;
  comboSkillDmgBonus: number;
  ultSkillDmgBonus: number;
  allSkillDmgBonus: number;
  allDmgBonus: number;
  spellDmgBonus: number;
  elemDmgBonus: Record<CombatElement, number>;
  activeSuitId: string | null;
  activeSuitName: string | null;
  activeStance: string | null;
  stanceId?: StanceId;
  weaponSkillId: string;
  slot0CdReduceSec?: number;
  gearStatContributions?: GearStatContributionReport[];
}

export interface SlotRoleReport {
  slot: number;
  operatorId: string;
  operatorName: string;
  intent: RoleIntent;
  resolved: ResolvedRole;
  badge?: string;
}

export interface ComputePanelsRequest {
  squad: SlotLoadoutState[];
}

export interface PaletteMoveSpecReport {
  action: InstructionActionKind;
  formId?: string;
  label: string;
  needsMainControl?: boolean;
}

export interface OperatorPaletteReport {
  slot: number;
  operatorId: string;
  operatorName: string;
  moves: PaletteMoveSpecReport[];
  hasDamagePool: boolean;
  hasPlungeField: boolean;
}

export interface ComputePanelsResponse {
  ok: boolean;
  error?: string;
  panels: Array<OperatorPanelReport | null>;
  derivedPolicies: DerivedPolicyMeta[];
  resolvedRoles: SlotRoleReport[];
  paletteBySlot?: OperatorPaletteReport[];
}

export interface ProgramInstruction {
  id: string;
  slot: number;
  operatorId?: OperatorId | "";
  operatorName: string;
  action: InstructionActionKind;
  formId?: string;
  cue: CueConditionKind;
  cueValue: number;
  holdKind?: HoldKind;
  holdMs?: number;
  section: SectionKind;
  loopRound: number;
}

export interface SlotGearChoice {
  slot: number;
  operatorId: string;
  operatorName: string;
  weaponId: string;
  equipIds: [string, string, string, string];
  changedWeapon: boolean;
  changedEquips: boolean;
}

export interface SlotChargeReport {
  slot: number;
  operatorId: string;
  operatorName: string;
  status: ChargeStatusKind;
  label: string;
  actualEff: number;
  requiredEff: number;
  marginPctPoints: number;
  ultCost: number;
  ultCasts: number;
  limitingCastLabel: string;
  baseFromBattle: number;
  baseFromCombo: number;
  baseFromSpConvert: number;
  flatEnergy: number;
  acceptsSpConvert?: boolean;
}

export interface DamageBreakdownReport {
  hitLabel: string;
  element: CombatElement;
  isReaction: boolean;
  isFixedTrueDmg: boolean;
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

export interface CueInstructionReport {
  programIndex: number;
  pressNumber: number | null;
  id: string;
  slot: number;
  operatorId: string;
  operatorName: string;
  action: InstructionActionKind;
  formId: string;
  actionLabel: string;
  shortLabel: string;
  iconKind: string;
  cueBadge: string;
  section: SectionKind;
  loopRound: number;
  isOffField: boolean;
  isTailAdjustment: boolean;
  pressElapsedMs: number;
  releaseElapsedMs: number;
  pressCombatMs: number;
  releaseCombatMs: number;
  cinematicMs: number;
  spBefore: number;
  spAfter: number;
  spCost: number;
  spDeltaNote: string;
  ultPctAfter: [number, number, number, number];
  directDamage: number;
  reactionDamage: number;
  followUpDamage: number;
  followUpOperator?: string;
  totalDamage: number;
  cumulativeDamage: number;
  slackMs: number;
  enemyBadges: string[];
  coveredBuffs: string[];
  blockedReason?: string;
  coverageWarning?: string;
  primaryBreakdown?: DamageBreakdownReport;
  reactionBreakdown?: DamageBreakdownReport;
}

export interface CueSectionReport {
  key: string;
  kind: SectionKind;
  title: string;
  repeatCount: number;
  hasTailVariation: boolean;
  startElapsedMs: number;
  endElapsedMs: number;
  startCombatMs: number;
  endCombatMs: number;
  totalDamage: number;
  templateProgramIndices: number[];
  roundProgramIndices: number[][];
}

export interface ChainStageSpan {
  slot: number;
  operatorName: string;
  stageIndex: number;
  totalStages: number;
  isFinalStrike: boolean;
  isEnhancedForm: boolean;
  startElapsedMs: number;
  endElapsedMs: number;
  hitElapsedMs: number;
  hitCombatMs: number;
  damage: number;
}

export interface ActorActionSpan {
  slot: number;
  operatorName: string;
  programIndex: number | null;
  pressNumber: number | null;
  action: InstructionActionKind;
  label: string;
  isOffField: boolean;
  startElapsedMs: number;
  endElapsedMs: number;
  startCombatMs: number;
  endCombatMs: number;
}

export interface CinematicSpan {
  slot: number;
  operatorName: string;
  label: string;
  startElapsedMs: number;
  endElapsedMs: number;
  frozenCombatMs: number;
}

export interface HitTickReport {
  elapsedMs: number;
  combatMs: number;
  slot: number;
  operatorName: string;
  programIndex: number | null;
  label: string;
  element: CombatElement;
  damage: number;
  isAnchorHit: boolean;
  isReaction: boolean;
  isFixedTrueDmg: boolean;
  activeCoverages: string[];
  missedCoverages: string[];
}

export interface BuffCoverageSpan {
  key: string;
  label: string;
  category: string;
  ownerSlot: number | null;
  element: CombatElement | null;
  valueLabel: string;
  startElapsedMs: number;
  endElapsedMs: number;
  startCombatMs: number;
  endCombatMs: number;
}

export interface HudBadgeSpec {
  slot: number;
  operatorName: string;
  element: CombatElement;
  label: string;
  valueText: string;
  iconSlot: string;
  stacks?: number;
  maxStacks?: number;
  remainSec?: number;
  totalSec?: number;
}

export interface HudPromptSpec {
  slot: number;
  operatorName: string;
  remainSec: number;
  reason: string;
}

export interface HudUltWindowSpec {
  slot: number;
  operatorName: string;
  label: string;
  remainSec: number;
  totalSec: number;
}

export interface HudSkillReadySpec {
  slot: number;
  operatorName: string;
  battleReady: boolean;
  battleLabel: string;
  battleSpCost: number;
  p2Active: boolean;
  p2Ready: boolean;
  p2ProgressHits: number;
  p2RemainSec: number;
  p2TotalSec: number;
}

export interface HudEnemySnap {
  inflictElem: CombatElement | null;
  inflictStacks: number;
  armorBreakStacks: number;
  poiseRatio: number;
  staggerRemainSec: number;
  burningRemainSec: number;
  conductRemainSec: number;
  conductLevel: number;
  conductIsOmni?: boolean;
  frozenRemainSec: number;
  corruptRemainSec: number;
  corruptShred?: number;
  fractureRemainSec: number;
  fractureVuln?: number;
  damagePoolAmount: number;
  damagePoolRemainSec: number;
  hasOriginiumCrystal?: boolean;
  hasWaterField?: boolean;
  hasArcaneMatrix?: boolean;
}

export interface HudKeyframe {
  elapsedMs: number;
  combatMs: number;
  controllerSlot: number;
  sp: number;
  ultEnergy: [number, number, number, number];
  ultMax: [number, number, number, number];
  comboCdRemainSec: [number, number, number, number];
  prompts: HudPromptSpec[];
  medallions: HudBadgeSpec[];
  ultWindows?: HudUltWindowSpec[];
  skillStates?: HudSkillReadySpec[];
  enemy: HudEnemySnap;
}

export interface MultiLaneReport {
  totalElapsedMs: number;
  totalCombatMs: number;
  controllerChains: ChainStageSpan[];
  actorSpans: ActorActionSpan[];
  cinematicSpans: CinematicSpan[];
  hits: HitTickReport[];
  buffSpans: BuffCoverageSpan[];
  hudKeyframes: HudKeyframe[];
}

export interface OperatorContributionReport {
  slot: number;
  operatorId: string;
  operatorName: string;
  element: CombatElement;
  directDamage: number;
  reactionDamage: number;
  trueDamage: number;
  totalDamage: number;
  sharePct: number;
  attackChains: number;
  battleCasts: number;
  comboCasts: number;
  ultCasts: number;
}

export interface AuditIssueReport {
  severity: AuditSeverity;
  category: string;
  programIndex: number | null;
  pressNumber: number | null;
  operatorName: string | null;
  title: string;
  detail: string;
  suggestion: string;
}

export interface ResistanceTierEvalReport {
  grade: string;
  resValue: number;
  totalDamage: number;
  elapsedDps: number;
  combatDps: number;
}

export interface SkillMasteryEntryReport {
  skillIndex: number;
  slotKey: "attack" | "battle" | "combo" | "ultimate";
  slotLabel: string;
  skillName: string;
  priorityTier: number;
  tierLabel: string;
  casts: number;
  teamDpsGainPct: number;
  personalGainPct: number;
  isThresholdCritical: boolean;
  highlightNote: string;
}

export interface OperatorMasteryPriorityReport {
  slot: number;
  operatorId: string;
  operatorName: string;
  expression: string;
  fullM3TeamGainPct: number;
  skills: [
    SkillMasteryEntryReport,
    SkillMasteryEntryReport,
    SkillMasteryEntryReport,
    SkillMasteryEntryReport,
  ];
}

export interface TierSolutionReport {
  tier: TierKey;
  tierLabel: string;
  feasible: boolean;
  infeasibleReason?: string;
  cycleBadge: string;
  timingNote: string;
  mainControlSlot: number;
  mainControlOperatorId: string;
  mainControlOperator: string;
  resolvedRoles: SlotRoleReport[];
  squadLoadout: SlotGearChoice[];
  panels: OperatorPanelReport[];
  chargeBySlot: SlotChargeReport[];
  elapsedMs: number;
  combatMs: number;
  totalDamage: number;
  burstDamage: number;
  elapsedDps: number;
  combatDps: number;
  burstElapsedDps: number;
  hpCutPct: number;
  spConsumedTotal: number;
  spRecoveredTotal: number;
  spOverflowTotal: number;
  buttonPressCount: number;
  chargeRepeatCount: number;
  hasTailVariation: boolean;
  tightestSlackMs: number;
  program: ProgramInstruction[];
  sections: CueSectionReport[];
  cues: CueInstructionReport[];
  multiLane: MultiLaneReport;
  byOperator: OperatorContributionReport[];
  resistanceCurve: ResistanceTierEvalReport[];
  masteryBySlot?: OperatorMasteryPriorityReport[];
  issues: AuditIssueReport[];
}

export interface CombatSolveV2Request {
  squad: SlotLoadoutState[];
  target: EnemyTargetConfig;
  scenario: ScenarioMode;
  timedSeconds: number;
  gearScope: GearScope;
  pinnedMainControl: string | null;
  derivedPolicies: DerivedPolicyEntry[];
  pinnedProgram?: ProgramInstruction[];
}

export interface CombatSolveV2Response {
  ok: boolean;
  error?: string;
  tiers: TierSolutionReport[];
  pinnedSolution?: TierSolutionReport;
  derivedPolicies: DerivedPolicyMeta[];
  simsEvaluated: number;
  searchComplete: boolean;
}

export interface OperatorDiffRow {
  operatorId: string;
  operatorName: string;
  manualDamage: number;
  benchmarkDamage: number;
  deltaPct: number;
  manualUlts: number;
  benchmarkUlts: number;
}

export interface ProgramComparisonReport {
  manualElapsedDps: number;
  benchmarkElapsedDps: number;
  elapsedDpsDeltaPct: number;
  manualCombatDps: number;
  benchmarkCombatDps: number;
  manualTotalDamage: number;
  benchmarkTotalDamage: number;
  manualElapsedSec: number;
  benchmarkElapsedSec: number;
  manualPresses: number;
  benchmarkPresses: number;
  byOperator: OperatorDiffRow[];
  summaryNotes: string[];
}

export interface CombatReplayV2Request {
  squad: SlotLoadoutState[];
  target: EnemyTargetConfig;
  scenario: ScenarioMode;
  timedSeconds: number;
  mainControlOperatorId?: string;
  mainControlOperator: string;
  program: ProgramInstruction[];
  benchmarkProgram?: ProgramInstruction[];
}

export interface CombatReplayV2Response {
  ok: boolean;
  error?: string;
  report?: TierSolutionReport;
  comparison?: ProgramComparisonReport;
}

export interface ChargeGearTierRowReport {
  tierLabel: string;
  suitName: string;
  equipIds: [string, string, string, string];
  equipNames: [string, string, string, string];
  chargePieces: number;
  ultChargeEff: number;
  panelAtk: number;
  personalDamage: number;
  teamElapsedDps: number;
  relPersonalPct: number;
  relTeamPct: number;
  meetsRequirement: boolean;
  isCurrent: boolean;
}

export interface WeaponPotentialTierReport {
  potential: number;
  weaponRanks: [number, number, number];
  panelAtk: number;
  ultChargeEff: number;
  personalDamage: number;
  teamElapsedDps: number;
  relPersonalPct: number;
  relTeamPct: number;
  meetsCharge: boolean;
}

export interface WeaponTableRowReport {
  weaponId: string;
  weaponName: string;
  rarity: number;
  skillSummary: string;
  defaultPotential: number;
  isSignature: boolean;
  isRecommended: boolean;
  isCurrentWeapon: boolean;
  tiers: WeaponPotentialTierReport[];
}

export interface SuitTableRowReport {
  suitId: string;
  suitName: string;
  equipIds: [string, string, string, string];
  equipSummary: string;
  panelAtk: number;
  ultChargeEff: number;
  personalDamage: number;
  teamElapsedDps: number;
  relPersonalPct: number;
  relTeamPct: number;
  meetsCharge: boolean;
  isCurrent: boolean;
}

export interface PotentialLadderRowReport {
  label: string;
  potential: number;
  refine: number;
  note: string;
  effectiveUltCost: number;
  panelAtk: number;
  personalDamage: number;
  teamElapsedDps: number;
  relFromP0r1PersonalPct: number;
  relFromP0r1TeamPct: number;
  stepGainPct: number;
  isCurrent: boolean;
}

export interface CombatTablesV2Request {
  squad: SlotLoadoutState[];
  target: EnemyTargetConfig;
  scenario: ScenarioMode;
  timedSeconds: number;
  mainControlOperatorId?: string;
  mainControlOperator: string;
  focusSlot: number;
  program: ProgramInstruction[];
}

export interface CombatTablesV2Response {
  ok: boolean;
  error?: string;
  focusOperatorId: string;
  focusOperator: string;
  requiredChargeEff: number;
  chargeRows: ChargeGearTierRowReport[];
  weaponRows: WeaponTableRowReport[];
  suitRows: SuitTableRowReport[];
  potentialRows: PotentialLadderRowReport[];
}

/* --- Stage Canvas HUD Projection Types --- */

export interface OperatorMechanismBadge {
  operatorName: string;
  element: CombatElement;
  label: string;
  valueText: string;
  icon: string;
  isPrimaryGauge?: boolean;
  stacks?: number;
  maxStacks?: number;
  remainSec?: number;
  totalSec?: number;
}

export interface JueP2HudState {
  active: boolean;
  clusterHits: number;
  p2Ready: boolean;
  windowRemainSec: number;
  windowTotalSec: number;
}

export interface HudBuffChip {
  id: string;
  label: string;
  icon: string;
  accent: string;
  remainSec: number;
  totalSec: number;
  stackText?: string;
}

export interface StepHudSnapshot {
  mechanisms: OperatorMechanismBadge[];
  hudBuffChips: HudBuffChip[];
  jueP2?: JueP2HudState;
  activeUltDurations: Record<
    string,
    { label: string; remainSec: number; totalSec: number }
  >;
  battleSkillOverride: Record<
    string,
    { label: string; icon: string; highlight?: boolean }
  >;
  battleReadyByOp?: Record<string, boolean>;
}

export interface StepEnemySnapshot {
  inflictElement: Exclude<CombatElement, "Physical"> | null;
  inflictStacks: number;
  armorBreakStacks: number;
  isStaggered: boolean;
  isFrozen: boolean;
  isBurning: boolean;
  isConduct: boolean;
  isOmniConduct: boolean;
  conductLevel: number;
  isCorrupt: boolean;
  corruptResShred: number;
  fractureBonus: number;
  hasSiInkPool: boolean;
  siInkPoolText: string;
  hasTangWaterField: boolean;
  hasJueMatrix: boolean;
  hasJuePrison: boolean;
  hasEndminCrystal: boolean;
  hasFluoriteBomb: boolean;
  hasMiminoUnit: boolean;
  argentFlowYinleiStacks: number;
  hasRossiClaw: boolean;
  vulnLabels: string[];
}

export interface SimulatedTimelineStep {
  index: number;
  programIndex: number | null;
  operatorName: string;
  kind: TimelineActionKind;
  actionLabel: string;
  timeStart: number;
  timeEnd: number;
  spBefore: number;
  spAfter: number;
  totalDamage: number;
  cumulativeDamage: number;
  triggerSource: string;
  orbHint?: string;
  waitReason?: "sp" | "combo_cd" | "ink_settle";
  waitTargetOperator?: string;
  creditedFollowUpOperator?: string;
  creditedFollowUpDamage?: number;
  primaryBreakdown?: DamageBreakdownReport;
  reactionBreakdown?: DamageBreakdownReport;
  diag?: { forcedSpWaitSec?: number };
}
