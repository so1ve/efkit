use crate::api::{
    CueLinkageKind, CueWaitKind, DerivedMovePolicyMode as Policy, GearScope,
    InstructionActionKind as Action, ProgramInstruction as Inst, ResolvedRole, RoleIntent,
    ScenarioMode, SectionKind as Section, SlotLoadoutInput, SlotRoleReport, TierKey,
    TierSolutionReport,
};
use crate::build::domain::{PreCompiledSquadTemplate, SlotChargeEnvelope, UltimateChargeProfile};
use crate::build::panel::compute_squad_panels;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::SquadSlotStatic;
use crate::operators::MoveList;
use crate::plan::beam::{
    BeamSearchInput, BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
    resegment_unsplit_sustained_charge, squad_opening_setup_priorities, staged_combo_mask,
    sustained_controller_closed, synthesize_beam_programs, tier_policy_map,
};
use crate::report::replay::role_reports_for_squad;
use crate::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    EASY_PRESS_COST, ProgSigKey, WinningNative, counters_attack, explicit_subcore_multiplier,
    is_clean_report, is_periodic_report, preference_score, tier_objective_score,
};
use super::loadout_opt::{
    LoadoutOptOutcome, LoadoutOptRequest, optimize_exact_program, optimize_full_loadout,
    polish_equips, screen_loadout, upgrade_weapons,
};
use super::prefix_tape::{PrefixTape, Step, needs_repeat_check, repeat_block_from};
use crate::report::energy::program_charge_intervals;
use rustc_hash::{FxHashMap, FxHashSet};
use smallvec::SmallVec;

pub(super) struct FastScreenJob {
    pub beam_score: f64,
    pub skey: ProgSigKey,
    pub tier: TierKey,
}

pub(super) struct FastScreenOutcome {
    pub countered: bool,
    pub skey: ProgSigKey,
    pub tier: TierKey,
    pub program: Vec<Inst>,
    pub score: f64,
    pub clean: bool,
    pub repeatable: bool,
    pub used_alt_weapon: bool,
    pub charge_repeat_count: u8,
    pub has_tail_variation: bool,
    pub sims: u32,
}

pub(super) struct DeepFinalistJob<'a> {
    pub tier: TierKey,
    pub hyp_idx: usize,
    pub ctrl_slot: u8,
    pub cand_prog: &'a [Inst],
}

pub(super) struct DeepFinalistOutcome {
    pub winner: WinningNative,
    pub used_alt_weapon: bool,
    pub sims: u32,
}

