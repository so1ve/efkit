export type Category = "clue" | "op_exp" | "wp_exp" | "grow";
export type MfgKind = "op_exp" | "wp_exp";
export type ObjectiveMode = "lexicographic" | "weighted";
export type ClueBalanceMode = "balanced16" | "balanced17" | "custom";
export type ClueSnipeMode = "zero_loss" | "light" | "strong";

export interface FacilityLevels {
  center: number;
  mfg1: number;
  mfg2: number;
  grow: number;
  guest: number;
}

export interface GrowAllocation {
  crystal: number;
  fungus: number;
  mineral: number;
}

export interface CluePolicy {
  mode: ClueBalanceMode;
  weights: [number, number, number, number, number, number, number];
  speed_tolerance: number;
  snipe_clues: number[];
  snipe_mode: ClueSnipeMode;
}

export interface ObjectiveWeights {
  clue: number;
  op_exp: number;
  wp_exp: number;
  grow: number;
}

export interface RoomLock {
  room_key: "center" | "guest" | "mfg1" | "mfg2" | "grow";
  hour?: number | null;
  locked_a: string[];
  locked_b: string[];
}

export interface RosterEntry {
  name: string;
  elite: number;
  latestSpaceshipSkillNodes?: string[];
}

export interface WorkspaceConfig {
  version: 2;
  operators: RosterEntry[];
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

export interface OperatorInput {
  id: string;
  name: string;
  elite: number;
  center_recovery: number;
  mfg_op_exp: number;
  mfg_wp_exp: number;
  mfg_mood_down: number;
  grow_crystal: number;
  grow_fungus: number;
  grow_mineral: number;
  grow_mood_down: number;
  guest_efficiency: number;
  guest_mood_down: number;
  clue_index: number;
  clue_tier: number;
}

export interface SolveInput {
  operators: OperatorInput[];
  levels: FacilityLevels;
  mfg: [MfgKind, MfgKind];
  grow: GrowAllocation;
  priority: Category[];
  objective: ObjectiveMode;
  weights: ObjectiveWeights;
  assist: boolean;
  clue_policy: CluePolicy;
  locks: RoomLock[];
  max_nodes: number;
}

export interface AssistResult {
  points: number;
  shift: "A" | "B";
  cycle: string[][];
}

export interface ManualRoomAssignment {
  room_key: string;
  hour: number;
  a: string[];
  b: string[];
  assist?: AssistResult | null;
}

export interface EvaluateInput {
  operators: OperatorInput[];
  levels: FacilityLevels;
  mfg: [MfgKind, MfgKind];
  grow: GrowAllocation;
  priority: Category[];
  assist: boolean;
  clue_policy: CluePolicy;
  assignments: ManualRoomAssignment[];
}

export interface TimelineSegment {
  t0: number;
  t1: number;
  recovery_bonus: number;
  recovery_rate: number;
}

export interface MoodPoint {
  t: number;
  mood: number;
  state: "working" | "burnout" | "resting" | "assist";
}

export interface OperatorMoodCurve {
  operator_name: string;
  shift: "A" | "B";
  start_mood: number;
  min_mood: number;
  end_mood: number;
  leave_hour: number | null;
  assist_hour: number | null;
  burned_out: boolean;
  hourly: number[];
  keyframes: MoodPoint[];
}

export interface CenterResult {
  hour: number;
  a: string[];
  b: string[];
  recovery_a: number;
  recovery_b: number;
  timeline: TimelineSegment[];
  mood_curves: OperatorMoodCurve[];
}

export interface RoomResult {
  room_key: "guest" | "mfg1" | "mfg2" | "grow";
  label: string;
  category: Category;
  level: number;
  slots: number;
  hour: number;
  a: string[];
  b: string[];
  bonus_a: number;
  bonus_b: number;
  drain_a: number;
  drain_b: number;
  stable_a: boolean;
  stable_b: boolean;
  daily_eq_hours: number;
  avg_by_kind: [string, number][];
  converged: boolean;
  cycle_len: number;
  sim_days: number;
  assist: AssistResult | null;
  mood_curves: OperatorMoodCurve[];
}

export interface ClueBoosterInfo {
  operator_name: string;
  shift: "A" | "B";
  clue_index: number;
  tier: number;
}

export interface ClueDistribution {
  total_daily: number;
  per_clue: [number, number, number, number, number, number, number];
  shares: [number, number, number, number, number, number, number];
  balance_score_1_6: number;
  balance_score_1_7: number;
  clue7_boosted: boolean;
  active_boosters: ClueBoosterInfo[];
}

export interface GrowOutputItem {
  kind: string;
  name: string;
  slots: number;
  eq_hours: number;
  daily_units: number;
}

export interface ProductionSummary {
  op_exp_daily: number;
  op_exp_sanity: number;
  wp_exp_daily: number;
  wp_exp_sanity: number;
  total_exp_sanity: number;
  clue_daily: number;
  grow_items: GrowOutputItem[];
}

export interface SolveOutput {
  ok: boolean;
  error: string | null;
  nodes_visited: number;
  centers_evaluated: number;
  search_complete: boolean;
  verified: boolean;
  verification_notes: string[];
  center: CenterResult | null;
  rooms: RoomResult[];
  clue_distribution: ClueDistribution | null;
  production: ProductionSummary;
  elapsed_ms?: number;
}
