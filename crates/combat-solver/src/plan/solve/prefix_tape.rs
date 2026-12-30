use smallvec::SmallVec;

use crate::api::{
    CueConditionKind, HoldKind, InstructionActionKind, ProgramInstruction, ScenarioMode,
    SectionKind, TargetInput, TierSolutionReport,
};
use crate::engine::observers::{NoopSink, SimSink};
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{SquadSlotStatic, WorldState};
use crate::operators::{
    FormId, MoveBlock, MoveList, SimMoveList, StateTags, resolve_instruction_slot,
};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RepeatCheckOutcome {
    /// Cycle 2 executed completely from the real end-of-Cycle-1 state and closed controller.
    Repeatable,
    /// Cycle 2 ran cleanly until an Ultimate on a slot that actually consumed a finite
    /// tactical item in Cycle 1 ran short of energy (first-cycle executable, finite-item dependent).
    FiniteItemDependent { blocked_index: usize },
    /// Cycle 2 stalled on a cooldown, SP, combo prompt, stance, non-finite energy shortage,
    /// or controller drift at the end of Cycle 2.
    Blocked { blocked_index: usize },
}

pub(super) fn needs_repeat_check(scenario: ScenarioMode, report: &TierSolutionReport) -> bool {
    scenario == ScenarioMode::Sustained && !report.program.is_empty()
}

fn slot_used_finite_tactical_item(world: &WorldState, dense_slot: usize) -> bool {
    let Some(sw) = world.slot(dense_slot) else {
        return false;
    };
    sw.spend_acc.tactical_item_uses > 0
        || sw
            .ult_intervals
            .iter()
            .any(|iv| iv.acc.tactical_item_uses > 0)
}

fn opener_already_active(
    sim: &SimStepper<'_>,
    inst: &ProgramInstruction,
    moves: &mut SimMoveList,
) -> bool {
    if inst.section != SectionKind::Opener {
        return false;
    }
    let Some(slot_idx) = resolve_instruction_slot(
        sim.squad(),
        inst.slot,
        &inst.operator_id,
        |s| s.slot,
        |s| s.operator_id,
    ) else {
        return false;
    };
    sim.describe_slot_moves(slot_idx, false, moves);
    let form = inst
        .form_id
        .as_deref()
        .and_then(|key| sim.squad()[slot_idx].kit.derived_form(key));
    moves.iter().any(|m| {
        m.action() == inst.action
            && form.map_or(
                matches!(m.form, FormId::BATTLE | FormId::COMBO | FormId::ULTIMATE),
                |f| m.form == f,
            )
            && matches!(m.block, Some(MoveBlock::AlreadyInStance { .. }))
    })
}

fn is_finite_item_energy_stop(
    sim: &SimStepper<'_>,
    inst: &ProgramInstruction,
    slot_used_finite_item: &[bool; 4],
    moves: &mut SimMoveList,
) -> bool {
    if !inst.is_base_ult() {
        return false;
    }
    let Some(dense_slot) = resolve_instruction_slot(
        sim.squad(),
        inst.slot,
        &inst.operator_id,
        |s| s.slot,
        |s| s.operator_id,
    ) else {
        return false;
    };
    if dense_slot >= 4 || !slot_used_finite_item[dense_slot] {
        return false;
    }
    let sw = &sim.world.active_slots()[dense_slot];
    if sim.world.effective_energy_milli(dense_slot) >= sw.ult_cost_milli {
        return false;
    }
    // Verify the ultimate is actually blocked by energy rather than cooldown or stance.
    sim.describe_slot_moves(dense_slot, false, moves);
    moves.iter().any(|m| {
        m.form == FormId::ULTIMATE && matches!(m.block, Some(MoveBlock::InsufficientEnergy { .. }))
    })
}

