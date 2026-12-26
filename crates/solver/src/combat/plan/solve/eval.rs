use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    ChargeStatusCode, CueConditionKind, CueWaitKind, DerivedMovePolicyMode, DerivedPolicyEntry,
    Elem, GearScope, HoldKind, InstructionActionKind, ProgramInstruction, ResolvedRole,
    ScenarioMode, SectionKind, SlotLoadoutInput, SlotRoleReport, TargetInput, TierKey,
    TierSolutionReport,
};
use crate::combat::build::domain::SlotChargeEnvelope;
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{
    BuffTarget, MoveBlock, MoveList, MoveTacticalRole, StartView, resolve_instruction_slot,
};
use crate::combat::plan::beam::{
    BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, BeamSearchInput, BurstPolishInput, MAX_INFLIGHT_PROBE_MS,
    SynthesizedProgram, has_unclosed_energy_locked_p2, polish_program_burst_on_squad,
    primary_core_max_progress, sustained_controller_closed, synthesize_beam_programs,
};
use crate::combat::plan::{
    report_primary_metric, slot_can_accelerate_mid_charge, slot_dual_purpose_lead_in_ms,
};
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, is_clean_report, preference_score, report_controller_closed,
    role_reports_for_squad, tier_objective_score,
};
use super::loadout_opt::{LoadoutOptRequest, LoadoutPass, optimize_loadout_for_program};

pub(super) struct FastScreenJob {
    pub beam_score: f64,
    pub skey: ProgSigKey,
    pub tier: TierKey,
}

pub(super) struct FastScreenOutcome {
    pub skey: ProgSigKey,
    pub program: Vec<ProgramInstruction>,
    pub score: f64,
    pub clean: bool,
    pub sims: u32,
}

pub(super) struct DeepFinalistJob<'a> {
    pub tier: TierKey,
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub cand_prog: &'a [ProgramInstruction],
}

pub(super) struct DeepFinalistOutcome {
    pub winner: WinningNative,
    pub sims: u32,
}

pub(super) fn eval_pinned_hypothesis(
    ctx: &SolveContext<'_>,
    incumbent: &[SlotLoadoutInput],
    hyp_idx: usize,
    ctrl: u8,
) -> (TierSolutionReport, u32) {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[hyp_idx];
    let pinned_prog = req.pinned_program.as_deref().unwrap();
    let mut sims = 0u32;
    let (opt_inputs, exact_prog, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp,
            gear_scope: req.gear_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: ctrl,
            raw_program: pinned_prog,
            charge_cushion: 0.0,
            pass: LoadoutPass::ExactProgram,
        },
        &mut sims,
    );
    let opt_panels = compute_squad_panels(&opt_inputs);
    let (roles, opt_role_reports, _) =
        crate::combat::build::roles::resolve_squad_roles(&opt_inputs, &opt_panels);
    let opt_squad =
        crate::combat::engine::world::compile_squad_static(&opt_inputs, &opt_panels, &roles);
    let rep = build_tier_solution_report(TierReportInput {
        tier: TierKey::Standard,
        squad: &opt_squad,
        incumbent_inputs: incumbent,
        chosen_inputs: &opt_inputs,
        role_reports: &opt_role_reports,
        target: &req.target,
        scenario: req.scenario,
        horizon_combat_ms: ctx.horizon_ms,
        controller_slot: ctrl,
        program: exact_prog,
        include_details: true,
        require_primary_ult_closure: false,
    });
    (rep, sims)
}

pub(super) fn eval_beam_spec(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    ctrl_slot: u8,
    synth_tier: TierKey,
    seed_envelopes: &[[SlotChargeEnvelope; 4]],
    run_consumable_seeds: bool,
) -> Vec<SynthesizedProgram> {
    let prep = &ctx.prepared_hyps[hyp_idx];
    let input = BeamSearchInput {
        squad: &prep.seed_squad,
        target: &ctx.req.target,
        scenario: ctx.req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot,
        tier: synth_tier,
        envelopes: &prep.envelopes,
        derived_policies: &ctx.req.derived_policies,
    };
    let consumable_seeds: &[Vec<SquadSlotStatic>] =
        if !run_consumable_seeds || prep.consumable_seeds.is_empty() {
            &[]
        } else {
            &prep.consumable_seeds[prep.consumable_seeds.len() - 1..]
        };
    let seeds: Vec<_> = seed_envelopes
        .iter()
        .map(|envelopes| (prep.seed_squad.as_slice(), envelopes))
        .chain(
            consumable_seeds
                .iter()
                .map(|squad| (squad.as_slice(), &prep.envelopes)),
        )
        .collect();
    crate::par_map(&seeds, |&(squad, envelopes)| {
        synthesize_beam_programs(&BeamSearchInput {
            squad,
            envelopes,
            ..input
        })
    })
    .into_iter()
    .flatten()
    .collect()
}

pub(super) fn eval_fast_screen(ctx: &SolveContext<'_>, job: &FastScreenJob) -> FastScreenOutcome {
    let hyp_idx = job.skey.hyp_idx as usize;
    let hyp = &ctx.hypotheses[hyp_idx];
    let cushion = job.tier.charge_cushion();
    let mut sims = 0u32;
    let (inputs, program, score) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp,
            gear_scope: ctx.req.gear_scope,
            auto_consumables: ctx.req.auto_consumables,
            target: &ctx.req.target,
            scenario: ctx.req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: job.skey.ctrl_slot,
            raw_program: &job.skey.program,
            charge_cushion: cushion,
            pass: LoadoutPass::Screen,
        },
        &mut sims,
    );
    let equipped = EquippedFinalist::new(ctx, job.tier, hyp_idx, job.skey.ctrl_slot, inputs);
    let clean = is_clean_report(&equipped.replay(program.clone()));
    FastScreenOutcome {
        skey: job.skey.clone(),
        program,
        score,
        clean,
        sims: sims + 1,
    }
}

fn slot_has_ultimate_follow_up(
    squad: &[SquadSlotStatic],
    idx: usize,
    slot: &SquadSlotStatic,
) -> bool {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    slot.kit.describe_moves(
        &slot.kit.initial_state(StartView { hot_start: false }),
        slot.probe_world_view(idx as u8, slot0_elem),
        &mut moves,
    );
    moves
        .items
        .iter()
        .any(|mv| mv.action == InstructionActionKind::UltimateP2)
}

fn support_has_ultimate_follow_up(squad: &[SquadSlotStatic]) -> bool {
    squad
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.role == ResolvedRole::PureSupport)
        .any(|(idx, slot)| slot_has_ultimate_follow_up(squad, idx, slot))
}

fn splits_immediate_precise_followup(report: &TierSolutionReport, insert_pos: usize) -> bool {
    insert_pos > 0
        && matches!(
            report
                .cues
                .iter()
                .find(|c| c.program_index == insert_pos)
                .and_then(|c| c.linkage.as_ref()),
            Some(crate::combat::api::CueLinkageKind::DerivedFollowUp {
                parent_program_index: Some(parent),
                is_precise_timing: true,
                ..
            }) if *parent + 1 == insert_pos
        )
}

fn has_ally_ult_after_primary_ult(
    squad: &[SquadSlotStatic],
    program: &[ProgramInstruction],
) -> bool {
    let mut seen_primary_ult = false;
    for step in program.iter().filter(|p| {
        p.section == SectionKind::BurstPayoff && p.action == InstructionActionKind::Ultimate
    }) {
        let Some(idx) = resolve_instruction_slot(
            squad,
            step.slot,
            &step.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        ) else {
            continue;
        };
        if squad[idx].role == ResolvedRole::PrimaryCore {
            seen_primary_ult = true;
        } else if seen_primary_ult {
            return true;
        }
    }
    false
}

fn promote_suffix_to_burst(program: &mut [ProgramInstruction], end: usize, first: usize) {
    if first >= end {
        return;
    }
    let (charge, payoff) = program[..end].split_at_mut(first);
    // Moving the payoff can leave just the anchor of a formerly longer round.
    if let [.., previous, last] = charge
        && last.loop_round != previous.loop_round
        && last.loop_round == payoff[0].loop_round
    {
        last.loop_round = previous.loop_round;
    }
    for step in payoff {
        step.section = SectionKind::BurstPayoff;
        step.loop_round = 0;
    }
}

/// Anchors `BurstPayoff` causally on the first `PrimaryCore` Ultimate `k_core`:
/// only Ultimates before `k_core` whose burst buff / field / zone still covers `k_core`
/// (with no cross-round SP-regen stall) are pulled into `BurstPayoff`; mid-charge
/// accelerating Ultimates and subsequent charging `Battle / Combo / Pickup` steps
/// remain in `SectionKind::ChargeLoop`.
fn normalize_burst(
    program: &mut [ProgramInstruction],
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
) {
    if scenario == ScenarioMode::HotBurst {
        for step in program.iter_mut() {
            step.section = SectionKind::BurstPayoff;
            step.loop_round = 0;
        }
        return;
    }
    let end = program.partition_point(|p| p.section == SectionKind::ChargeLoop);
    if end == 0 || squad.is_empty() {
        return;
    }
    if scenario == ScenarioMode::Timed {
        let tail = program[..end]
            .iter()
            .rposition(|p| p.action == InstructionActionKind::Battle)
            .map_or(0, |i| i + 1);
        let mut first = program[..end].iter().enumerate().find_map(|(i, p)| {
            (i >= tail && p.action == InstructionActionKind::Ultimate).then_some(i)
        });
        if let Some(h_ms) = horizon_ms.filter(|&h| h >= 20_000) {
            let endgame_cutoff = h_ms.saturating_sub(7_000);
            let scan_from = program.len().saturating_sub(12).min(end);
            if program[scan_from..end]
                .iter()
                .any(|p| p.action == InstructionActionKind::Ultimate)
            {
                let mut sim = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
                let mut scratch = MoveList {
                    items: Vec::with_capacity(8),
                };
                for (i, inst) in program[..end].iter().enumerate() {
                    if !sim.step_instruction(i, inst, &mut scratch) {
                        break;
                    }
                    if i >= scan_from
                        && inst.action == InstructionActionKind::Ultimate
                        && sim.world.clock.combat_ms >= endgame_cutoff
                    {
                        first = Some(first.map_or(i, |prev| prev.min(i)));
                        break;
                    }
                }
            }
        }
        if let Some(first_idx) = first {
            promote_suffix_to_burst(program, end, first_idx);
        }
        return;
    }

    if !program[..end]
        .iter()
        .any(|p| p.action == InstructionActionKind::Ultimate)
    {
        return;
    }

    let has_primary = squad.iter().any(|s| s.role == ResolvedRole::PrimaryCore);
    let is_primary_slot = |fslot: u8| {
        if has_primary {
            squad
                .iter()
                .any(|s| s.slot == fslot && s.role == ResolvedRole::PrimaryCore)
        } else {
            fslot == squad[0].slot
        }
    };
    let Some(k_core) = program
        .iter()
        .position(|p| p.action == InstructionActionKind::Ultimate && is_primary_slot(p.slot))
    else {
        return;
    };

    let mut sim = SimStepper::new(squad, target, scenario, horizon_ms, ctrl_slot);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut press_cb = Vec::with_capacity(k_core + 1);
    for (i, inst) in program[..k_core].iter().enumerate() {
        if !sim.step_instruction(i, inst, &mut scratch) {
            return;
        }
        press_cb.push(sim.world.clock.combat_ms);
    }
    sim.flush_now();
    // Advance up to `k_core` press readiness without consuming its cues so active buffs/fields are exact.
    let mut probe_core = sim.clone();
    if probe_core.step_instruction(k_core, &program[k_core], &mut scratch) {
        let delta = probe_core
            .world
            .clock
            .combat_ms
            .saturating_sub(sim.world.clock.combat_ms);
        if delta > 0 {
            sim.advance_by_combat_ms(delta);
        }
    }
    let t_core = sim.world.clock.combat_ms;
    press_cb.push(t_core);

    let tail = program[..k_core.min(end)]
        .iter()
        .rposition(|p| {
            matches!(
                p.action,
                InstructionActionKind::Battle
                    | InstructionActionKind::Combo
                    | InstructionActionKind::Pickup
            )
        })
        .map_or(0, |i| i + 1);

    let mut burst_start = k_core.min(end);
    for j in (0..k_core.min(end)).rev() {
        if program[j].action != InstructionActionKind::Ultimate {
            continue;
        }
        let Some(dense_j) = resolve_instruction_slot(
            squad,
            program[j].slot,
            &program[j].operator_id,
            |s| s.slot,
            |s| s.operator_id,
        ) else {
            continue;
        };
        let slot_j = &squad[dense_j];
        let t_j = press_cb[j];
        if j >= tail {
            if t_core.saturating_sub(t_j) <= 15_000 {
                burst_start = j;
            }
            continue;
        }
        if slot_can_accelerate_mid_charge(slot_j) {
            continue;
        }
        if slot_dual_purpose_lead_in_ms(slot_j).is_none() {
            burst_start = j;
            continue;
        }
        let covers_core = sim.world.buffs.iter().any(|b| {
            usize::from(b.owner_slot) == dense_j
                && b.expires_combat_ms > t_core
                && matches!(
                    b.target,
                    BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
                )
        }) || sim
            .world
            .active_fields
            .iter()
            .any(|f| usize::from(f.owner_slot) == dense_j && f.expires_combat_ms > t_core)
            || sim.world.active_slots()[dense_j].energy_lock_until_ms > t_core;
        let max_ult_win = slot_j
            .ult_charge_profile
            .short_burst_window_ms
            .map(|w| u64::from(w) + 600)
            .or_else(|| {
                (slot_j.ult_charge_profile.self_energy_lock_ms > 0)
                    .then_some(u64::from(slot_j.ult_charge_profile.self_energy_lock_ms) + 600)
            })
            .unwrap_or(12_000);
        let max_gap = (j..k_core)
            .map(|m| press_cb[m + 1].saturating_sub(press_cb[m]))
            .max()
            .unwrap_or(0);
        if covers_core && max_gap <= 6_500 && t_core.saturating_sub(t_j) <= max_ult_win {
            burst_start = j;
        }
    }

    promote_suffix_to_burst(program, end, burst_start);
}