pub(super) fn eval_pinned_hypothesis(
    ctx: &SolveContext<'_>,
    squad_template: &PreCompiledSquadTemplate,
    incumbent: &[SlotLoadoutInput],
    hyp_idx: usize,
    ctrl: u8,
) -> (TierSolutionReport, u32) {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[hyp_idx];
    let pinned_prog = req.pinned_program.as_deref().unwrap();
    let mut sims = 0u32;
    let (opt_inputs, exact_prog, _) = optimize_exact_program(
        &LoadoutOptRequest {
            incumbent_loadout: &ctx.req.squad,
            squad_template,
            hyp,
            gear_scope: req.gear_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: ctrl,
            raw_program: pinned_prog,
            charge_cushion: 0.0,
        },
        &mut sims,
    );
    let opt_panels = compute_squad_panels(&opt_inputs);
    let (roles, opt_role_reports, _) =
        crate::build::roles::resolve_squad_roles(&opt_inputs, &opt_panels);
    let plain_roles: Vec<ResolvedRole> = roles.into_iter().map(|(r, _)| r).collect();
    let opt_squad =
        crate::engine::world::compile_squad_static(&opt_inputs, &opt_panels, &plain_roles);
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

fn seed_envelopes(ctx: &SolveContext<'_>, hyp_idx: usize) -> [SlotChargeEnvelope; 4] {
    let prep = &ctx.prepared_hyps[hyp_idx];
    let mut envelopes = prep.envelopes;
    for (i, slot) in prep.seed_squad.iter().enumerate() {
        let universe = ctx.hypotheses[hyp_idx].universes[slot.slot as usize]
            .as_ref()
            .unwrap();
        envelopes[i].max_eff -= universe.charge_envelope.max_eff - universe.seed_weapon_max_eff;
    }
    envelopes
}

pub(super) fn beam_envelopes(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    synth_tier: TierKey,
) -> [SlotChargeEnvelope; 4] {
    let prep = &ctx.prepared_hyps[hyp_idx];
    // Keep team loops comparable across gear scopes. A solo carry has no
    // allies to fund an Ultimate, so its free beam needs the full weapon range.
    if ctx.req.gear_scope == GearScope::WeaponsAndEquips
        && (synth_tier == TierKey::Easy || prep.seed_squad.len() > 1)
    {
        seed_envelopes(ctx, hyp_idx)
    } else {
        prep.envelopes
    }
}

pub(super) fn eval_beam_spec(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    ctrl_slot: u8,
    synth_tier: TierKey,
) -> Vec<SynthesizedProgram> {
    let prep = &ctx.prepared_hyps[hyp_idx];
    let envelopes = beam_envelopes(ctx, hyp_idx, synth_tier);
    let input = BeamSearchInput {
        squad: &prep.seed_squad,
        target: &ctx.req.target,
        scenario: ctx.req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot,
        tier: synth_tier,
        envelopes: &envelopes,
        derived_policies: &ctx.req.derived_policies,
    };
    let mut base = synthesize_beam_programs(&input);
    if synth_tier == TierKey::Limit
        && ctx.req.scenario == ScenarioMode::Sustained
        && let Some(squad) = prep.tactical_seed.as_deref()
        && base.first().is_some_and(|best| {
            best.peak_requirements
                .iter()
                .zip(prep.envelopes)
                .any(|(req, env)| *req > env.free_0chg_eff + 1e-4)
                || tactical_advances_round(&input, squad, &best.program)
        })
    {
        base.extend(synthesize_beam_programs(&BeamSearchInput {
            squad,
            ..input
        }));
    }
    base
}

fn tactical_advances_round(
    input: &BeamSearchInput<'_>,
    assisted: &[SquadSlotStatic],
    program: &[Inst],
) -> bool {
    let ready_rounds = |squad: &[SquadSlotStatic]| {
        let mut ready = [u8::MAX; 4];
        let mut moves = MoveList::default();
        let mut probe = SimStepper::new(
            squad,
            input.target,
            input.scenario,
            input.horizon_ms,
            input.ctrl_slot,
        );
        probe.world.virtual_max_charge_eff = Some(input.envelopes.map(|env| env.max_eff));
        for (i, step) in program.iter().enumerate() {
            if step.section == Section::BurstPayoff || !probe.step_instruction(i, step, &mut moves)
            {
                break;
            }
            probe.flush_now();
            for (idx, slot) in squad.iter().enumerate() {
                if slot.role != ResolvedRole::PureSupport
                    && probe.world.effective_energy_milli(idx)
                        >= probe.world.active_slots()[idx].ult_cost_milli
                {
                    ready[idx] = ready[idx].min(step.loop_round);
                }
            }
        }
        ready
    };
    let base = ready_rounds(input.squad);
    let boosted = ready_rounds(assisted);
    let final_round = program
        .iter()
        .map(|step| step.loop_round)
        .max()
        .unwrap_or(0);
    (0..assisted.len()).any(|i| boosted[i] < base[i].min(final_round))
}

pub(super) fn eval_fast_screen(ctx: &SolveContext<'_>, job: &FastScreenJob) -> FastScreenOutcome {
    let hyp_idx = job.skey.hyp_idx as usize;
    let hyp = &ctx.hypotheses[hyp_idx];
    let cushion = job.tier.charge_cushion();
    let mut sims = 0u32;
    let ((inputs, program, score), used_alt_weapon) = screen_loadout(
        &LoadoutOptRequest {
            incumbent_loadout: &ctx.req.squad,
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
        },
        &mut sims,
    );
    let equipped = EquippedFinalist::new(ctx, job.tier, hyp_idx, job.skey.ctrl_slot, inputs);
    let rep = equipped.audit(program.clone());
    let clean = is_clean_report(&rep) && rep.cues.iter().all(|c| c.coverage_warning.is_none());
    let repeatable = if needs_repeat_check(ctx.req.scenario, &rep) {
        let start = SimStepper::new(
            &equipped.squad,
            &ctx.req.target,
            ctx.req.scenario,
            ctx.horizon_ms,
            job.skey.ctrl_slot,
        );
        repeat_block_from(&start, 0, &rep, ctx.req.auto_consumables, &mut sims).is_none()
    } else {
        true
    };
    FastScreenOutcome {
        countered: super::finalize::counters_attack(&rep),
        skey: job.skey.clone(),
        tier: job.tier,
        program,
        score,
        clean,
        repeatable,
        used_alt_weapon,
        charge_repeat_count: rep.charge_repeat_count,
        has_tail_variation: rep.has_tail_variation,
        sims: sims + 1,
    }
}

pub(super) struct EquippedFinalist<'a> {
    pub(super) ctx: &'a SolveContext<'a>,
    pub(super) tier: TierKey,
    hyp_idx: usize,
    ctrl: u8,
    inputs: Vec<SlotLoadoutInput>,
    pub(super) squad: Vec<SquadSlotStatic>,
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

    fn audit(&self, program: Vec<Inst>) -> TierSolutionReport {
        let req = self.ctx.req;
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

    fn apply_loadout_pass(
        &self,
        program: &[Inst],
        run: impl FnOnce(&LoadoutOptRequest<'_>, &mut u32) -> LoadoutOptOutcome,
        sims: &mut u32,
    ) -> Option<Self> {
        let req = self.ctx.req;
        let mut warm = self.ctx.hypotheses[self.hyp_idx].clone();
        warm.seed_inputs.clone_from(&self.inputs);
        let opt_req = LoadoutOptRequest {
            incumbent_loadout: &req.squad,
            squad_template: &self.ctx.squad_template,
            hyp: &warm,
            gear_scope: req.gear_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: self.ctx.horizon_ms,
            controller_slot: self.ctrl,
            raw_program: program,
            charge_cushion: self.tier.charge_cushion(),
        };
        let (inputs, actual, _) = run(&opt_req, sims);
        if actual != program
            || inputs.iter().zip(&self.inputs).all(|(a, b)| {
                a.weapon_id == b.weapon_id
                    && a.equip_ids == b.equip_ids
                    && a.tactical_item_id == b.tactical_item_id
                    && a.prebattle_potion_id == b.prebattle_potion_id
            })
        {
            return None;
        }
        Some(Self::new(
            self.ctx,
            self.tier,
            self.hyp_idx,
            self.ctrl,
            inputs,
        ))
    }

    fn winner(&self, outcome: Outcome) -> WinningNative {
        let report = outcome.report;
        WinningNative {
            preferred_count: outcome.preferred,
            obj: if self.ctx.req.scenario == ScenarioMode::Sustained {
                tier_objective_score(
                    self.tier,
                    self.ctx.req.scenario,
                    &report,
                    self.ctx.req.gear_scope != GearScope::LockedOnly,
                )
            } else {
                outcome.weight
            },
            valid: outcome.valid,
            report,
            hyp_idx: self.hyp_idx,
            ctrl_slot: self.ctrl,
            inputs: self.inputs.clone(),
        }
    }
}

// The section boundary belongs to the rotation. All edits preserve the charge
// round of their destination, except for an Ultimate starting the payoff.
pub(super) fn segment(
    program: &mut [Inst],
    squad: &[SquadSlotStatic],
    ult_profiles: &[UltimateChargeProfile; 4],
    scenario: ScenarioMode,
) {
    let end = program.partition_point(|p| p.section != Section::BurstPayoff);
    let burst = match scenario {
        ScenarioMode::HotBurst => 0,
        ScenarioMode::Timed => program[..end]
            .iter()
            .rposition(Inst::is_base_ult)
            .unwrap_or(end),
        ScenarioMode::Sustained => program[..end]
            .iter()
            .position(|p| {
                p.is_base_ult()
                    && squad.iter().enumerate().any(|(i, s)| {
                        s.slot == p.slot && !ult_profiles[i].can_accelerate_mid_charge()
                    })
            })
            .unwrap_or(end),
    };
    for inst in &mut program[burst..] {
        inst.section = Section::BurstPayoff;
        inst.loop_round = 0;
    }
    if scenario == ScenarioMode::Sustained {
        resegment_unsplit_sustained_charge(&mut program[..burst], squad);
    }
}

pub(super) fn rank(win: &WinningNative) -> (bool, bool, bool, f64) {
    (
        win.report.feasible,
        is_clean_report(&win.report),
        win.valid,
        preference_score(win.obj, win.preferred_count),
    )
}

pub(super) fn retier(
    ctx: &SolveContext<'_>,
    source: &WinningNative,
    tier: TierKey,
    sims: &mut u32,
) -> Option<WinningNative> {
    let eq = EquippedFinalist::new(
        ctx,
        tier,
        source.hyp_idx,
        source.ctrl_slot,
        source.inputs.clone(),
    );
    let mut candidate = eq.winner(evaluate(&eq, source.report.program.clone(), sims));
    if !candidate.valid
        && tier == TierKey::Standard
        && source.report.tier == TierKey::Limit
        && ctx.req.scenario == ScenarioMode::Sustained
    {
        candidate = eq.winner(optimize_rotation(
            &eq,
            source.report.program.clone(),
            None,
            sims,
        ));
    }
    (candidate.valid && is_clean_report(&candidate.report)).then_some(candidate)
}

fn try_reoptimize_winner<'a>(
    eq: &EquippedFinalist<'a>,
    winner: &mut WinningNative,
    proposal: Option<Vec<Inst>>,
    require_non_decreasing_sustained_dps: bool,
    sims: &mut u32,
    used_alt_weapon: &mut bool,
) -> Option<EquippedFinalist<'a>> {
    let target_prog = proposal.as_deref().unwrap_or(&winner.report.program);
    let mut borrowed = false;
    let next = eq.apply_loadout_pass(
        target_prog,
        |req, sims| {
            let (out, b) = optimize_full_loadout(req, true, sims);
            borrowed |= b;
            out
        },
        sims,
    );
    *used_alt_weapon |= borrowed;
    let next = next?;
    let candidate = next.winner(evaluate(
        &next,
        proposal.unwrap_or_else(|| winner.report.program.clone()),
        sims,
    ));
    let dps_ok = !require_non_decreasing_sustained_dps
        || eq.ctx.req.scenario != ScenarioMode::Sustained
        || candidate.report.elapsed_dps >= winner.report.elapsed_dps;
    if rank(&candidate) > rank(winner) && dps_ok {
        *winner = candidate;
        Some(next)
    } else {
        None
    }
}

