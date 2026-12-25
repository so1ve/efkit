use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    ChargeStatusCode, CueConditionKind, DerivedMovePolicyMode, Elem, GearScope,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind,
    SlotLoadoutInput, SlotRoleReport, TargetInput, TierKey, TierSolutionReport,
};
use crate::combat::build::domain::SlotChargeEnvelope;
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{BuffTarget, MoveList, StartView, resolve_instruction_slot};
use crate::combat::plan::beam::{
    BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, BeamSearchInput, BurstPolishInput, MAX_INFLIGHT_PROBE_MS,
    SynthesizedProgram, has_unclosed_energy_locked_p2, polish_program_burst_on_squad,
    primary_core_max_progress, synthesize_beam_programs,
};
use crate::combat::plan::{
    report_primary_metric, slot_can_accelerate_mid_charge, slot_dual_purpose_lead_in_ms,
};
use crate::combat::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, is_clean_report, preference_score, role_reports_for_squad,
    tier_objective_score,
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
    let consumable_seeds = if run_consumable_seeds {
        prep.consumable_seeds.as_slice()
    } else {
        &[]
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
        if let Some(first) = program[..end].iter().enumerate().find_map(|(i, p)| {
            (i >= tail && p.action == InstructionActionKind::Ultimate).then_some(i)
        }) {
            promote_suffix_to_burst(program, end, first);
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

fn has_wasted_burst_support_link(squad: &[SquadSlotStatic], report: &TierSolutionReport) -> bool {
    if !squad.iter().any(|s| s.role != ResolvedRole::PureSupport) {
        return false;
    }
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
            if in_burst && is_pure_support && consumer.action == InstructionActionKind::Ultimate {
                return true;
            }
        }
    }
    false
}

