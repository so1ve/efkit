use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    ChargeStatusCode, CueConditionKind, CueWaitKind, DerivedMovePolicyMode, DerivedPolicyEntry,
    Elem, GearScope, HoldKind, InstructionActionKind, ProgramInstruction, ResolvedRole,
    ScenarioMode, SectionKind, SlotLoadoutInput, SlotRoleReport, TargetInput, TierKey,
    TierSolutionReport,
};
use crate::combat::build::domain::SlotChargeEnvelope;
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::engine::observers::{SimObservers, TraceSink};
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{
    BuffTarget, MoveBlock, MoveList, MoveTacticalRole, StartView, resolve_instruction_slot,
};
use crate::combat::plan::beam::{
    BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, BeamSearchInput, BurstPolishInput, MAX_INFLIGHT_PROBE_MS,
    SynthesizedProgram, has_unclosed_energy_locked_p2, polish_program_burst_on_squad,
    primary_core_max_progress, resegment_unsplit_sustained_charge, sustained_controller_closed,
    synthesize_beam_programs,
};
use crate::combat::plan::{
    report_primary_metric, slot_can_accelerate_mid_charge, slot_dual_purpose_lead_in_ms,
};
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, is_clean_report, is_memorizable_easy_charge, preference_score,
    report_controller_closed, role_reports_for_squad, tier_objective_score,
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
    pub reusable_across_weapons: bool,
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
    let rep = equipped.replay(program.clone());
    let unclosed_p2 =
        squad_report_has_unclosed_energy_locked_p2(&equipped.squad, ctx.req.scenario, &rep);
    let clean = is_clean_report(&rep) && rep.cues.iter().all(|c| c.coverage_warning.is_none());
    let prep = &ctx.prepared_hyps[hyp_idx];
    let reusable_across_weapons = !ctx.req.auto_consumables
        && !unclosed_p2
        && clean
        && program == job.skey.program
        && rep.charge_by_slot.iter().all(|c| {
            !matches!(
                c.status,
                ChargeStatusCode::Tight | ChargeStatusCode::Deficit | ChargeStatusCode::Unreachable
            )
        })
        && prep
            .envelopes
            .iter()
            .zip(&rep.charge_by_slot)
            .all(|(env, chg)| {
                chg.ult_casts == 0 || env.max_eff >= chg.required_eff + cushion + 0.03
            });
    FastScreenOutcome {
        skey: job.skey.clone(),
        program,
        score,
        clean,
        reusable_across_weapons,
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

pub(super) fn squad_report_has_unclosed_energy_locked_p2(
    squad: &[SquadSlotStatic],
    scenario: ScenarioMode,
    report: &TierSolutionReport,
) -> bool {
    if scenario != ScenarioMode::Sustained || report.cues.len() != report.program.len() {
        return false;
    }
    squad
        .iter()
        .filter(|s| s.ult_charge_profile.requires_sustained_p2_closure())
        .any(|s| {
            let lock_ms = u64::from(s.ult_charge_profile.self_energy_lock_ms);
            let mut open_lock_until = None;
            for c in report
                .cues
                .iter()
                .filter(|c| c.slot == s.slot && c.blocked_reason.is_none())
            {
                if c.action == InstructionActionKind::Ultimate {
                    open_lock_until = Some(c.press_combat_ms.saturating_add(lock_ms));
                } else if c.action == InstructionActionKind::UltimateP2 {
                    open_lock_until = None;
                }
            }
            if s.role != ResolvedRole::PureSupport {
                open_lock_until.is_some()
            } else {
                open_lock_until.is_some_and(|until| until > report.combat_ms)
            }
        })
}

pub(super) fn winner_has_unclosed_energy_locked_p2(
    ctx: &SolveContext<'_>,
    winner: &WinningNative,
) -> bool {
    squad_report_has_unclosed_energy_locked_p2(
        &ctx.prepared_hyps[winner.hyp_idx].seed_squad,
        ctx.req.scenario,
        &winner.report,
    )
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

pub(super) fn ally_ults_after_primary_count(
    squad: &[SquadSlotStatic],
    program: &[ProgramInstruction],
) -> usize {
    let mut seen_primary_ult = false;
    let mut count = 0usize;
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
            count += 1;
        }
    }
    count
}

pub(super) fn has_ally_ult_after_primary_ult(
    squad: &[SquadSlotStatic],
    program: &[ProgramInstruction],
) -> bool {
    ally_ults_after_primary_count(squad, program) > 0
}

fn has_support_ult_after_primary_ult(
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
        } else if seen_primary_ult && squad[idx].role == ResolvedRole::PureSupport {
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
    let end = program.partition_point(|p| p.section != SectionKind::BurstPayoff);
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
    if burst_start < end {
        resegment_unsplit_sustained_charge(&mut program[..burst_start], squad);
    }
}

#[derive(Clone, Copy)]
enum EditMode {
    Equipped,
    ChargeProbe,
    FixWastedLink { charge_probe: bool },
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
                    EditMode::ChargeProbe
                        | EditMode::FixWastedLink { charge_probe: true }
                        | EditMode::InsertUlt { charge_probe: true }
                ) || b.status != ChargeStatusCode::Tight
                    || a.status == ChargeStatusCode::Tight)
        })
}