#[derive(Clone, Copy)]
enum EditMode {
    Equipped,
    ChargeProbe,
    InsertUlt { charge_probe: bool },
    AddPreference,
}

fn preserves_casts_and_charge(
    base: &TierSolutionReport,
    trial: &TierSolutionReport,
    mode: EditMode,
) -> bool {
    // Both reports are for the same occupied slots. Feasibility already
    // excludes Deficit and Unreachable, leaving only the tier reserve to check.
    base.charge_by_slot
        .iter()
        .zip(&trial.charge_by_slot)
        .all(|(a, b)| {
            b.ult_casts >= a.ult_casts
                && (matches!(
                    mode,
                    EditMode::ChargeProbe | EditMode::InsertUlt { charge_probe: true }
                ) || b.status != ChargeStatusCode::Tight
                    || a.status == ChargeStatusCode::Tight)
        })
}

pub(super) fn has_high_sp_non_sp_dead_stall(report: &TierSolutionReport) -> bool {
    report.cues.iter().any(|cue| {
        cue.sp_before >= 150.0
            && cue.wait_before.as_ref().is_some_and(|w| {
                w.wait_combat_ms > 4_000
                    && matches!(
                        w.reason,
                        CueWaitKind::StanceLockout { .. } | CueWaitKind::SkillCooldown { .. }
                    )
            })
    })
}

fn wasted_burst_link_count(squad: &[SquadSlotStatic], report: &TierSolutionReport) -> usize {
    if !squad.iter().any(|s| s.role != ResolvedRole::PureSupport) {
        return 0;
    }
    let mut count = 0usize;
    for (idx, cue) in report.cues.iter().enumerate() {
        if !cue.grants_link {
            continue;
        }
        if let Some(consumer) = report.cues[idx + 1..]
            .iter()
            .find(|c| c.consumed_link_stacks > 0)
        {
            let in_burst = cue.section == SectionKind::BurstPayoff
                || consumer.section == SectionKind::BurstPayoff;
            let is_pure_support = squad
                .iter()
                .any(|s| s.slot == consumer.slot && s.role == ResolvedRole::PureSupport);
            if in_burst
                && (consumer.total_damage <= 1e-6
                    || (is_pure_support
                        && matches!(
                            consumer.action,
                            InstructionActionKind::Ultimate | InstructionActionKind::Battle
                        )))
            {
                count += 1;
            }
        }
    }
    count
}

fn has_wasted_burst_support_link(squad: &[SquadSlotStatic], report: &TierSolutionReport) -> bool {
    wasted_burst_link_count(squad, report) > 0
}

fn slot_stance_ult_duration_ms(
    squad: &[SquadSlotStatic],
    idx: usize,
    slot: &SquadSlotStatic,
) -> Option<u32> {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    slot.kit.describe_moves(
        &slot.kit.initial_state(StartView { hot_start: false }),
        slot.probe_world_view(idx as u8, slot0_elem),
        &mut moves,
    );
    moves.items.iter().find_map(|mv| {
        (mv.action == InstructionActionKind::Ultimate)
            .then(|| mv.opens_enhanced_basic_stance_ms())
            .flatten()
    })
}

fn slot_ult_can_off_field_without_stance(
    squad: &[SquadSlotStatic],
    idx: usize,
    slot: &SquadSlotStatic,
) -> bool {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    slot.kit.describe_moves(
        &slot.kit.initial_state(StartView { hot_start: false }),
        slot.probe_world_view(idx as u8, slot0_elem),
        &mut moves,
    );
    moves.items.iter().any(|mv| {
        mv.action == InstructionActionKind::Ultimate
            && mv.can_off_field
            && mv.opens_enhanced_stance.is_none()
    })
}