fn insert_ready_move(
    program: &[ProgramInstruction],
    i: usize,
    slot: &SquadSlotStatic,
    action: InstructionActionKind,
    form_id: Option<String>,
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
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: next.map_or(SectionKind::BurstPayoff, |p| p.section),
            loop_round: next.map_or(0, |p| p.loop_round),
        },
    );
    trial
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
                pass: LoadoutPass::Finalist,
            },
            sims,
        );
        let equipped = Self::new(self.ctx, self.tier, self.hyp_idx, self.ctrl, inputs);
        let candidate = equipped.replay(program);
        *sims += 1;
        if candidate.feasible
            && (!is_clean_report(base) || is_clean_report(&candidate))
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
        report = self.defer_wasted_link_granters(report, EditMode::Equipped, sims);
        // A different loadout may fund an earlier cast. Use the envelope only
        // to find the order, then fit real gear once for the entire program.
        if let Some(probe) = self.charge_probe() {
            let base = probe.replay(report.program.clone());
            *sims += 1;
            let advanced = probe.advance_ultimates(base, EditMode::ChargeProbe, sims);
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
            ScenarioMode::Timed => report.program.len().saturating_sub(ENDGAME_STEPS),
            ScenarioMode::HotBurst => 0,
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
                if (j >= endgame || can_accelerate || in_lead_in)
                    && prefix.clone().step_instruction(j, step, &mut scratch)
                {
                    positions.push(j);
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

    fn defer_wasted_link_granters(
        &self,
        mut report: TierSolutionReport,
        mode: EditMode,
        sims: &mut u32,
    ) -> TierSolutionReport {
        for _ in 0..2 {
            let len = report.program.len();
            if report.cues.len() != len {
                break;
            }
            let mut trials = Vec::new();
            for (g, cue) in report.cues.iter().enumerate() {
                if !cue.grants_link || cue.sp_cost > 1e-6 {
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
                let is_pure_support = self
                    .squad
                    .iter()
                    .any(|s| s.slot == consumer.slot && s.role == ResolvedRole::PureSupport);
                let wasted_ult = consumer.action == InstructionActionKind::Ultimate
                    && (is_pure_support || consumer.total_damage <= 1e-6);
                if !wasted_ult {
                    continue;
                }
                for k in u..=(u + 5).min(len - 1) {
                    let mut trial = report.program.clone();
                    trial[g].section = trial[k].section;
                    trial[g].loop_round = trial[k].loop_round;
                    trial[g..=k].rotate_left(1);
                    trials.push(trial);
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

    fn prune(
        &self,
        mut report: TierSolutionReport,
        allow_prune_p2: bool,
        sims: &mut u32,
    ) -> TierSolutionReport {
        let req = self.ctx.req;
        // Revisit earlier decisions after a removal, with a fixed bound for long loops.
        for _ in 0..4 {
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
            let mut policy_meta: Vec<Option<(&'static str, bool)>> =
                Vec::with_capacity(report.program.len());
            for (i, inst) in report.program.iter().enumerate() {
                sim.step_instruction(i, inst, &mut scratch);
                policy_meta.push(sim.last_derived_policy);
            }

            let mut trials = Vec::new();
            for (i, p) in report.program.iter().enumerate().rev() {
                if p.action == InstructionActionKind::Ultimate
                    || (!allow_prune_p2 && p.action == InstructionActionKind::UltimateP2)
                {
                    continue;
                }
                // Removing a 0-SP stance-closing ChainContinuation alone would leave its opener
                // orphaned in BurstPayoff; try removing the paired (opener, closer) together.
                let zero_sp = report.cues.get(i).is_some_and(|c| c.sp_cost <= 1e-6);
                if zero_sp
                    && let Some((key, false)) = policy_meta.get(i).copied().flatten()
                    && let Some(opener) = (0..i).rev().find(|&j| {
                        report.program[j].slot == p.slot
                            && report.program[j].section == p.section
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

    // 1. Endgame Ultimate insertion for non-PrimaryCore allies that haven't cast.
    if !winner.report.charge_by_slot.iter().all(|c| c.ult_casts > 0) {
        for slot_idx in 0..equipped.squad.len() {
            let slot = equipped.squad[slot_idx].clone();
            let report = &winner.report;
            let eligible = slot.role != ResolvedRole::PrimaryCore;
            if !eligible
                || report
                    .program
                    .iter()
                    .any(|p| p.slot == slot.slot && p.action == InstructionActionKind::Ultimate)
            {
                continue;
            }
            let min_pos = if scenario == ScenarioMode::Sustained {
                report
                    .program
                    .partition_point(|p| p.section == SectionKind::ChargeLoop)
                    .max(report.program.len().saturating_sub(14))
            } else {
                report.program.len().saturating_sub(ENDGAME_STEPS)
            };
            let mk_trials = |prog: &[ProgramInstruction]| {
                let len = prog.len();
                (min_pos.min(len)..=len)
                    .rev()
                    .map(|i| {
                        insert_ready_move(prog, i, &slot, InstructionActionKind::Ultimate, None)
                    })
                    .collect::<Vec<_>>()
            };
            let trials = mk_trials(&report.program);
            if let Some(next) = equipped.best_edit(
                report,
                trials.clone().into_iter(),
                EditMode::InsertUlt {
                    charge_probe: false,
                },
                sims,
            ) && report_primary_metric(scenario, &next)
                >= report_primary_metric(scenario, report)
            {
                accept(winner, &equipped, next);
            } else if scenario == ScenarioMode::Sustained
                && let Some(probe) = equipped.charge_probe()
                && let Some(probed) = probe.best_edit(
                    report,
                    trials.into_iter(),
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
            }
        }
    }

    // 2. Ready UltimateP2 follow-up insertion across all scenarios (including Sustained).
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
        let mut positions_by_slot: [Vec<usize>; 4] = std::array::from_fn(|_| Vec::new());
        let mut record_ready_p2 =
            |st: &SimStepper<'_>, pos: usize, moves: &mut MoveList| {
                for (slot_idx, positions) in positions_by_slot
                    .iter_mut()
                    .enumerate()
                    .take(equipped.squad.len().min(4))
                {
                    st.describe_slot_moves(slot_idx, false, moves);
                    if moves.items.iter().any(|mv| {
                        mv.action == InstructionActionKind::UltimateP2 && mv.block.is_none()
                    }) && !positions.contains(&pos)
                    {
                        positions.push(pos);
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
        let must_close_locked_p2 = scenario == ScenarioMode::Sustained
            && has_unclosed_energy_locked_p2(&finished_probe, &mut moves);

        let mut trials = Vec::new();
        for (slot_idx, slot) in equipped.squad.iter().enumerate().take(4) {
            for &pos in positions_by_slot[slot_idx].iter().rev() {
                trials.push(insert_ready_move(
                    &report.program,
                    pos,
                    slot,
                    InstructionActionKind::UltimateP2,
                    None,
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

    // 3. Defer any 0-SP Link-granting follow-up whose Link was eaten by a PureSupport
    //    or 0-damage stance-opening Ultimate, then run a bounded single-step prune pass.
    let link_aligned =
        equipped.defer_wasted_link_granters(winner.report.clone(), EditMode::Equipped, sims);
    if link_aligned.program != winner.report.program
        && report_primary_metric(scenario, &link_aligned)
            >= report_primary_metric(scenario, &winner.report) - 1e-6
    {
        accept(winner, &equipped, link_aligned);
    }

    let pruned = equipped.prune(winner.report.clone(), false, sims);
    if pruned.program != winner.report.program
        && report_primary_metric(scenario, &pruned)
            >= report_primary_metric(scenario, &winner.report) - 1e-6
    {
        accept(winner, &equipped, pruned);
    }

    // 4. Re-fit gear on unlocked loadouts: full reoptimize if the program changed,
    // plus one fast warm-start hill climb so no single-piece upgrade is left behind.
    if ctx.req.gear_scope != GearScope::LockedOnly {
        if winner.report.program != orig_program
            && let Some((reopt_equipped, reopt_rep)) =
                equipped.reoptimize(&winner.report, &winner.report.program, sims)
            && report_primary_metric(scenario, &reopt_rep)
                >= report_primary_metric(scenario, &winner.report) - 1e-6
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
            if pol_rep.feasible
                && (!is_clean_report(&winner.report) || is_clean_report(&pol_rep))
                && pol_obj > winner.obj + 1e-3
                && report_primary_metric(scenario, &pol_rep)
                    >= report_primary_metric(scenario, &winner.report) - 1e-6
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