pub(super) fn eval_deep_finalist(
    ctx: &SolveContext<'_>,
    job: &DeepFinalistJob<'_>,
) -> DeepFinalistOutcome {
    let req = ctx.req;
    let mut sims = 0;
    let ((inputs, mut program, _), mut used_alt_weapon) = optimize_full_loadout(
        &LoadoutOptRequest {
            incumbent_loadout: &req.squad,
            squad_template: &ctx.squad_template,
            hyp: &ctx.hypotheses[job.hyp_idx],
            gear_scope: req.gear_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: job.ctrl_slot,
            raw_program: job.cand_prog,
            charge_cushion: job.tier.charge_cushion(),
        },
        false,
        &mut sims,
    );
    let eq = EquippedFinalist::new(ctx, job.tier, job.hyp_idx, job.ctrl_slot, inputs);
    let ult_profiles = ctx.squad_template.ult_profiles_for(&eq.squad, eq.ctrl);
    segment(&mut program, &eq.squad, &ult_profiles, req.scenario);
    // Stage two can afford an equipped burst beam once per finalist. Its result
    // competes with the screened route before the incremental neighborhood search.
    let alternative = polish_program_burst_on_squad(&BurstPolishInput {
        squad: &eq.squad,
        target: &req.target,
        scenario: req.scenario,
        horizon_ms: ctx.horizon_ms,
        ctrl_slot: eq.ctrl,
        tier: eq.tier,
        derived_policies: &req.derived_policies,
        existing_program: &program,
        allow_inflight_combo_ult: job.tier == TierKey::Standard,
    });
    let mut result = optimize_rotation(&eq, program, alternative, &mut sims);
    let refit = result.refit;
    let proposal = result.proposal.take();
    let mut winner = eq.winner(result);
    if (refit || proposal.is_some())
        && (req.gear_scope != GearScope::LockedOnly || req.auto_consumables)
    {
        try_reoptimize_winner(
            &eq,
            &mut winner,
            proposal,
            false,
            &mut sims,
            &mut used_alt_weapon,
        );
    }
    DeepFinalistOutcome {
        winner,
        used_alt_weapon,
        sims,
    }
}