fn pool_settlement_policy_keys(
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
        for mv in &moves.items {
            if mv.waits_for_inflight_damage
                && mv.tactical_role == MoveTacticalRole::ChainContinuation
                && let Some(key) = mv.derived_policy_key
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

fn squad_supports_plunge_with_policies(
    squad: &[SquadSlotStatic],
    derived_policies: &[DerivedPolicyEntry],
) -> bool {
    if derived_policies
        .iter()
        .any(|p| p.mode == DerivedMovePolicyMode::Forbid && p.key.ends_with("plunge"))
    {
        return false;
    }
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    squad.iter().enumerate().take(4).any(|(idx, slot)| {
        slot.kit.describe_moves(
            &slot.kit.initial_state(StartView { hot_start: false }),
            slot.probe_world_view(idx as u8, slot0_elem),
            &mut moves,
        );
        moves
            .items
            .iter()
            .any(|m| m.tactical_role == MoveTacticalRole::PlungeEnabler)
    })
}

fn insert_move_with_cue(
    program: &[ProgramInstruction],
    i: usize,
    slot: &SquadSlotStatic,
    action: InstructionActionKind,
    form_id: Option<String>,
    cue: CueConditionKind,
    cue_value: u8,
) -> Vec<ProgramInstruction> {
    let mut trial = program.to_vec();
    let next = program.get(i);
    trial.insert(
        i,
        ProgramInstruction {
            slot: slot.slot,
            operator_id: slot.operator_id.to_string(),
            action,
            form_id,
            cue,
            cue_value,
            hold_kind: None,
            hold_ms: None,
            section: next.map_or(SectionKind::BurstPayoff, |p| p.section),
            loop_round: next.map_or(0, |p| p.loop_round),
        },
    );
    trial
}

fn insert_ready_move(
    program: &[ProgramInstruction],
    i: usize,
    slot: &SquadSlotStatic,
    action: InstructionActionKind,
    form_id: Option<String>,
) -> Vec<ProgramInstruction> {
    insert_move_with_cue(
        program,
        i,
        slot,
        action,
        form_id,
        CueConditionKind::OnReady,
        0,
    )
}

struct EquippedFinalist<'a> {
    ctx: &'a SolveContext<'a>,
    tier: TierKey,
    hyp_idx: usize,
    ctrl: u8,
    inputs: Vec<SlotLoadoutInput>,
    squad: Vec<SquadSlotStatic>,
    roles: Vec<SlotRoleReport>,
}

impl<'a> EquippedFinalist<'a> {
    fn new(
        ctx: &'a SolveContext<'a>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl: u8,
        inputs: Vec<SlotLoadoutInput>,
    ) -> Self {
        let panels = compute_squad_panels(&inputs);
        let squad = ctx
            .squad_template
            .instantiate_with_roles(&panels, &ctx.hypotheses[hyp_idx].roles);
        let roles = role_reports_for_squad(&squad, &inputs);
        Self {
            ctx,
            tier,
            hyp_idx,
            ctrl,
            inputs,
            squad,
            roles,
        }
    }

    fn replay(&self, mut program: Vec<ProgramInstruction>) -> TierSolutionReport {
        let req = self.ctx.req;
        normalize_burst(
            &mut program,
            &self.squad,
            &req.target,
            req.scenario,
            self.ctx.horizon_ms,
            self.ctrl,
        );
        build_tier_solution_report(TierReportInput {
            tier: self.tier,
            squad: &self.squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &self.inputs,
            role_reports: &self.roles,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: self.ctx.horizon_ms,
            controller_slot: self.ctrl,
            program,
            include_details: false,
            require_primary_ult_closure: true,
        })
    }

    // A different prefix can change which form actually executes. Count the
    // resolved policy keys, including follow-ups, instead of guessing from form IDs.
    fn preferred_executions(
        &self,
        program: &[ProgramInstruction],
    ) -> Option<FxHashMap<&'static str, usize>> {
        let req = self.ctx.req;
        let mut counts = FxHashMap::default();
        if req.derived_policies.is_empty() {
            return Some(counts);
        }
        let mut sim = SimStepper::new(
            &self.squad,
            &req.target,
            req.scenario,
            self.ctx.horizon_ms,
            self.ctrl,
        );
        let mut scratch = MoveList {
            items: Vec::with_capacity(8),
        };
        let mut used = FxHashSet::default();
        for (i, inst) in program.iter().enumerate() {
            sim.step_instruction(i, inst, &mut scratch);
            if let Some((key, starts_policy)) = sim.last_derived_policy {
                match req
                    .derived_policies
                    .iter()
                    .rev()
                    .find(|p| p.key == key)
                    .map(|p| p.mode)
                {
                    Some(DerivedMovePolicyMode::Prefer) => *counts.entry(key).or_default() += 1,
                    Some(DerivedMovePolicyMode::Forbid) => return None,
                    Some(DerivedMovePolicyMode::OncePerRound)
                        if starts_policy && !used.insert((inst.loop_round, key)) =>
                    {
                        return None;
                    }
                    _ => {}
                }
            }
        }
        Some(counts)
    }

    // A clean winner can end screening before the beam reaches a route
    // with every preferred action. Try missing moves where they are ready.
    fn add_preferred_moves(
        &self,
        mut report: TierSolutionReport,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let req = self.ctx.req;
        for policy in &req.derived_policies {
            if policy.mode != DerivedMovePolicyMode::Prefer
                || self
                    .preferred_executions(&report.program)
                    .is_none_or(|counts| counts.contains_key(policy.key.as_str()))
            {
                continue;
            }
            let mut prefix = SimStepper::new(
                &self.squad,
                &req.target,
                req.scenario,
                self.ctx.horizon_ms,
                self.ctrl,
            );
            let mut moves = MoveList::default();
            let mut trials = Vec::new();
            for (i, inst) in report.program.iter().enumerate() {
                for (slot_idx, slot) in self.squad.iter().enumerate() {
                    prefix.describe_slot_moves(slot_idx, true, &mut moves);
                    for mv in &moves.items {
                        if mv.block.is_some() || mv.derived_policy_key != Some(policy.key.as_str())
                        {
                            continue;
                        }
                        trials.push(insert_ready_move(
                            &report.program,
                            i,
                            slot,
                            mv.action,
                            Some(mv.form_id.into()),
                        ));
                    }
                }
                if !prefix.step_instruction(i, inst, &mut moves) {
                    break;
                }
            }
            if let Some(next) =
                self.best_edit(&report, trials.into_iter(), EditMode::AddPreference, sims)
            {
                report = next;
            }
        }
        report
    }

    // Score edits against the same incumbent so the iteration order cannot
    // turn a series of small losses into an accepted tie.
    fn best_edit(
        &self,
        base: &TierSolutionReport,
        trials: impl Iterator<Item = Vec<ProgramInstruction>>,
        mode: EditMode,
        sims: &mut u32,
    ) -> Option<TierSolutionReport> {
        let scenario = self.ctx.req.scenario;
        let preferred = self.preferred_executions(&base.program)?;
        let base_clean = is_clean_report(base);
        let base_ctrl_closed = report_controller_closed(base);
        let base_dead_stall = has_high_sp_non_sp_dead_stall(base);
        let base_cov_warn = base.cues.iter().any(|c| c.coverage_warning.is_some());
        let guard_support_link = matches!(mode, EditMode::InsertUlt { .. })
            && !has_wasted_burst_support_link(&self.squad, base);
        let objective = |report: &TierSolutionReport, count| {
            let score = tier_objective_score(self.tier, scenario, report);
            if matches!(mode, EditMode::AddPreference) {
                preference_score(score, count)
            } else {
                score
            }
        };
        let obj = objective(base, preferred.len());
        let mut best = None;
        let mut best_obj = f64::NEG_INFINITY;
        for trial in trials {
            let cand = self.replay(trial);
            *sims += 1;
            if !cand.feasible
                || (base_clean && !is_clean_report(&cand))
                || (base_ctrl_closed && !report_controller_closed(&cand))
                || (!base_dead_stall && has_high_sp_non_sp_dead_stall(&cand))
                || (!base_cov_warn && cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                || (guard_support_link && has_wasted_burst_support_link(&self.squad, &cand))
                // Keep exact solo templates repeatable on replay.
                || (self.squad.len() == 1
                    && base.charge_repeat_count > 1
                    && !base.has_tail_variation
                    && (cand.has_tail_variation || cand.charge_repeat_count <= 1))
                || !preserves_casts_and_charge(base, &cand, mode)
            {
                continue;
            }
            let Some(counts) = self.preferred_executions(&cand.program) else {
                continue;
            };
            let score = objective(&cand, counts.len());
            if score <= best_obj {
                continue;
            }
            let safe_tie = cand.program.len() <= base.program.len()
                && (cand.button_press_count < base.button_press_count
                    || cand.program.len() < base.program.len())
                && score >= obj - 1e-6
                && report_primary_metric(scenario, &cand)
                    >= report_primary_metric(scenario, base) - 1e-6
                && cand.tightest_slack_ms.unwrap_or(u32::MAX)
                    >= base.tightest_slack_ms.unwrap_or(u32::MAX);
            if (score > obj + 1e-3 || safe_tie)
                && preferred
                    .iter()
                    .all(|(key, count)| counts.get(key) >= Some(count))
            {
                best = Some(cand);
                best_obj = score;
            }
        }
        best
    }

    fn reoptimize(
        &self,
        base: &TierSolutionReport,
        program: &[ProgramInstruction],
        sims: &mut u32,
    ) -> Option<(Self, TierSolutionReport)> {
        let req = self.ctx.req;
        let mut warm_hyp = self.ctx.hypotheses[self.hyp_idx].clone();
        warm_hyp.seed_inputs.clone_from(&self.inputs);
        let (inputs, program, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &self.ctx.squad_template,
                hyp: &warm_hyp,
                gear_scope: req.gear_scope,
                auto_consumables: req.auto_consumables,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: self.ctx.horizon_ms,
                controller_slot: self.ctrl,
                raw_program: program,
                charge_cushion: self.tier.charge_cushion(),
                pass: LoadoutPass::Reoptimize,
            },
            sims,
        );
        let equipped = Self::new(self.ctx, self.tier, self.hyp_idx, self.ctrl, inputs);
        let candidate = equipped.replay(program);
        *sims += 1;
        let base_cov_warn = base.cues.iter().any(|c| c.coverage_warning.is_some());
        if candidate.feasible
            && (!is_clean_report(base) || is_clean_report(&candidate))
            && (base_cov_warn || candidate.cues.iter().all(|c| c.coverage_warning.is_none()))
            && tier_objective_score(self.tier, req.scenario, &candidate)
                > tier_objective_score(self.tier, req.scenario, base) + 1e-3
            && let Some(counts) = equipped.preferred_executions(&candidate.program)
            && self
                .preferred_executions(&base.program)
                .is_none_or(|preferred| {
                    preferred
                        .iter()
                        .all(|(key, count)| counts.get(key) >= Some(count))
                })
        {
            Some((equipped, candidate))
        } else {
            None
        }
    }

    fn charge_probe(&self) -> Option<Self> {
        let req = self.ctx.req;
        if req.gear_scope == GearScope::LockedOnly || req.scenario == ScenarioMode::HotBurst {
            return None;
        }
        let prep = &self.ctx.prepared_hyps[self.hyp_idx];
        let mut inputs = self.inputs.clone();
        let mut boosted = false;
        for (member, envelope) in self.squad.iter().zip(&prep.envelopes) {
            let slot = &mut inputs[member.slot as usize];
            let available = envelope.max_eff - self.tier.charge_cushion();
            let current = member.panel.report.ult_charge_eff;
            if available > current && !slot.equip_locked.iter().all(|&locked| locked) {
                slot.extra_ult_charge += (available - current) * 100.0;
                boosted = true;
            }
        }
        boosted.then(|| Self::new(self.ctx, self.tier, self.hyp_idx, self.ctrl, inputs))
    }

    fn refine(&mut self, mut report: TierSolutionReport, sims: &mut u32) -> TierSolutionReport {
        if !report.feasible {
            return report;
        }
        // In a sustained cycle, remove wasted charging presses before deciding
        // how far a support Ultimate can advance. In fixed windows, give the
        // last casts a chance to land before testing whether they contribute.
        let scenario = self.ctx.req.scenario;
        if scenario == ScenarioMode::Sustained {
            report = self.prune(report, true, sims);
        }
        let original = report.program.clone();
        report = self.advance_ultimates(report, EditMode::Equipped, sims);
        report = self.align_short_window_ultimates(report, EditMode::Equipped, sims);
        report = self.defer_wasted_link_granters(report, EditMode::Equipped, sims);
        // A different loadout may fund an earlier cast. Use the envelope only
        // to find the order, then fit real gear once for the entire program.
        if let Some(probe) = self.charge_probe() {
            let base = probe.replay(report.program.clone());
            *sims += 1;
            let advanced = probe.advance_ultimates(base, EditMode::ChargeProbe, sims);
            let advanced =
                probe.align_short_window_ultimates(advanced, EditMode::ChargeProbe, sims);
            let advanced = probe.defer_wasted_link_granters(advanced, EditMode::ChargeProbe, sims);
            // If the probe cannot win on real gear, an advance that was
            // already affordable can still change which pieces are best.
            let proposed = (advanced.program != report.program).then_some(&advanced.program);
            let affordable =
                (report.program != original && is_clean_report(&report)).then_some(&report.program);
            let winner = proposed.into_iter().chain(affordable).find_map(|program| {
                self.reoptimize(&report, program, sims)
                    .filter(|(_, candidate)| {
                        preserves_casts_and_charge(&report, candidate, EditMode::Equipped)
                    })
            });
            if let Some((equipped, candidate)) = winner {
                *self = equipped;
                report = candidate;
            }
        }
        if scenario != ScenarioMode::Sustained {
            report = self.prune(report, false, sims);
        }
        report
    }

    fn advance_ultimates(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let req = self.ctx.req;
        let scenario = req.scenario;
        let prep = &self.ctx.prepared_hyps[self.hyp_idx];
        // Timed terminals can consist entirely of charging steps. Look back
        // through the last few presses regardless of the section labels.
        let endgame = match scenario {
            ScenarioMode::Sustained => report
                .program
                .partition_point(|p| p.section == SectionKind::ChargeLoop),
            ScenarioMode::Timed | ScenarioMode::HotBurst => 0,
        };
        for i in endgame..report.program.len() {
            let step = &report.program[i];
            if step.action != InstructionActionKind::Ultimate
                || (scenario != ScenarioMode::HotBurst
                    && self
                        .squad
                        .iter()
                        .any(|s| s.slot == step.slot && s.role == ResolvedRole::PrimaryCore))
            {
                continue;
            }
            let Some((_, slot_entry)) = self
                .squad
                .iter()
                .enumerate()
                .find(|(_, s)| s.slot == step.slot)
            else {
                continue;
            };
            let can_accelerate =
                scenario == ScenarioMode::Sustained && slot_can_accelerate_mid_charge(slot_entry);
            // Most earlier positions have too little energy. Walk the shared
            // prefix once and only build full audit traces for possible casts.
            let mut prefix = SimStepper::new(
                &self.squad,
                &req.target,
                scenario,
                self.ctx.horizon_ms,
                self.ctrl,
            );
            let mut scratch = MoveList {
                items: Vec::with_capacity(8),
            };
            let mut positions = Vec::new();
            for (j, inst) in report.program[..i].iter().enumerate() {
                let in_lead_in = scenario == ScenarioMode::Sustained
                    && j >= endgame.saturating_sub(6)
                    && primary_core_max_progress(&prefix, &self.squad, &prep.envelopes)
                        >= BURST_LEAD_IN_MIN_PRIMARY_PROGRESS;
                let in_window = if scenario == ScenarioMode::Timed {
                    j >= i.saturating_sub(14)
                } else {
                    j >= endgame
                };
                if (in_window || can_accelerate || in_lead_in)
                    && !splits_immediate_precise_followup(&report, j)
                {
                    let mut probe_step = prefix.clone();
                    if probe_step.step_instruction(j, step, &mut scratch)
                        && (scenario != ScenarioMode::Timed
                            || step.section != SectionKind::BurstPayoff
                            || report.program[j].section == SectionKind::BurstPayoff
                            || self
                                .ctx
                                .horizon_ms
                                .filter(|&h| h >= 20_000)
                                .is_none_or(|h| {
                                    probe_step.world.clock.combat_ms >= h.saturating_sub(7_000)
                                }))
                    {
                        positions.push(j);
                    }
                }
                if !prefix.step_instruction(j, inst, &mut scratch) {
                    break;
                }
            }
            let trials = positions.into_iter().rev().map(|j| {
                let mut trial = report.program.clone();
                trial[i].section = trial[j].section;
                trial[i].loop_round = trial[j].loop_round;
                trial[j..=i].rotate_right(1);
                trial
            });
            if let Some(next) = self.best_edit(&report, trials, mode, sims) {
                report = next;
            }
        }
        report
    }

    /// Moves premature short-window off-field buffer Ultimates (`<= 12s`) later into a long carry
    /// stance (`stance_dur_ms >= short_win_ms + 3s`, without crossing their own `UltimateP2`) so
    /// their buff window covers the enhanced Battle payoff.
    fn align_short_window_ultimates(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let len = report.program.len();
        if len < 2 {
            return report;
        }
        let stance_ult_durs: [Option<u32>; 4] = std::array::from_fn(|idx| {
            self.squad
                .get(idx)
                .and_then(|s| slot_stance_ult_duration_ms(&self.squad, idx, s))
        });
        if stance_ult_durs.iter().all(Option::is_none) {
            return report;
        }
        for i in 0..len {
            if i >= report.program.len() {
                break;
            }
            let step = &report.program[i];
            if step.action != InstructionActionKind::Ultimate {
                continue;
            }
            let Some((dense_idx, slot_entry)) = self
                .squad
                .iter()
                .enumerate()
                .find(|(_, s)| s.slot == step.slot)
            else {
                continue;
            };
            if slot_entry.role == ResolvedRole::PrimaryCore
                || !slot_ult_can_off_field_without_stance(&self.squad, dense_idx, slot_entry)
            {
                continue;
            }
            let Some(short_win_ms) = slot_entry
                .ult_charge_profile
                .short_burst_window_ms
                .filter(|&w| w <= 12_000)
            else {
                continue;
            };
            let cur_len = report.program.len();
            let raw_max_k = (i + 8).min(cur_len.saturating_sub(1));
            if i >= raw_max_k {
                continue;
            }
            let mut max_k = i;
            for (k, p) in report
                .program
                .iter()
                .enumerate()
                .take(raw_max_k + 1)
                .skip(i + 1)
            {
                if p.slot == step.slot && p.action == InstructionActionKind::UltimateP2 {
                    break;
                }
                if p.action == InstructionActionKind::Ultimate
                    && let Some((d, s)) = self
                        .squad
                        .iter()
                        .enumerate()
                        .find(|(_, s)| s.slot == p.slot)
                    && s.role == ResolvedRole::PrimaryCore
                    && !stance_ult_durs
                        .get(d)
                        .copied()
                        .flatten()
                        .is_some_and(|dur| dur >= short_win_ms.saturating_add(3_000))
                {
                    break;
                }
                max_k = k;
            }
            if i >= max_k {
                continue;
            }
            let Some(rel_st) = report.program[i + 1..=max_k].iter().position(|p| {
                p.action == InstructionActionKind::Ultimate
                    && self
                        .squad
                        .iter()
                        .enumerate()
                        .find(|(_, s)| s.slot == p.slot)
                        .and_then(|(d, _)| stance_ult_durs.get(d).copied().flatten())
                        .is_some_and(|dur| dur >= short_win_ms.saturating_add(3_000))
            }) else {
                continue;
            };
            let start_k = i + 1 + rel_st;
            let trials = (start_k..=max_k)
                .filter(|&k| !splits_immediate_precise_followup(&report, k + 1))
                .map(|k| {
                    let mut trial = report.program.clone();
                    trial[i].section = trial[k].section;
                    trial[i].loop_round = trial[k].loop_round;
                    trial[i..=k].rotate_left(1);
                    trial
                });
            if let Some(next) = self.best_edit(&report, trials, mode, sims) {
                report = next;
            }
        }
        report
    }

    fn defer_wasted_link_granters(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let has_core = self
            .squad
            .iter()
            .any(|s| s.role != ResolvedRole::PureSupport);
        for _ in 0..2 {
            let len = report.program.len();
            if report.cues.len() != len {
                break;
            }
            let mut trials = Vec::new();
            for (g, cue) in report.cues.iter().enumerate() {
                if !cue.grants_link {
                    continue;
                }
                let Some((rel_u, consumer)) = report.cues[g + 1..]
                    .iter()
                    .enumerate()
                    .find(|(_, c)| c.consumed_link_stacks > 0)
                else {
                    continue;
                };
                let u = g + 1 + rel_u;
                let is_pure_support = has_core
                    && self
                        .squad
                        .iter()
                        .any(|s| s.slot == consumer.slot && s.role == ResolvedRole::PureSupport);
                let wasted = consumer.total_damage <= 1e-6
                    || (is_pure_support
                        && matches!(
                            consumer.action,
                            InstructionActionKind::Ultimate | InstructionActionKind::Battle
                        ))
                    || (cue.sp_cost <= 1e-6
                        && consumer.action == InstructionActionKind::Battle
                        && report.cues[u + 1..(u + 6).min(len)].iter().any(|later| {
                            later.action == InstructionActionKind::Ultimate
                                && self.squad.iter().any(|s| {
                                    s.slot == later.slot && s.role == ResolvedRole::PrimaryCore
                                })
                        }));
                if !wasted {
                    continue;
                }
                let defer_cap = if cue.sp_cost <= 1e-6 {
                    (u + 5).min(len - 1)
                } else {
                    u
                };
                for k in u..=defer_cap {
                    let mut trial = report.program.clone();
                    trial[g].section = trial[k].section;
                    trial[g].loop_round = trial[k].loop_round;
                    trial[g..=k].rotate_left(1);
                    trials.push(trial);
                }
                if consumer.sp_cost <= 1e-6 {
                    for j in g.saturating_sub(4)..=g {
                        let mut trial = report.program.clone();
                        trial[u].section = trial[j].section;
                        trial[u].loop_round = trial[j].loop_round;
                        trial[j..=u].rotate_right(1);
                        trials.push(trial);
                    }
                }
            }
            if trials.is_empty() {
                break;
            }
            if let Some(next) = self.best_edit(&report, trials.into_iter(), mode, sims) {
                report = next;
            } else {
                break;
            }
        }
        report
    }

    fn collect_policy_meta(
        &self,
        program: &[ProgramInstruction],
    ) -> Vec<Option<(&'static str, bool)>> {
        let req = self.ctx.req;
        let mut sim = SimStepper::new(
            &self.squad,
            &req.target,
            req.scenario,
            self.ctx.horizon_ms,
            self.ctrl,
        );
        let mut scratch = MoveList {
            items: Vec::with_capacity(8),
        };
        let mut policy_meta = Vec::with_capacity(program.len());
        for (i, inst) in program.iter().enumerate() {
            sim.step_instruction(i, inst, &mut scratch);
            policy_meta.push(sim.last_derived_policy);
        }
        policy_meta
    }

    fn dead_pool_prep_indices(
        &self,
        report: &TierSolutionReport,
        pool_keys: &FxHashSet<&'static str>,
        policy_meta: &[Option<(&'static str, bool)>],
        include_nonzero_orphans: bool,
    ) -> FxHashSet<usize> {
        let mut dead_indices = FxHashSet::default();
        if pool_keys.is_empty() || report.cues.len() != report.program.len() {
            return dead_indices;
        }
        for (i, meta) in policy_meta.iter().copied().enumerate() {
            let Some((key, is_opener)) = meta else {
                continue;
            };
            if !pool_keys.contains(key) {
                continue;
            }
            if is_opener && (include_nonzero_orphans || report.cues[i].total_damage <= 1e-6) {
                let slot = report.program[i].slot;
                let next_match = ((i + 1)..report.program.len()).find(|&j| {
                    report.program[j].slot == slot && policy_meta[j].is_some_and(|(k, _)| k == key)
                });
                match next_match {
                    None => {
                        dead_indices.insert(i);
                    }
                    Some(j) if policy_meta[j] == Some((key, true)) => {
                        dead_indices.insert(i);
                    }
                    Some(j)
                        if policy_meta[j] == Some((key, false))
                            && report.cues[j].total_damage <= 1e-6 =>
                    {
                        dead_indices.insert(i);
                        dead_indices.insert(j);
                    }
                    _ => {}
                }
            } else if !is_opener && report.cues[i].total_damage <= 1e-6 {
                dead_indices.insert(i);
            }
        }
        dead_indices
    }

    fn has_dead_pool_prep(
        &self,
        report: &TierSolutionReport,
        include_nonzero_orphans: bool,
    ) -> bool {
        let pool_keys = pool_settlement_policy_keys(&self.squad, &self.ctx.req.derived_policies);
        if pool_keys.is_empty() || report.cues.len() != report.program.len() {
            return false;
        }
        let policy_meta = self.collect_policy_meta(&report.program);
        !self
            .dead_pool_prep_indices(report, &pool_keys, &policy_meta, include_nonzero_orphans)
            .is_empty()
    }

    fn prune(
        &self,
        mut report: TierSolutionReport,
        allow_prune_p2: bool,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let req = self.ctx.req;
        let pool_keys = pool_settlement_policy_keys(&self.squad, &req.derived_policies);
        // Revisit earlier decisions after a removal, with a fixed bound for long loops.
        for _ in 0..4 {
            let policy_meta = self.collect_policy_meta(&report.program);

            // Clean up orphaned pool-settlement openers and 0-damage
            // pool-settlement closers / pairs when not explicitly preferred by policy.
            let dead_indices = self.dead_pool_prep_indices(&report, &pool_keys, &policy_meta, true);
            if !dead_indices.is_empty() && dead_indices.len() < report.program.len() {
                let cleaned: Vec<_> = report
                    .program
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| !dead_indices.contains(idx))
                    .map(|(_, p)| p.clone())
                    .collect();
                let cand = self.replay(cleaned);
                *sims += 1;
                let base_clean = is_clean_report(&report);
                let base_ctrl = report_controller_closed(&report);
                let base_stall = has_high_sp_non_sp_dead_stall(&report);
                let base_cov_warn = report.cues.iter().any(|c| c.coverage_warning.is_some());
                if cand.feasible
                    && (!base_clean || is_clean_report(&cand))
                    && (!base_ctrl || report_controller_closed(&cand))
                    && (base_stall || !has_high_sp_non_sp_dead_stall(&cand))
                    && (base_cov_warn || !cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                    && preserves_casts_and_charge(&report, &cand, EditMode::Equipped)
                    && report_primary_metric(req.scenario, &cand)
                        >= report_primary_metric(req.scenario, &report) * 0.995
                    && let Some(counts) = self.preferred_executions(&cand.program)
                    && self
                        .preferred_executions(&report.program)
                        .is_none_or(|pref| pref.iter().all(|(k, cnt)| counts.get(k) >= Some(cnt)))
                {
                    report = cand;
                    continue;
                }
            }

            let mut trials = Vec::new();
            for (i, p) in report.program.iter().enumerate().rev() {
                if p.action == InstructionActionKind::Ultimate
                    || (!allow_prune_p2 && p.action == InstructionActionKind::UltimateP2)
                {
                    continue;
                }
                // Removing a 0-SP stance-closing ChainContinuation alone would leave its opener
                // orphaned; try removing the paired (opener, closer) together across sections.
                let zero_sp = report.cues.get(i).is_some_and(|c| c.sp_cost <= 1e-6);
                if zero_sp
                    && let Some((key, false)) = policy_meta.get(i).copied().flatten()
                    && let Some(opener) = (0..i).rev().find(|&j| {
                        report.program[j].slot == p.slot
                            && policy_meta.get(j).copied().flatten() == Some((key, true))
                    })
                {
                    let mut paired = report.program.clone();
                    paired.remove(i);
                    paired.remove(opener);
                    trials.push(paired);
                    continue;
                }
                let mut trial = report.program.clone();
                trial.remove(i);
                trials.push(trial);
            }
            let Some(next) = self.best_edit(&report, trials.into_iter(), EditMode::Equipped, sims)
            else {
                break;
            };
            report = next;
        }
        report
    }
}

fn report_has_controller_transition(rep: &TierSolutionReport) -> bool {
    rep.program
        .iter()
        .any(|p| p.action == InstructionActionKind::SwitchController)
        || rep
            .cues
            .iter()
            .any(|c| c.blocked_reason.is_none() && c.controller_slot_after != rep.main_control_slot)
        || rep
            .multi_lane
            .controller_spans
            .iter()
            .any(|s| s.slot != rep.main_control_slot)
}

/// Checks whether a controller-changing `Sustained` rotation survives a 2nd consecutive cycle
/// `[round1 (+ tail drain), round2]` without stalling on prompt/cooldown/prerequisite drift.
/// Returns `Some(k)` for the first 0-based instruction index `k` in Round 2 that blocks.
fn first_round2_controller_cycle_block(
    equipped: &EquippedFinalist<'_>,
    rep: &TierSolutionReport,
    sims: &mut u32,
) -> Option<usize> {
    if equipped.ctx.req.scenario != ScenarioMode::Sustained
        || rep.program.is_empty()
        || !report_has_controller_transition(rep)
    {
        return None;
    }
    let req = equipped.ctx.req;
    let mut stepper = SimStepper::new(
        &equipped.squad,
        &req.target,
        ScenarioMode::Sustained,
        None,
        equipped.ctrl,
    );
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    *sims += 1;
    let len = rep.program.len();
    for (idx, inst) in rep.program.iter().enumerate() {
        if !stepper.step_instruction(idx, inst, &mut scratch) || stepper.any_blocked {
            return Some(0);
        }
    }
    let mut fin_probe = stepper.clone();
    fin_probe.finish_in_place(&mut SimObservers::none());
    let target_end_cb = fin_probe.world.clock.combat_ms;
    let hold_start_cb = stepper.world.clock.combat_ms.saturating_add(170);
    let mut prog_cursor = len;
    if target_end_cb >= hold_start_cb.saturating_add(100) {
        let mut rem = target_end_cb - hold_start_cb;
        while rem >= 100 {
            let chunk = rem.min(20_000) as u32;
            let hold_inst = ProgramInstruction {
                slot: rep.main_control_slot,
                operator_id: rep.main_control_operator_id.clone(),
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(HoldKind::CustomDuration),
                hold_ms: Some(chunk),
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            };
            if !stepper.step_instruction(prog_cursor, &hold_inst, &mut scratch)
                || stepper.any_blocked
            {
                return Some(0);
            }
            prog_cursor += 1;
            rem = rem.saturating_sub(u64::from(chunk));
        }
    }
    stepper.flush_now();
    // Skip 2-round check only if a 0-SP persistent `priority == 1` toggle prelude remains active.
    for idx in 0..equipped.squad.len().min(4) {
        stepper.describe_slot_moves(idx, false, &mut scratch);
        if scratch.items.iter().any(|m| {
            m.sp_cost_milli == 0
                && matches!(
                    m.tactical_role,
                    MoveTacticalRole::OpeningSetup {
                        priority: 1,
                        active: true,
                    }
                )
        }) {
            return None;
        }
    }
    for (k, inst) in rep.program.iter().enumerate() {
        let mut probe_energy_stop = false;
        if req.auto_consumables
            && inst.action == InstructionActionKind::Ultimate
            && let Some(dense) = resolve_instruction_slot(
                &equipped.squad,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
        {
            probe_energy_stop = stepper.world.effective_energy_milli(dense)
                < stepper.world.active_slots()[dense].ult_cost_milli;
        }
        if !stepper.step_instruction(prog_cursor + k, inst, &mut scratch) || stepper.any_blocked {
            if req.auto_consumables
                && inst.action == InstructionActionKind::Ultimate
                && probe_energy_stop
            {
                return None;
            }
            return Some(k);
        }
    }
    if !sustained_controller_closed(&stepper.world) {
        return Some(len.saturating_sub(1));
    }
    None
}

fn ensure_sustained_two_round_repeatability<'a>(
    equipped: &mut EquippedFinalist<'a>,
    winner_inputs: &mut Vec<SlotLoadoutInput>,
    base: &TierSolutionReport,
    sims: &mut u32,
) -> Option<TierSolutionReport> {
    let mut cur = base.clone();
    let mut changed = false;
    let base_pref = equipped.preferred_executions(&base.program);
    let base_clean = is_clean_report(base);
    let base_stall = has_high_sp_non_sp_dead_stall(base);
    let base_wasted_link = has_wasted_burst_support_link(&equipped.squad, base);

    for _ in 0..6 {
        let Some(k) = first_round2_controller_cycle_block(equipped, &cur, sims) else {
            break;
        };
        let prog = &cur.program;
        let len = prog.len();
        if k >= len {
            break;
        }
        let rem_before = len - k;
        let mut trials: Vec<(bool, Vec<ProgramInstruction>)> = Vec::new();
        if prog[k].action == InstructionActionKind::Combo {
            for pos in k.saturating_sub(6)..k {
                let mut t = prog.clone();
                t[k].section = t[pos].section;
                t[k].loop_round = t[pos].loop_round;
                t[pos..=k].rotate_right(1);
                trials.push((false, t));
            }
            if k > 0
                && prog[k - 1].action == InstructionActionKind::Battle
                && prog[k - 1].cue == CueConditionKind::OnReady
            {
                for (ck, cv) in [
                    (CueConditionKind::AtInflictStacks, 1),
                    (CueConditionKind::AfterFinalStrike, 1),
                ] {
                    let mut t = prog.clone();
                    t[k - 1].cue = ck;
                    t[k - 1].cue_value = cv;
                    trials.push((false, t));
                }
            }
            if prog[k].cue == CueConditionKind::OnReady {
                for cv in [1u8, 2] {
                    let mut t = prog.clone();
                    t[k].cue = CueConditionKind::AfterFinalStrike;
                    t[k].cue_value = cv;
                    trials.push((false, t));
                }
            }
            let part_pt = prog.partition_point(|p| p.section == SectionKind::ChargeLoop);
            for j in (part_pt.max(k + 1)..len).rev() {
                if prog[j].action == InstructionActionKind::Combo {
                    let mut t = prog.clone();
                    t.remove(j);
                    trials.push((true, t));
                }
            }
        }
        if prog[k].action != InstructionActionKind::Ultimate
            && prog[k].action != InstructionActionKind::SwitchController
        {
            let mut t = prog.clone();
            t.remove(k);
            trials.push((false, t));
            if prog[k].action == InstructionActionKind::Combo {
                for s_entry in &equipped.squad {
                    let mut rep_t = prog.clone();
                    rep_t[k] = ProgramInstruction {
                        slot: s_entry.slot,
                        operator_id: s_entry.operator_id.to_string(),
                        action: InstructionActionKind::Battle,
                        form_id: None,
                        cue: CueConditionKind::OnReady,
                        cue_value: 0,
                        hold_kind: None,
                        hold_ms: None,
                        section: prog[k].section,
                        loop_round: prog[k].loop_round,
                    };
                    trials.push((true, rep_t));
                }
            }
        }

        let mut best_full: Option<(f64, TierSolutionReport)> = None;
        let mut best_partial: Option<(usize, f64, TierSolutionReport)> = None;
        for (after_k, trial) in &trials {
            let cand = equipped.replay(trial.clone());
            *sims += 1;
            if !cand.feasible
                || (base_clean && !is_clean_report(&cand))
                || !report_controller_closed(&cand)
                || (!base_stall && has_high_sp_non_sp_dead_stall(&cand))
                || (!base_wasted_link && has_wasted_burst_support_link(&equipped.squad, &cand))
                || !preserves_casts_and_charge(base, &cand, EditMode::ChargeProbe)
            {
                continue;
            }
            if let Some(ref pref) = base_pref
                && equipped
                    .preferred_executions(&cand.program)
                    .is_none_or(|counts| {
                        !pref
                            .iter()
                            .all(|(key, count)| counts.get(key) >= Some(count))
                    })
            {
                continue;
            }
            let sc = tier_objective_score(cand.tier, ScenarioMode::Sustained, &cand);
            match first_round2_controller_cycle_block(equipped, &cand, sims) {
                None => {
                    if best_full.as_ref().is_none_or(|(bsc, _)| sc > *bsc) {
                        best_full = Some((sc, cand));
                    }
                }
                Some(nk)
                    if if *after_k {
                        nk > k
                    } else {
                        cand.program.len().saturating_sub(nk) < rem_before
                    } =>
                {
                    let rem_after = cand.program.len().saturating_sub(nk);
                    if best_partial.as_ref().is_none_or(|(brem, bsc, _)| {
                        (rem_after < *brem) || (rem_after == *brem && sc > *bsc)
                    }) {
                        best_partial = Some((rem_after, sc, cand));
                    }
                }
                _ => {}
            }
        }

        if best_full.is_none()
            && best_partial.is_none()
            && let Some(probe) = equipped.charge_probe()
        {
            let mut best_probed_full: Option<(f64, Vec<ProgramInstruction>)> = None;
            let mut best_probed_part: Option<(usize, f64, bool, Vec<ProgramInstruction>)> = None;
            for (after_k, trial) in trials {
                let cand = probe.replay(trial);
                *sims += 1;
                if !cand.feasible
                    || (base_clean && !is_clean_report(&cand))
                    || !report_controller_closed(&cand)
                    || (!base_stall && has_high_sp_non_sp_dead_stall(&cand))
                    || (!base_wasted_link && has_wasted_burst_support_link(&probe.squad, &cand))
                    || !preserves_casts_and_charge(base, &cand, EditMode::ChargeProbe)
                {
                    continue;
                }
                let sc = tier_objective_score(cand.tier, ScenarioMode::Sustained, &cand);
                match first_round2_controller_cycle_block(&probe, &cand, sims) {
                    None => {
                        if best_probed_full.as_ref().is_none_or(|(bsc, _)| sc > *bsc) {
                            best_probed_full = Some((sc, cand.program));
                        }
                    }
                    Some(nk)
                        if if after_k {
                            nk > k
                        } else {
                            cand.program.len().saturating_sub(nk) < rem_before
                        } =>
                    {
                        let rem_after = cand.program.len().saturating_sub(nk);
                        if best_probed_part.as_ref().is_none_or(|(brem, bsc, _, _)| {
                            (rem_after < *brem) || (rem_after == *brem && sc > *bsc)
                        }) {
                            best_probed_part = Some((rem_after, sc, after_k, cand.program));
                        }
                    }
                    _ => {}
                }
            }
            let chosen_probe = best_probed_full
                .map(|(_, p)| (true, false, p))
                .or_else(|| best_probed_part.map(|(_, _, ak, p)| (false, ak, p)));
            if let Some((expect_done, after_k, probed_prog)) = chosen_probe {
                let req = equipped.ctx.req;
                let mut warm_hyp = equipped.ctx.hypotheses[equipped.hyp_idx].clone();
                warm_hyp.seed_inputs.clone_from(&equipped.inputs);
                let (re_inputs, re_prog, _) = optimize_loadout_for_program(
                    &LoadoutOptRequest {
                        squad_template: &equipped.ctx.squad_template,
                        hyp: &warm_hyp,
                        gear_scope: req.gear_scope,
                        auto_consumables: req.auto_consumables,
                        target: &req.target,
                        scenario: req.scenario,
                        horizon_ms: equipped.ctx.horizon_ms,
                        controller_slot: equipped.ctrl,
                        raw_program: &probed_prog,
                        charge_cushion: equipped.tier.charge_cushion(),
                        pass: LoadoutPass::Reoptimize,
                    },
                    sims,
                );
                let re_eq = EquippedFinalist::new(
                    equipped.ctx,
                    equipped.tier,
                    equipped.hyp_idx,
                    equipped.ctrl,
                    re_inputs,
                );
                let re_rep = re_eq.replay(re_prog);
                *sims += 1;
                if re_rep.feasible
                    && (!base_clean || is_clean_report(&re_rep))
                    && report_controller_closed(&re_rep)
                    && (!base_stall || !has_high_sp_non_sp_dead_stall(&re_rep))
                    && (!base_wasted_link || !has_wasted_burst_support_link(&re_eq.squad, &re_rep))
                    && preserves_casts_and_charge(base, &re_rep, EditMode::ChargeProbe)
                {
                    let next_blk = first_round2_controller_cycle_block(&re_eq, &re_rep, sims);
                    let progressed = next_blk.is_none()
                        || next_blk.is_some_and(|nk| {
                            if after_k {
                                nk > k
                            } else {
                                re_rep.program.len().saturating_sub(nk) < rem_before
                            }
                        });
                    if progressed {
                        winner_inputs.clone_from(&re_eq.inputs);
                        *equipped = re_eq;
                        cur = re_rep;
                        changed = true;
                        if expect_done && next_blk.is_none() {
                            break;
                        }
                        continue;
                    }
                }
            }
        }

        if let Some((_, fixed)) = best_full {
            cur = fixed;
            changed = true;
            break;
        } else if let Some((_, _, partial)) = best_partial {
            cur = partial;
            changed = true;
        } else {
            break;
        }
    }
    changed.then_some(cur)
}

const ENDGAME_STEPS: usize = 8;

/// Weapon changes, burst polish, and cross-tier carry can expose an unused
/// Ultimate, a ready UltimateP2 follow-up, or a newly redundant press on the
/// final winning loadout. Run one bounded local polish pass on that winner.
pub(super) fn polish_final_winner(
    ctx: &SolveContext<'_>,
    winner: &mut WinningNative,
    sims: &mut u32,
) {
    let scenario = ctx.req.scenario;
    if !winner.report.feasible {
        return;
    }
    let orig_program = winner.report.program.clone();
    let mut equipped = EquippedFinalist::new(
        ctx,
        winner.report.tier,
        winner.hyp_idx,
        winner.ctrl_slot,
        winner.inputs.clone(),
    );
    let accept =
        |winner: &mut WinningNative, equipped: &EquippedFinalist<'_>, next: TierSolutionReport| {
            winner.obj = tier_objective_score(next.tier, scenario, &next);
            winner.preferred_count = equipped
                .preferred_executions(&next.program)
                .map_or(0, |counts| counts.len());
            winner.report = next;
        };

    // 1. Endgame Ultimate insertion for any slot (including PrimaryCore) with ult_casts == 0.
    if !winner.report.charge_by_slot.iter().all(|c| c.ult_casts > 0) {
        let mut slot_order: Vec<usize> = (0..equipped.squad.len()).collect();
        slot_order.sort_by_key(|&idx| {
            let role_rank = match equipped.squad[idx].role {
                ResolvedRole::PureSupport => 0u8,
                ResolvedRole::SubCore => 1,
                ResolvedRole::PrimaryCore => 2,
            };
            (role_rank, idx)
        });
        for slot_idx in slot_order {
            let slot = equipped.squad[slot_idx].clone();
            let report = &winner.report;
            if report
                .program
                .iter()
                .any(|p| p.slot == slot.slot && p.action == InstructionActionKind::Ultimate)
            {
                continue;
            }
            let len = report.program.len();
            let min_pos = match scenario {
                ScenarioMode::Sustained => {
                    let part_pt = report
                        .program
                        .partition_point(|p| p.section == SectionKind::ChargeLoop);
                    part_pt.saturating_sub(6).min(len.saturating_sub(14))
                }
                ScenarioMode::Timed => len.saturating_sub(12),
                ScenarioMode::HotBurst => len.saturating_sub(ENDGAME_STEPS),
            };
            let mk_trials = |rep: &TierSolutionReport, start_pos: usize, end_pos: usize| {
                let prog = &rep.program;
                let len = prog.len();
                (start_pos.min(len)..=end_pos.min(len))
                    .rev()
                    .filter(|&i| !splits_immediate_precise_followup(rep, i))
                    .map(|i| {
                        insert_ready_move(prog, i, &slot, InstructionActionKind::Ultimate, None)
                    })
                    .collect::<Vec<_>>()
            };
            let endgame_min_pos = if scenario == ScenarioMode::Timed
                && slot.role != ResolvedRole::PrimaryCore
                && let Some(h_ms) = ctx.horizon_ms.filter(|&h| h >= 20_000)
            {
                let cutoff = h_ms.saturating_sub(7_000);
                let base_min = len.saturating_sub(12);
                (base_min..=len)
                    .find(|&i| {
                        if i == 0 {
                            false
                        } else {
                            report
                                .cues
                                .get(i - 1)
                                .is_some_and(|prev| prev.release_combat_ms >= cutoff)
                        }
                    })
                    .unwrap_or(len)
            } else {
                min_pos
            };
            let mut try_insert_range = |start_pos: usize, end_pos: usize| -> bool {
                if start_pos > end_pos {
                    return false;
                }
                let report = &winner.report;
                if let Some(next) = equipped.best_edit(
                    report,
                    mk_trials(report, start_pos, end_pos).into_iter(),
                    EditMode::InsertUlt {
                        charge_probe: false,
                    },
                    sims,
                ) && report_primary_metric(scenario, &next)
                    >= report_primary_metric(scenario, report)
                {
                    accept(winner, &equipped, next);
                    true
                } else if scenario != ScenarioMode::HotBurst
                    && let Some(probe) = equipped.charge_probe()
                    && let Some(probed) = probe.best_edit(
                        report,
                        mk_trials(report, start_pos, end_pos).into_iter(),
                        EditMode::InsertUlt { charge_probe: true },
                        sims,
                    )
                    && let Some((next_eq, next_rep)) =
                        equipped.reoptimize(report, &probed.program, sims)
                    && (has_wasted_burst_support_link(&equipped.squad, report)
                        || !has_wasted_burst_support_link(&next_eq.squad, &next_rep))
                    && report_primary_metric(scenario, &next_rep)
                        >= report_primary_metric(scenario, report)
                {
                    winner.inputs.clone_from(&next_eq.inputs);
                    equipped = next_eq;
                    accept(winner, &equipped, next_rep);
                    true
                } else {
                    false
                }
            };
            try_insert_range(endgame_min_pos, len);
        }
    }

    // 2. Ready (or NeedsFinalStrikes <= 2) UltimateP2 follow-up insertion across all scenarios.
    for _ in 0..2 {
        let report = &winner.report;
        let len = report.program.len();
        let min_pos = if scenario == ScenarioMode::Sustained {
            report
                .program
                .partition_point(|p| p.section == SectionKind::ChargeLoop)
                .min(len.saturating_sub(ENDGAME_STEPS))
        } else {
            len.saturating_sub(ENDGAME_STEPS)
        };
        let mut stepper = SimStepper::new(
            &equipped.squad,
            &ctx.req.target,
            scenario,
            ctx.horizon_ms,
            winner.ctrl_slot,
        );
        let mut moves = MoveList::default();
        let mut positions_by_slot: [Vec<(usize, CueConditionKind, u8)>; 4] =
            std::array::from_fn(|_| Vec::new());
        let mut record_ready_p2 = |st: &SimStepper<'_>, pos: usize, moves: &mut MoveList| {
            for (slot_idx, positions) in positions_by_slot
                .iter_mut()
                .enumerate()
                .take(equipped.squad.len().min(4))
            {
                st.describe_slot_moves(slot_idx, false, moves);
                for mv in &moves.items {
                    if mv.action != InstructionActionKind::UltimateP2 {
                        continue;
                    }
                    let cue_spec = match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            Some((pos, CueConditionKind::OnReady, 0))
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) if remaining <= 2 => {
                            Some((pos, CueConditionKind::AfterFinalStrike, remaining.max(1)))
                        }
                        _ => None,
                    };
                    if let Some(spec) = cue_spec
                        && !positions.contains(&spec)
                    {
                        positions.push(spec);
                    }
                }
            }
        };
        for (i, inst) in report.program.iter().enumerate() {
            if i >= min_pos {
                record_ready_p2(&stepper, i, &mut moves);
            }
            if !stepper.step_instruction(i, inst, &mut moves) {
                break;
            }
        }
        stepper.flush_now();
        record_ready_p2(&stepper, len, &mut moves);
        let locked_before_drain = scenario == ScenarioMode::Sustained
            && has_unclosed_energy_locked_p2(&stepper, &mut moves);
        if stepper.has_pending_active_cues() {
            let mut probe = stepper.clone();
            let mut advanced_ms = 0u64;
            for _ in 0..16 {
                let rem = MAX_INFLIGHT_PROBE_MS.saturating_sub(advanced_ms);
                if rem == 0 {
                    break;
                }
                let offs = probe.pending_active_cue_offsets_ms(rem);
                let Some(&d) = offs.first() else {
                    break;
                };
                probe.advance_by_combat_ms(d);
                advanced_ms += d;
                record_ready_p2(&probe, len, &mut moves);
            }
        }
        let mut finished_probe = stepper;
        finished_probe.finish_in_place(&mut SimObservers::none());
        record_ready_p2(&finished_probe, len, &mut moves);
        let must_close_locked_p2 = locked_before_drain
            || (scenario == ScenarioMode::Sustained
                && has_unclosed_energy_locked_p2(&finished_probe, &mut moves));

        let mut trials = Vec::new();
        for (slot_idx, slot) in equipped.squad.iter().enumerate().take(4) {
            for &(pos, cue_kind, cue_val) in positions_by_slot[slot_idx].iter().rev() {
                trials.push(insert_move_with_cue(
                    &report.program,
                    pos,
                    slot,
                    InstructionActionKind::UltimateP2,
                    None,
                    cue_kind,
                    cue_val,
                ));
            }
        }
        if must_close_locked_p2 {
            let base_clean = is_clean_report(report);
            let base_wasted_link = has_wasted_burst_support_link(&equipped.squad, report);
            let base_pref = equipped.preferred_executions(&report.program);
            let base_p2_cnt = report
                .program
                .iter()
                .filter(|p| p.action == InstructionActionKind::UltimateP2)
                .count();
            let mut best_repair: Option<(f64, TierSolutionReport)> = None;
            for trial in trials {
                let cand = equipped.replay(trial);
                *sims += 1;
                if !cand.feasible
                    || (base_clean && !is_clean_report(&cand))
                    || (!base_wasted_link && has_wasted_burst_support_link(&equipped.squad, &cand))
                    || !preserves_casts_and_charge(report, &cand, EditMode::Equipped)
                {
                    continue;
                }
                let cand_p2_cnt = cand
                    .program
                    .iter()
                    .filter(|p| p.action == InstructionActionKind::UltimateP2)
                    .count();
                if cand_p2_cnt <= base_p2_cnt {
                    continue;
                }
                if let Some(ref pref) = base_pref
                    && equipped
                        .preferred_executions(&cand.program)
                        .is_none_or(|counts| {
                            !pref
                                .iter()
                                .all(|(key, count)| counts.get(key) >= Some(count))
                        })
                {
                    continue;
                }
                let score = tier_objective_score(cand.tier, scenario, &cand);
                if best_repair
                    .as_ref()
                    .is_none_or(|(best_sc, _)| score > *best_sc)
                {
                    best_repair = Some((score, cand));
                }
            }
            if let Some((_, next)) = best_repair {
                accept(winner, &equipped, next);
            } else {
                break;
            }
        } else if let Some(next) =
            equipped.best_edit(report, trials.into_iter(), EditMode::Equipped, sims)
            && report_primary_metric(scenario, &next) >= report_primary_metric(scenario, report)
        {
            accept(winner, &equipped, next);
        } else {
            break;
        }
    }

    // 2b. Generic 0-SP ready `followup_window` & `Plunge` window completion across the rotation.
    let include_plunge =
        squad_supports_plunge_with_policies(&equipped.squad, &ctx.req.derived_policies);
    for _ in 0..2 {
        let report = &winner.report;
        let mut stepper = SimStepper::new(
            &equipped.squad,
            &ctx.req.target,
            scenario,
            ctx.horizon_ms,
            winner.ctrl_slot,
        );
        let mut moves = MoveList::default();
        let mut free_specs: Vec<(bool, usize, usize, InstructionActionKind, Option<String>)> =
            Vec::new();
        let mut record_free_followups = |st: &SimStepper<'_>, pos: usize, moves: &mut MoveList| {
            for (slot_idx, slot) in equipped.squad.iter().enumerate().take(4) {
                let fslot = slot.slot;
                st.describe_slot_moves(slot_idx, include_plunge, moves);
                for mv in &moves.items {
                    if mv.action == InstructionActionKind::UltimateP2
                        || mv.sp_cost_milli != 0
                        || mv.ergonomics_cost >= 18
                        || !matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
                    {
                        continue;
                    }
                    let is_free_followup = mv.followup_window.is_some();
                    let is_ready_plunge = mv.action == InstructionActionKind::Plunge;
                    let now_cb = st.world.clock.combat_ms;
                    let is_free_pool_closer = mv.waits_for_inflight_damage
                        && st.world.target.damage_pools.iter().any(|p| {
                            p.accumulated > 1e-6
                                && (pos == report.program.len()
                                    || p.expires_combat_ms <= now_cb.saturating_add(3_500))
                        });
                    if !is_free_followup && !is_ready_plunge && !is_free_pool_closer {
                        continue;
                    }
                    if is_free_followup
                        && slot.role == ResolvedRole::PrimaryCore
                        && st.world.active_slots()[slot_idx].stats.ult_casts == 0
                        && report.program[pos..]
                            .iter()
                            .any(|p| p.slot == fslot && p.action == InstructionActionKind::Ultimate)
                        && report.program[..pos].iter().any(|p| {
                            p.action == InstructionActionKind::Ultimate
                                && equipped
                                    .squad
                                    .iter()
                                    .find(|s| s.slot == p.slot)
                                    .is_some_and(|s| {
                                        s.ult_charge_profile
                                            .short_burst_window_ms
                                            .is_some_and(|w| w <= 12_000)
                                    })
                        })
                    {
                        continue;
                    }
                    if let Some(pk) = mv.derived_policy_key
                        && ctx
                            .req
                            .derived_policies
                            .iter()
                            .rev()
                            .find(|p| p.key == pk)
                            .is_some_and(|p| p.mode == DerivedMovePolicyMode::Forbid)
                    {
                        continue;
                    }
                    let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                        None
                    } else {
                        Some(mv.form_id.to_string())
                    };
                    let already_next = report.program.get(pos).is_some_and(|nxt| {
                        nxt.action == mv.action
                            && (is_ready_plunge || (nxt.slot == fslot && nxt.form_id == form_opt))
                    });
                    if already_next {
                        continue;
                    }
                    let immediate_precise =
                        mv.is_precise_followup && pos > 0 && report.program[pos - 1].slot == fslot;
                    if !free_specs.iter().any(|(_, p, s, a, f)| {
                        *p == pos && *s == slot_idx && *a == mv.action && *f == form_opt
                    }) {
                        free_specs.push((immediate_precise, pos, slot_idx, mv.action, form_opt));
                    }
                }
            }
        };
        record_free_followups(&stepper, 0, &mut moves);
        for (i, inst) in report.program.iter().enumerate() {
            if !stepper.step_instruction(i, inst, &mut moves) {
                break;
            }
            let next_pos = i + 1;
            stepper.flush_now();
            record_free_followups(&stepper, next_pos, &mut moves);
            if stepper.has_pending_active_cues() {
                let mut probe = stepper.clone();
                let mut advanced_ms = 0u64;
                for _ in 0..8 {
                    let rem = MAX_INFLIGHT_PROBE_MS.saturating_sub(advanced_ms);
                    if rem == 0 {
                        break;
                    }
                    let offs = probe.pending_active_cue_offsets_ms(rem);
                    let Some(&d) = offs.first() else {
                        break;
                    };
                    probe.advance_by_combat_ms(d);
                    advanced_ms += d;
                    record_free_followups(&probe, next_pos, &mut moves);
                }
            }
        }
        if free_specs.is_empty() {
            break;
        }
        free_specs.reverse();
        free_specs.sort_by_key(|(immediate_precise, ..)| !*immediate_precise);
        let trials = free_specs
            .into_iter()
            .take(16)
            .map(|(_, pos, slot_idx, action, form_id)| {
                insert_ready_move(
                    &report.program,
                    pos,
                    &equipped.squad[slot_idx],
                    action,
                    form_id,
                )
            });
        if let Some(next) = equipped.best_edit(report, trials, EditMode::Equipped, sims)
            && report_primary_metric(scenario, &next) >= report_primary_metric(scenario, report)
        {
            accept(winner, &equipped, next);
        } else {
            break;
        }
    }

    // 3. Advance / align Ultimates & Link granters on the final loadout, then run a bounded prune pass.
    if scenario != ScenarioMode::Timed {
        let had_cov_warn = winner
            .report
            .cues
            .iter()
            .any(|c| c.coverage_warning.is_some());
        let ult_adv = equipped.advance_ultimates(winner.report.clone(), EditMode::Equipped, sims);
        if ult_adv.program != winner.report.program
            && (had_cov_warn || ult_adv.cues.iter().all(|c| c.coverage_warning.is_none()))
            && report_primary_metric(scenario, &ult_adv)
                >= report_primary_metric(scenario, &winner.report) - 1e-6
        {
            accept(winner, &equipped, ult_adv);
        }
    }
    let ult_aligned =
        equipped.align_short_window_ultimates(winner.report.clone(), EditMode::Equipped, sims);
    if ult_aligned.program != winner.report.program
        && report_primary_metric(scenario, &ult_aligned)
            >= report_primary_metric(scenario, &winner.report) - 1e-6
    {
        accept(winner, &equipped, ult_aligned);
    }
    let link_aligned =
        equipped.defer_wasted_link_granters(winner.report.clone(), EditMode::Equipped, sims);
    if link_aligned.program != winner.report.program
        && (wasted_burst_link_count(&equipped.squad, &link_aligned)
            < wasted_burst_link_count(&equipped.squad, &winner.report)
            || report_primary_metric(scenario, &link_aligned)
                >= report_primary_metric(scenario, &winner.report) - 1e-6)
    {
        accept(winner, &equipped, link_aligned);
    }

    let had_cov_warn = winner
        .report
        .cues
        .iter()
        .any(|c| c.coverage_warning.is_some());
    let pruned = equipped.prune(winner.report.clone(), false, sims);
    if pruned.program != winner.report.program
        && (report_primary_metric(scenario, &pruned)
            >= report_primary_metric(scenario, &winner.report) - 1e-6
            || (had_cov_warn && pruned.cues.iter().all(|c| c.coverage_warning.is_none()))
            || (equipped.has_dead_pool_prep(&winner.report, true)
                && !equipped.has_dead_pool_prep(&pruned, true)))
    {
        accept(winner, &equipped, pruned);
    }
    if ctx.req.gear_scope != GearScope::LockedOnly
        && equipped.has_dead_pool_prep(&winner.report, true)
    {
        let pool_keys = pool_settlement_policy_keys(&equipped.squad, &ctx.req.derived_policies);
        let policy_meta = equipped.collect_policy_meta(&winner.report.program);
        let dead_indices =
            equipped.dead_pool_prep_indices(&winner.report, &pool_keys, &policy_meta, true);
        if !dead_indices.is_empty() && dead_indices.len() < winner.report.program.len() {
            let cleaned: Vec<_> = winner
                .report
                .program
                .iter()
                .enumerate()
                .filter(|(idx, _)| !dead_indices.contains(idx))
                .map(|(_, p)| p.clone())
                .collect();
            for pass in [LoadoutPass::Reoptimize, LoadoutPass::Finalist] {
                let mut warm_hyp = ctx.hypotheses[winner.hyp_idx].clone();
                warm_hyp.seed_inputs.clone_from(&winner.inputs);
                let (re_inputs, re_prog, _) = optimize_loadout_for_program(
                    &LoadoutOptRequest {
                        squad_template: &ctx.squad_template,
                        hyp: &warm_hyp,
                        gear_scope: ctx.req.gear_scope,
                        auto_consumables: ctx.req.auto_consumables,
                        target: &ctx.req.target,
                        scenario,
                        horizon_ms: ctx.horizon_ms,
                        controller_slot: winner.ctrl_slot,
                        raw_program: &cleaned,
                        charge_cushion: winner.report.tier.charge_cushion(),
                        pass,
                    },
                    sims,
                );
                let re_eq = EquippedFinalist::new(
                    ctx,
                    winner.report.tier,
                    winner.hyp_idx,
                    winner.ctrl_slot,
                    re_inputs,
                );
                let re_rep = re_eq.replay(re_prog);
                *sims += 1;
                let base_clean = is_clean_report(&winner.report);
                let base_stall = has_high_sp_non_sp_dead_stall(&winner.report);
                let base_wasted = wasted_burst_link_count(&equipped.squad, &winner.report);
                let base_cov_warn = winner
                    .report
                    .cues
                    .iter()
                    .any(|c| c.coverage_warning.is_some());
                if re_rep.feasible
                    && (!base_clean || is_clean_report(&re_rep))
                    && report_controller_closed(&re_rep)
                    && (base_stall || !has_high_sp_non_sp_dead_stall(&re_rep))
                    && (base_cov_warn || !re_rep.cues.iter().any(|c| c.coverage_warning.is_some()))
                    && wasted_burst_link_count(&re_eq.squad, &re_rep) <= base_wasted
                    && !re_eq.has_dead_pool_prep(&re_rep, true)
                    && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::ChargeProbe)
                {
                    winner.inputs.clone_from(&re_eq.inputs);
                    equipped = re_eq;
                    accept(winner, &equipped, re_rep);
                    break;
                }
                if ctx.req.auto_consumables {
                    break;
                }
            }
        }
    }
    if equipped.has_dead_pool_prep(&winner.report, true) {
        let pool_keys = pool_settlement_policy_keys(&equipped.squad, &ctx.req.derived_policies);
        let mut st = SimStepper::new(
            &equipped.squad,
            &ctx.req.target,
            scenario,
            ctx.horizon_ms,
            winner.ctrl_slot,
        );
        let mut moves = MoveList::default();
        let mut close_cands: Vec<(usize, usize, InstructionActionKind, String)> = Vec::new();
        for (i, inst) in winner.report.program.iter().enumerate() {
            if !st.step_instruction(i, inst, &mut moves) {
                break;
            }
            st.flush_now();
            let pos = i + 1;
            let mut record_closers = |sim_st: &SimStepper<'_>, mlist: &mut MoveList| {
                if !sim_st
                    .world
                    .target
                    .damage_pools
                    .iter()
                    .any(|p| p.accumulated > 1e-6)
                {
                    return;
                }
                for (slot_idx, _) in equipped.squad.iter().enumerate().take(4) {
                    sim_st.describe_slot_moves(slot_idx, false, mlist);
                    for mv in &mlist.items {
                        if mv.waits_for_inflight_damage
                            && mv.sp_cost_milli == 0
                            && mv.derived_policy_key.is_some_and(|k| pool_keys.contains(k))
                            && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
                        {
                            let fid = mv.form_id.to_string();
                            if !close_cands.iter().any(|(p, s, a, f)| {
                                *p == pos && *s == slot_idx && *a == mv.action && *f == fid
                            }) {
                                close_cands.push((pos, slot_idx, mv.action, fid));
                            }
                        }
                    }
                }
            };
            record_closers(&st, &mut moves);
            if st.has_pending_active_cues() {
                let mut probe = st.clone();
                let mut advanced_ms = 0u64;
                for _ in 0..6 {
                    let rem = MAX_INFLIGHT_PROBE_MS.saturating_sub(advanced_ms);
                    if rem == 0 {
                        break;
                    }
                    let offs = probe.pending_active_cue_offsets_ms(rem);
                    let Some(&d) = offs.first() else {
                        break;
                    };
                    probe.advance_by_combat_ms(d);
                    advanced_ms += d;
                    record_closers(&probe, &mut moves);
                }
            }
        }
        let base_clean = is_clean_report(&winner.report);
        let base_stall = has_high_sp_non_sp_dead_stall(&winner.report);
        let base_wasted = wasted_burst_link_count(&equipped.squad, &winner.report);
        let base_cov_warn = winner
            .report
            .cues
            .iter()
            .any(|c| c.coverage_warning.is_some());
        let base_metric = report_primary_metric(scenario, &winner.report);
        for (pos, slot_idx, action, fid) in close_cands.into_iter().rev().take(8) {
            let trial = insert_ready_move(
                &winner.report.program,
                pos,
                &equipped.squad[slot_idx],
                action,
                Some(fid),
            );
            let cand = equipped.replay(trial);
            *sims += 1;
            if cand.feasible
                && (!base_clean || is_clean_report(&cand))
                && report_controller_closed(&cand)
                && (base_stall || !has_high_sp_non_sp_dead_stall(&cand))
                && (base_cov_warn || !cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                && wasted_burst_link_count(&equipped.squad, &cand) <= base_wasted
                && !equipped.has_dead_pool_prep(&cand, true)
                && preserves_casts_and_charge(&winner.report, &cand, EditMode::Equipped)
                && report_primary_metric(scenario, &cand) >= base_metric * 0.98
            {
                accept(winner, &equipped, cand);
                break;
            }
        }
        if equipped.has_dead_pool_prep(&winner.report, true)
            && let Some(ctrl_member) = equipped.squad.get(usize::from(winner.ctrl_slot))
        {
            let policy_meta = equipped.collect_policy_meta(&winner.report.program);
            let dead_indices =
                equipped.dead_pool_prep_indices(&winner.report, &pool_keys, &policy_meta, true);
            if !dead_indices.is_empty() {
                for hold_ms in [900u32, 1_300] {
                    let replaced: Vec<_> = winner
                        .report
                        .program
                        .iter()
                        .enumerate()
                        .map(|(idx, p)| {
                            if dead_indices.contains(&idx) {
                                ProgramInstruction {
                                    slot: ctrl_member.slot,
                                    operator_id: ctrl_member.operator_id.to_string(),
                                    action: InstructionActionKind::Hold,
                                    form_id: None,
                                    cue: CueConditionKind::Immediate,
                                    cue_value: 0,
                                    hold_kind: Some(HoldKind::CustomDuration),
                                    hold_ms: Some(hold_ms),
                                    section: p.section,
                                    loop_round: p.loop_round,
                                }
                            } else {
                                p.clone()
                            }
                        })
                        .collect();
                    let cand = equipped.replay(replaced);
                    *sims += 1;
                    if cand.feasible
                        && (!base_clean || is_clean_report(&cand))
                        && report_controller_closed(&cand)
                        && (base_stall || !has_high_sp_non_sp_dead_stall(&cand))
                        && (base_cov_warn
                            || !cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                        && wasted_burst_link_count(&equipped.squad, &cand) <= base_wasted
                        && !equipped.has_dead_pool_prep(&cand, true)
                        && preserves_casts_and_charge(&winner.report, &cand, EditMode::Equipped)
                    {
                        accept(winner, &equipped, cand);
                        break;
                    }
                }
            }
        }
    }

    if let Some(repeatable) = ensure_sustained_two_round_repeatability(
        &mut equipped,
        &mut winner.inputs,
        &winner.report,
        sims,
    ) {
        accept(winner, &equipped, repeatable);
    }
    let was_two_round_clean =
        first_round2_controller_cycle_block(&equipped, &winner.report, sims).is_none();

    // 4. Re-fit gear on unlocked loadouts: full reoptimize if the program changed,
    // plus one fast warm-start hill climb so no single-piece upgrade is left behind.
    if ctx.req.gear_scope != GearScope::LockedOnly {
        if winner.report.program != orig_program
            && let Some((reopt_equipped, reopt_rep)) =
                equipped.reoptimize(&winner.report, &winner.report.program, sims)
            && preserves_casts_and_charge(&winner.report, &reopt_rep, EditMode::Equipped)
            && report_primary_metric(scenario, &reopt_rep)
                >= report_primary_metric(scenario, &winner.report) - 1e-6
            && (!was_two_round_clean
                || first_round2_controller_cycle_block(&reopt_equipped, &reopt_rep, sims).is_none())
        {
            winner.obj = tier_objective_score(reopt_rep.tier, scenario, &reopt_rep);
            winner.preferred_count = reopt_equipped
                .preferred_executions(&reopt_rep.program)
                .map_or(0, |counts| counts.len());
            winner.inputs = reopt_equipped.inputs;
            winner.report = reopt_rep;
        }
        let mut warm_hyp = ctx.hypotheses[winner.hyp_idx].clone();
        warm_hyp.seed_inputs.clone_from(&winner.inputs);
        let (polished_inputs, polished_prog, _) = optimize_loadout_for_program(
            &LoadoutOptRequest {
                squad_template: &ctx.squad_template,
                hyp: &warm_hyp,
                gear_scope: ctx.req.gear_scope,
                auto_consumables: ctx.req.auto_consumables,
                target: &ctx.req.target,
                scenario,
                horizon_ms: ctx.horizon_ms,
                controller_slot: winner.ctrl_slot,
                raw_program: &winner.report.program,
                charge_cushion: winner.report.tier.charge_cushion(),
                pass: LoadoutPass::PolishGear,
            },
            sims,
        );
        let equips_changed = polished_inputs
            .iter()
            .zip(&winner.inputs)
            .any(|(a, b)| a.equip_ids != b.equip_ids);
        if equips_changed && polished_prog == winner.report.program {
            let pol_equipped = EquippedFinalist::new(
                ctx,
                winner.report.tier,
                winner.hyp_idx,
                winner.ctrl_slot,
                polished_inputs,
            );
            let pol_rep = pol_equipped.replay(polished_prog);
            *sims += 1;
            let pol_obj = tier_objective_score(pol_rep.tier, scenario, &pol_rep);
            let win_cov_warn = winner
                .report
                .cues
                .iter()
                .any(|c| c.coverage_warning.is_some());
            if pol_rep.feasible
                && (!is_clean_report(&winner.report) || is_clean_report(&pol_rep))
                && (win_cov_warn || pol_rep.cues.iter().all(|c| c.coverage_warning.is_none()))
                && pol_obj > winner.obj + 1e-3
                && report_primary_metric(scenario, &pol_rep)
                    >= report_primary_metric(scenario, &winner.report) - 1e-6
                && (!was_two_round_clean
                    || first_round2_controller_cycle_block(&pol_equipped, &pol_rep, sims).is_none())
            {
                winner.obj = pol_obj;
                winner.preferred_count = pol_equipped
                    .preferred_executions(&pol_rep.program)
                    .map_or(0, |counts| counts.len());
                winner.inputs = pol_equipped.inputs;
                winner.report = pol_rep;
            }
        }
    }
}

