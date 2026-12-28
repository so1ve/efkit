mod burst;
mod charge_loop;
mod easy_tier;
mod rollout;
mod state;

pub use self::burst::{BurstPolishInput, polish_program_burst_on_squad};
pub(super) use self::state::{
    ActionSpace, allows_burst_ultimate, cast_edge, make_program_instruction,
    resegment_unsplit_sustained_charge, sustained_controller_closed,
};
pub use self::state::{SlotChargeEnvelope, SynthesizedProgram};

use crate::combat::api::{
    DerivedPolicyEntry, ProgramInstruction, ResolvedRole, ScenarioMode, TargetInput, TierKey,
};
use crate::combat::engine::observers::{NoopSink, SensitivitySink, SimSink};
use crate::combat::engine::scheduler::{SimStepper, SimulationResult, execute_program_observed};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::equipment::SlotDamageSensitivity;

use self::burst::run_rollout_burst_beam;
use self::charge_loop::run_stratified_charge_beam;
use self::easy_tier::search_easy_repeating_trajectories;
use self::rollout::calibrate_squad_potential;
pub(super) use self::rollout::controller_probe;
pub(super) use self::state::staged_combo_mask;
use self::state::{
    BeamCtx, EasyTierCtx, RolloutCtx, append_sustained_controller_closure,
    finalize_synthesized_programs, prune_pareto_trajectories,
};
pub(super) use self::state::{
    build_policy_map, squad_opening_setup_priorities, squad_supports_plunge,
};
use crate::combat::api::{DerivedMovePolicyMode, Elem};
use crate::combat::operators::{MoveFlags, MoveList, StartView};
use rustc_hash::{FxHashMap, FxHashSet};

pub(super) fn pool_settlement_policy_keys(
    squad: &[SquadSlotStatic],
    derived_policies: &[DerivedPolicyEntry],
) -> FxHashSet<&'static str> {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    let mut keys = FxHashSet::default();
    for (idx, slot) in squad.iter().enumerate().take(4) {
        slot.kit.describe_moves(
            &slot.kit.initial_state(StartView { hot_start: false }),
            slot.probe_world_view(idx as u8, slot0_elem),
            &mut moves,
        );
        for mv in moves.iter() {
            if mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
                && let Some(key) = slot
                    .kit
                    .form_policy(
                        &slot.kit.initial_state(StartView { hot_start: false }),
                        0,
                        mv.form,
                    )
                    .map(|p| p.key)
                && !derived_policies
                    .iter()
                    .rev()
                    .find(|p| p.key == key)
                    .is_some_and(|p| p.mode == DerivedMovePolicyMode::Prefer)
            {
                keys.insert(key);
            }
        }
    }
    keys
}

pub(super) fn tier_policy_map<'a>(
    squad: &[SquadSlotStatic],
    entries: &'a [DerivedPolicyEntry],
    tier: TierKey,
) -> FxHashMap<&'a str, DerivedMovePolicyMode> {
    let mut policies = build_policy_map(entries);
    if tier == TierKey::Easy {
        // The periodic generator leaves optional pool management to natural settlement.
        for key in pool_settlement_policy_keys(squad, entries) {
            policies.insert(key, DerivedMovePolicyMode::Forbid);
        }
    }
    policies
}

pub struct BeamSearchInput<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub tier: TierKey,
    pub envelopes: &'a [SlotChargeEnvelope; 4],
    pub derived_policies: &'a [DerivedPolicyEntry],
}

fn run_hot_burst(ctx: &BeamCtx<'_>) -> Vec<SynthesizedProgram> {
    let root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ScenarioMode::HotBurst,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    let bw = match ctx.tier {
        TierKey::Easy => 12,
        TierKey::Standard => 16,
        TierKey::Limit => 20,
    };
    let max_steps: usize = 26;
    let full_ctx = RolloutCtx {
        scenario: ctx.scenario,
        tier: ctx.tier,
        beam_width: bw,
        max_burst_steps: max_steps,
        allowed_ult_mask: ctx.full_mask,
        allow_inflight_combo_ult: false,
        envelopes: ctx.envelopes,
        calib: &ctx.calib,
        policy_map: &ctx.policy_map,
    };
    let mut trajs = run_rollout_burst_beam(root.clone(), Vec::new(), &full_ctx);
    if ctx.core_mask != ctx.full_mask {
        let core_ctx = RolloutCtx {
            scenario: ctx.scenario,
            tier: ctx.tier,
            beam_width: (bw / 2).max(8),
            max_burst_steps: max_steps.saturating_sub(2).max(8),
            allowed_ult_mask: ctx.core_mask,
            allow_inflight_combo_ult: false,
            envelopes: ctx.envelopes,
            calib: &ctx.calib,
            policy_map: &ctx.policy_map,
        };
        trajs.extend(run_rollout_burst_beam(root, Vec::new(), &core_ctx));
    }
    trajs = prune_pareto_trajectories(trajs, 8);
    finalize_synthesized_programs(ctx.squad, ctx.scenario, trajs)
}

