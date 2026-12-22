use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RoomKey {
    ControlCenter,
    Reception,
    Manufacture1,
    Manufacture2,
    GrowthChamber,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Clue,
    OpExp,
    WpExp,
    Grow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DijiangGoalKey {
    Clue,
    OpExp,
    WpExp,
    Crystal,
    Fungus,
    Mineral,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum GrowGradeKey {
    Purple1,
    Purple2,
    Gold,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MfgKind {
    #[default]
    OpExp,
    WpExp,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ObjectiveMode {
    #[default]
    Lexicographic,
    Weighted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ClueBalanceMode {
    Balanced16,
    Balanced17,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ClueSnipeMode {
    #[default]
    ZeroLoss,
    Light,
    Strong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MoodState {
    Working,
    Burnout,
    Resting,
    Assist,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DijiangErrorCode {
    InvalidInput,
    EmptyRoster,
    TooManyOperators,
    InvalidControlCenterLevel,
    InvalidFacilityConfig,
    InvalidLockHour,
    DuplicateLockedOperator,
    LockExceedsSlots,
    NoFeasibleCenterSchedule,
    NoFeasibleSchedule,
    MissingCenterAssignment,
    InvalidCenterHour,
    UnknownRosterOperator,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct DijiangError {
    pub code: DijiangErrorCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub room: Option<RoomKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub operator_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub value: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub detail: Option<String>,
}

impl DijiangError {
    pub fn simple(code: DijiangErrorCode) -> Self {
        Self {
            code,
            room: None,
            operator_id: None,
            value: None,
            limit: None,
            detail: None,
        }
    }

    pub fn invalid_input(detail: impl Into<String>) -> Self {
        Self {
            detail: Some(detail.into()),
            ..Self::simple(DijiangErrorCode::InvalidInput)
        }
    }

    pub fn with_limit(code: DijiangErrorCode, limit: u32) -> Self {
        Self {
            limit: Some(limit),
            ..Self::simple(code)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DijiangNoteCode {
    VerifiedClean,
    DuplicateOperatorInCenter,
    DuplicateOperatorAcrossShifts,
    RoomExceedsSlots,
    RoomNotConverged,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct DijiangNote {
    pub code: DijiangNoteCode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub room: Option<RoomKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub operator_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub limit: Option<u32>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct OperatorRosterInput {
    pub id: String,
    #[serde(default = "default_true")]
    pub owned: bool,
    pub elite: u8,
    /// Optional explicit subset of active spaceship skill IDs (when omitted, all skills unlocked at `elite` apply).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub active_skill_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ResolvedOperator {
    pub id: String,
    /// Control center ship-wide mood recovery rate (e.g. 0.12, 0.16)
    pub center_recovery: f64,
    /// Manufacturing cabin bonuses
    pub mfg_op_exp: f64,
    pub mfg_wp_exp: f64,
    pub mfg_mood_down: f64,
    /// Growth cabin bonuses
    pub grow_crystal: f64,
    pub grow_fungus: f64,
    pub grow_mineral: f64,
    pub grow_mood_down: f64,
    /// Reception room bonuses
    pub guest_efficiency: f64,
    pub guest_mood_down: f64,
    /// Clue probability skill: clue_index in 1..=7, tier in 1..=2 (1=alpha, 2=beta), 0 if none
    pub clue_index: u8,
    pub clue_tier: u8,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct FacilityLevels {
    pub center: u8,
    pub mfg1: u8,
    pub mfg2: u8,
    pub grow: u8,
    pub guest: u8,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct GrowAllocation {
    pub crystal: u8,
    pub fungus: u8,
    pub mineral: u8,
}

impl GrowAllocation {
    pub fn total(&self) -> u16 {
        u16::from(self.crystal) + u16::from(self.fungus) + u16::from(self.mineral)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct CluePolicy {
    pub mode: ClueBalanceMode,
    /// Per-clue weights for Clues 1..=7 (default [1,1,1,1,1,1,0])
    pub weights: [f64; 7],
    /// Allowed fractional total clue-speed trade-off (0.0 = strict max speed, e.g. 0.02 = up to 2% for better balance)
    pub speed_tolerance: f64,
    /// Specific clue numbers (1..=7) the user urgently wants right now (temporary snipe)
    #[serde(default)]
    pub snipe_clues: Vec<u8>,
    /// Trade-off aggressiveness when snipe_clues is non-empty
    #[serde(default)]
    pub snipe_mode: ClueSnipeMode,
}

impl Default for CluePolicy {
    fn default() -> Self {
        Self {
            mode: ClueBalanceMode::Balanced16,
            weights: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
            speed_tolerance: 0.0,
            snipe_clues: Vec::new(),
            snipe_mode: ClueSnipeMode::ZeroLoss,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ObjectiveWeights {
    pub clue: f64,
    pub op_exp: f64,
    pub wp_exp: f64,
    pub grow: f64,
}

impl Default for ObjectiveWeights {
    fn default() -> Self {
        Self {
            clue: 1.0,
            op_exp: 1.0,
            wp_exp: 1.0,
            grow: 0.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct RoomLock {
    pub room_key: RoomKey,
    pub hour: Option<u8>,
    #[serde(default)]
    pub locked_a: Vec<String>,
    #[serde(default)]
    pub locked_b: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(default)]
pub struct SolveInput {
    pub operators: Vec<OperatorRosterInput>,
    pub levels: FacilityLevels,
    pub mfg: [MfgKind; 2],
    pub grow: GrowAllocation,
    pub priority: Vec<Category>,
    pub objective: ObjectiveMode,
    pub weights: ObjectiveWeights,
    pub assist: bool,
    pub clue_policy: CluePolicy,
    pub locks: Vec<RoomLock>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub max_nodes: u64,
}

impl Default for SolveInput {
    fn default() -> Self {
        Self {
            operators: Vec::new(),
            levels: FacilityLevels::default(),
            mfg: [MfgKind::OpExp; 2],
            grow: GrowAllocation::default(),
            priority: Vec::new(),
            objective: ObjectiveMode::Lexicographic,
            weights: ObjectiveWeights::default(),
            assist: false,
            clue_policy: CluePolicy::default(),
            locks: Vec::new(),
            max_nodes: 2_000_000,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ManualRoomAssignment {
    pub room_key: RoomKey,
    pub hour: u8,
    pub a: Vec<String>,
    pub b: Vec<String>,
    #[serde(default)]
    pub assist: Option<AssistResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct EvaluateInput {
    pub operators: Vec<OperatorRosterInput>,
    pub levels: FacilityLevels,
    pub mfg: [MfgKind; 2],
    pub grow: GrowAllocation,
    pub priority: Vec<Category>,
    pub assist: bool,
    #[serde(default)]
    pub clue_policy: CluePolicy,
    pub assignments: Vec<ManualRoomAssignment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct TimelineSegment {
    pub t0: f64,
    pub t1: f64,
    pub recovery_bonus: f64,
    pub recovery_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct MoodPoint {
    pub t: f64,
    pub mood: f64,
    pub state: MoodState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct OperatorMoodCurve {
    pub operator_id: String,
    pub shift: String,
    pub start_mood: f64,
    pub min_mood: f64,
    pub end_mood: f64,
    pub leave_hour: Option<f64>,
    pub assist_hour: Option<f64>,
    pub burned_out: bool,
    /// Hourly samples t = 0, 1, ..., 24 for quick plotting
    pub hourly: Vec<f64>,
    /// Exact piecewise-linear event keyframes across [0, 24]
    pub keyframes: Vec<MoodPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct AssistResult {
    pub points: u8,
    pub shift: String,
    /// Rotating cycle of daily target operator IDs
    pub cycle: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct CenterResult {
    pub hour: u8,
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub recovery_a: f64,
    pub recovery_b: f64,
    pub timeline: Vec<TimelineSegment>,
    pub mood_curves: Vec<OperatorMoodCurve>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct RoomResult {
    pub room_key: RoomKey,
    pub category: Category,
    pub level: u8,
    pub slots: u8,
    pub hour: u8,
    pub a: Vec<String>,
    pub b: Vec<String>,
    pub bonus_a: f64,
    pub bonus_b: f64,
    pub drain_a: f64,
    pub drain_b: f64,
    pub stable_a: bool,
    pub stable_b: bool,
    pub daily_eq_hours: f64,
    pub avg_by_kind: Vec<(DijiangGoalKey, f64)>,
    pub converged: bool,
    pub cycle_len: u32,
    pub sim_days: u32,
    pub assist: Option<AssistResult>,
    pub mood_curves: Vec<OperatorMoodCurve>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ClueBoosterInfo {
    pub operator_id: String,
    pub shift: String,
    pub clue_index: u8,
    pub tier: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ClueDistribution {
    pub total_daily: f64,
    pub per_clue: [f64; 7],
    pub shares: [f64; 7],
    /// 0..100 uniformity score across Clues 1..=6
    pub balance_score_1_6: f64,
    /// 0..100 uniformity score across Clues 1..=7
    pub balance_score_1_7: f64,
    pub clue7_boosted: bool,
    pub active_boosters: Vec<ClueBoosterInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct GrowOutputItem {
    pub kind: DijiangGoalKey,
    pub grade: GrowGradeKey,
    pub slots: u8,
    pub eq_hours: f64,
    pub daily_units: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct ProductionSummary {
    pub op_exp_daily: f64,
    pub op_exp_sanity: f64,
    pub wp_exp_daily: f64,
    pub wp_exp_sanity: f64,
    pub total_exp_sanity: f64,
    pub clue_daily: f64,
    pub grow_items: Vec<GrowOutputItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub struct SolveOutput {
    pub ok: bool,
    pub error: Option<DijiangError>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub nodes_visited: u64,
    pub centers_evaluated: u32,
    pub search_complete: bool,
    pub verified: bool,
    pub verification_notes: Vec<DijiangNote>,
    pub center: Option<CenterResult>,
    pub rooms: Vec<RoomResult>,
    pub clue_distribution: Option<ClueDistribution>,
    pub production: ProductionSummary,
}

impl SolveOutput {
    pub fn err(error: DijiangError) -> Self {
        Self {
            ok: false,
            error: Some(error),
            nodes_visited: 0,
            centers_evaluated: 0,
            search_complete: false,
            verified: false,
            verification_notes: Vec::new(),
            center: None,
            rooms: Vec::new(),
            clue_distribution: None,
            production: ProductionSummary::default(),
        }
    }
}