pub(super) fn eval_deep_finalist(
    ctx: &SolveContext<'_>,
    job: &DeepFinalistJob<'_>,
) -> DeepFinalistOutcome {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[job.hyp_idx];
    let cushion = job.tier.charge_cushion();
    let mut sims = 0u32;
    let (opt_inputs, clean_prog, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp,
            gear_scope: req.gear_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: job.ctrl_slot,
            raw_program: job.cand_prog,
            charge_cushion: cushion,
            pass: LoadoutPass::Finalist,
        },
        &mut sims,
    );

    let mut equipped = EquippedFinalist::new(ctx, job.tier, job.hyp_idx, job.ctrl_slot, opt_inputs);
    let mut report = equipped.replay(clean_prog);
    let refine = !ctx.has_preferences();
    // Give an ally Ultimate a chance to advance before burst polish introduces
    // a follow-up that depends on its timing. Repair coverage first when needed.
    let refine_first = refine
        && req.scenario == ScenarioMode::Sustained
        && is_clean_report(&report)
        && support_has_ultimate_follow_up(&equipped.squad);
    if refine_first {
        report = equipped.refine(report, &mut sims);
    }
    if let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
        squad: &equipped.squad,
        target: &req.target,
        scenario: req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot: job.ctrl_slot,
        tier: job.tier,
        derived_policies: &req.derived_policies,
        existing_program: &report.program,
        allow_inflight_combo_ult: false,
    }) && polished_prog != report.program
        && let Some((polished, candidate)) = equipped.reoptimize(&report, &polished_prog, &mut sims)
    {
        equipped = polished;
        report = candidate;
    }
    if has_ally_ult_after_primary_ult(&equipped.squad, &report.program)
        && let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
            squad: &equipped.squad,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            ctrl_slot: job.ctrl_slot,
            tier: job.tier,
            derived_policies: &req.derived_policies,
            existing_program: &report.program,
            allow_inflight_combo_ult: true,
        })
        && polished_prog != report.program
        && let Some((polished, candidate)) = equipped.reoptimize(&report, &polished_prog, &mut sims)
        && report_primary_metric(req.scenario, &candidate)
            > report_primary_metric(req.scenario, &report)
    {
        equipped = polished;
        report = candidate;
    }
    if refine && !refine_first {
        report = equipped.refine(report, &mut sims);
    }
    let preferred_count = equipped
        .preferred_executions(&report.program)
        .map_or(0, |counts| counts.len());
    DeepFinalistOutcome {
        winner: WinningNative {
            preferred_count,
            obj: tier_objective_score(job.tier, req.scenario, &report),
            report,
            hyp_idx: job.hyp_idx,
            ctrl_slot: job.ctrl_slot,
            inputs: equipped.inputs,
        },
        sims,
    }
}