pub(super) struct FinishLoadoutOutcome {
    pub used_alt_weapon: bool,
    pub pre_weapon: Option<WinningNative>,
}

/// Exact piece swaps and weapon rechecks are only needed on the selected rotation.
pub(super) fn finish_loadout(
    ctx: &SolveContext<'_>,
    winner: &mut WinningNative,
    sims: &mut u32,
) -> FinishLoadoutOutcome {
    let req = ctx.req;
    let mut used_alt_weapon = false;

    let mut eq = EquippedFinalist::new(
        ctx,
        winner.report.tier,
        winner.hyp_idx,
        winner.ctrl_slot,
        winner.inputs.clone(),
    );
    let preserve_easy_periodic =
        winner.report.tier == TierKey::Easy && winner.valid && is_periodic_report(&winner.report);
    let mut result = optimize_rotation(&eq, winner.report.program.clone(), None, sims);
    let refit = result.refit;
    let proposal = result.proposal.take();
    let rotation = eq.winner(result);
    let changed = rank(&rotation) > rank(winner)
        && (!preserve_easy_periodic || is_periodic_report(&rotation.report));
    if changed {
        *winner = rotation;
    }
    if req.gear_scope == GearScope::LockedOnly && !req.auto_consumables {
        return FinishLoadoutOutcome {
            used_alt_weapon: false,
            pre_weapon: None,
        };
    }
    if (changed && refit || proposal.is_some())
        && let Some(next) =
            try_reoptimize_winner(&eq, winner, proposal, true, sims, &mut used_alt_weapon)
    {
        eq = next;
    }
    if req.gear_scope == GearScope::LockedOnly {
        return FinishLoadoutOutcome {
            used_alt_weapon,
            pre_weapon: None,
        };
    }
    let apply_pass =
        |eq: &mut EquippedFinalist<'_>,
         winner: &mut WinningNative,
         sims: &mut u32,
         pass_fn: fn(&LoadoutOptRequest<'_>, &mut u32) -> LoadoutOptOutcome| {
            let Some(next) = eq.apply_loadout_pass(&winner.report.program, pass_fn, sims) else {
                return false;
            };
            let candidate = next.winner(evaluate(&next, winner.report.program.clone(), sims));
            // This is the same rotation. Keep its playability and preferences,
            // then compare the actual damage of the two equipped replays.
            if candidate.valid
                && candidate.preferred_count >= winner.preferred_count
                && candidate
                    .report
                    .cues
                    .iter()
                    .all(|c| c.coverage_warning.is_none())
                && req.scenario.report_primary_metric(&candidate.report)
                    >= req.scenario.report_primary_metric(&winner.report)
            {
                *winner = candidate;
                *eq = next;
                true
            } else {
                false
            }
        };
    apply_pass(&mut eq, winner, sims, polish_equips);
    let pre_weapon = if req.gear_scope == GearScope::WeaponsAndEquips {
        let before_weapons = winner.clone();
        let upgraded = apply_pass(&mut eq, winner, sims, |r, s| upgrade_weapons(r, false, s))
            | apply_pass(&mut eq, winner, sims, |r, s| upgrade_weapons(r, true, s));
        upgraded.then_some(before_weapons)
    } else {
        None
    };
    FinishLoadoutOutcome {
        used_alt_weapon,
        pre_weapon,
    }
}