pub(super) fn check_repeat_from(
    start: &SimStepper<'_>,
    k: usize,
    report: &TierSolutionReport,
    sims: &mut u32,
) -> RepeatCheckOutcome {
    if !needs_repeat_check(start.scenario(), report) {
        return RepeatCheckOutcome::Repeatable;
    }
    *sims += 1;
    let mut sim = start.clone();
    let mut moves = MoveList::default();
    let mut probe_moves = SimMoveList::default();
    for (i, inst) in report.program.iter().enumerate().skip(k) {
        if !sim.step_instruction(i, inst, &mut moves) {
            return RepeatCheckOutcome::Blocked { blocked_index: 0 };
        }
    }
    let mut cursor = report.program.len();
    if report.tail_span.is_some()
        && let Some(last) = report
            .cues
            .iter()
            .rev()
            .find(|c| c.blocked_reason.is_none())
            .map(|c| c.press_combat_ms)
    {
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
                return RepeatCheckOutcome::Blocked { blocked_index: 0 };
            }
            cursor += 1;
            remaining -= chunk;
        }
    }
    // Always drain live clock through the end of Cycle 1 (`report.combat_ms`)
    // even when `tail_span.is_none()`, so active cast animations, pending cues,
    // cooldowns, and SP regen settle consistently before Cycle 2 starts.
    if sim.world.clock.combat_ms < report.combat_ms {
        sim.advance_by_combat_ms(report.combat_ms - sim.world.clock.combat_ms);
    }
    // Snapshot actual Cycle 1 finite tactical item consumption per dense slot
    // before replaying Cycle 2 from the real end-of-cycle state.
    let slot_used_finite_item: [bool; 4] = std::array::from_fn(|s| {
        slot_used_finite_tactical_item(&sim.world, s)
            || sim.squad().get(s).is_some_and(|member| {
                report
                    .charge_by_slot
                    .iter()
                    .any(|cr| cr.slot == member.slot && cr.tactical_item_uses > 0)
            })
    });

    for (i, inst) in report.program.iter().enumerate() {
        // One-time opener stances that remain permanently active from Cycle 1
        // (including those finishing activation during an in-flight Cycle 1 cue)
        // do not need to be re-pressed at the start of Cycle 2.
        if inst.section == SectionKind::Opener {
            if opener_already_active(&sim, inst, &mut probe_moves) {
                continue;
            }
            let mut trial = sim.clone();
            if trial.step_instruction(cursor + i, inst, &mut moves) {
                sim = trial;
                continue;
            }
            if opener_already_active(&trial, inst, &mut probe_moves) {
                continue;
            }
            return RepeatCheckOutcome::Blocked { blocked_index: i };
        }
        if !sim.step_instruction(cursor + i, inst, &mut moves) {
            if is_finite_item_energy_stop(&sim, inst, &slot_used_finite_item, &mut probe_moves) {
                return RepeatCheckOutcome::FiniteItemDependent { blocked_index: i };
            }
            return RepeatCheckOutcome::Blocked { blocked_index: i };
        }
    }
    if sustained_controller_closed(&sim.world) {
        RepeatCheckOutcome::Repeatable
    } else {
        RepeatCheckOutcome::Blocked {
            blocked_index: cursor.saturating_sub(1),
        }
    }
}

pub(super) fn repeat_block_from(
    start: &SimStepper<'_>,
    k: usize,
    report: &TierSolutionReport,
    _finite_items: bool,
    sims: &mut u32,
) -> Option<usize> {
    match check_repeat_from(start, k, report, sims) {
        RepeatCheckOutcome::Repeatable | RepeatCheckOutcome::FiniteItemDependent { .. } => None,
        RepeatCheckOutcome::Blocked { blocked_index } => Some(blocked_index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{
        CombatReplayRequest, GearScope, RoleIntent, SlotLoadoutInput, TargetConditions, TargetInput,
    };
    use crate::build::panel::compute_squad_panels;
    use crate::build::roles::resolve_squad_roles;
    use crate::catalog::CATALOG;
    use crate::engine::world::compile_squad_static;
    use crate::report::replay::replay_combat;

    fn mk_slot(slug: &str) -> SlotLoadoutInput {
        let op = CATALOG.resolve_operator(slug).unwrap();
        SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12; 4],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [9; 3],
            weapon_pool: None,
            weapon_locked: false,
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 3,
            equip_locked: [false; 4],
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            role_intent: RoleIntent::Auto,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }
    }

    #[test]
    fn needs_repeat_check_covers_all_non_empty_sustained_routes() {
        let squad = vec![mk_slot("liino")];
        let program = vec![ProgramInstruction {
            slot: 0,
            operator_id: squad[0].operator_id.clone(),
            action: InstructionActionKind::Battle,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::Opener,
            loop_round: 0,
        }];
        let target = TargetInput {
            level: 90,
            poise: 200.0,
            conditions: TargetConditions::default(),
            ..TargetInput::default()
        };
        let rep = replay_combat(&CombatReplayRequest {
            tier: None,
            resolved_roles: None,
            squad: squad.clone(),
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            main_control_operator_id: squad[0].operator_id.clone(),
            pinned_combo_priority: None,
            program: program.clone(),
            benchmark_program: None,
        })
        .report
        .unwrap();
        // Even with zero controller switches, Sustained must undergo 2nd-loop check.
        assert!(needs_repeat_check(ScenarioMode::Sustained, &rep));
        assert!(!needs_repeat_check(ScenarioMode::HotBurst, &rep));
        assert!(!needs_repeat_check(ScenarioMode::Timed, &rep));

        // Permanent Opener stance (`liino:battle`) is already active in Cycle 2 and
        // must not cause a false repeatability block.
        let panels = compute_squad_panels(&squad);
        let (roles, _, _) = resolve_squad_roles(&squad, &panels);
        let plain: Vec<_> = roles.into_iter().map(|(r, _)| r).collect();
        let compiled = compile_squad_static(&squad, &panels, &plain);
        let start = SimStepper::new(&compiled, &target, ScenarioMode::Sustained, None, 0);
        let mut sims = 0;
        assert_eq!(
            check_repeat_from(&start, 0, &rep, &mut sims),
            RepeatCheckOutcome::Repeatable
        );
        assert_eq!(sims, 1);

        // Without actual finite-item consumption, an infeasible 2nd-loop ult must be
        // Blocked even when the caller passes `finite_items = true`.
        let mut broken_prog = program;
        broken_prog.push(ProgramInstruction {
            slot: 0,
            operator_id: squad[0].operator_id.clone(),
            action: InstructionActionKind::Ultimate,
            form_id: None,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        });
        let mut broken_rep = rep;
        broken_rep.program = broken_prog;
        assert!(repeat_block_from(&start, 0, &broken_rep, true, &mut sims).is_some());
        let _ = GearScope::LockedOnly;
    }
}
