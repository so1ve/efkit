mod burst;
mod charge_loop;
mod easy_tier;
mod rollout;
mod state;

pub use self::burst::{BurstPolishInput, polish_program_burst_on_squad};
pub(super) use self::state::{
    BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, MAX_INFLIGHT_PROBE_MS, has_unclosed_energy_locked_p2,
    primary_core_max_progress, resegment_unsplit_sustained_charge, sustained_controller_closed,
};
pub use self::state::{SlotChargeEnvelope, SynthesizedProgram, squad_has_zero_sp_cancel_toggle};

use crate::combat::api::{
    DerivedPolicyEntry, ProgramInstruction, ResolvedRole, ScenarioMode, TargetInput, TierKey,
};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::{SimStepper, SimulationResult, execute_program_observed};
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::equipment::SlotDamageSensitivity;

use self::burst::run_rollout_burst_beam;
use self::charge_loop::run_stratified_charge_beam;
use self::easy_tier::search_easy_repeating_trajectories;
use self::rollout::calibrate_squad_potential;
use self::state::{
    BeamCtx, EasyTierCtx, RolloutCtx, append_sustained_controller_closure, build_policy_map,
    finalize_synthesized_programs, make_program_instruction, prune_pareto_trajectories,
    squad_supports_plunge, squad_zero_sp_cancel_forms,
};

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
    let max_steps = ctx
        .horizon_ms
        .map(|h| ((h / 1_300) as usize).clamp(10, 24))
        .unwrap_or(14);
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
    trajs = prune_pareto_trajectories(trajs, 8, &ctx.zsp_forms);
    finalize_synthesized_programs(ctx.squad, ctx.scenario, trajs, &ctx.zsp_forms)
}

/// Full general Stratified Multi-Round Charging Beam + Rollout Burst Beam over `SimStepper`.
pub fn synthesize_beam_programs(input: &BeamSearchInput<'_>) -> Vec<SynthesizedProgram> {
    if input.squad.is_empty() {
        return Vec::new();
    }
    let policy_map = build_policy_map(input.derived_policies);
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
    let zsp_forms = squad_zero_sp_cancel_forms(input.squad);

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
        zsp_forms,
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
        if !trajs.is_empty() {
            return finalize_synthesized_programs(ctx.squad, ctx.scenario, trajs, &ctx.zsp_forms);
        }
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
        squad, target, scenario, horizon_ms, ctrl_slot, program, None,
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
        Some(sens_out),
    )
}

fn sanitize_candidate_inner(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    mut program: Vec<ProgramInstruction>,
    mut sens_out: Option<&mut [SlotDamageSensitivity; 4]>,
) -> (Vec<ProgramInstruction>, SimulationResult) {
    for _ in 0..3 {
        if let Some(sens) = sens_out.as_deref_mut() {
            *sens = [SlotDamageSensitivity::default(); 4];
        }
        let mut observers = SimObservers {
            trace: None,
            sensitivity: sens_out.as_deref_mut(),
        };
        let sim = execute_program_observed(
            squad,
            target,
            scenario,
            horizon_ms,
            ctrl_slot,
            &program,
            &mut observers,
        );
        if !sim.any_blocked || program.len() <= 1 {
            if scenario == ScenarioMode::Sustained && !sustained_controller_closed(&sim.world) {
                let mut repair_st = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
                let mut mscratch = crate::combat::operators::MoveList {
                    items: Vec::with_capacity(8),
                };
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
                        if let Some(sens) = sens_out.as_deref_mut() {
                            *sens = [SlotDamageSensitivity::default(); 4];
                        }
                        let mut rep_obs = SimObservers {
                            trace: None,
                            sensitivity: sens_out,
                        };
                        let rep_sim = execute_program_observed(
                            squad,
                            target,
                            scenario,
                            horizon_ms,
                            ctrl_slot,
                            &program,
                            &mut rep_obs,
                        );
                        return (program, rep_sim);
                    }
                }
            }
            return (program, sim);
        }
        let has_blocked_ready_p2 =
            program
                .iter()
                .zip(sim.executed_mask.iter())
                .any(|(inst, &ok)| {
                    !ok && inst.action == crate::combat::api::InstructionActionKind::UltimateP2
                        && inst.cue == crate::combat::api::CueConditionKind::OnReady
                });
        let mut filtered = Vec::with_capacity(program.len());
        if has_blocked_ready_p2 {
            let mut probe_st = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
            let mut mscratch = crate::combat::operators::MoveList {
                items: Vec::with_capacity(8),
            };
            for (mut inst, &ok) in program.into_iter().zip(sim.executed_mask.iter()) {
                if ok {
                    let _ = probe_st.step_instruction(filtered.len(), &inst, &mut mscratch);
                    filtered.push(inst);
                } else if inst.action == crate::combat::api::InstructionActionKind::UltimateP2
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
                    if let Some(rem) = mscratch.items.iter().find_map(|m| {
                        (m.action == crate::combat::api::InstructionActionKind::UltimateP2)
                            .then_some(m.block)
                            .flatten()
                            .and_then(|b| match b {
                                crate::combat::operators::MoveBlock::NeedsFinalStrikes {
                                    remaining,
                                    ..
                                } if remaining <= 2 => Some(remaining.max(1)),
                                _ => None,
                            })
                    }) {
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
    if let Some(sens) = sens_out.as_deref_mut() {
        *sens = [SlotDamageSensitivity::default(); 4];
    }
    let mut observers = SimObservers {
        trace: None,
        sensitivity: sens_out,
    };
    let sim = execute_program_observed(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        &program,
        &mut observers,
    );
    (program, sim)
}