struct Outcome {
    report: TierSolutionReport,
    preferred: usize,
    valid: bool,
    refit: bool,
    proposal: Option<Vec<Inst>>,
    weight: f64,
}

#[derive(Clone, Copy, Default)]
struct Profile {
    required: [f64; 4],
    share: [f64; 4],
}

impl Profile {
    fn shifted(self, previous: Self) -> bool {
        (0..4).any(|i| {
            (self.required[i] - previous.required[i]).abs() > 0.02 * previous.required[i]
                || (self.share[i] - previous.share[i]).abs() > 0.02
        })
    }
}

pub(super) struct Trial {
    pub(super) cut: usize,
    program: Vec<Inst>,
    pub(super) score: f64,
    profile: Profile,
    preferred: usize,
    closed: bool,
}

pub(super) struct Selection {
    pub(super) report: TierSolutionReport,
    pub(super) score: f64,
    profile: Profile,
    preferred: usize,
    pub(super) valid: bool,
    pub(super) blocked: Option<usize>,
}

#[derive(Clone, Copy)]
struct SearchConfig {
    refine: bool,
    step_budget: usize,
}

impl SearchConfig {
    fn eval_only() -> Self {
        Self {
            refine: false,
            step_budget: 0,
        }
    }

    fn optimize(eq: &EquippedFinalist<'_>, len: usize, refine: bool) -> Self {
        Self {
            refine,
            step_budget: step_budget(eq, len, refine),
        }
    }
}

pub(super) struct Search<'a> {
    pub(super) eq: &'a EquippedFinalist<'a>,
    pub(super) tape: PrefixTape<'a>,
    pub(super) policies: FxHashMap<&'a str, Policy>,
    pub(super) staged: u8,
    combo_focus: bool,
    pub(super) setup: [Option<u8>; 4],
    settlements: FxHashSet<&'static str>,
    scratch: Option<SimStepper<'a>>,
    pub(super) moves: MoveList,
    pub(super) steps_left: usize,
    sims: u32,
    proposal: Option<Trial>,
    charge_ceiling: Option<[f64; 4]>,
    pub(super) ult_profiles: [UltimateChargeProfile; 4],
    pub(super) focus: usize,
    pub(super) refine: bool,
    pub(super) visited: FxHashSet<u64>,
}

impl<'a> Search<'a> {
    fn new(eq: &'a EquippedFinalist<'a>, program: Vec<Inst>, config: SearchConfig) -> Self {
        let req = eq.ctx.req;
        let ult_profiles = eq.ctx.squad_template.ult_profiles_for(&eq.squad, eq.ctrl);
        Self {
            eq,
            // Reward repeatable combo chains when they drive the charge loop.
            // A locked energy window instead needs its basic attack sequence.
            combo_focus: eq
                .squad
                .iter()
                .enumerate()
                .filter(|&(i, s)| {
                    s.role == ResolvedRole::PrimaryCore && ult_profiles[i].self_energy_lock_ms == 0
                })
                .any(|(_, s)| {
                    let casts = program
                        .iter()
                        .take_while(|p| p.section != Section::BurstPayoff)
                        .filter(|p| p.slot == s.slot);
                    let triggers = casts.clone().filter(|p| p.action == Action::Combo).count();
                    triggers > 0 && triggers >= casts.filter(|p| p.action == Action::Battle).count()
                }),
            tape: PrefixTape::build(
                &eq.squad,
                &req.target,
                req.scenario,
                eq.ctx.horizon_ms,
                eq.ctrl,
                program,
            ),
            policies: tier_policy_map(&eq.squad, &req.derived_policies, eq.tier),
            staged: staged_combo_mask(&eq.squad),
            settlements: crate::plan::beam::pool_settlement_policy_keys(&eq.squad, &[]),
            setup: squad_opening_setup_priorities(&eq.squad),
            scratch: None,
            moves: MoveList::default(),
            steps_left: config.step_budget,
            sims: 1,
            proposal: None,
            ult_profiles,
            charge_ceiling: (req.scenario == ScenarioMode::Timed
                || (req.scenario == ScenarioMode::Sustained
                    && !req.auto_consumables
                    && eq.tier == TierKey::Standard
                    && req.gear_scope != GearScope::LockedOnly))
                .then(|| seed_envelopes(eq.ctx, eq.hyp_idx).map(|e| e.max_eff)),
            focus: 0,
            refine: config.refine,
            visited: FxHashSet::default(),
        }
    }

