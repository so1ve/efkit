use serde::{Deserialize, Serialize};

use super::{BuffCategory, BuffScope, BuffStatKind, ComboTriggerKind, Elem, InstructionActionKind};
use crate::combat::operators::{BuffTarget, ElemFilter};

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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudBadgeSpec {
    pub slot: u8,
    pub operator_id: String,
    pub element: Elem,
    pub badge_key: String,
    pub icon_slot: String,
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
    pub total_sec: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub value: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudPromptSpec {
    pub slot: u8,
    pub operator_id: String,
    pub remain_sec: f64,
    pub trigger: ComboTriggerKind,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudUltWindowSpec {
    pub slot: u8,
    pub operator_id: String,
    pub badge_key: String,
    pub remain_sec: f64,
    pub total_sec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudSkillReadySpec {
    pub slot: u8,
    pub battle_form_id: String,
    pub battle_action_key: String,
    pub battle_sp_cost: f64,
    pub battle_ready: bool,
    pub p2_active: bool,
    pub p2_ready: bool,
    pub p2_progress_hits: u8,
    pub p2_remain_sec: f64,
    pub p2_total_sec: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-export", ts(optional))]
    pub ult_p2_key: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudEnemyMarker {
    pub key: String,
    pub visual_tag: String,
    pub owner_slot: u8,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudFieldOverlay {
    pub key: String,
    pub visual_tag: String,
    pub owner_slot: u8,
    pub remain_sec: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudEnemySnap {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub armor_break_stacks: u8,
    pub poise_ratio: f64,
    pub stagger_remain_sec: f64,
    pub burning_remain_sec: f64,
    pub conduct_remain_sec: f64,
    pub conduct_level: u8,
    #[serde(default)]
    pub conduct_is_omni: bool,
    pub frozen_remain_sec: f64,
    pub corrupt_remain_sec: f64,
    #[serde(default)]
    pub corrupt_shred: f64,
    pub fracture_remain_sec: f64,
    #[serde(default)]
    pub fracture_vuln: f64,
    pub damage_pool_amount: f64,
    pub damage_pool_remain_sec: f64,
    #[serde(default)]
    pub attachments: Vec<HudEnemyMarker>,
    #[serde(default)]
    pub fields: Vec<HudFieldOverlay>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct HudKeyframe {
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub elapsed_ms: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub combat_ms: u64,
    pub controller_slot: u8,
    pub sp: f64,
    pub ult_energy: [f64; 4],
    pub ult_max: [f64; 4],
    pub combo_cd_remain_sec: [f64; 4],
    pub prompts: Vec<HudPromptSpec>,
    pub medallions: Vec<HudBadgeSpec>,
    #[serde(default)]
    pub ult_windows: Vec<HudUltWindowSpec>,
    #[serde(default)]
    pub skill_states: Vec<HudSkillReadySpec>,
    pub enemy: HudEnemySnap,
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
    pub hud_keyframes: Vec<HudKeyframe>,
    #[serde(default)]
    pub controller_spans: Vec<ControllerSpanReport>,
    #[serde(default)]
    pub stance_spans: Vec<StanceWindowSpan>,
}
