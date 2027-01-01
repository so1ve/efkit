mod effects;
mod healing;
mod hold;
mod instruction;
mod stepper;

#[cfg(test)]
mod gear_tests;

pub use self::stepper::{SimStepper, execute_program, execute_program_observed};

use crate::engine::world::WorldState;

#[derive(Clone, Debug)]
pub struct SimulationResult {
    pub world: WorldState,
    pub executed_mask: Vec<bool>,
    pub button_press_count: u32,
    pub any_blocked: bool,
}