/// Full general Stratified Multi-Round Charging Beam + Rollout Burst Beam over `SimStepper`.
pub fn synthesize_beam_programs(input: &BeamSearchInput<'_>) -> Vec<SynthesizedProgram> {
    if input.squad.is_empty() {
        return Vec::new();
    }
    let policy_map = tier_policy_map(input.squad, input.derived_policies, input.tier);
    let calib = calibrate_squad_potential(input.squad, input.target, input.ctrl_slot, &policy_map);
    let n_slots = input.squad.len().min(4);
    let full_mask = (1u8 << n_slots) - 1;
    let core_mask = {
        let mut m = 0u8;
        for (i, slot) in input.squad.iter().enumerate().take(n_slots) {
            if slot.role == ResolvedRole::PrimaryCore
                || calib.slot_ult_value[i] > calib.burst_total_dmg * 0.06
            {
                m |= 1u8 << i;
            }
        }
        if m == 0 { full_mask } else { m }
    };
    let include_plunge = squad_supports_plunge(input.squad, &policy_map);

    let ctx = BeamCtx {
        squad: input.squad,
        target: input.target,
        scenario: input.scenario,
        horizon_ms: input.horizon_ms,
        ctrl_slot: input.ctrl_slot,
        tier: input.tier,
        envelopes: input.envelopes,
        calib,
        policy_map,
        include_plunge,
        opening_priorities: state::squad_opening_setup_priorities(input.squad),
        n_slots,
        full_mask,
        core_mask,
    };

    // 1. HotBurst: start directly in RolloutBurstBeam at t = 0
    if ctx.scenario == ScenarioMode::HotBurst {
        return run_hot_burst(&ctx);
    }

    // 2. Easy tier uses a compact one-round loop followed by a burst beam.
    //    Only falls back to the free-form charging beam if NO feasible repeating template exists.
    if ctx.tier == TierKey::Easy && ctx.scenario == ScenarioMode::Sustained {
        let mut max_effs = [1.0; 4];
        for (i, slot_max) in max_effs.iter_mut().enumerate().take(ctx.n_slots) {
            *slot_max = ctx.envelopes[i].max_eff;
        }
        let easy_ctx = EasyTierCtx {
            squad: ctx.squad,
            target: ctx.target,
            scenario: ctx.scenario,
            horizon_ms: ctx.horizon_ms,
            ctrl_slot: ctx.ctrl_slot,
            envelopes: ctx.envelopes,
            calib: &ctx.calib,
            policy_map: &ctx.policy_map,
            include_plunge: ctx.include_plunge,
            n_slots: ctx.n_slots,
            max_effs,
        };
        let trajs = search_easy_repeating_trajectories(&easy_ctx);
        return if trajs.is_empty() {
            Vec::new()
        } else {
            finalize_synthesized_programs(ctx.squad, ctx.scenario, trajs)
        };
    }

    // 3. Standard & Limit Tiers (and Timed mode): Stratified State-Space Charging Beam
    run_stratified_charge_beam(&ctx)
}

/// Prunes un-executable generated steps ONLY for auto-synthesized candidate programs
/// (NEVER called on user-supplied `pinned_program`!).
pub fn sanitize_candidate_via_dry_run(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
) -> (Vec<ProgramInstruction>, SimulationResult) {
    sanitize_candidate_inner(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        program,
        &mut NoopSink,
    )
}

pub fn sanitize_candidate_with_sensitivity(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
    sens_out: &mut [SlotDamageSensitivity; 4],
) -> (Vec<ProgramInstruction>, SimulationResult) {
    sanitize_candidate_inner(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        program,
        &mut SensitivitySink(sens_out),
    )
}

