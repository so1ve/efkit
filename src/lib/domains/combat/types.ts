import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type {
  DerivedMovePolicyMode, Elem, GearScope, HudEnemyMarker, HudFieldOverlay,
  InstructionActionKind, ProgramInstruction, RoleIntent, ScenarioMode,
  SectionKind, SlotLoadoutInput, TargetConditions, TargetInput, TierKey,
} from "./api.gen";
export * from "./api.gen";

export type CombatElement = Elem;
export type ProgressionSource = "roster" | "benchmark_01" | "benchmark_56" | "custom";
export type TargetCount = 1 | 2 | 3 | 4;
export type SceneConditions = Pick<TargetConditions,
  "enemyAttacks" | "enableFinisher" | "targetBelowHalfHp" | "allowTargetKill" | "assumeOverheal"
> & {
  pickupFootworkMs: number;
};
export type EnemyTargetConfig = Omit<TargetInput, "conditions"> & { conditions: SceneConditions };
export type GearOverrideSource = "locked" | "auto";

export interface CombatRosterEntry {
  readonly owned: boolean;
  readonly elite: number;
  readonly level: number;
  readonly skills: readonly [number, number, number, number];
  readonly weaponId: string;
  readonly weaponLevel: number;
}
export interface SlotUserInput {
  operatorId: OperatorId;
  level: number;
  elite: number;
  potential: 0 | 1 | 2 | 3 | 4 | 5;
  skillLevels: [number, number, number, number];
  weaponLevel: number;
  weaponRanks: [number, number, number];
  equipForge: 0 | 1 | 2 | 3;
  roleIntent: RoleIntent;
  weaponOverride: string | null;
  suitOverride: string | null;
  equipOverrides: [string | null, string | null, string | null, string | null];
  tacticalItemId: string | null;
  tacticalItemAuto: boolean;
  prebattlePotionId: string | null;
  prebattlePotionAuto: boolean;
  extraAtkPct: number;
  extraElemDmg: number;
  extraCritRate: number;
  extraCritDmg: number;
  extraUltCharge: number;
  extraArtsIntensity: number;
}
export interface ResolvedSlotLoadout extends Omit<SlotLoadoutInput, "operatorId"> {
  operatorId: OperatorId;
  weaponSource: GearOverrideSource;
  suitSource: GearOverrideSource;
  equipSources: [GearOverrideSource, GearOverrideSource, GearOverrideSource, GearOverrideSource];
  tacticalItemSource: GearOverrideSource;
  prebattlePotionSource: GearOverrideSource;
  userInput: SlotUserInput;
}
export type OperatorCombatLoadout = ResolvedSlotLoadout;

export interface CombatPlannerState {
  version: 10;
  presetId: string;
  scenario: ScenarioMode;
  hotBurstSeconds: number;
  timedSeconds: number;
  activeTier: TierKey;
  progressionSource: ProgressionSource;
  gearScope: GearScope;
  pinnedMainControl: OperatorId | null;
  squad: [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
  target: EnemyTargetConfig;
  derivedPolicies: Record<string, DerivedMovePolicyMode>;
  customProgram: ProgramInstruction[] | null;
}
export interface SimulatedTimelineStep {
  index: number;
  pressNumber: number | null;
  programIndex: number;
  slot: number;
  operatorId: OperatorId;
  controllerOperatorId?: OperatorId;
  action: InstructionActionKind;
  formId?: string;
  visualTag: string;
  iconKind: string;
  elemHint?: Elem;
  actionLabel: string;
  shortLabel: string;
  timeStart: number;
  timeEnd: number;
  cinematicSec: number;
  isOffField: boolean;
  spBefore: number;
  spAfter: number;
  spCost: number;
  directDamage: number;
  reactionDamage: number;
  followUpDamage: number;
  followUpOperatorId?: OperatorId;
  totalDamage: number;
  cumulativeDamage: number;
  ultPctAfter: [number, number, number, number];
  section: SectionKind;
  loopRound: number;
  cueBadge: string;
  enemyBadges: string[];
  coveredBuffs: string[];
  blockedReason?: string;
}
export interface StepEnemySnapshot {
  inflictElement: Elem | null;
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
  damagePoolAmount: number;
  damagePoolRemainSec: number;
  attachments: HudEnemyMarker[];
  fields: HudFieldOverlay[];
  vulnLabels: string[];
}
export interface OperatorMechanismBadge {
  slot: number;
  operatorId: OperatorId;
  element: Elem;
  label: string;
  valueText: string;
  iconSlot: string;
  stacks?: number;
  maxStacks?: number;
  remainSec?: number;
  totalSec?: number;
}
export interface UltP2HudState {
  slot: number;
  operatorId: OperatorId;
  active: boolean;
  ready: boolean;
  progressHits: number;
  remainSec: number;
  totalSec: number;
  label: string;
}
export interface StepHudSnapshot {
  mechanisms: OperatorMechanismBadge[];
  hudBuffChips: string[];
  activeUltDurations: Partial<Record<OperatorId, { label: string; remainSec: number; totalSec: number }>>;
  battleSkillOverride: Partial<Record<OperatorId, string>>;
  battleReadyByOp: Partial<Record<OperatorId, boolean>>;
  ultP2BySlot: Record<number, UltP2HudState>;
}
