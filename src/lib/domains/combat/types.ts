import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type { EquipForgeLevel, OperatorPotential } from "#lib/domains/operators/progression";
import type {
  DerivedMovePolicyMode, Elem, GearScope,
  ProgramInstruction, RoleIntent, ScenarioMode,
  SlotLoadoutInput, TargetConditions, TargetInput, TierKey,
} from "./api.gen";
export * from "./api.gen";

export type CombatElement = Elem;
export type ProgressionSource =
  | "roster"
  | "benchmark_01"
  | "benchmark_56"
  | "protocol_lv85"
  | "custom";
export type RosterStage = "actual" | "planned" | "maxed";
export type WeaponPoolMode = "all" | "owned";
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
  readonly potential?: OperatorPotential;
  readonly skills: readonly [number, number, number, number];
  readonly weaponId: string;
  readonly weaponLevel: number;
  readonly weaponRanks?: readonly [number, number, number];
  readonly equipIds?: readonly [string, string, string, string];
  readonly equipForge?: EquipForgeLevel;
}

export interface CombatWeaponEntry {
  readonly owned: boolean;
  readonly count?: number;
  readonly level: number;
  readonly ranks: readonly [number, number, number];
}

export interface CombatPlannedGoalOverlay {
  readonly elite: number;
  readonly level: number;
  readonly skills: readonly [number, number, number, number];
  readonly includeWeapon: boolean;
  readonly weaponId?: string;
  readonly weaponLevel?: number;
}

export type CombatPlannedGoalMap = Readonly<Partial<Record<OperatorId, CombatPlannedGoalOverlay>>>;

export type CombatWeaponMap = Readonly<Partial<Record<string, CombatWeaponEntry>>>;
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

export interface SavedSquadSnapshot {
  id: string;
  name: string;
  updatedAt: number;
  squad: [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
  scenario: ScenarioMode;
  hotBurstSeconds: number;
  timedSeconds: number;
  activeTier: TierKey;
  progressionSource: ProgressionSource;
  rosterStage: RosterStage;
  gearScope: GearScope;
  weaponPoolMode: WeaponPoolMode;
  weaponCopyStrict: boolean;
  pinnedMainControl: OperatorId | null;
  pinnedComboPriority: OperatorId[] | null;
  derivedPolicies: Record<string, DerivedMovePolicyMode>;
  customProgram: ProgramInstruction[] | null;
}

export interface CombatPlannerState {
  version: 11;
  presetId: string;
  scenario: ScenarioMode;
  hotBurstSeconds: number;
  timedSeconds: number;
  activeTier: TierKey;
  progressionSource: ProgressionSource;
  rosterStage: RosterStage;
  gearScope: GearScope;
  weaponPoolMode: WeaponPoolMode;
  weaponCopyStrict: boolean;
  pinnedMainControl: OperatorId | null;
  pinnedComboPriority: OperatorId[] | null;
  squad: [SlotUserInput, SlotUserInput, SlotUserInput, SlotUserInput];
  target: EnemyTargetConfig;
  derivedPolicies: Record<string, DerivedMovePolicyMode>;
  customProgram: ProgramInstruction[] | null;
  savedSquads: SavedSquadSnapshot[];
}
