use serde::{Deserialize, Serialize};

use super::{
    BuffCategory, BuffScope, BuffStatKind, BuffTarget, Elem, ElemFilter, InstructionActionKind,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ChainStageSpan {
    pub slot: u8,
    pub operator_id: String,
    pub stage_index: u8,
    pub total_stages: u8,
    pub is_final_strike: bool,
    pub is_enhanced_form: bool,
    #[serde(default)]
    pub is_finisher: bool,
    #[serde(default)]
    pub is_aerial: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub triggered_by_slot: Option<u8>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub hit_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub hit_combat_ms: u64,
    pub damage: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ActorActionSpan {
    pub slot: u8,
    pub operator_id: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub program_index: Option<usize>,
    pub press_number: Option<u32>,
    pub action: InstructionActionKind,
    pub action_key: String,
    pub is_off_field: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct CinematicSpan {
    pub slot: u8,
    pub operator_id: String,
    pub action_key: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub frozen_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HitTickReport {
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub combat_ms: u64,
    pub slot: u8,
    pub operator_id: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number | null"))]
    pub program_index: Option<usize>,
    pub hit_key: String,
    pub element: Elem,
    pub damage: f64,
    pub is_anchor_hit: bool,
    pub is_final_strike: bool,
    pub is_reaction: bool,
    pub is_fixed_true_dmg: bool,
    pub active_coverages: Vec<String>,
    pub missed_coverages: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum DamageWindowEnd {
    Expiry,
    Removal,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BuffCoverageSpan {
    pub key: String,
    pub buff_key: String,
    pub category: BuffCategory,
    #[serde(default)]
    pub scope: BuffScope,
    #[serde(default)]
    pub stat: BuffStatKind,
    pub owner_slot: Option<u8>,
    // Display element. Coverage uses the full filter and formation-slot target.
    pub element: Option<Elem>,
    pub elem_filter: ElemFilter,
    pub target: BuffTarget,
    // None for utility effects and one-shot triggers.
    pub damage_window_end: Option<DamageWindowEnd>,
    pub value: f64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudBadgeSpec {
    pub slot: u8,
    pub badge_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub stacks: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub max_stacks: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub secondary_stacks: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub remain_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub value: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ComboPromptSpan {
    pub slot: u8,
    pub trigger_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub source_slot: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub source_program_index: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub causal_fact_key: Option<String>,
    pub controller_slot: u8,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub opened_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub opened_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub ready_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub expires_combat_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ControllerSpanKind {
    Base,
    ForcedTakeover,
    ManualSwitch,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ControllerSpanReport {
    pub slot: u8,
    pub operator_id: String,
    pub kind: ControllerSpanKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub source_program_index: Option<usize>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StanceWindowKind {
    EnhancedBasicStance,
    AerialVolley,
    ChanneledCast,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StanceWindowSpan {
    pub slot: u8,
    pub operator_id: String,
    pub kind: StanceWindowKind,
    pub stance_key: String,
    pub takes_forced_control: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional, type = "number"))]
    pub source_program_index: Option<usize>,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub start_combat_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub end_combat_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct MultiLaneReport {
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub total_elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub total_combat_ms: u64,
    pub controller_chains: Vec<ChainStageSpan>,
    pub actor_spans: Vec<ActorActionSpan>,
    pub cinematic_spans: Vec<CinematicSpan>,
    pub hits: Vec<HitTickReport>,
    pub buff_spans: Vec<BuffCoverageSpan>,
    #[serde(default)]
    pub combo_prompt_spans: Vec<ComboPromptSpan>,
    #[serde(default)]
    pub controller_spans: Vec<ControllerSpanReport>,
    #[serde(default)]
    pub stance_spans: Vec<StanceWindowSpan>,
}
