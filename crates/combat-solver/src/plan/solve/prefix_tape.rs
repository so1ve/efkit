use smallvec::SmallVec;

use crate::api::{
    CueConditionKind, HoldKind, InstructionActionKind, ProgramInstruction, ScenarioMode,
    SectionKind, TargetInput, TierSolutionReport,
};
use crate::engine::observers::{NoopSink, SimSink};
use crate::engine::scheduler::SimStepper;
use crate::engine::world::SquadSlotStatic;
use crate::operators::{MoveList, StateTags};
use crate::plan::beam::sustained_controller_closed;

#[derive(Clone, Copy, Default)]
pub struct Step {
    pub executed: bool,
    pub empowered: bool,
    pub combo_source: Option<usize>,
    pub policy: Option<(&'static str, bool)>,
}

impl SimSink for Step {
    const ENABLED: bool = false;

    fn on_cast(&mut self, tags_at_press: StateTags, combo_source: Option<usize>) {
        self.empowered =
            tags_at_press.intersects(StateTags::ENHANCED_BASIC | StateTags::AERIAL_VOLLEY);
        self.combo_source = combo_source;
    }
}

fn advance(
    sim: &mut SimStepper<'_>,
    i: usize,
    inst: &ProgramInstruction,
    moves: &mut MoveList,
) -> Step {
    let mut step = Step::default();
    step.executed = sim.step_instruction_observed(i, inst, moves, &mut step);
    if inst.action == InstructionActionKind::Combo {
        // An enhanced controller can open team prompts with basic attacks,
        // which have no source instruction.
        let ctrl = usize::from(sim.world.current_controller_slot());
        step.empowered = sim.state_tags(ctrl).contains(StateTags::ENHANCED_BASIC);
    }
    step.policy = sim.last_derived_policy;
    step
}

/// Checkpoint k is just before instruction k. Draining the tail would consume
/// pending events that an edit at the end of the program can still interact with.
pub struct PrefixTape<'a> {
    pub checkpoints: Vec<SimStepper<'a>>,
    pub program: Vec<ProgramInstruction>,
    pub(super) steps: Vec<Step>,
}

impl<'a> PrefixTape<'a> {
    pub fn build(
        squad: &'a [SquadSlotStatic],
        target: &TargetInput,
        scenario: ScenarioMode,
        horizon_ms: Option<u64>,
        base_controller_slot: u8,
        program: Vec<ProgramInstruction>,
    ) -> Self {
        let mut checkpoints = Vec::with_capacity(program.len() + 1);
        checkpoints.push(SimStepper::new(
            squad,
            target,
            scenario,
            horizon_ms,
            base_controller_slot,
        ));
        let mut tape = Self {
            checkpoints,
            program: Vec::new(),
            steps: Vec::with_capacity(program.len()),
        };
        tape.commit(0, program);
        tape
    }

    /// The finished world stays in scratch so evaluating a neighbor needs no
    /// allocation for a result world. Keep the actual resolved policy per press.
    pub fn eval_from(
        &self,
        k: usize,
        suffix: &[ProgramInstruction],
        scratch: &mut Option<SimStepper<'a>>,
        moves: &mut MoveList,
    ) -> SmallVec<[Step; 64]> {
        self.evaluate(k, suffix, scratch, moves, None)
    }

    pub fn evaluate(
        &self,
        k: usize,
        suffix: &[ProgramInstruction],
        scratch: &mut Option<SimStepper<'a>>,
        moves: &mut MoveList,
        charge: Option<[f64; 4]>,
    ) -> SmallVec<[Step; 64]> {
        let checkpoint = &self.checkpoints[k];
        let sim = match scratch {
            Some(sim) => {
                sim.clone_from(checkpoint);
                sim
            }
            None => scratch.insert(checkpoint.clone()),
        };
        sim.world.virtual_max_charge_eff = charge;
        let mut steps = SmallVec::from_slice(&self.steps[..k]);
        for (offset, inst) in suffix.iter().enumerate() {
            steps.push(advance(sim, k + offset, inst, moves));
        }
        sim.finish_in_place(&mut NoopSink);
        steps
    }

    pub fn commit(&mut self, k: usize, new_suffix: Vec<ProgramInstruction>) {
        self.checkpoints.truncate(k + 1);
        self.steps.truncate(k);
        self.program.truncate(k);
        self.program.extend(new_suffix);
        let mut moves = MoveList::default();
        for (i, inst) in self.program.iter().enumerate().skip(k) {
            let mut sim = self.checkpoints[i].clone();
            self.steps.push(advance(&mut sim, i, inst, &mut moves));
            self.checkpoints.push(sim);
        }
    }

    // The second cycle must start on the live clock. A finished simulation
    // cancels the controller swing, whereas a player waiting through the tail
    // keeps it. Model the same explicit waits as a two-cycle manual program.
    pub fn repeat_block(
        &self,
        k: usize,
        report: &TierSolutionReport,
        finite_items: bool,
        sims: &mut u32,
    ) -> Option<usize> {
        repeat_block_from(&self.checkpoints[k], k, report, finite_items, sims)
    }
}

pub(super) fn needs_repeat_check(scenario: ScenarioMode, report: &TierSolutionReport) -> bool {
    scenario == ScenarioMode::Sustained
        && (report.cues.iter().any(|c| {
            c.action == InstructionActionKind::SwitchController
                || c.controller_slot_after != report.main_control_slot
        }) || report
            .multi_lane
            .controller_spans
            .iter()
            .any(|span| span.slot != report.main_control_slot))
}

pub(super) fn repeat_block_from(
    start: &SimStepper<'_>,
    k: usize,
    report: &TierSolutionReport,
    finite_items: bool,
    sims: &mut u32,
) -> Option<usize> {
    if !needs_repeat_check(start.scenario(), report) {
        return None;
    }
    *sims += 1;
    let mut sim = start.clone();
    let mut moves = MoveList::default();
    for (i, inst) in report.program.iter().enumerate().skip(k) {
        if !sim.step_instruction(i, inst, &mut moves) {
            return Some(0);
        }
    }
    let mut cursor = report.program.len();
    if report.tail_span.is_some() {
        let last = report.cues.last()?.press_combat_ms;
        let mut remaining = report.combat_ms.saturating_sub(last + 170);
        while remaining >= 100 {
            let chunk = remaining.min(20_000);
            let wait = ProgramInstruction {
                slot: report.main_control_slot,
                operator_id: report.main_control_operator_id.clone(),
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(HoldKind::CustomDuration),
                hold_ms: Some(chunk as u32),
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            };
            if !sim.step_instruction(cursor, &wait, &mut moves) {
                return Some(0);
            }
            cursor += 1;
            remaining -= chunk;
        }
    }
    for (i, inst) in report.program.iter().enumerate() {
        if !sim.step_instruction(cursor + i, inst, &mut moves) {
            // A finite tactical charge can only fund the first cycle.
            let energy_stop = finite_items
                && inst.is_base_ult()
                && sim
                    .squad()
                    .iter()
                    .position(|s| s.slot == inst.slot)
                    .is_some_and(|slot| {
                        sim.world.effective_energy_milli(slot)
                            < sim.world.active_slots()[slot].ult_cost_milli
                    });
            return (!energy_stop).then_some(i);
        }
    }
    (!sustained_controller_closed(&sim.world)).then_some(cursor.saturating_sub(1))
}