fn sanitize_candidate_inner<S: SimSink>(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    mut program: Vec<ProgramInstruction>,
    sink: &mut S,
) -> (Vec<ProgramInstruction>, SimulationResult) {
    for _ in 0..3 {
        if let Some(sens) = sink.sensitivity_mut() {
            *sens = [SlotDamageSensitivity::default(); 4];
        }
        let sim = execute_program_observed(
            squad, target, scenario, horizon_ms, ctrl_slot, &program, sink,
        );
        if !sim.any_blocked || program.len() <= 1 {
            if scenario == ScenarioMode::Sustained && !sustained_controller_closed(&sim.world) {
                let mut repair_st = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
                let mut mscratch = crate::combat::operators::MoveList::default();
                let mut all_ok = true;
                for (idx, inst) in program.iter().enumerate() {
                    if !repair_st.step_instruction(idx, inst, &mut mscratch)
                        || repair_st.any_blocked
                    {
                        all_ok = false;
                        break;
                    }
                }
                if all_ok {
                    let mut extra = Vec::new();
                    if append_sustained_controller_closure(
                        &mut repair_st,
                        program.len(),
                        |raw| extra.push(make_program_instruction(squad, &raw, 0)),
                        &mut mscratch,
                    ) && !extra.is_empty()
                    {
                        program.extend(extra);
                        if let Some(sens) = sink.sensitivity_mut() {
                            *sens = [SlotDamageSensitivity::default(); 4];
                        }
                        let rep_sim = execute_program_observed(
                            squad, target, scenario, horizon_ms, ctrl_slot, &program, sink,
                        );
                        return (program, rep_sim);
                    }
                }
            }
            return (program, sim);
        }
        let has_blocked_ready_followup =
            program
                .iter()
                .zip(sim.executed_mask.iter())
                .any(|(inst, &ok)| {
                    !ok && inst.is_derived_ult()
                        && inst.cue == crate::combat::api::CueConditionKind::OnReady
                });
        let mut filtered = Vec::with_capacity(program.len());
        if has_blocked_ready_followup {
            let mut probe_st = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
            let mut mscratch = crate::combat::operators::MoveList::default();
            for (mut inst, &ok) in program.into_iter().zip(sim.executed_mask.iter()) {
                if ok {
                    let _ = probe_st.step_instruction(filtered.len(), &inst, &mut mscratch);
                    filtered.push(inst);
                } else if inst.is_derived_ult()
                    && inst.cue == crate::combat::api::CueConditionKind::OnReady
                    && let Some(si) = crate::combat::operators::resolve_instruction_slot(
                        squad,
                        inst.slot,
                        &inst.operator_id,
                        |s| s.slot,
                        |s| s.operator_id,
                    )
                {
                    probe_st.describe_slot_moves(si, false, &mut mscratch);
                    let remaining = mscratch.iter().find_map(|m| {
                        (m.is_derived_ult()
                            && inst.form_id.as_deref() == Some(squad[si].kit.form_key(m.form)))
                        .then_some(m.block)
                        .flatten()
                        .and_then(|b| match b {
                            crate::combat::operators::MoveBlock::NeedsFinalStrikes {
                                remaining,
                                ..
                            } if remaining <= 2 => Some(remaining.max(1)),
                            _ => None,
                        })
                    });
                    if let Some(rem) = remaining {
                        inst.cue = crate::combat::api::CueConditionKind::AfterFinalStrike;
                        inst.cue_value = rem;
                        if probe_st.step_instruction(filtered.len(), &inst, &mut mscratch) {
                            filtered.push(inst);
                        }
                    }
                }
            }
        } else {
            for (inst, &ok) in program.into_iter().zip(sim.executed_mask.iter()) {
                if ok {
                    filtered.push(inst);
                }
            }
        }
        if filtered.is_empty() {
            return (filtered, sim);
        }
        program = filtered;
    }
    if let Some(sens) = sink.sensitivity_mut() {
        *sens = [SlotDamageSensitivity::default(); 4];
    }
    let sim = execute_program_observed(
        squad, target, scenario, horizon_ms, ctrl_slot, &program, sink,
    );
    (program, sim)
}