// With explicit preferences, first select a clean route that meets them.
// Otherwise repairing an unrelated warning can stop recovery early.
pub(super) fn refine_finalist(
    ctx: &SolveContext<'_>,
    mut winner: WinningNative,
    sims: &mut u32,
) -> WinningNative {
    if !ctx.has_preferences() {
        return winner;
    }
    let tier = winner.report.tier;
    let mut equipped =
        EquippedFinalist::new(ctx, tier, winner.hyp_idx, winner.ctrl_slot, winner.inputs);
    winner.report = equipped.refine(winner.report, sims);
    if is_clean_report(&winner.report) {
        winner.report = equipped.add_preferred_moves(winner.report, sims);
    }
    winner.obj = tier_objective_score(tier, ctx.req.scenario, &winner.report);
    winner.preferred_count = equipped
        .preferred_executions(&winner.report.program)
        .map_or(0, |counts| counts.len());
    winner.inputs = equipped.inputs;
    winner
}

pub(super) fn try_weapon_upgrade_for_winner(
    ctx: &SolveContext<'_>,
    pass: LoadoutPass,
    keep: &mut WinningNative,
    sims_evaluated: &mut u32,
) {
    let req = ctx.req;
    let tier = keep.report.tier;
    let hyp = &ctx.hypotheses[keep.hyp_idx];
    let mut warm_hyp = hyp.clone();
    warm_hyp.seed_inputs.clone_from(&keep.inputs);
    let (wpn_inputs, wpn_prog, _) = optimize_loadout_for_program(
        &LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp: &warm_hyp,
            gear_scope: GearScope::WeaponsAndEquips,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: keep.ctrl_slot,
            raw_program: &keep.report.program,
            charge_cushion: tier.charge_cushion(),
            pass,
        },
        sims_evaluated,
    );
    let loadout_changed = wpn_inputs.iter().zip(keep.inputs.iter()).any(|(a, b)| {
        a.weapon_id != b.weapon_id
            || a.equip_ids != b.equip_ids
            || a.tactical_item_id != b.tactical_item_id
            || a.prebattle_potion_id != b.prebattle_potion_id
    });
    if !loadout_changed || wpn_prog != keep.report.program {
        return;
    }
    let equipped = EquippedFinalist::new(ctx, tier, keep.hyp_idx, keep.ctrl_slot, wpn_inputs);
    let wpn_rep = equipped.replay(wpn_prog);
    let wpn_obj = tier_objective_score(tier, req.scenario, &wpn_rep);
    if is_clean_report(&wpn_rep)
        && report_primary_metric(req.scenario, &wpn_rep)
            > report_primary_metric(req.scenario, &keep.report)
        && wpn_obj > keep.obj + 1e-3
    {
        keep.obj = wpn_obj;
        keep.report = wpn_rep;
        keep.inputs = equipped.inputs;
    }
}
