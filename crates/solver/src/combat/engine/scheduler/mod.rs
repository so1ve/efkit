mod effects;
#[cfg(test)]
mod gear_tests;
mod healing;
mod hold;
mod instruction;
mod stepper;

pub use self::stepper::{SimStepper, execute_program, execute_program_observed};

use crate::combat::engine::world::WorldState;

#[derive(Clone, Debug)]
pub struct SimulationResult {
    pub world: WorldState,
    pub executed_mask: Vec<bool>,
    pub button_press_count: u32,
    pub any_blocked: bool,
}
