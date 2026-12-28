import type { OperatorId } from "#lib/domains/operators/operators.gen";
import type {
  Category,
  CluePolicy,
  FacilityLevels,
  GrowAllocation,
  MfgKind,
  ObjectiveMode,
  ObjectiveWeights,
  ProductionSummary,
  RoomLock,
  SolveOutput,
} from "./api.gen";

export * from "./api.gen";

export interface RosterSolverEntry {
  id: OperatorId;
  name: string;
  elite: number;
  latestSpaceshipSkillNodes?: string[];
}

export type DijiangSolveOutput = SolveOutput & {
  elapsed_ms?: number;
};

export interface DijiangConfig {
  levels: FacilityLevels;
  mfg: [MfgKind, MfgKind];
  grow: GrowAllocation;
  priority: Category[];
  objective: ObjectiveMode;
  weights: ObjectiveWeights;
  assist: boolean;
  cluePolicy: CluePolicy;
  locks: RoomLock[];
}

export interface GrowDailyEqHoursByKind {
  crystal: number;
  fungus: number;
  mineral: number;
}

export interface VerifiedDijiangOutput {
  opExpDaily: number;
  wpExpDaily: number;
  clueDaily: number;
  growLevel: number;
  growDailyEqHoursByKind: GrowDailyEqHoursByKind;
  growDailyEqHoursTotal: number;
  production: ProductionSummary;
}