    // A policy applies to the resolved form, which can change after an edit
    // even on an instruction whose wire address stayed the same.
    fn policy_score(&self, program: &[Inst], steps: &[Step]) -> Option<usize> {
        if self.policies.is_empty() {
            return Some(0);
        }
        let mut preferred = SmallVec::<[&str; 4]>::new();
        let mut started = SmallVec::<[(u8, &str); 8]>::new();
        for (inst, step) in program.iter().zip(steps) {
            let Some((key, start)) = step.policy else {
                continue;
            };
            match self.policies.get(key) {
                Some(Policy::Forbid)
                    if self.eq.ctx.req.scenario == ScenarioMode::Sustained
                        || self
                            .eq
                            .ctx
                            .req
                            .derived_policies
                            .iter()
                            .any(|p| p.key == key) =>
                {
                    return None;
                }
                Some(Policy::OncePerRound) if start => {
                    let pair = (inst.loop_round, key);
                    if started.contains(&pair) {
                        return None;
                    }
                    started.push(pair);
                }
                Some(Policy::Prefer) if !preferred.contains(&key) => preferred.push(key),
                _ => {}
            }
        }
        Some(preferred.len())
    }

    // A late combo must come from a payoff, not a prompt left over from
    // charging. Derived attacks can finish a chain but cannot justify an
    // unrelated base Battle between that chain and the last Ultimate.
    fn has_charge_tail(&self, program: &[Inst], steps: &[Step]) -> bool {
        let anchor = |i: usize| {
            let inst = &program[i];
            let step = steps[i];
            inst.section == Section::BurstPayoff
                && (matches!(inst.action, Action::Ultimate | Action::Plunge)
                    || inst.action == Action::Battle && step.empowered
                    || step.policy.is_some_and(|(key, start)| {
                        !start && self.settlements.contains(key)
                            || self.policies.get(key) == Some(&Policy::Prefer)
                    }))
        };
        for (i, inst) in program.iter().enumerate().rev() {
            if inst.section != Section::BurstPayoff || anchor(i) {
                break;
            }
            if inst.form_id.is_some() {
                continue;
            }
            match inst.action {
                Action::Battle => return true,
                Action::Combo
                    if !steps[i].empowered
                        && !steps[i].combo_source.is_some_and(|j| {
                            anchor(j)
                                || program[j].section == Section::BurstPayoff
                                    && program[j].form_id.is_some()
                        }) =>
                {
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    pub(super) fn score(
        &mut self,
        cut: usize,
        program: &[Inst],
        incumbent: Option<&Selection>,
    ) -> Option<Trial> {
        let initial = incumbent.is_none();
        let suffix = &program[cut..];
        let cost = suffix.len() + 1;
        if !initial && cost > self.steps_left {
            return None;
        }
        self.steps_left = self.steps_left.saturating_sub(cost);
        self.sims += 1;
        let explore = !initial && self.charge_ceiling.is_some();
        let steps = if explore {
            self.tape.evaluate(
                cut,
                suffix,
                &mut self.scratch,
                &mut self.moves,
                self.charge_ceiling,
            )
        } else {
            self.tape
                .eval_from(cut, suffix, &mut self.scratch, &mut self.moves)
        };
        let mut needs_gear = false;
        let sim = self.scratch.as_ref().unwrap();
        let world = &sim.world;
        let scenario = sim.scenario();
        let sustained = scenario == ScenarioMode::Sustained;
        let allowed = self.policy_score(program, &steps);
        let mut feasible = allowed.is_some()
            && !sim.any_blocked
            && !world.combo_precedence.has_conflict()
            && steps.iter().all(|s| s.executed)
            && (!sustained || sustained_controller_closed(world));
        if !initial && !feasible {
            return None;
        }
        let mut profile = Profile::default();
        let mut closed = !sustained || !self.has_charge_tail(program, &steps);
        let mut unpaired = 0;
        for (i, step) in steps.iter().enumerate() {
            if let Some((key, true)) = step.policy
                && self.settlements.contains(key)
                && steps[i + 1..]
                    .iter()
                    .filter_map(|s| s.policy)
                    .find(|p| p.0 == key)
                    != Some((key, false))
            {
                unpaired += 1;
            }
        }
        let mut weight = 1.0;
        let primary = |slot| {
            sim.squad()
                .iter()
                .any(|s| s.slot == slot && s.role == ResolvedRole::PrimaryCore)
        };
        let carry = program
            .iter()
            .rposition(|p| p.is_base_ult() && primary(p.slot));
        let charges = program_charge_intervals(
            sim.squad(),
            world,
            program,
            scenario,
            self.eq.tier.charge_cushion(),
            true,
        );
        let mut explicit_sub_ults = 0usize;
        for (i, (slot, sw, charge)) in charges.enumerate() {
            if scenario == ScenarioMode::Timed {
                if charge.status == crate::api::ChargeStatusCode::Tight {
                    weight *= 0.82;
                }
                weight /= 1.0 + 0.09 * (charge.required_eff - 1.0).max(0.0);
            }
            needs_gear |= charge.status.is_shortfall();
            feasible &= !charge.status.is_shortfall() || explore;
            let stats = &sw.stats;
            profile.required[i] = world.slot_peak_required_eff(i);
            profile.share[i] = (stats.direct_damage + stats.reaction_damage + stats.true_damage)
                / world.total_damage.max(1.0);
            if sustained
                && self.combo_focus
                && slot.role == ResolvedRole::PrimaryCore
                && self.eq.ctx.req.gear_scope != GearScope::LockedOnly
            {
                weight *= 1.09_f64.powi(stats.combo_casts as i32)
                    / (1.0 + 0.01 * f64::from(stats.attack_chains));
            }
            if slot.role == ResolvedRole::PrimaryCore && stats.ult_casts == 0 {
                if sustained {
                    feasible = false;
                }
                weight *= 0.65;
            }
            if stats.ult_casts == 0 {
                weight *= if sustained { 0.995 } else { 0.80 };
            } else if self.eq.ctx.req.squad[slot.slot as usize].role_intent == RoleIntent::SubCore {
                explicit_sub_ults += 1;
            }
            if self.staged & (1 << i) != 0 {
                let mut open = false;
                for inst in program
                    .iter()
                    .filter(|p| p.slot == slot.slot && p.action == Action::Combo)
                {
                    if inst.form_id.is_none() && open {
                        closed = false;
                    }
                    open = inst.form_id.is_none();
                }
                closed &= !open;
            }
            if stats.ult_casts > 0
                && self.eq.tier == TierKey::Easy
                && sustained
                && self.ult_profiles[i].plunge_field
                && !program.iter().any(|p| p.action == Action::Plunge)
            {
                weight *= 0.87;
            }
            if stats.ult_casts > 0 {
                let last = program
                    .iter()
                    .rposition(|p| p.slot == slot.slot && p.action == Action::Ultimate)?;
                if sustained && self.ult_profiles[i].requires_sustained_followup_closure() {
                    closed &= program[last].is_derived_ult();
                    if Some(last) < carry {
                        weight *= 0.83;
                    }
                }
                if self.ult_profiles[i].short_burst_window_ms.is_some()
                    && program[last].is_base_ult()
                {
                    if carry.is_some_and(|c| c < last) && !sustained {
                        weight *= 0.70;
                    }
                    if scenario == ScenarioMode::Timed
                        && slot.role == ResolvedRole::PureSupport
                        && carry.is_some_and(|c| c > last)
                    {
                        weight *= 0.95_f64.powi(
                            program[last..carry.unwrap()]
                                .iter()
                                .filter(|p| p.action == Action::Battle)
                                .count() as i32,
                        );
                    }
                    if scenario == ScenarioMode::HotBurst {
                        for (j, p) in program.iter().enumerate() {
                            if p.slot == slot.slot || !p.is_base_ult() {
                                continue;
                            }
                            if j < last
                                || program[last..j].iter().any(|step| {
                                    step.action == Action::Combo && step.form_id.is_some()
                                })
                            {
                                weight *= 0.88;
                            }
                        }
                    }
                }
            }
        }
        weight *= explicit_subcore_multiplier(self.eq.tier, explicit_sub_ults);
        if sustained
            && self.eq.ctx.req.gear_scope != GearScope::LockedOnly
            && world
                .active_slots()
                .iter()
                .filter(|s| s.stats.ult_casts == 0)
                .count()
                >= 2
        {
            weight *= 0.70;
        }
        if !feasible && !initial {
            return None;
        }
        let preferred = allowed.unwrap_or(0);
        weight *= 0.88_f64.powi(unpaired);
        if !closed {
            weight *= 0.55;
        }
        if !feasible {
            weight *= 0.1;
        }
        let metric = scenario.primary_metric(world.total_damage, world.clock.elapsed_ms);
        let cost = match self.eq.tier {
            TierKey::Easy if sustained => EASY_PRESS_COST,
            TierKey::Easy => 0.00045,
            TierKey::Standard => 0.00015,
            TierKey::Limit => 0.0,
        };
        let score = preference_score(metric * weight, preferred)
            / (1.0 + cost * f64::from(sim.button_press_count));
        let closed = closed && unpaired == 0 && feasible;
        // Most neighbors lose on the simulation alone. Only copy the full
        // instruction vector for the shortlist or a loadout proposal.
        if let Some(best) = incumbent
            && best.valid
            && !(explore && needs_gear)
            && (!closed
                || score <= best.score + 1e-6
                    && !(score == best.score && program.len() < best.report.program.len()))
        {
            return None;
        }
        let trial = Trial {
            cut,
            program: program.to_vec(),
            score,
            profile,
            preferred,
            closed,
        };
        if explore && needs_gear {
            if trial.closed && self.proposal.as_ref().is_none_or(|p| p.score < trial.score) {
                self.proposal = Some(trial);
            }
            return None;
        }
        Some(trial)
    }

    // Coverage, precise timing and damage attribution need event data. Project
    // only shortlisted contenders, never the whole neighborhood.
    pub(super) fn select(&mut self, trial: Trial) -> Selection {
        self.sims += 1;
        let report = self.eq.audit(trial.program);
        let blocked = self.tape.repeat_block(
            trial.cut,
            &report,
            self.eq.ctx.req.auto_consumables,
            &mut self.sims,
        );
        let mut score = trial.score;
        let mut valid = trial.closed && blocked.is_none() && is_clean_report(&report);
        if self.eq.tier == TierKey::Easy
            && report.charge_repeat_count >= 2
            && report.cues.first().is_some_and(|c| c.press_elapsed_ms > 0)
        {
            score *= 0.9;
        }
        if !is_clean_report(&report) {
            score *= 0.45;
        }
        if blocked.is_some() {
            score *= 0.55;
        }
        if self.eq.tier == TierKey::Easy
            && self.eq.ctx.req.target.conditions.enemy_attacks
            && !counters_attack(&report)
        {
            score *= 0.8;
        }
        let has_core_ally = self
            .eq
            .squad
            .iter()
            .any(|s| s.role != ResolvedRole::PureSupport);
        for cue in &report.cues {
            if cue.consumed_link_stacks > 0
                && cue.total_damage <= 1e-6
                && cue.section == Section::BurstPayoff
            {
                score *= 0.8;
            }
            if has_core_ally
                && cue.section == Section::BurstPayoff
                && cue.consumed_link_stacks > 0
                && cue.is_base_ult()
                && report
                    .resolved_roles
                    .iter()
                    .any(|r| r.slot == cue.slot && r.resolved == ResolvedRole::PureSupport)
            {
                score *= 0.5;
                valid = false;
            }
            if cue.sp_before >= 150.0
                && cue.wait_before.as_ref().is_some_and(|w| {
                    w.wait_combat_ms > 5000
                        && matches!(
                            w.reason,
                            CueWaitKind::StanceLockout { .. } | CueWaitKind::SkillCooldown { .. }
                        )
                })
            {
                score *= 0.9;
            }
            if cue.action == Action::Combo
                && cue.form_id != "combo"
                && !cue.form_id.is_empty()
                && matches!(
                    cue.linkage,
                    Some(CueLinkageKind::DerivedFollowUp {
                        is_precise_timing: false,
                        ..
                    })
                )
            {
                score *= 0.75;
                valid = false;
            }
        }
        Selection {
            report,
            score,
            profile: trial.profile,
            preferred: trial.preferred,
            valid,
            blocked,
        }
    }

    fn seed(&mut self) -> Selection {
        let program = self.tape.program.clone();
        let trial = self.score(program.len(), &program, None).unwrap();
        self.select(trial)
    }
}

// Charge by replayed suffix length, with a larger allowance for a single
// route than for a pair of competing seeds. No wall clock enters selection.
fn step_budget(eq: &EquippedFinalist<'_>, len: usize, refine: bool) -> usize {
    let team_search = eq.ctx.req.gear_scope != GearScope::LockedOnly
        && eq.ctx.req.scenario == ScenarioMode::Sustained;
    match (team_search, refine) {
        (false, false) => 19_000,
        (false, true) => 33_000,
        (true, false) => (600 * len).min(if eq.tier == TierKey::Easy {
            19_000
        } else {
            15_000
        }),
        (true, true) => (1450 * len).min(39_000),
    }
}

fn optimize_rotation(
    eq: &EquippedFinalist<'_>,
    program: Vec<Inst>,
    alternative: Option<Vec<Inst>>,
    sims: &mut u32,
) -> Outcome {
    let config = SearchConfig::optimize(eq, program.len(), alternative.is_none());
    let mut search = Search::new(eq, program, config);
    let seed = search.seed();
    let before = seed.profile;
    let result = search.improve(seed, alternative);
    *sims += search.sims;
    let proposal = search
        .proposal
        .filter(|p| p.score > result.score)
        .map(|p| p.program);
    Outcome {
        proposal,
        weight: result.score,
        report: result.report,
        valid: result.valid,
        preferred: result.preferred,
        refit: result.profile.shifted(before),
    }
}

fn evaluate(eq: &EquippedFinalist<'_>, program: Vec<Inst>, sims: &mut u32) -> Outcome {
    let mut search = Search::new(eq, program, SearchConfig::eval_only());
    let result = search.seed();
    *sims += search.sims;
    Outcome {
        report: result.report,
        valid: result.valid,
        preferred: result.preferred,
        refit: false,
        proposal: None,
        weight: result.score,
    }
}
