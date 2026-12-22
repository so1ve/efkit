mod effects;
mod hold;
mod instruction;
mod stepper;

pub use self::stepper::{SimStepper, execute_program};

use crate::combat::api::Elem;
use crate::combat::engine::world::WorldState;

#[derive(Clone, Debug)]
pub struct ExecutedCueRecord {
    pub press_number: Option<u32>,
    pub resolved_slot: u8,
    pub operator_id: String,
    pub operator_name: String,
    pub action_label: String,
    pub short_label: String,
    pub form_id: String,
    pub icon_kind: String,
    pub cue_badge: String,
    pub visual_tag: String,
    pub elem_hint: Option<Elem>,
    pub is_off_field: bool,
    pub press_elapsed_ms: u64,
    pub release_elapsed_ms: u64,
    pub press_combat_ms: u64,
    pub release_combat_ms: u64,
    pub cinematic_ms: u32,
    pub sp_before: f64,
    pub sp_after: f64,
    pub sp_cost: f64,
    pub sp_delta_note: String,
    pub ult_pct_after: [f64; 4],
    pub enemy_badges: Vec<String>,
    pub covered_buffs: Vec<String>,
    pub blocked_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SimulationResult {
    pub world: WorldState,
    pub cue_records: Vec<ExecutedCueRecord>,
    pub executed_mask: Vec<bool>,
    pub button_press_count: u32,
    pub any_blocked: bool,
}