pub(super) fn report_burst_tail_unconditionally_anchored(report: &TierSolutionReport) -> bool {
    if report.tier == TierKey::Limit {
        return true;
    }
    let len = report.program.len();
    if len <= 1 || report.cues.len() != len {
        return true;
    }
    let first_burst = report
        .program
        .partition_point(|p| p.section != SectionKind::BurstPayoff);
    if first_burst >= len {
        return true;
    }
    let body_end = if report.program[len - 1].action == InstructionActionKind::SwitchController {
        len - 1
    } else {
        len
    };
    if body_end <= first_burst {
        return true;
    }
    let check_idx = if report.program[body_end - 1].action == InstructionActionKind::UltimateP2 {
        if body_end - 1 <= first_burst {
            return true;
        }
        body_end - 2
    } else {
        body_end - 1
    };
    let tail_cue = &report.cues[check_idx];
    tail_cue.blocked_reason.is_some()
        || matches!(
            tail_cue.action,
            InstructionActionKind::Ultimate
                | InstructionActionKind::UltimateP2
                | InstructionActionKind::Plunge
                | InstructionActionKind::SwitchController
                | InstructionActionKind::Hold
        )
        || tail_cue.active_stance_owner_slot.is_some()
        || (tail_cue.action == InstructionActionKind::Battle
            && !(tail_cue.form_id.is_empty() || tail_cue.form_id == "battle"))
        || (tail_cue.action == InstructionActionKind::Combo
            && !tail_cue.form_id.is_empty()
            && tail_cue.form_id != "combo")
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
        if mv.action != InstructionActionKind::Ultimate {
            return None;
        }
        mv.opens_enhanced_basic_stance_ms().or_else(|| {
            (slot.role == ResolvedRole::PrimaryCore)
                .then(|| mv.opens_final_strike_window.map(|(_, _, dur)| dur))
                .flatten()
        })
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
        let base_unclosed_p2 =
            squad_report_has_unclosed_energy_locked_p2(&self.squad, scenario, base);
        let base_dead_pool = self.has_dead_pool_prep(base, true);
        let base_wasted_links = wasted_burst_link_count(&self.squad, base);
        let objective = |report: &TierSolutionReport, count| {
            let mut score = tier_objective_score(self.tier, scenario, report);
            if matches!(mode, EditMode::InsertUlt { .. })
                && self.tier == TierKey::Easy
                && !base.has_tail_variation
                && report.has_tail_variation
                && is_memorizable_easy_charge(
                    &report.program,
                    report.charge_repeat_count,
                    report.has_tail_variation,
                )
            {
                score /= 0.985;
            }
            if matches!(mode, EditMode::AddPreference) {
                preference_score(score, count)
            } else {
                score
            }
        };
        let obj = objective(base, preferred.len());
        let mut best = None;
        let mut best_obj = f64::NEG_INFINITY;
        let mut best_fixed_links = 0usize;
        for trial in trials {
            let cand = self.replay(trial);
            *sims += 1;
            let cand_wasted_links = wasted_burst_link_count(&self.squad, &cand);
            if !cand.feasible
                || (base_clean && !is_clean_report(&cand))
                || (base_ctrl_closed && !report_controller_closed(&cand))
                || (!base_dead_stall && has_high_sp_non_sp_dead_stall(&cand))
                || (!base_cov_warn && cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                || (!base_unclosed_p2
                    && squad_report_has_unclosed_energy_locked_p2(&self.squad, scenario, &cand))
                || (!base_dead_pool && self.has_dead_pool_prep(&cand, true))
                || cand_wasted_links > base_wasted_links
                // Keep periodic Easy and solo templates repeatable on local edits, while
                // allowing missing-Ultimate recovery to open BurstPayoff early on the final
                // round when the final round stays a strict prefix of the repeating template.
                || ((self.tier == TierKey::Easy || self.squad.len() == 1)
                    && base.charge_repeat_count > 1
                    && is_memorizable_easy_charge(
                        &base.program,
                        base.charge_repeat_count,
                        base.has_tail_variation,
                    )
                    && if (matches!(mode, EditMode::InsertUlt { .. }) || base.has_tail_variation)
                        && self.squad.len() > 1
                    {
                        !is_memorizable_easy_charge(
                            &cand.program,
                            cand.charge_repeat_count,
                            cand.has_tail_variation,
                        )
                    } else {
                        cand.has_tail_variation || cand.charge_repeat_count <= 1
                    })
                || !preserves_casts_and_charge(base, &cand, mode)
            {
                continue;
            }
            let Some(counts) = self.preferred_executions(&cand.program) else {
                continue;
            };
            let score = objective(&cand, counts.len());
            let fixed_links = base_wasted_links.saturating_sub(cand_wasted_links);
            let fixes_wasted_link = matches!(mode, EditMode::FixWastedLink { .. })
                && fixed_links > 0
                && score >= obj * 0.985;
            let beats_current_best = if matches!(mode, EditMode::FixWastedLink { .. }) {
                (fixed_links, score) > (best_fixed_links, best_obj)
            } else {
                score > best_obj
            };
            if !beats_current_best {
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
            if (score > obj + 1e-3 || safe_tie || fixes_wasted_link)
                && preferred
                    .iter()
                    .all(|(key, count)| counts.get(key) >= Some(count))
            {
                best = Some(cand);
                best_obj = score;
                best_fixed_links = fixed_links;
            }
        }
        best
    }

    fn refit_program(
        &self,
        base_prog: &[ProgramInstruction],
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
        let mut candidate = equipped.replay(program);
        *sims += 1;
        if candidate.feasible && candidate.cues.iter().any(|c| c.coverage_warning.is_some()) {
            candidate =
                equipped.repair_burst_coverage_warnings(candidate, EditMode::Equipped, sims);
        }
        let counts = equipped.preferred_executions(&candidate.program)?;
        if self
            .preferred_executions(base_prog)
            .is_some_and(|preferred| {
                !preferred
                    .iter()
                    .all(|(key, count)| counts.get(key) >= Some(count))
            })
        {
            return None;
        }
        Some((equipped, candidate))
    }

    fn reoptimize(
        &self,
        base: &TierSolutionReport,
        program: &[ProgramInstruction],
        sims: &mut u32,
    ) -> Option<(Self, TierSolutionReport)> {
        let req = self.ctx.req;
        let (equipped, candidate) = self.refit_program(&base.program, program, sims)?;
        let base_cov_warn = base.cues.iter().any(|c| c.coverage_warning.is_some());
        let base_unclosed_p2 =
            squad_report_has_unclosed_energy_locked_p2(&self.squad, req.scenario, base);
        let cand_unclosed_p2 =
            squad_report_has_unclosed_energy_locked_p2(&equipped.squad, req.scenario, &candidate);
        let base_eff_obj = tier_objective_score(self.tier, req.scenario, base)
            * if base_unclosed_p2 { 0.65 } else { 1.0 };
        let cand_eff_obj = tier_objective_score(self.tier, req.scenario, &candidate)
            * if cand_unclosed_p2 { 0.65 } else { 1.0 };
        if candidate.feasible
            && (base_unclosed_p2 || !cand_unclosed_p2)
            && ((!base_unclosed_p2 && !is_clean_report(base))
                || (base_unclosed_p2 && !cand_unclosed_p2 && report_controller_closed(&candidate))
                || is_clean_report(&candidate))
            && (base_cov_warn
                || (base_unclosed_p2 && !cand_unclosed_p2)
                || candidate.cues.iter().all(|c| c.coverage_warning.is_none()))
            && cand_eff_obj > base_eff_obj + 1e-3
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

    fn max_envelope_probe(&self) -> Option<Self> {
        let req = self.ctx.req;
        if req.gear_scope == GearScope::LockedOnly || req.scenario == ScenarioMode::HotBurst {
            return None;
        }
        let prep = &self.ctx.prepared_hyps[self.hyp_idx];
        let mut inputs = self.inputs.clone();
        let mut boosted = false;
        for (member, envelope) in self.squad.iter().zip(&prep.envelopes) {
            let slot = &mut inputs[member.slot as usize];
            let available = envelope.max_eff;
            let current = member.panel.report.ult_charge_eff;
            if available > current && !slot.equip_locked.iter().all(|&locked| locked) {
                slot.extra_ult_charge += (available - current) * 100.0;
                boosted = true;
            }
        }
        boosted.then(|| Self::new(self.ctx, self.tier, self.hyp_idx, self.ctrl, inputs))
    }

    fn try_polish_ally_ults_before_primary(
        &mut self,
        report: &mut TierSolutionReport,
        allow_envelope_probe: bool,
        sims: &mut u32,
    ) -> bool {
        if !has_ally_ult_after_primary_ult(&self.squad, &report.program) {
            return false;
        }
        let req = self.ctx.req;
        let mut changed = false;
        for use_probe in [false, true] {
            if use_probe
                && (!allow_envelope_probe
                    || req.scenario != ScenarioMode::Sustained
                    || changed
                    || !has_support_ult_after_primary_ult(&self.squad, &report.program))
            {
                break;
            }
            let old_after = ally_ults_after_primary_count(&self.squad, &report.program);
            if old_after == 0 {
                break;
            }
            let probe = if use_probe {
                self.max_envelope_probe()
            } else {
                None
            };
            if use_probe && probe.is_none() {
                break;
            }
            let pol_squad = probe.as_ref().map_or(&self.squad, |p| &p.squad);
            if let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
                squad: pol_squad,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: self.ctx.horizon_ms,
                ctrl_slot: self.ctrl,
                tier: self.tier,
                derived_policies: &req.derived_policies,
                existing_program: &report.program,
                allow_inflight_combo_ult: true,
            }) && polished_prog != report.program
                && ally_ults_after_primary_count(pol_squad, &polished_prog) < old_after
                && let Some((polished_eq, candidate)) =
                    self.reoptimize(report, &polished_prog, sims)
                && ally_ults_after_primary_count(&polished_eq.squad, &candidate.program) < old_after
                && (use_probe
                    || report_primary_metric(req.scenario, &candidate)
                        > report_primary_metric(req.scenario, report))
            {
                *self = polished_eq;
                *report = candidate;
                changed = true;
            }
        }
        changed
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
            report = self.prune(report, false, sims);
        }
        let original = report.program.clone();
        report = self.advance_ultimates(report, EditMode::Equipped, false, sims);
        report = self.align_short_window_ultimates(report, EditMode::Equipped, sims);
        report = self.defer_wasted_link_granters(report, EditMode::Equipped, sims);
        report = self.defer_premature_ally_ult_p2(report, EditMode::Equipped, sims);
        report = self.repair_burst_coverage_warnings(report, EditMode::Equipped, sims);
        // A different loadout may fund an earlier cast. Use the envelope only
        // to find the order, then fit real gear once for the entire program.
        if let Some(probe) = self.charge_probe() {
            let base = probe.replay(report.program.clone());
            *sims += 1;
            let advanced = probe.advance_ultimates(base, EditMode::ChargeProbe, false, sims);
            let advanced =
                probe.align_short_window_ultimates(advanced, EditMode::ChargeProbe, sims);
            let advanced = probe.defer_wasted_link_granters(advanced, EditMode::ChargeProbe, sims);
            let advanced = if probe.has_premature_ally_ult_p2(&advanced) {
                probe.defer_premature_ally_ult_p2(advanced, EditMode::ChargeProbe, sims)
            } else {
                advanced
            };
            let advanced =
                probe.repair_burst_coverage_warnings(advanced, EditMode::ChargeProbe, sims);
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
        } else {
            report = self.trim_trailing_unarmed_burst_filler(report, EditMode::Equipped, sims);
        }
        report
    }

    fn advance_ultimates(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        allow_defer_primary: bool,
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
                .partition_point(|p| p.section != SectionKind::BurstPayoff),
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
            let mut trials: Vec<Vec<ProgramInstruction>> = positions
                .into_iter()
                .rev()
                .map(|j| {
                    let mut trial = report.program.clone();
                    trial[i].section = trial[j].section;
                    trial[i].loop_round = trial[j].loop_round;
                    trial[j..=i].rotate_right(1);
                    trial
                })
                .collect();
            if allow_defer_primary {
                for p_idx in endgame.max(i.saturating_sub(10))..i {
                    let p_step = &report.program[p_idx];
                    if p_step.action != InstructionActionKind::Ultimate
                        || !self
                            .squad
                            .iter()
                            .any(|s| s.slot == p_step.slot && s.role == ResolvedRole::PrimaryCore)
                        || splits_immediate_precise_followup(&report, p_idx + 1)
                    {
                        continue;
                    }
                    let crossed_p2: Vec<usize> = (p_idx + 1..=i)
                        .filter(|&mid_idx| {
                            let mid = &report.program[mid_idx];
                            mid.action == InstructionActionKind::UltimateP2
                                && self.squad.iter().any(|s| {
                                    s.slot == mid.slot && s.role == ResolvedRole::PureSupport
                                })
                        })
                        .collect();
                    if crossed_p2.is_empty() {
                        let mut trial = report.program.clone();
                        trial[p_idx].section = trial[i].section;
                        trial[p_idx].loop_round = trial[i].loop_round;
                        trial[p_idx..=i].rotate_left(1);
                        trials.push(trial);
                    } else {
                        let mut base_without: Vec<ProgramInstruction> =
                            Vec::with_capacity(report.program.len() - 1 - crossed_p2.len());
                        let mut moved_prim = report.program[p_idx].clone();
                        moved_prim.section = report.program[i].section;
                        moved_prim.loop_round = report.program[i].loop_round;
                        let mut moved_p2s = Vec::with_capacity(crossed_p2.len());
                        let mut insert_after_i = 0usize;
                        for (idx, inst) in report.program.iter().enumerate() {
                            if idx == p_idx {
                                continue;
                            }
                            if crossed_p2.contains(&idx) {
                                let mut p2_copy = inst.clone();
                                p2_copy.section = SectionKind::BurstPayoff;
                                p2_copy.loop_round = 0;
                                moved_p2s.push(p2_copy);
                                continue;
                            }
                            base_without.push(inst.clone());
                            if idx == i {
                                insert_after_i = base_without.len();
                            }
                        }
                        if insert_after_i > 0 {
                            let mut trial_adj = base_without.clone();
                            trial_adj.insert(insert_after_i, moved_prim.clone());
                            for (off, p2_inst) in moved_p2s.iter().cloned().enumerate() {
                                trial_adj.insert(insert_after_i + 1 + off, p2_inst);
                            }
                            trials.push(trial_adj);

                            let mut trial_end = base_without;
                            trial_end.insert(insert_after_i, moved_prim);
                            trial_end.extend(moved_p2s);
                            if trials.last() != Some(&trial_end) {
                                trials.push(trial_end);
                            }
                        }
                    }
                }
            }
            if let Some(next) = self.best_edit(&report, trials.into_iter(), mode, sims) {
                report = next;
            }
        }
        report
    }

    fn has_premature_ally_ult_p2(&self, report: &TierSolutionReport) -> bool {
        if self.ctx.req.scenario != ScenarioMode::Sustained {
            return false;
        }
        let Some(last_prim_ult) = report.program.iter().rposition(|p| {
            p.action == InstructionActionKind::Ultimate
                && self
                    .squad
                    .iter()
                    .any(|s| s.slot == p.slot && s.role == ResolvedRole::PrimaryCore)
        }) else {
            return false;
        };
        report.program[..last_prim_ult].iter().any(|p| {
            p.action == InstructionActionKind::UltimateP2
                && self
                    .squad
                    .iter()
                    .any(|s| s.slot == p.slot && s.role != ResolvedRole::PrimaryCore)
        })
    }

    fn defer_premature_ally_ult_p2(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        if self.ctx.req.scenario != ScenarioMode::Sustained {
            return report;
        }
        let last_prim_ult = report.program.iter().rposition(|p| {
            p.action == InstructionActionKind::Ultimate
                && self
                    .squad
                    .iter()
                    .any(|s| s.slot == p.slot && s.role == ResolvedRole::PrimaryCore)
        });
        let last_prim_payoff = report.program.iter().enumerate().rposition(|(idx, p)| {
            let is_prim = self
                .squad
                .iter()
                .any(|s| s.slot == p.slot && s.role == ResolvedRole::PrimaryCore);
            is_prim
                && (p.action == InstructionActionKind::Ultimate
                    || (p.action == InstructionActionKind::Battle
                        && (p.section == SectionKind::BurstPayoff
                            || report
                                .cues
                                .get(idx)
                                .is_some_and(|c| c.active_stance_owner_slot == Some(p.slot)))))
        });
        let (Some(min_target), Some(pref_target)) = (
            last_prim_ult.or(last_prim_payoff),
            last_prim_payoff.or(last_prim_ult),
        ) else {
            return report;
        };
        let Some(premature_p2) = (0..pref_target).find(|&idx| {
            let p = &report.program[idx];
            p.action == InstructionActionKind::UltimateP2
                && self
                    .squad
                    .iter()
                    .any(|s| s.slot == p.slot && s.role != ResolvedRole::PrimaryCore)
        }) else {
            return report;
        };
        let p2_slot = report.program[premature_p2].slot;
        let premature_ult = (0..premature_p2).rposition(|idx| {
            let p = &report.program[idx];
            p.slot == p2_slot && p.action == InstructionActionKind::Ultimate
        });
        let len = report.program.len();
        let orig_p2_cue = (
            report.program[premature_p2].cue,
            report.program[premature_p2].cue_value,
        );
        let before_prim_ult = premature_p2 < min_target;
        let base_clean = is_clean_report(&report);
        let base_stall = has_high_sp_non_sp_dead_stall(&report);
        let base_cov_warn = report.cues.iter().any(|c| c.coverage_warning.is_some());
        let base_dead_pool = self.has_dead_pool_prep(&report, true);
        let base_wasted = wasted_burst_link_count(&self.squad, &report);
        let base_pref = self.preferred_executions(&report.program);
        let base_score = tier_objective_score(self.tier, ScenarioMode::Sustained, &report);
        let min_dps = if before_prim_ult {
            report.elapsed_dps * 0.94
        } else if self.tier != TierKey::Limit {
            report.elapsed_dps * 0.985
        } else {
            report.elapsed_dps - 1e-6
        };

        let eval_batch = |batch: Vec<Vec<ProgramInstruction>>,
                          sims: &mut u32|
         -> Option<TierSolutionReport> {
            let mut best_cand: Option<(f64, TierSolutionReport)> = None;
            for trial in batch {
                let cand = self.replay(trial);
                *sims += 1;
                if !cand.feasible
                    || (base_clean && !is_clean_report(&cand))
                    || !report_controller_closed(&cand)
                    || (!base_stall && has_high_sp_non_sp_dead_stall(&cand))
                    || (!base_cov_warn && cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                    || (!base_dead_pool && self.has_dead_pool_prep(&cand, true))
                    || wasted_burst_link_count(&self.squad, &cand) > base_wasted
                    || (before_prim_ult && self.has_premature_ally_ult_p2(&cand))
                    || ((self.tier == TierKey::Easy || self.squad.len() == 1)
                        && report.charge_repeat_count > 1
                        && !report.has_tail_variation
                        && (cand.has_tail_variation || cand.charge_repeat_count <= 1))
                    || !preserves_casts_and_charge(&report, &cand, mode)
                    || cand.elapsed_dps < min_dps
                {
                    continue;
                }
                if let Some(ref pref) = base_pref
                    && self
                        .preferred_executions(&cand.program)
                        .is_none_or(|counts| {
                            !pref
                                .iter()
                                .all(|(key, count)| counts.get(key) >= Some(count))
                        })
                {
                    continue;
                }
                let sc = tier_objective_score(self.tier, ScenarioMode::Sustained, &cand);
                let closes_burst_on_p2 = self.tier != TierKey::Limit
                    && !self.burst_tail_unconditionally_anchored(&report)
                    && cand
                        .program
                        .iter()
                        .rev()
                        .find(|p| p.action != InstructionActionKind::SwitchController)
                        .is_some_and(|p| p.action == InstructionActionKind::UltimateP2);
                if !before_prim_ult && !closes_burst_on_p2 && sc <= base_score + 1e-3 {
                    continue;
                }
                if best_cand.as_ref().is_none_or(|(bsc, _)| sc > *bsc) {
                    best_cand = Some((sc, cand));
                }
            }
            best_cand.map(|(_, c)| c)
        };

        let mut p2_targets = Vec::with_capacity(4);
        for k in [len.saturating_sub(1), pref_target, min_target] {
            if k > premature_p2
                && k < len
                && !p2_targets.contains(&k)
                && (k + 1 == len || !splits_immediate_precise_followup(&report, k + 1))
            {
                p2_targets.push(k);
            }
        }
        let mut p2_trials: Vec<Vec<ProgramInstruction>> = Vec::new();
        for k in p2_targets {
            let mut trial_ready = report.program.clone();
            trial_ready[premature_p2].section = SectionKind::BurstPayoff;
            trial_ready[premature_p2].loop_round = 0;
            trial_ready[premature_p2].cue = CueConditionKind::OnReady;
            trial_ready[premature_p2].cue_value = 0;
            trial_ready[premature_p2..=k].rotate_left(1);
            p2_trials.push(trial_ready);
            if orig_p2_cue.0 != CueConditionKind::OnReady {
                let mut trial_orig = report.program.clone();
                trial_orig[premature_p2].section = SectionKind::BurstPayoff;
                trial_orig[premature_p2].loop_round = 0;
                trial_orig[premature_p2..=k].rotate_left(1);
                p2_trials.push(trial_orig);
            } else if before_prim_ult {
                let mut trial_fs = report.program.clone();
                trial_fs[premature_p2].section = SectionKind::BurstPayoff;
                trial_fs[premature_p2].loop_round = 0;
                trial_fs[premature_p2].cue = CueConditionKind::AfterFinalStrike;
                trial_fs[premature_p2].cue_value = 1;
                trial_fs[premature_p2..=k].rotate_left(1);
                p2_trials.push(trial_fs);
            }
        }
        let fixed_p2 = eval_batch(p2_trials, sims);
        if let Some(ref fixed) = fixed_p2
            && fixed
                .program
                .last()
                .is_some_and(|p| p.action == InstructionActionKind::UltimateP2)
        {
            return fixed_p2.unwrap();
        }
        if !before_prim_ult {
            return fixed_p2.unwrap_or(report);
        }
        let mut pair_trials: Vec<Vec<ProgramInstruction>> = Vec::new();
        if let Some(u_idx) = premature_ult {
            let first_burst = report
                .program
                .partition_point(|p| p.section != SectionKind::BurstPayoff);
            let min_u_dest = u_idx
                .saturating_add(1)
                .max(first_burst)
                .max(min_target.saturating_sub(2));
            for u_dest in (min_u_dest..=min_target).rev() {
                if splits_immediate_precise_followup(&report, u_dest) {
                    continue;
                }
                let mut base_without = Vec::with_capacity(len - 2);
                let mut u_inst = report.program[u_idx].clone();
                u_inst.section = SectionKind::BurstPayoff;
                u_inst.loop_round = 0;
                let mut p2_inst = report.program[premature_p2].clone();
                p2_inst.section = SectionKind::BurstPayoff;
                p2_inst.loop_round = 0;
                let mut u_insert_at = None;
                let mut prim_after_u = 0usize;
                for (idx, inst) in report.program.iter().enumerate() {
                    if idx == u_dest && u_insert_at.is_none() {
                        u_insert_at = Some(base_without.len());
                    }
                    if idx == u_idx || idx == premature_p2 {
                        continue;
                    }
                    base_without.push(inst.clone());
                    if idx == min_target {
                        prim_after_u = base_without.len();
                    }
                }
                let ins_u = u_insert_at.unwrap_or(prim_after_u.saturating_sub(1));
                base_without.insert(ins_u, u_inst);
                if ins_u <= prim_after_u {
                    prim_after_u += 1;
                }
                let end_pos = base_without.len();
                let p2_positions: &[usize] = if prim_after_u == end_pos {
                    &[end_pos]
                } else {
                    &[end_pos, prim_after_u]
                };
                for &p2_pos in p2_positions {
                    let mut t_ready = base_without.clone();
                    let mut p2_ready = p2_inst.clone();
                    p2_ready.cue = CueConditionKind::OnReady;
                    p2_ready.cue_value = 0;
                    t_ready.insert(p2_pos, p2_ready);
                    pair_trials.push(t_ready);

                    let mut t_fs = base_without.clone();
                    let mut p2_fs = p2_inst.clone();
                    p2_fs.cue = CueConditionKind::AfterFinalStrike;
                    p2_fs.cue_value = 1;
                    t_fs.insert(p2_pos, p2_fs);
                    pair_trials.push(t_fs);
                }
            }
        }
        if let Some(fixed_pair) = eval_batch(pair_trials, sims) {
            let prefers_end_p2 = fixed_pair
                .program
                .last()
                .is_some_and(|p| p.action == InstructionActionKind::UltimateP2)
                && fixed_p2
                    .as_ref()
                    .is_none_or(|p2| fixed_pair.elapsed_dps >= p2.elapsed_dps * 0.985);
            if prefers_end_p2
                || fixed_p2.as_ref().is_none_or(|p2| {
                    tier_objective_score(self.tier, ScenarioMode::Sustained, &fixed_pair)
                        > tier_objective_score(self.tier, ScenarioMode::Sustained, p2)
                })
            {
                report = fixed_pair;
            } else if let Some(p2) = fixed_p2 {
                return p2;
            }
        } else if let Some(p2) = fixed_p2 {
            return p2;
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
            let stance_slot = report.program[start_k].slot;
            let paired_combo = ((i + 1)..start_k).find(|&c_idx| {
                report.program[c_idx].slot == stance_slot
                    && report.program[c_idx].action == InstructionActionKind::Combo
            });
            let mut trial_list = Vec::new();
            for k in
                (start_k..=max_k).filter(|&k| !splits_immediate_precise_followup(&report, k + 1))
            {
                let mut trial = report.program.clone();
                trial[i].section = trial[k].section;
                trial[i].loop_round = trial[k].loop_round;
                trial[i..=k].rotate_left(1);
                trial_list.push(trial);
                if let Some(c_idx) = paired_combo {
                    let mut pair_trial = report.program.clone();
                    let target_sec = pair_trial[k].section;
                    let target_rnd = pair_trial[k].loop_round;
                    let mut c_inst = pair_trial.remove(c_idx);
                    let mut u_inst = pair_trial.remove(i);
                    u_inst.section = target_sec;
                    u_inst.loop_round = target_rnd;
                    c_inst.section = target_sec;
                    c_inst.loop_round = target_rnd;
                    let ins_at = k - 1;
                    pair_trial.insert(ins_at, u_inst);
                    pair_trial.insert(ins_at + 1, c_inst);
                    trial_list.push(pair_trial);
                }
            }
            if let Some(next) = self.best_edit(&report, trial_list.into_iter(), mode, sims) {
                report = next;
            }
        }
        report
    }

    fn repair_burst_coverage_warnings(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        for _ in 0..3 {
            let len = report.program.len();
            if report.cues.len() != len {
                break;
            }
            let first_burst = if self.ctx.req.scenario == ScenarioMode::Sustained {
                report
                    .program
                    .partition_point(|p| p.section != SectionKind::BurstPayoff)
            } else {
                0
            };
            let Some(w_idx) = report.cues[first_burst..]
                .iter()
                .position(|c| c.coverage_warning.is_some())
                .map(|rel| first_burst + rel)
            else {
                break;
            };
            let mut trials = Vec::new();
            for u_idx in first_burst..w_idx {
                let u_step = &report.program[u_idx];
                if u_step.action != InstructionActionKind::Ultimate {
                    continue;
                }
                let is_primary = self
                    .squad
                    .iter()
                    .any(|s| s.slot == u_step.slot && s.role == ResolvedRole::PrimaryCore);
                if is_primary {
                    continue;
                }
                let max_k = report.program[u_idx + 1..w_idx]
                    .iter()
                    .position(|p| {
                        p.slot == u_step.slot && p.action == InstructionActionKind::UltimateP2
                    })
                    .map_or(w_idx.saturating_sub(1), |rel| u_idx + rel);
                for k in (u_idx + 1)..=max_k {
                    if splits_immediate_precise_followup(&report, k + 1) {
                        continue;
                    }
                    let mut trial = report.program.clone();
                    trial[u_idx].section = trial[k].section;
                    trial[u_idx].loop_round = trial[k].loop_round;
                    trial[u_idx..=k].rotate_left(1);
                    trials.push(trial);
                }
            }
            let push_with_p2_cue_variants =
                |base_prog: Vec<ProgramInstruction>,
                 p2_pos: usize,
                 out: &mut Vec<Vec<ProgramInstruction>>| {
                    if base_prog
                        .get(p2_pos)
                        .is_some_and(|w| w.action == InstructionActionKind::UltimateP2)
                    {
                        let orig = (base_prog[p2_pos].cue, base_prog[p2_pos].cue_value);
                        for (ck, cv) in [
                            (CueConditionKind::OnReady, 0),
                            (CueConditionKind::AfterFinalStrike, 1),
                            (CueConditionKind::AfterFinalStrike, 2),
                        ] {
                            if (ck, cv) != orig {
                                let mut variant = base_prog.clone();
                                variant[p2_pos].cue = ck;
                                variant[p2_pos].cue_value = cv;
                                out.push(variant);
                            }
                        }
                    }
                    out.push(base_prog);
                };
            if report.program[w_idx].action == InstructionActionKind::UltimateP2
                && self.squad.iter().any(|s| {
                    s.slot == report.program[w_idx].slot && s.role != ResolvedRole::PureSupport
                })
            {
                let min_p2_pos = report.program[..w_idx]
                    .iter()
                    .rposition(|p| p.action == InstructionActionKind::Ultimate)
                    .map_or(first_burst, |u| u + 1)
                    .max(first_burst);
                for ins_pos in min_p2_pos..w_idx {
                    if splits_immediate_precise_followup(&report, ins_pos) {
                        continue;
                    }
                    let mut trial = report.program.clone();
                    trial[w_idx].section = trial[ins_pos].section;
                    trial[w_idx].loop_round = trial[ins_pos].loop_round;
                    trial[ins_pos..=w_idx].rotate_right(1);
                    push_with_p2_cue_variants(trial, ins_pos, &mut trials);
                }
            }
            for c_idx in first_burst..w_idx {
                let c_step = &report.program[c_idx];
                if c_step.action != InstructionActionKind::Combo {
                    continue;
                }
                let child_idx = ((c_idx + 1)..w_idx).find(|&d_idx| {
                    report.program[d_idx].slot == c_step.slot
                        && matches!(
                            report.cues.get(d_idx).and_then(|c| c.linkage.as_ref()),
                            Some(crate::combat::api::CueLinkageKind::DerivedFollowUp {
                                parent_program_index: Some(p),
                                ..
                            }) if *p == c_idx
                        )
                });
                let max_k = child_idx.map_or(w_idx, |d| d.saturating_sub(1));
                for k in (c_idx + 1)..=max_k {
                    if k + 1 < len && splits_immediate_precise_followup(&report, k + 1) {
                        continue;
                    }
                    let mut trial = report.program.clone();
                    trial[c_idx].section = trial[k].section;
                    trial[c_idx].loop_round = trial[k].loop_round;
                    trial[c_idx..=k].rotate_left(1);
                    let p2_pos = if k == w_idx { w_idx - 1 } else { w_idx };
                    push_with_p2_cue_variants(trial, p2_pos, &mut trials);
                }
                if let Some(d_idx) = child_idx {
                    for dest in (c_idx + 1)..=w_idx {
                        if dest == d_idx
                            || (dest + 1 < len
                                && splits_immediate_precise_followup(&report, dest + 1))
                        {
                            continue;
                        }
                        let mut base_without = Vec::with_capacity(len);
                        let mut ins_pos = None;
                        for (idx, inst) in report.program.iter().enumerate() {
                            if idx == c_idx || idx == d_idx {
                                continue;
                            }
                            base_without.push(inst.clone());
                            if idx == dest {
                                ins_pos = Some(base_without.len());
                            }
                        }
                        if let Some(pos) = ins_pos {
                            let mut c_copy = report.program[c_idx].clone();
                            let mut d_copy = report.program[d_idx].clone();
                            c_copy.section = SectionKind::BurstPayoff;
                            c_copy.loop_round = 0;
                            d_copy.section = SectionKind::BurstPayoff;
                            d_copy.loop_round = 0;
                            base_without.insert(pos, c_copy);
                            base_without.insert(pos + 1, d_copy);
                            let p2_pos = if dest == w_idx { w_idx - 2 } else { w_idx };
                            push_with_p2_cue_variants(base_without, p2_pos, &mut trials);
                        }
                    }
                }
            }
            if trials.is_empty() {
                break;
            }
            let min_metric = report_primary_metric(self.ctx.req.scenario, &report) * 0.96;
            if let Some(next) = self.best_edit(&report, trials.into_iter(), mode, sims)
                && report_primary_metric(self.ctx.req.scenario, &next) >= min_metric
            {
                report = next;
            } else {
                break;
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
        let fix_mode = EditMode::FixWastedLink {
            charge_probe: matches!(
                mode,
                EditMode::ChargeProbe
                    | EditMode::FixWastedLink { charge_probe: true }
                    | EditMode::InsertUlt { charge_probe: true }
            ),
        };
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
                        && consumer.consumed_link_stacks >= 2
                        && report.cues[u + 1..(u + 6).min(len)].iter().any(|later| {
                            later.consumed_link_stacks == 0
                                && later.total_damage > 1e-6
                                && matches!(
                                    later.action,
                                    InstructionActionKind::Battle | InstructionActionKind::Ultimate
                                )
                                && self.squad.iter().any(|s| {
                                    s.slot == later.slot && s.role != ResolvedRole::PureSupport
                                })
                        }))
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
                if is_pure_support {
                    for k in (u + 1)..=(u + 5).min(len - 1) {
                        let mut trial = report.program.clone();
                        trial[u].section = trial[k].section;
                        trial[u].loop_round = trial[k].loop_round;
                        trial[u..=k].rotate_left(1);
                        trials.push(trial);
                    }
                }
            }
            if trials.is_empty() {
                break;
            }
            if let Some(next) = self.best_edit(&report, trials.into_iter(), fix_mode, sims) {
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

    fn burst_tail_unconditionally_anchored(&self, report: &TierSolutionReport) -> bool {
        if self.tier == TierKey::Limit {
            return true;
        }
        report_burst_tail_unconditionally_anchored(report)
    }

    fn trim_trailing_unarmed_burst_filler(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let req = self.ctx.req;
        if req.scenario != ScenarioMode::Sustained || report.program.len() <= 1 {
            return report;
        }

        let orig_dps = report.elapsed_dps;
        let req_slack = self.tier.safety_margin_ms() as u32;
        let accept_trimmed =
            |base: &TierSolutionReport, cand: &TierSolutionReport, min_dps_ratio: f64| -> bool {
                let base_clean = is_clean_report(base);
                let base_stall = has_high_sp_non_sp_dead_stall(base);
                let base_cov_warn = base.cues.iter().any(|c| c.coverage_warning.is_some());
                let base_issue_cov = base.issues.iter().any(|i| i.coverage_warning.is_some());
                let base_slack_ok = base.tightest_slack_ms.is_none_or(|ms| ms >= req_slack);
                let cand_slack_ok = cand.tightest_slack_ms.is_none_or(|ms| ms >= req_slack);
                let base_wasted = wasted_burst_link_count(&self.squad, base);
                let base_dead_pool = self.has_dead_pool_prep(base, true);
                cand.feasible
                    && (!base_clean || is_clean_report(cand))
                    && report_controller_closed(cand)
                    && (base_stall || !has_high_sp_non_sp_dead_stall(cand))
                    && (base_cov_warn || !cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                    && (base_issue_cov || !cand.issues.iter().any(|i| i.coverage_warning.is_some()))
                    && (!base_slack_ok || cand_slack_ok)
                    && wasted_burst_link_count(&self.squad, cand) <= base_wasted
                    && (base_dead_pool || !self.has_dead_pool_prep(cand, true))
                    && preserves_casts_and_charge(base, cand, mode)
                    && cand.elapsed_dps >= base.elapsed_dps * min_dps_ratio
                    && cand.elapsed_dps >= orig_dps * min_dps_ratio
                    && self.preferred_executions(&base.program).is_none_or(|pref| {
                        self.preferred_executions(&cand.program)
                            .is_some_and(|counts| {
                                pref.iter().all(|(k, cnt)| counts.get(k) >= Some(cnt))
                            })
                    })
            };

        // 1. Across all tiers (including Standard & Limit), trim a back-to-back [pool_open, pool_close]
        //    pair tacked onto the end of BurstPayoff after all Ultimates / P2s have already finished.
        let pool_keys = pool_settlement_policy_keys(&self.squad, &req.derived_policies);
        if !pool_keys.is_empty() && report.program.len() >= 3 {
            let len = report.program.len();
            let a = &report.program[len - 2];
            let b = &report.program[len - 1];
            if a.section == SectionKind::BurstPayoff
                && b.section == SectionKind::BurstPayoff
                && a.slot == b.slot
                && !matches!(
                    a.action,
                    InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
                )
                && !matches!(
                    b.action,
                    InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
                )
                && report.cues.get(len - 1).is_some_and(|c| c.sp_cost <= 1e-6)
                && report.program[..len - 2].iter().any(|p| {
                    matches!(
                        p.action,
                        InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
                    )
                })
            {
                let policy_meta = self.collect_policy_meta(&report.program);
                if let (Some((ka, true)), Some((kb, false))) =
                    (policy_meta[len - 2], policy_meta[len - 1])
                    && ka == kb
                    && pool_keys.contains(ka)
                {
                    let trimmed_prog = report.program[..len - 2].to_vec();
                    let cand = self.replay(trimmed_prog);
                    *sims += 1;
                    let pool_trim_ratio = if self.tier == TierKey::Limit {
                        0.999
                    } else {
                        0.90
                    };
                    if accept_trimmed(&report, &cand, pool_trim_ratio) {
                        report = cand;
                    }
                }
            }
        }

        if self.tier == TierKey::Limit {
            return report;
        }

        // 2. For Easy & Standard, trim any trailing next-cycle filler suffix (unarmed base Battles
        //    plus any reactive / FinalStrike-waiting Combos) at the end of BurstPayoff or
        //    immediately preceding a final UltimateP2 closer.
        for _ in 0..3 {
            let len = report.program.len();
            if len <= 1 || report.cues.len() != len {
                break;
            }
            if self.burst_tail_unconditionally_anchored(&report) {
                break;
            }
            let first_burst = report
                .program
                .partition_point(|p| p.section != SectionKind::BurstPayoff);

            let mut sim = SimStepper::new(
                &self.squad,
                &req.target,
                req.scenario,
                self.ctx.horizon_ms,
                self.ctrl,
            );
            let mut moves = MoveList {
                items: Vec::with_capacity(8),
            };
            let mut step_armed_battle = vec![false; len];
            let mut sim_ok = true;
            for (i, inst) in report.program.iter().enumerate() {
                let cue = &report.cues[i];
                if i >= first_burst
                    && inst.action == InstructionActionKind::Battle
                    && (cue.form_id.is_empty() || cue.form_id == "battle")
                {
                    let mut pre_sim = sim.clone();
                    pre_sim.flush_now();
                    let wait_cb = cue
                        .press_combat_ms
                        .saturating_sub(pre_sim.world.clock.combat_ms);
                    if wait_cb > 0 {
                        pre_sim.advance_by_combat_ms(wait_cb);
                    }
                    if let Some(dense_slot) = resolve_instruction_slot(
                        &self.squad,
                        cue.slot,
                        &cue.operator_id,
                        |s| s.slot,
                        |s| s.operator_id,
                    ) {
                        let role = self.squad[dense_slot].role;
                        pre_sim.describe_slot_moves(dense_slot, false, &mut moves);
                        let cashes_link =
                            cue.consumed_link_stacks > 0 && role != ResolvedRole::PureSupport;
                        let break_before = pre_sim.world.target.break_stacks > 0;
                        let has_later_p2 = report.program[i + 1..]
                            .iter()
                            .any(|p| p.action == InstructionActionKind::UltimateP2);
                        let is_cur_ctrl =
                            usize::from(pre_sim.world.current_controller_slot()) == dense_slot;
                        step_armed_battle[i] = cashes_link
                            || moves.items.iter().any(|mv| {
                                mv.action == InstructionActionKind::Battle
                                    && matches!(mv.form_id, "" | "battle")
                                    && (mv.is_armed_payoff
                                        || mv.opens_enhanced_stance.is_some()
                                        || matches!(
                                            mv.tactical_role,
                                            MoveTacticalRole::ChainContinuation
                                        )
                                        || (role == ResolvedRole::PrimaryCore
                                            && mv.consumes_team_reaction_for_self
                                            && break_before)
                                        || (role == ResolvedRole::PrimaryCore
                                            && is_cur_ctrl
                                            && has_later_p2
                                            && mv.preserves_controller_chain
                                            && mv.continues_controller_swing)
                                        || mv.derived_policy_key.is_some_and(|k| {
                                            req.derived_policies
                                                .iter()
                                                .rev()
                                                .find(|p| p.key == k)
                                                .is_some_and(|p| {
                                                    p.mode == DerivedMovePolicyMode::Prefer
                                                })
                                        }))
                            });
                    }
                }
                if !sim.step_instruction(i, inst, &mut moves) {
                    sim_ok = false;
                    break;
                }
            }
            if !sim_ok {
                break;
            }

            let is_primary_slot = |fslot: u8| {
                self.squad
                    .iter()
                    .any(|s| s.slot == fslot && s.role == ResolvedRole::PrimaryCore)
            };
            let mut seen_filler_battle_since_hard_anchor = false;
            let mut is_anchor = vec![true; len];
            for i in first_burst..len {
                let cue = &report.cues[i];
                if cue.blocked_reason.is_some() {
                    is_anchor[i] = true;
                    continue;
                }
                let hard_anchor = matches!(
                    cue.action,
                    InstructionActionKind::Ultimate
                        | InstructionActionKind::UltimateP2
                        | InstructionActionKind::Plunge
                        | InstructionActionKind::SwitchController
                        | InstructionActionKind::Hold
                ) || cue.active_stance_owner_slot.is_some()
                    || (cue.action == InstructionActionKind::Battle
                        && (!(cue.form_id.is_empty() || cue.form_id == "battle")
                            || step_armed_battle[i]))
                    || (cue.action == InstructionActionKind::Combo
                        && !cue.form_id.is_empty()
                        && cue.form_id != "combo");
                if hard_anchor {
                    seen_filler_battle_since_hard_anchor = false;
                    is_anchor[i] = true;
                    continue;
                }
                if cue.action == InstructionActionKind::Battle {
                    let before_own_primary_p2 = is_primary_slot(cue.slot)
                        && report.program[i + 1..].iter().any(|p| {
                            p.slot == cue.slot && p.action == InstructionActionKind::UltimateP2
                        });
                    if before_own_primary_p2 {
                        is_anchor[i] = true;
                    } else {
                        seen_filler_battle_since_hard_anchor = true;
                        is_anchor[i] = false;
                    }
                    continue;
                }
                if cue.action == InstructionActionKind::Combo {
                    let before_own_primary_p2 = is_primary_slot(cue.slot)
                        && report.program[i + 1..].iter().any(|p| {
                            p.slot == cue.slot && p.action == InstructionActionKind::UltimateP2
                        });
                    let immediate_ult_reaction = cue
                        .wait_before
                        .as_ref()
                        .is_none_or(|w| w.basic_stages == 0 && w.final_strikes == 0)
                        && matches!(
                            cue.linkage,
                            Some(crate::combat::api::CueLinkageKind::ComboFromTrigger {
                                source_program_index: Some(src),
                                ..
                            }) if src >= first_burst && is_anchor[src]
                        );
                    is_anchor[i] = !seen_filler_battle_since_hard_anchor
                        && (before_own_primary_p2 || immediate_ult_reaction);
                }
            }

            let trailing_switch = (report.program[len - 1].action
                == InstructionActionKind::SwitchController)
                .then(|| report.program[len - 1].clone());
            let body_len = if trailing_switch.is_some() {
                len - 1
            } else {
                len
            };
            if body_len <= first_burst {
                break;
            }

            let mut candidate_programs: Vec<(usize, Vec<ProgramInstruction>, f64)> = Vec::new();
            let battle_trim_ratio = if self.tier == TierKey::Easy {
                0.925
            } else {
                0.935
            };
            let ratio_for_slice = |slice: &[ProgramInstruction]| -> f64 {
                if slice.len() >= 2
                    || slice
                        .iter()
                        .any(|p| p.action == InstructionActionKind::Battle)
                {
                    battle_trim_ratio
                } else {
                    0.978
                }
            };
            let last_anchor = (0..body_len).rev().find(|&i| is_anchor[i]).unwrap_or(0);
            if last_anchor + 1 < body_len
                && report.program[..=last_anchor].iter().any(|p| {
                    matches!(
                        p.action,
                        InstructionActionKind::Ultimate | InstructionActionKind::UltimateP2
                    )
                })
            {
                for cut in (last_anchor + 1)..body_len {
                    if report.program[last_anchor + 1..cut]
                        .iter()
                        .any(|p| p.action == InstructionActionKind::Battle)
                    {
                        continue;
                    }
                    let min_ratio = ratio_for_slice(&report.program[cut..body_len]);
                    let mut cand_p = report.program[..cut].to_vec();
                    if let Some(ref sw) = trailing_switch {
                        cand_p.push(sw.clone());
                        candidate_programs.push((cut, cand_p, min_ratio));
                        candidate_programs.push((cut, report.program[..cut].to_vec(), min_ratio));
                        if let Some((ctrl_slot_id, ctrl_op_id)) = self
                            .squad
                            .get(usize::from(self.ctrl))
                            .map(|m| (m.slot, m.operator_id))
                        {
                            let prev_press = cut
                                .checked_sub(1)
                                .and_then(|p| report.cues.get(p))
                                .map_or(0, |c| c.press_combat_ms);
                            let prev_rel = cut
                                .checked_sub(1)
                                .and_then(|p| report.cues.get(p))
                                .map_or(0, |c| c.release_combat_ms);
                            let full_span = report.cues.get(body_len - 1).map_or(1_200, |c| {
                                c.press_combat_ms
                                    .saturating_sub(prev_press)
                                    .clamp(600, 7_500) as u32
                            });
                            let rel_span = report.cues.get(body_len - 1).map_or(1_200, |c| {
                                c.press_combat_ms.saturating_sub(prev_rel).clamp(600, 7_500) as u32
                            });
                            for cut_span in [rel_span, full_span] {
                                let mut cand_hold = report.program[..cut].to_vec();
                                cand_hold.push(ProgramInstruction {
                                    slot: ctrl_slot_id,
                                    operator_id: ctrl_op_id.to_string(),
                                    action: InstructionActionKind::Hold,
                                    form_id: None,
                                    cue: CueConditionKind::Immediate,
                                    cue_value: 0,
                                    hold_kind: Some(HoldKind::CustomDuration),
                                    hold_ms: Some(cut_span),
                                    section: SectionKind::BurstPayoff,
                                    loop_round: 0,
                                });
                                cand_hold.push(sw.clone());
                                candidate_programs.push((cut, cand_hold, min_ratio));
                                if full_span == rel_span {
                                    break;
                                }
                            }
                        }
                    } else {
                        candidate_programs.push((cut, cand_p, min_ratio));
                    }
                }
            } else if report.program[body_len - 1].action == InstructionActionKind::UltimateP2 {
                let prev_anchor = (0..body_len - 1).rev().find(|&i| is_anchor[i]).unwrap_or(0);
                if prev_anchor + 1 < body_len - 1
                    && report.program[..=prev_anchor]
                        .iter()
                        .any(|p| p.action == InstructionActionKind::Ultimate)
                {
                    let p2_orig = &report.program[body_len - 1];
                    for cut in (prev_anchor + 1)..(body_len - 1) {
                        if report.program[prev_anchor + 1..cut]
                            .iter()
                            .any(|p| p.action == InstructionActionKind::Battle)
                        {
                            continue;
                        }
                        let slice = &report.program[cut..(body_len - 1)];
                        let cuts_primary_battle = slice.iter().any(|p| {
                            p.action == InstructionActionKind::Battle && is_primary_slot(p.slot)
                        });
                        let min_ratio = if cuts_primary_battle {
                            0.962
                        } else {
                            ratio_for_slice(slice)
                        };
                        let mut cut_before_p2 = report.program[..cut].to_vec();
                        cut_before_p2.push(p2_orig.clone());
                        if let Some(ref sw) = trailing_switch {
                            cut_before_p2.push(sw.clone());
                        }
                        candidate_programs.push((cut, cut_before_p2, min_ratio));
                        if p2_orig.cue == CueConditionKind::OnReady {
                            let mut cut_fs_p2 = report.program[..cut].to_vec();
                            let mut p2_fs = p2_orig.clone();
                            p2_fs.cue = CueConditionKind::AfterFinalStrike;
                            p2_fs.cue_value = 1;
                            cut_fs_p2.push(p2_fs);
                            if let Some(ref sw) = trailing_switch {
                                cut_fs_p2.push(sw.clone());
                            }
                            candidate_programs.push((cut, cut_fs_p2, min_ratio));
                        } else {
                            let mut cut_ready_p2 = report.program[..cut].to_vec();
                            let mut p2_ready = p2_orig.clone();
                            p2_ready.cue = CueConditionKind::OnReady;
                            p2_ready.cue_value = 0;
                            cut_ready_p2.push(p2_ready);
                            if let Some(ref sw) = trailing_switch {
                                cut_ready_p2.push(sw.clone());
                            }
                            candidate_programs.push((cut, cut_ready_p2, min_ratio));
                        }
                    }
                }
            }

            let mut best_for_cut: Option<(usize, TierSolutionReport)> = None;
            for (cut, trial_prog, min_ratio) in candidate_programs {
                if best_for_cut.as_ref().is_some_and(|(bcut, _)| cut > *bcut) {
                    break;
                }
                let cand = self.replay(trial_prog);
                *sims += 1;
                if accept_trimmed(&report, &cand, min_ratio)
                    && best_for_cut
                        .as_ref()
                        .is_none_or(|(_, bcand)| cand.elapsed_dps > bcand.elapsed_dps)
                {
                    best_for_cut = Some((cut, cand));
                }
            }
            if let Some((_, best_cand)) = best_for_cut {
                report = best_cand;
            } else {
                break;
            }
        }
        report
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
                let broke_easy_loop = (self.tier == TierKey::Easy || self.squad.len() == 1)
                    && report.charge_repeat_count > 1
                    && !report.has_tail_variation
                    && (cand.has_tail_variation || cand.charge_repeat_count <= 1);
                if cand.feasible
                    && !broke_easy_loop
                    && (!base_clean || is_clean_report(&cand))
                    && (!base_ctrl || report_controller_closed(&cand))
                    && (base_stall || !has_high_sp_non_sp_dead_stall(&cand))
                    && (base_cov_warn || !cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                    && wasted_burst_link_count(&self.squad, &cand)
                        <= wasted_burst_link_count(&self.squad, &report)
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
            let protect_periodic_loop = (self.tier == TierKey::Easy || self.squad.len() == 1)
                && report.charge_repeat_count > 1
                && !report.has_tail_variation;
            for (i, p) in report.program.iter().enumerate().rev() {
                if protect_periodic_loop && p.section == SectionKind::ChargeLoop {
                    continue;
                }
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
            if protect_periodic_loop
                && let Some(charge_sec) = report
                    .sections
                    .iter()
                    .find(|s| s.kind == SectionKind::ChargeLoop)
                && charge_sec.round_program_indices.len() >= 2
            {
                let tmpl_len = charge_sec.round_program_indices[0].len();
                if tmpl_len > 2
                    && charge_sec
                        .round_program_indices
                        .iter()
                        .all(|r| r.len() == tmpl_len)
                {
                    for j in (0..tmpl_len).rev() {
                        let first_pidx = charge_sec.round_program_indices[0][j];
                        if report.program.get(first_pidx).is_some_and(|p| {
                            p.action == InstructionActionKind::Ultimate
                                || (!allow_prune_p2
                                    && p.action == InstructionActionKind::UltimateP2)
                        }) {
                            continue;
                        }
                        let mut to_remove: Vec<usize> = charge_sec
                            .round_program_indices
                            .iter()
                            .map(|r| r[j])
                            .collect();
                        to_remove.sort_unstable();
                        let mut trial = report.program.clone();
                        for &idx in to_remove.iter().rev() {
                            if idx < trial.len() {
                                trial.remove(idx);
                            }
                        }
                        trials.push(trial);
                    }
                }
            }
            let Some(next) = self.best_edit(&report, trials.into_iter(), EditMode::Equipped, sims)
            else {
                break;
            };
            report = next;
        }
        report
    }

    fn insert_ready_ultimate_p2(
        &self,
        mut report: TierSolutionReport,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let ctx = self.ctx;
        let scenario = ctx.req.scenario;
        for _ in 0..2 {
            let len = report.program.len();
            let min_pos = if scenario == ScenarioMode::Sustained {
                report
                    .program
                    .partition_point(|p| p.section != SectionKind::BurstPayoff)
                    .min(len.saturating_sub(ENDGAME_STEPS))
            } else {
                len.saturating_sub(ENDGAME_STEPS)
            };
            let last_prim_ult = (scenario == ScenarioMode::Sustained)
                .then(|| {
                    report.program.iter().enumerate().rposition(|(idx, p)| {
                        let is_prim = self
                            .squad
                            .iter()
                            .any(|s| s.slot == p.slot && s.role == ResolvedRole::PrimaryCore);
                        is_prim
                            && (p.action == InstructionActionKind::Ultimate
                                || (p.action == InstructionActionKind::Battle
                                    && report.cues.get(idx).is_some_and(|c| {
                                        c.active_stance_owner_slot == Some(p.slot)
                                    })))
                    })
                })
                .flatten();
            let mut stepper = SimStepper::new(
                &self.squad,
                &ctx.req.target,
                scenario,
                ctx.horizon_ms,
                self.ctrl,
            );
            let mut moves = MoveList::default();
            let mut positions_by_slot: [Vec<(usize, CueConditionKind, u8)>; 4] =
                std::array::from_fn(|_| Vec::new());
            let mut record_ready_p2 = |st: &SimStepper<'_>, pos: usize, moves: &mut MoveList| {
                for (slot_idx, slot_positions) in positions_by_slot
                    .iter_mut()
                    .enumerate()
                    .take(self.squad.len().min(4))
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
                            Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                                if remaining <= 2 =>
                            {
                                Some((pos, CueConditionKind::AfterFinalStrike, remaining.max(1)))
                            }
                            _ => None,
                        };
                        if let Some(spec) = cue_spec
                            && !slot_positions.contains(&spec)
                        {
                            slot_positions.push(spec);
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
            for (slot_idx, slot) in self.squad.iter().enumerate().take(4) {
                let min_p2_pos = if slot.role == ResolvedRole::PureSupport {
                    last_prim_ult.map_or(0, |idx| idx + 1)
                } else {
                    0
                };
                let has_post_prim = positions_by_slot[slot_idx]
                    .iter()
                    .any(|&(pos, ..)| pos >= min_p2_pos);
                for &(pos, cue_kind, cue_val) in positions_by_slot[slot_idx].iter().rev() {
                    if has_post_prim && pos < min_p2_pos {
                        continue;
                    }
                    if !has_post_prim && !must_close_locked_p2 && pos < min_p2_pos {
                        continue;
                    }
                    trials.push(insert_move_with_cue(
                        &report.program,
                        pos,
                        slot,
                        InstructionActionKind::UltimateP2,
                        None,
                        cue_kind,
                        cue_val,
                    ));
                    if must_close_locked_p2
                        && slot.role == ResolvedRole::PrimaryCore
                        && last_prim_ult.is_none_or(|idx| pos > idx)
                    {
                        let with_combo = insert_move_with_cue(
                            &report.program,
                            pos,
                            slot,
                            InstructionActionKind::Combo,
                            None,
                            CueConditionKind::OnReady,
                            0,
                        );
                        trials.push(insert_move_with_cue(
                            &with_combo,
                            pos + 1,
                            slot,
                            InstructionActionKind::UltimateP2,
                            None,
                            cue_kind,
                            cue_val,
                        ));
                        if cue_kind == CueConditionKind::AfterFinalStrike && cue_val >= 1 {
                            let fs_combo = insert_move_with_cue(
                                &report.program,
                                pos,
                                slot,
                                InstructionActionKind::Combo,
                                None,
                                CueConditionKind::AfterFinalStrike,
                                cue_val,
                            );
                            trials.push(insert_move_with_cue(
                                &fs_combo,
                                pos + 1,
                                slot,
                                InstructionActionKind::UltimateP2,
                                None,
                                CueConditionKind::OnReady,
                                0,
                            ));
                        }
                    }
                }
            }
            if must_close_locked_p2 {
                let base_wasted_link = has_wasted_burst_support_link(&self.squad, &report);
                let base_pref = self.preferred_executions(&report.program);
                let base_p2_cnt = report
                    .program
                    .iter()
                    .filter(|p| p.action == InstructionActionKind::UltimateP2)
                    .count();
                let mut best_repair: Option<((bool, f64), TierSolutionReport)> = None;
                let try_repair_prog = |trial: Vec<ProgramInstruction>,
                                       best_repair: &mut Option<(
                    (bool, f64),
                    TierSolutionReport,
                )>,
                                       sims: &mut u32| {
                    let mut cand = self.replay(trial);
                    *sims += 1;
                    if cand.feasible
                        && (!is_clean_report(&cand)
                            || cand.cues.iter().any(|c| c.coverage_warning.is_some()))
                    {
                        cand = self.advance_ultimates(cand, EditMode::Equipped, true, sims);
                        cand = self.align_short_window_ultimates(cand, EditMode::Equipped, sims);
                        cand = self.repair_burst_coverage_warnings(cand, EditMode::Equipped, sims);
                    }
                    let cand_no_err = cand.cues.iter().all(|c| c.blocked_reason.is_none())
                        && !cand
                            .issues
                            .iter()
                            .any(|i| i.severity == crate::combat::api::AuditSeverity::Error);
                    if !cand.feasible
                        || !cand_no_err
                        || !report_controller_closed(&cand)
                        || (!base_wasted_link && has_wasted_burst_support_link(&self.squad, &cand))
                        || !preserves_casts_and_charge(&report, &cand, EditMode::Equipped)
                    {
                        return;
                    }
                    let cand_p2_cnt = cand
                        .program
                        .iter()
                        .filter(|p| p.action == InstructionActionKind::UltimateP2)
                        .count();
                    if cand_p2_cnt <= base_p2_cnt {
                        return;
                    }
                    if let Some(ref pref) = base_pref
                        && self
                            .preferred_executions(&cand.program)
                            .is_none_or(|counts| {
                                !pref
                                    .iter()
                                    .all(|(key, count)| counts.get(key) >= Some(count))
                            })
                    {
                        return;
                    }
                    let rank = (
                        is_clean_report(&cand)
                            && cand.cues.iter().all(|c| c.coverage_warning.is_none()),
                        tier_objective_score(cand.tier, scenario, &cand),
                    );
                    if best_repair.as_ref().is_none_or(|(best_rk, _)| {
                        (rank.0 && !best_rk.0) || (rank.0 == best_rk.0 && rank.1 > best_rk.1)
                    }) {
                        *best_repair = Some((rank, cand));
                    }
                };
                for trial in trials {
                    try_repair_prog(trial, &mut best_repair, sims);
                }
                if best_repair.is_none() {
                    for allow_inflight in [false, true] {
                        if let Some(polished_prog) =
                            polish_program_burst_on_squad(&BurstPolishInput {
                                squad: &self.squad,
                                target: &ctx.req.target,
                                scenario,
                                horizon_ms: ctx.horizon_ms,
                                ctrl_slot: self.ctrl,
                                tier: report.tier,
                                derived_policies: &ctx.req.derived_policies,
                                existing_program: &report.program,
                                allow_inflight_combo_ult: allow_inflight,
                            })
                            && polished_prog != report.program
                        {
                            try_repair_prog(polished_prog, &mut best_repair, sims);
                        }
                    }
                }
                if let Some((_, next)) = best_repair {
                    report = next;
                } else {
                    break;
                }
            } else if let Some(next) =
                self.best_edit(&report, trials.into_iter(), EditMode::Equipped, sims)
                && report_primary_metric(scenario, &next)
                    >= report_primary_metric(scenario, &report)
            {
                report = next;
            } else {
                break;
            }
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

pub(super) fn winner_has_round2_controller_block(
    ctx: &SolveContext<'_>,
    winner: &WinningNative,
    sims: &mut u32,
) -> bool {
    if ctx.req.scenario != ScenarioMode::Sustained
        || !report_has_controller_transition(&winner.report)
    {
        return false;
    }
    let eq = EquippedFinalist::new(
        ctx,
        winner.report.tier,
        winner.hyp_idx,
        winner.ctrl_slot,
        winner.inputs.clone(),
    );
    first_round2_controller_cycle_block(&eq, &winner.report, sims).is_some()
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
    let len = rep.program.len();
    let mut trace = TraceSink::with_program_len(len * 2 + 4);
    let mut stepper = {
        let mut obs = SimObservers::with_trace(&mut trace);
        SimStepper::new_observed(
            &equipped.squad,
            &req.target,
            ScenarioMode::Sustained,
            None,
            equipped.ctrl,
            &mut obs,
        )
    };
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    *sims += 1;
    for (idx, inst) in rep.program.iter().enumerate() {
        let mut obs = SimObservers::with_trace(&mut trace);
        if !stepper.step_instruction_observed(idx, inst, &mut scratch, &mut obs)
            || stepper.any_blocked
        {
            return Some(0);
        }
    }
    let mut prog_cursor = len;
    if rep.tail_span.is_some() {
        let last_press_cb = rep
            .cues
            .iter()
            .rev()
            .find(|c| c.blocked_reason.is_none())
            .map_or(stepper.world.clock.combat_ms, |c| c.press_combat_ms);
        let hold_start_cb = last_press_cb.saturating_add(170);
        if rep.combat_ms >= hold_start_cb.saturating_add(100) {
            let mut rem = rep.combat_ms - hold_start_cb;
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
                let mut obs = SimObservers::with_trace(&mut trace);
                if !stepper.step_instruction_observed(
                    prog_cursor,
                    &hold_inst,
                    &mut scratch,
                    &mut obs,
                ) || stepper.any_blocked
                {
                    return Some(0);
                }
                prog_cursor += 1;
                rem = rem.saturating_sub(u64::from(chunk));
            }
        }
    }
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
        let mut obs = SimObservers::with_trace(&mut trace);
        let ok = stepper.step_instruction_observed(prog_cursor + k, inst, &mut scratch, &mut obs);
        if !ok || stepper.any_blocked {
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
            let part_pt = prog.partition_point(|p| p.section != SectionKind::BurstPayoff);
            for pos in (k + 1)..=(k + 4).min(len.saturating_sub(1)) {
                let mut t = prog.clone();
                t[k].section = t[pos].section;
                t[k].loop_round = t[pos].loop_round;
                t[k..=pos].rotate_left(1);
                trials.push((true, t));
            }
            for j in (part_pt.max(k + 1)..len).rev() {
                if prog[j].action == InstructionActionKind::Combo {
                    let mut t = prog.clone();
                    t.remove(j);
                    if prog[j].slot == prog[k].slot
                        && let Some((ctrl_slot_id, ctrl_op_id)) = equipped
                            .squad
                            .get(usize::from(equipped.ctrl))
                            .map(|m| (m.slot, m.operator_id))
                    {
                        for hms in [2_600u32, 4_200] {
                            let mut th = t.clone();
                            th.push(ProgramInstruction {
                                slot: ctrl_slot_id,
                                operator_id: ctrl_op_id.to_string(),
                                action: InstructionActionKind::Hold,
                                form_id: None,
                                cue: CueConditionKind::Immediate,
                                cue_value: 0,
                                hold_kind: Some(HoldKind::CustomDuration),
                                hold_ms: Some(hms),
                                section: SectionKind::BurstPayoff,
                                loop_round: 0,
                            });
                            trials.push((true, th));
                        }
                    }
                    trials.push((true, t));
                }
            }
        }
        if k <= 4
            && let Some((ctrl_slot_id, ctrl_op_id)) = equipped
                .squad
                .get(usize::from(equipped.ctrl))
                .map(|m| (m.slot, m.operator_id))
        {
            for hms in [1_600u32, 2_800, 4_200, 5_600] {
                let mut t = prog.clone();
                t.push(ProgramInstruction {
                    slot: ctrl_slot_id,
                    operator_id: ctrl_op_id.to_string(),
                    action: InstructionActionKind::Hold,
                    form_id: None,
                    cue: CueConditionKind::Immediate,
                    cue_value: 0,
                    hold_kind: Some(HoldKind::CustomDuration),
                    hold_ms: Some(hms),
                    section: SectionKind::BurstPayoff,
                    loop_round: 0,
                });
                trials.push((true, t));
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
                        .partition_point(|p| p.section != SectionKind::BurstPayoff);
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
            let burst_only_pt = (scenario == ScenarioMode::Sustained
                && report.tier == TierKey::Easy
                && report.charge_repeat_count >= 2
                && !report.has_tail_variation)
                .then(|| {
                    report
                        .program
                        .partition_point(|p| p.section != SectionKind::BurstPayoff)
                });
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
                            * if scenario == ScenarioMode::Sustained
                                && report.tier == TierKey::Easy
                                && slot.role != ResolvedRole::PureSupport
                            {
                                0.96
                            } else {
                                1.0
                            }
                {
                    winner.inputs.clone_from(&next_eq.inputs);
                    equipped = next_eq;
                    accept(winner, &equipped, next_rep);
                    true
                } else {
                    false
                }
            };
            if let Some(burst_pt) = burst_only_pt {
                if !try_insert_range(burst_pt.max(endgame_min_pos), len)
                    && endgame_min_pos < burst_pt
                {
                    try_insert_range(endgame_min_pos, burst_pt - 1);
                }
            } else {
                try_insert_range(endgame_min_pos, len);
            }
        }
    }

    // 2. Ready (or NeedsFinalStrikes <= 2) UltimateP2 follow-up insertion across all scenarios.
    let with_p2 = equipped.insert_ready_ultimate_p2(winner.report.clone(), sims);
    if with_p2.program != winner.report.program {
        accept(winner, &equipped, with_p2);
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
        let ult_adv =
            equipped.advance_ultimates(winner.report.clone(), EditMode::Equipped, true, sims);
        if ult_adv.program != winner.report.program
            && (had_cov_warn || ult_adv.cues.iter().all(|c| c.coverage_warning.is_none()))
            && report_primary_metric(scenario, &ult_adv)
                >= report_primary_metric(scenario, &winner.report) - 1e-6
        {
            accept(winner, &equipped, ult_adv);
        }
        if has_support_ult_after_primary_ult(&equipped.squad, &winner.report.program) {
            let mut probe_rep = winner.report.clone();
            if equipped.try_polish_ally_ults_before_primary(&mut probe_rep, true, sims) {
                winner.inputs.clone_from(&equipped.inputs);
                accept(winner, &equipped, probe_rep);
            }
        }
        if has_support_ult_after_primary_ult(&equipped.squad, &winner.report.program)
            && let Some(probe) = equipped.charge_probe()
        {
            let probe_base = probe.replay(winner.report.program.clone());
            *sims += 1;
            let probe_adv = probe.advance_ultimates(probe_base, EditMode::ChargeProbe, true, sims);
            if probe_adv.program != winner.report.program
                && let Some((re_eq, re_rep)) =
                    equipped.reoptimize(&winner.report, &probe_adv.program, sims)
                && (!is_clean_report(&winner.report) || is_clean_report(&re_rep))
                && (winner
                    .report
                    .cues
                    .iter()
                    .any(|c| c.coverage_warning.is_some())
                    || re_rep.cues.iter().all(|c| c.coverage_warning.is_none()))
                && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::Equipped)
            {
                winner.inputs.clone_from(&re_eq.inputs);
                equipped = re_eq;
                accept(winner, &equipped, re_rep);
            }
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
        && winner
            .report
            .cues
            .iter()
            .any(|c| c.coverage_warning.is_some())
        && let Some(probe) = equipped.charge_probe()
    {
        let probe_base = probe.replay(winner.report.program.clone());
        *sims += 1;
        let probe_pruned = probe.prune(probe_base, false, sims);
        if probe_pruned.program != winner.report.program
            && probe_pruned
                .cues
                .iter()
                .all(|c| c.coverage_warning.is_none())
            && let Some((re_eq, re_rep)) =
                equipped.reoptimize(&winner.report, &probe_pruned.program, sims)
            && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::Equipped)
        {
            winner.inputs.clone_from(&re_eq.inputs);
            equipped = re_eq;
            accept(winner, &equipped, re_rep);
        }
    }
    let prog_after_mid_prune = winner.report.program.clone();
    let p2_deferred =
        equipped.defer_premature_ally_ult_p2(winner.report.clone(), EditMode::Equipped, sims);
    if p2_deferred.program != winner.report.program {
        accept(winner, &equipped, p2_deferred);
    }
    if ctx.req.gear_scope != GearScope::LockedOnly
        && equipped.has_premature_ally_ult_p2(&winner.report)
        && let Some(probe) = equipped.charge_probe()
    {
        let probe_base = probe.replay(winner.report.program.clone());
        *sims += 1;
        let probe_def = probe.defer_premature_ally_ult_p2(probe_base, EditMode::ChargeProbe, sims);
        if probe_def.program != winner.report.program
            && !probe.has_premature_ally_ult_p2(&probe_def)
            && let Some((re_eq, re_rep)) =
                equipped.reoptimize(&winner.report, &probe_def.program, sims)
            && re_rep.feasible
            && (!is_clean_report(&winner.report) || is_clean_report(&re_rep))
            && report_controller_closed(&re_rep)
            && (winner
                .report
                .cues
                .iter()
                .any(|c| c.coverage_warning.is_some())
                || re_rep.cues.iter().all(|c| c.coverage_warning.is_none()))
            && !re_eq.has_premature_ally_ult_p2(&re_rep)
            && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::Equipped)
            && re_rep.elapsed_dps >= winner.report.elapsed_dps * 0.94
        {
            winner.inputs.clone_from(&re_eq.inputs);
            equipped = re_eq;
            accept(winner, &equipped, re_rep);
        }
    }
    if scenario == ScenarioMode::Sustained {
        let trimmed = equipped.trim_trailing_unarmed_burst_filler(
            winner.report.clone(),
            EditMode::Equipped,
            sims,
        );
        if trimmed.program != winner.report.program {
            accept(winner, &equipped, trimmed);
        }
        let has_trailing_unarmed_battle = winner.report.tier != TierKey::Limit
            && ctx.req.gear_scope != GearScope::LockedOnly
            && !equipped.burst_tail_unconditionally_anchored(&winner.report)
            && {
                let first_burst = winner
                    .report
                    .program
                    .partition_point(|p| p.section != SectionKind::BurstPayoff);
                let last_hard = winner
                    .report
                    .cues
                    .iter()
                    .enumerate()
                    .skip(first_burst)
                    .rfind(|(_, c)| {
                        matches!(
                            c.action,
                            InstructionActionKind::Ultimate
                                | InstructionActionKind::Plunge
                                | InstructionActionKind::Hold
                        ) || c.active_stance_owner_slot.is_some()
                            || (c.action == InstructionActionKind::Battle
                                && !(c.form_id.is_empty() || c.form_id == "battle"))
                            || (c.action == InstructionActionKind::Combo
                                && !c.form_id.is_empty()
                                && c.form_id != "combo")
                    })
                    .map(|(idx, _)| idx);
                last_hard.is_some_and(|h| {
                    winner.report.cues[h + 1..].iter().any(|c| {
                        c.action == InstructionActionKind::Battle
                            && (c.form_id.is_empty() || c.form_id == "battle")
                    })
                })
            };
        if has_trailing_unarmed_battle && let Some(probe) = equipped.charge_probe() {
            let probe_base = probe.replay(winner.report.program.clone());
            *sims += 1;
            let probe_trimmed =
                probe.trim_trailing_unarmed_burst_filler(probe_base, EditMode::ChargeProbe, sims);
            if probe_trimmed.program != winner.report.program
                && let Some((re_eq, re_rep)) =
                    equipped.refit_program(&winner.report.program, &probe_trimmed.program, sims)
            {
                let req_slack = winner.report.tier.safety_margin_ms() as u32;
                let base_slack_ok = winner
                    .report
                    .tightest_slack_ms
                    .is_none_or(|ms| ms >= req_slack);
                let re_slack_ok = re_rep.tightest_slack_ms.is_none_or(|ms| ms >= req_slack);
                let base_unclosed_p2 = squad_report_has_unclosed_energy_locked_p2(
                    &equipped.squad,
                    scenario,
                    &winner.report,
                );
                let re_unclosed_p2 =
                    squad_report_has_unclosed_energy_locked_p2(&re_eq.squad, scenario, &re_rep);
                if re_rep.feasible
                    && (base_unclosed_p2 || !re_unclosed_p2)
                    && (!is_clean_report(&winner.report) || is_clean_report(&re_rep))
                    && report_controller_closed(&re_rep)
                    && (has_high_sp_non_sp_dead_stall(&winner.report)
                        || !has_high_sp_non_sp_dead_stall(&re_rep))
                    && (winner
                        .report
                        .cues
                        .iter()
                        .any(|c| c.coverage_warning.is_some())
                        || re_rep.cues.iter().all(|c| c.coverage_warning.is_none()))
                    && (!base_slack_ok || re_slack_ok)
                    && wasted_burst_link_count(&re_eq.squad, &re_rep)
                        <= wasted_burst_link_count(&equipped.squad, &winner.report)
                    && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::Equipped)
                    && re_rep.elapsed_dps
                        >= winner.report.elapsed_dps
                            * if winner.report.tier == TierKey::Easy {
                                0.925
                            } else {
                                0.935
                            }
                {
                    winner.inputs.clone_from(&re_eq.inputs);
                    equipped = re_eq;
                    accept(winner, &equipped, re_rep);
                }
            }
        }
    }
    let mut deferred_dead_free_reopt: Option<(EquippedFinalist, TierSolutionReport)> = None;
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
                let mut re_rep = re_eq.replay(re_prog);
                *sims += 1;
                re_rep = re_eq.align_short_window_ultimates(re_rep, EditMode::ChargeProbe, sims);
                let base_clean = is_clean_report(&winner.report);
                let base_stall = has_high_sp_non_sp_dead_stall(&winner.report);
                let base_wasted = wasted_burst_link_count(&equipped.squad, &winner.report);
                let base_cov_warn = winner
                    .report
                    .cues
                    .iter()
                    .any(|c| c.coverage_warning.is_some());
                let no_err = re_rep.cues.iter().all(|c| c.blocked_reason.is_none())
                    && !re_rep
                        .issues
                        .iter()
                        .any(|i| i.severity == crate::combat::api::AuditSeverity::Error);
                if re_rep.feasible
                    && no_err
                    && report_controller_closed(&re_rep)
                    && !re_eq.has_dead_pool_prep(&re_rep, true)
                    && preserves_casts_and_charge(&winner.report, &re_rep, EditMode::ChargeProbe)
                {
                    if (!base_clean || is_clean_report(&re_rep))
                        && (base_stall || !has_high_sp_non_sp_dead_stall(&re_rep))
                        && (base_cov_warn
                            || !re_rep.cues.iter().any(|c| c.coverage_warning.is_some()))
                        && wasted_burst_link_count(&re_eq.squad, &re_rep) <= base_wasted
                    {
                        winner.inputs.clone_from(&re_eq.inputs);
                        equipped = re_eq;
                        accept(winner, &equipped, re_rep);
                        deferred_dead_free_reopt = None;
                        break;
                    }
                    if (!base_clean || is_clean_report(&re_rep))
                        && deferred_dead_free_reopt.as_ref().is_none_or(|(_, prev)| {
                            report_primary_metric(scenario, &re_rep)
                                > report_primary_metric(scenario, prev)
                        })
                    {
                        deferred_dead_free_reopt = Some((re_eq, re_rep));
                    }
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
                && preserves_casts_and_charge(&winner.report, &cand, EditMode::ChargeProbe)
                && report_primary_metric(scenario, &cand) >= base_metric * 0.98
            {
                accept(winner, &equipped, cand);
                break;
            }
        }
        if equipped.has_dead_pool_prep(&winner.report, true)
            && let Some((ctrl_slot_id, ctrl_op_id)) = equipped
                .squad
                .get(usize::from(winner.ctrl_slot))
                .map(|m| (m.slot, m.operator_id))
        {
            let policy_meta = equipped.collect_policy_meta(&winner.report.program);
            let dead_indices =
                equipped.dead_pool_prep_indices(&winner.report, &pool_keys, &policy_meta, true);
            if !dead_indices.is_empty() {
                let first_dead = *dead_indices.iter().min().unwrap_or(&0);
                let prev_rel = first_dead
                    .checked_sub(1)
                    .and_then(|p| winner.report.cues.get(p))
                    .map_or(0, |c| c.release_combat_ms);
                let dead_span = winner.report.cues.get(first_dead).map_or(1_300, |c| {
                    c.release_combat_ms
                        .saturating_sub(prev_rel)
                        .clamp(400, 4_500) as u32
                });
                for hold_ms in [
                    None,
                    Some(460u32),
                    Some(650),
                    Some(dead_span),
                    Some(dead_span.saturating_add(2_500)),
                    Some(900),
                    Some(1_300),
                    Some(2_200),
                    Some(3_000),
                ] {
                    let replaced: Vec<_> = match hold_ms {
                        None => winner
                            .report
                            .program
                            .iter()
                            .enumerate()
                            .filter(|(idx, _)| !dead_indices.contains(idx))
                            .map(|(_, p)| p.clone())
                            .collect(),
                        Some(hms) => winner
                            .report
                            .program
                            .iter()
                            .enumerate()
                            .map(|(idx, p)| {
                                if dead_indices.contains(&idx) {
                                    ProgramInstruction {
                                        slot: ctrl_slot_id,
                                        operator_id: ctrl_op_id.to_string(),
                                        action: InstructionActionKind::Hold,
                                        form_id: None,
                                        cue: CueConditionKind::Immediate,
                                        cue_value: 0,
                                        hold_kind: Some(HoldKind::CustomDuration),
                                        hold_ms: Some(hms),
                                        section: p.section,
                                        loop_round: p.loop_round,
                                    }
                                } else {
                                    p.clone()
                                }
                            })
                            .collect(),
                    };
                    if replaced.is_empty() {
                        continue;
                    }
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
                        && preserves_casts_and_charge(&winner.report, &cand, EditMode::ChargeProbe)
                    {
                        accept(winner, &equipped, cand);
                        break;
                    }
                }
                if equipped.has_dead_pool_prep(&winner.report, true)
                    && let Some((re_eq, re_rep)) = deferred_dead_free_reopt.take()
                    && (!base_clean || is_clean_report(&re_rep))
                {
                    winner.inputs.clone_from(&re_eq.inputs);
                    equipped = re_eq;
                    accept(winner, &equipped, re_rep);
                }
                if equipped.has_dead_pool_prep(&winner.report, true) {
                    for hold_ms in [None, Some(dead_span), Some(dead_span.saturating_add(2_500))] {
                        let replaced: Vec<_> = match hold_ms {
                            None => winner
                                .report
                                .program
                                .iter()
                                .enumerate()
                                .filter(|(idx, _)| !dead_indices.contains(idx))
                                .map(|(_, p)| p.clone())
                                .collect(),
                            Some(hms) => winner
                                .report
                                .program
                                .iter()
                                .enumerate()
                                .map(|(idx, p)| {
                                    if dead_indices.contains(&idx) {
                                        ProgramInstruction {
                                            slot: ctrl_slot_id,
                                            operator_id: ctrl_op_id.to_string(),
                                            action: InstructionActionKind::Hold,
                                            form_id: None,
                                            cue: CueConditionKind::Immediate,
                                            cue_value: 0,
                                            hold_kind: Some(HoldKind::CustomDuration),
                                            hold_ms: Some(hms),
                                            section: p.section,
                                            loop_round: p.loop_round,
                                        }
                                    } else {
                                        p.clone()
                                    }
                                })
                                .collect(),
                        };
                        if replaced.is_empty() {
                            continue;
                        }
                        let mut cand = equipped.replay(replaced);
                        *sims += 1;
                        cand = equipped.align_short_window_ultimates(
                            cand,
                            EditMode::ChargeProbe,
                            sims,
                        );
                        let has_blocked_or_err =
                            cand.cues.iter().any(|c| c.blocked_reason.is_some())
                                || cand.issues.iter().any(|i| {
                                    i.severity == crate::combat::api::AuditSeverity::Error
                                });
                        if cand.feasible
                            && !has_blocked_or_err
                            && (!base_clean || is_clean_report(&cand))
                            && report_controller_closed(&cand)
                            && !equipped.has_dead_pool_prep(&cand, true)
                            && preserves_casts_and_charge(
                                &winner.report,
                                &cand,
                                EditMode::ChargeProbe,
                            )
                        {
                            accept(winner, &equipped, cand);
                            break;
                        }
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

    if winner.report.program != prog_after_mid_prune {
        let final_eq = EquippedFinalist::new(
            ctx,
            winner.report.tier,
            winner.hyp_idx,
            winner.ctrl_slot,
            winner.inputs.clone(),
        );
        let final_pruned = final_eq.prune(winner.report.clone(), false, sims);
        if final_pruned.program != winner.report.program
            && wasted_burst_link_count(&final_eq.squad, &final_pruned)
                <= wasted_burst_link_count(&final_eq.squad, &winner.report)
            && report_primary_metric(scenario, &final_pruned)
                >= report_primary_metric(scenario, &winner.report) - 1e-6
            && (!was_two_round_clean
                || first_round2_controller_cycle_block(&final_eq, &final_pruned, sims).is_none())
        {
            accept(winner, &final_eq, final_pruned);
        }
    }
    if !was_two_round_clean {
        let mut final_eq = EquippedFinalist::new(
            ctx,
            winner.report.tier,
            winner.hyp_idx,
            winner.ctrl_slot,
            winner.inputs.clone(),
        );
        if let Some(repeatable) = ensure_sustained_two_round_repeatability(
            &mut final_eq,
            &mut winner.inputs,
            &winner.report,
            sims,
        ) {
            accept(winner, &final_eq, repeatable);
        }
    }
    if winner
        .report
        .cues
        .iter()
        .any(|c| c.coverage_warning.is_some())
    {
        let final_eq = EquippedFinalist::new(
            ctx,
            winner.report.tier,
            winner.hyp_idx,
            winner.ctrl_slot,
            winner.inputs.clone(),
        );
        let cov_fixed = final_eq.repair_burst_coverage_warnings(
            winner.report.clone(),
            EditMode::Equipped,
            sims,
        );
        if cov_fixed.program != winner.report.program
            && (!was_two_round_clean
                || first_round2_controller_cycle_block(&final_eq, &cov_fixed, sims).is_none())
        {
            accept(winner, &final_eq, cov_fixed);
        }
    }
    if has_wasted_burst_support_link(&equipped.squad, &winner.report) {
        let final_eq = EquippedFinalist::new(
            ctx,
            winner.report.tier,
            winner.hyp_idx,
            winner.ctrl_slot,
            winner.inputs.clone(),
        );
        let link_fixed =
            final_eq.defer_wasted_link_granters(winner.report.clone(), EditMode::Equipped, sims);
        if link_fixed.program != winner.report.program
            && wasted_burst_link_count(&final_eq.squad, &link_fixed)
                < wasted_burst_link_count(&final_eq.squad, &winner.report)
            && (!was_two_round_clean
                || first_round2_controller_cycle_block(&final_eq, &link_fixed, sims).is_none())
        {
            accept(winner, &final_eq, link_fixed);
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
    let mut burst_repolished = false;
    let polish_tiers: &[TierKey] = if job.tier == TierKey::Limit
        && req.gear_scope == GearScope::LockedOnly
        && req.scenario == ScenarioMode::Sustained
    {
        &[TierKey::Limit, TierKey::Standard]
    } else {
        std::slice::from_ref(&job.tier)
    };
    for &pol_tier in polish_tiers {
        if let Some(polished_prog) = polish_program_burst_on_squad(&BurstPolishInput {
            squad: &equipped.squad,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            ctrl_slot: job.ctrl_slot,
            tier: pol_tier,
            derived_policies: &req.derived_policies,
            existing_program: &report.program,
            allow_inflight_combo_ult: false,
        }) && polished_prog != report.program
            && let Some((polished, candidate)) =
                equipped.reoptimize(&report, &polished_prog, &mut sims)
        {
            equipped = polished;
            report = candidate;
            burst_repolished = true;
        }
    }
    let _ = equipped.try_polish_ally_ults_before_primary(&mut report, false, &mut sims);
    if refine && (!refine_first || burst_repolished) {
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
