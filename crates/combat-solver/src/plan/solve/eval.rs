use crate::api::{
    ChargeStatusCode, CueLinkageKind, CueWaitKind, DerivedMovePolicyMode as Policy, GearScope,
    InstructionActionKind as Action, ProgramInstruction as Inst, ResolvedRole, RoleIntent,
    ScenarioMode, SectionKind as Section, SlotLoadoutInput, SlotRoleReport, TierKey,
    TierSolutionReport,
};
use crate::build::domain::consumables::{
    best_cdr_potion, best_single_tactical_item, best_team_tactical_item,
};
use crate::build::domain::{
    PreCompiledSquadTemplate, SlotChargeEnvelope, UltimateChargeProfile, count_charge_pieces,
    loadout_satisfies_weapon_copy_limits,
};
use crate::build::panel::compute_squad_panels;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{SquadSlotStatic, apply_pinned_combo_priority};
use crate::operators::{
    ActionButton, FormId, MoveBlock, MoveFlags, MoveList, SimMoveList, StartView,
};
use crate::plan::beam::{
    BeamSearchInput, BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
    resegment_unsplit_sustained_charge, squad_opening_setup_priorities, staged_combo_mask,
    sustained_controller_closed, synthesize_beam_programs, tier_policy_map,
};
use crate::report::replay::role_reports_for_squad;
use crate::report::trace::{TierReportInput, build_tier_solution_report};

use super::context::SolveContext;
use super::finalize::{
    ProgSigKey, WinningNative, apply_tier_press_cost, counters_attack, explicit_subcore_multiplier,
    is_clean_report, is_periodic_report, preference_score, slot_charge_risk_factor,
    tier_objective_score,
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
            weapon_copy_limits: req.weapon_copy_limits.as_ref(),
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
    let mut opt_squad =
        crate::engine::world::compile_squad_static(&opt_inputs, &opt_panels, &plain_roles);
    apply_pinned_combo_priority(&mut opt_squad, req.pinned_combo_priority.as_deref());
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

fn consumable_seed_key(inputs: &[SlotLoadoutInput]) -> [(Option<String>, Option<String>); 4] {
    std::array::from_fn(|i| {
        inputs.get(i).map_or((None, None), |s| {
            (s.tactical_item_id.clone(), s.prebattle_potion_id.clone())
        })
    })
}

fn build_auxiliary_consumable_squad(
    ctx: &SolveContext<'_>,
    hyp_idx: usize,
    tactical_id: Option<&str>,
    cdr_potion_id: Option<&str>,
    seen: &mut FxHashSet<[(Option<String>, Option<String>); 4]>,
) -> Option<Vec<SquadSlotStatic>> {
    let hyp = &ctx.hypotheses[hyp_idx];
    let prep = &ctx.prepared_hyps[hyp_idx];
    let mut inputs = hyp.seed_inputs.clone();
    let mut changed = false;
    for member in &prep.seed_squad {
        let slot = member.slot as usize;
        let input = &mut inputs[slot];
        if let Some(tid) = tactical_id
            && !input.tactical_item_locked
            && member.accepts_sp_convert
            && input.tactical_item_id.as_deref() != Some(tid)
        {
            input.tactical_item_id = Some(tid.to_owned());
            changed = true;
        }
        if let Some(pid) = cdr_potion_id
            && !input.prebattle_potion_locked
            && input.prebattle_potion_id.as_deref() != Some(pid)
        {
            input.prebattle_potion_id = Some(pid.to_owned());
            changed = true;
        }
    }
    if !changed || !seen.insert(consumable_seed_key(&inputs)) {
        return None;
    }
    let panels = compute_squad_panels(&inputs);
    Some(
        ctx.squad_template
            .instantiate_with_roles(&panels, &hyp.roles),
    )
}

fn cdr_helps_program(
    input: &BeamSearchInput<'_>,
    cdr_squad: &[SquadSlotStatic],
    program: &[Inst],
) -> bool {
    if !program.iter().any(|p| p.action == Action::Combo) {
        return false;
    }
    let run = |squad: &[SquadSlotStatic]| {
        let mut moves = MoveList::default();
        let mut sim = SimStepper::new(
            squad,
            input.target,
            input.scenario,
            input.horizon_ms,
            input.ctrl_slot,
        );
        sim.world.virtual_max_charge_eff = Some(input.envelopes.map(|env| env.max_eff));
        for (i, step) in program.iter().enumerate() {
            if !sim.step_instruction(i, step, &mut moves) {
                break;
            }
        }
        sim.finish_in_place(&mut crate::engine::observers::NoopSink);
        (
            sim.any_blocked,
            sim.world.clock.elapsed_ms,
            sim.world.total_damage,
        )
    };
    let (base_blocked, base_ms, base_dmg) = run(input.squad);
    let (cdr_blocked, cdr_ms, cdr_dmg) = run(cdr_squad);
    (base_blocked && !cdr_blocked) || cdr_ms + 50 < base_ms || cdr_dmg > base_dmg + 1.0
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
    if !ctx.req.auto_consumables {
        return base;
    }

    let hyp = &ctx.hypotheses[hyp_idx];
    let mut seen_seeds: FxHashSet<[(Option<String>, Option<String>); 4]> = FxHashSet::default();
    seen_seeds.insert(consumable_seed_key(&hyp.seed_inputs));

    let charge_pressured = base.is_empty()
        || base.iter().take(3).any(|cand| {
            cand.peak_requirements
                .iter()
                .zip(prep.envelopes)
                .any(|(req, env)| *req > env.free_0chg_eff + 1e-4)
        });

    let mut aux_squads: Vec<Vec<SquadSlotStatic>> = Vec::new();
    // 1. Decoupled CD-potion seed (works across Sustained, Timed, HotBurst, and all tiers).
    if let Some(cdr_id) = best_cdr_potion()
        && let Some(cdr_squad) =
            build_auxiliary_consumable_squad(ctx, hyp_idx, None, Some(cdr_id), &mut seen_seeds)
        && (base.is_empty()
            || base
                .iter()
                .take(2)
                .any(|cand| cdr_helps_program(&input, &cdr_squad, &cand.program)))
    {
        aux_squads.push(cdr_squad);
    }

    // 2. Decoupled single-energy and team-energy tactical seeds (Sustained & Timed, both Limit & Easy).
    if matches!(
        ctx.req.scenario,
        ScenarioMode::Sustained | ScenarioMode::Timed
    ) {
        let energy_needed = |squad: &[SquadSlotStatic]| {
            charge_pressured
                || (ctx.req.scenario == ScenarioMode::Sustained
                    && base
                        .iter()
                        .take(2)
                        .any(|cand| tactical_advances_round(&input, squad, &cand.program)))
        };
        if let Some(single_id) = best_single_tactical_item()
            && let Some(single_squad) = build_auxiliary_consumable_squad(
                ctx,
                hyp_idx,
                Some(single_id),
                None,
                &mut seen_seeds,
            )
            && energy_needed(&single_squad)
        {
            aux_squads.push(single_squad);
        }
        if let Some(team_id) = best_team_tactical_item()
            && let Some(team_squad) =
                build_auxiliary_consumable_squad(ctx, hyp_idx, Some(team_id), None, &mut seen_seeds)
            && energy_needed(&team_squad)
        {
            aux_squads.push(team_squad);
        }
        // Also retain the combined role-matched tactical + CDR seed when distinct.
        if let Some(combo_squad) = prep.tactical_seed.as_deref()
            && energy_needed(combo_squad)
            && !aux_squads.iter().any(|sq| {
                sq.len() == combo_squad.len()
                    && sq.iter().zip(combo_squad).all(|(a, b)| {
                        (a.panel.report.ult_charge_eff - b.panel.report.ult_charge_eff).abs() < 1e-9
                            && (a.panel.report.combo_cd_reduction
                                - b.panel.report.combo_cd_reduction)
                                .abs()
                                < 1e-9
                            && a.panel.tactical_item.map(|t| t.id)
                                == b.panel.tactical_item.map(|t| t.id)
                    })
            })
        {
            aux_squads.push(combo_squad.to_vec());
        }
    }

    for squad in &aux_squads {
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
                if (slot.role != ResolvedRole::PureSupport
                    || program
                        .iter()
                        .any(|p| p.slot == slot.slot && p.is_base_ult()))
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
            weapon_copy_limits: ctx.req.weapon_copy_limits.as_ref(),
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
            weapon_copy_limits: req.weapon_copy_limits.as_ref(),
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
    let end = program
        .iter()
        .position(|p| p.section == Section::BurstPayoff)
        .unwrap_or(program.len());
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
    for inst in &mut program[..burst] {
        if inst.section == Section::BurstPayoff {
            inst.section = Section::ChargeLoop;
        }
    }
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

fn apply_loadout_upgrade(
    eq: &mut EquippedFinalist<'_>,
    winner: &mut WinningNative,
    sims: &mut u32,
    pass_fn: impl FnOnce(&LoadoutOptRequest<'_>, &mut u32) -> LoadoutOptOutcome,
) -> bool {
    let Some(next) = eq.apply_loadout_pass(&winner.report.program, pass_fn, sims) else {
        return false;
    };
    let req = eq.ctx.req;
    let accepts = |winner: &WinningNative, candidate: &WinningNative| -> bool {
        let keeps_coverage = candidate
            .report
            .cues
            .iter()
            .all(|c| c.coverage_warning.is_none())
            || !winner
                .report
                .cues
                .iter()
                .all(|c| c.coverage_warning.is_none());
        let keeps_validity = candidate.valid || !winner.valid;
        let keeps_clean = is_clean_report(&candidate.report) || !is_clean_report(&winner.report);
        let keeps_charge = candidate
            .report
            .charge_by_slot
            .iter()
            .all(|c| !c.status.is_shortfall())
            || winner
                .report
                .charge_by_slot
                .iter()
                .any(|c| c.status.is_shortfall());
        candidate.report.feasible
            && keeps_clean
            && keeps_validity
            && keeps_charge
            && candidate.preferred_count >= winner.preferred_count
            && keeps_coverage
            && req.scenario.report_primary_metric(&candidate.report)
                >= req.scenario.report_primary_metric(&winner.report)
    };
    let candidate = next.winner(evaluate(&next, winner.report.program.clone(), sims));
    if accepts(winner, &candidate) {
        *winner = candidate;
        *eq = next;
        return true;
    }

    // When a combined multi-slot (or multi-piece) loadout pass improves Cycle-1 DPS
    // but one slot's greedy change breaks Cycle-2 repeatability, coverage, or cleanliness,
    // recover every valid per-slot (and per-equip-position) upgrade independently.
    let changed_slots: SmallVec<[usize; 4]> = (0..eq.inputs.len().min(next.inputs.len()))
        .filter(|&i| {
            eq.inputs[i].weapon_id != next.inputs[i].weapon_id
                || eq.inputs[i].equip_ids != next.inputs[i].equip_ids
                || eq.inputs[i].tactical_item_id != next.inputs[i].tactical_item_id
                || eq.inputs[i].prebattle_potion_id != next.inputs[i].prebattle_potion_id
        })
        .collect();
    let mut improved = false;
    for &slot_idx in &changed_slots {
        if changed_slots.len() > 1 {
            let mut trial_inputs = eq.inputs.clone();
            trial_inputs[slot_idx] = next.inputs[slot_idx].clone();
            if loadout_satisfies_weapon_copy_limits(&trial_inputs, req.weapon_copy_limits.as_ref())
            {
                let trial_eq =
                    EquippedFinalist::new(eq.ctx, eq.tier, eq.hyp_idx, eq.ctrl, trial_inputs);
                let trial_cand =
                    trial_eq.winner(evaluate(&trial_eq, winner.report.program.clone(), sims));
                if accepts(winner, &trial_cand) {
                    *winner = trial_cand;
                    *eq = trial_eq;
                    improved = true;
                    continue;
                }
            }
        }
        let same_non_equip = eq.inputs[slot_idx].weapon_id == next.inputs[slot_idx].weapon_id
            && eq.inputs[slot_idx].tactical_item_id == next.inputs[slot_idx].tactical_item_id
            && eq.inputs[slot_idx].prebattle_potion_id == next.inputs[slot_idx].prebattle_potion_id;
        if same_non_equip {
            let changed_pos: SmallVec<[usize; 4]> = (0..4)
                .filter(|&p| eq.inputs[slot_idx].equip_ids[p] != next.inputs[slot_idx].equip_ids[p])
                .collect();
            if changed_pos.len() > 1 {
                for &pos in &changed_pos {
                    let mut trial_inputs = eq.inputs.clone();
                    trial_inputs[slot_idx].equip_ids[pos]
                        .clone_from(&next.inputs[slot_idx].equip_ids[pos]);
                    let panels = compute_squad_panels(&trial_inputs);
                    let valid_panel = panels[slot_idx].as_ref().is_some_and(|p| {
                        p.report.stance_id == eq.ctx.hypotheses[eq.hyp_idx].stances[slot_idx]
                            && crate::build::domain::panel_satisfies_suit_lock(
                                &trial_inputs[slot_idx],
                                p,
                            )
                    });
                    if !valid_panel {
                        continue;
                    }
                    let trial_eq =
                        EquippedFinalist::new(eq.ctx, eq.tier, eq.hyp_idx, eq.ctrl, trial_inputs);
                    let trial_cand =
                        trial_eq.winner(evaluate(&trial_eq, winner.report.program.clone(), sims));
                    if accepts(winner, &trial_cand) {
                        *winner = trial_cand;
                        *eq = trial_eq;
                        improved = true;
                    }
                }
            }
        }
    }
    improved
}

/// Re-optimizes and polishes equips (and weapons under `WeaponsAndEquips`) for
/// `winner.report.tier`'s exact `charge_cushion`, preserving validity, cleanliness,
/// preferences, and non-decreasing primary metric. Used when `reconcile_tiers`
/// transfers a rotation across tiers so looser tiers drop unneeded stricter-tier
/// charge pieces with zero single-piece misses.
pub(super) fn polish_loadout_for_tier(
    ctx: &SolveContext<'_>,
    winner: &mut WinningNative,
    sims: &mut u32,
) {
    let req = ctx.req;
    let mut eq = EquippedFinalist::new(
        ctx,
        winner.report.tier,
        winner.hyp_idx,
        winner.ctrl_slot,
        winner.inputs.clone(),
    );
    let refreshed = eq.winner(evaluate(&eq, winner.report.program.clone(), sims));
    if refreshed.report.feasible
        && (is_clean_report(&refreshed.report) || !is_clean_report(&winner.report))
        && (refreshed.valid || !winner.valid)
    {
        *winner = refreshed;
    }
    if req.gear_scope == GearScope::LockedOnly && !req.auto_consumables {
        return;
    }
    let has_charge_piece = winner
        .inputs
        .iter()
        .any(|s| !s.is_empty_slot() && count_charge_pieces(&s.equip_ids) > 0);
    let has_multi_charge = winner
        .inputs
        .iter()
        .any(|s| !s.is_empty_slot() && count_charge_pieces(&s.equip_ids) >= 2);
    let has_charge_issue = winner
        .report
        .charge_by_slot
        .iter()
        .any(|c| c.status.is_shortfall() || c.status == ChargeStatusCode::Tight);

    // 1. Warm coordinate ascent only when multiple charge pieces, charge issues,
    //    or consumables may need coordinated re-allocation across suits/slots.
    if has_multi_charge || has_charge_issue || req.auto_consumables {
        apply_loadout_upgrade(&mut eq, winner, sims, |r, s| {
            optimize_full_loadout(r, true, s).0
        });
    }
    if req.gear_scope == GearScope::LockedOnly {
        return;
    }
    // 2. Exact single-piece equip hill climb when charge gear or issues exist.
    if has_charge_piece || has_charge_issue || req.auto_consumables || !winner.valid {
        apply_loadout_upgrade(&mut eq, winner, sims, polish_equips);
    }
    // 3. Fast weapon recheck under WeaponsAndEquips (catches charge weapons
    //    unlocked by a looser cushion); if a weapon upgrades, re-polish equips.
    if req.gear_scope == GearScope::WeaponsAndEquips
        && apply_loadout_upgrade(&mut eq, winner, sims, |r, s| upgrade_weapons(r, true, s))
    {
        apply_loadout_upgrade(&mut eq, winner, sims, polish_equips);
    }
}

fn retier_inner(
    ctx: &SolveContext<'_>,
    source: &WinningNative,
    tier: TierKey,
    sims: &mut u32,
) -> WinningNative {
    let mut eq = EquippedFinalist::new(
        ctx,
        tier,
        source.hyp_idx,
        source.ctrl_slot,
        source.inputs.clone(),
    );
    let mut candidate = eq.winner(evaluate(&eq, source.report.program.clone(), sims));
    let can_adapt_gear = ctx.req.gear_scope != GearScope::LockedOnly || ctx.req.auto_consumables;
    if can_adapt_gear && tier.charge_cushion() > source.report.tier.charge_cushion() + 1e-6 {
        // Moving to a stricter charge cushion (e.g. Limit -> Standard or Standard -> Easy):
        // adapt gear/consumables only when the stricter cushion is not already comfortable.
        let needs_cushion_adapt = !candidate.valid
            || !is_clean_report(&candidate.report)
            || candidate
                .report
                .charge_by_slot
                .iter()
                .any(|c| c.status.is_shortfall() || c.status == ChargeStatusCode::Tight);
        if needs_cushion_adapt
            && let Some(mut next) = eq.apply_loadout_pass(
                &source.report.program,
                |r, s| optimize_full_loadout(r, true, s).0,
                sims,
            )
        {
            let mut adapted = next.winner(evaluate(&next, source.report.program.clone(), sims));
            let adapted_clean = adapted.valid && is_clean_report(&adapted.report);
            if adapted_clean || (adapted.report.feasible && rank(&adapted) > rank(&candidate)) {
                if ctx.req.gear_scope != GearScope::LockedOnly {
                    apply_loadout_upgrade(&mut next, &mut adapted, sims, polish_equips);
                }
                if ctx.req.gear_scope == GearScope::WeaponsAndEquips
                    && apply_loadout_upgrade(&mut next, &mut adapted, sims, |r, s| {
                        upgrade_weapons(r, true, s)
                    })
                {
                    apply_loadout_upgrade(&mut next, &mut adapted, sims, polish_equips);
                }
                if (adapted_clean && (!candidate.valid || !is_clean_report(&candidate.report)))
                    || rank(&adapted) > rank(&candidate)
                {
                    eq = next;
                    candidate = adapted;
                }
            }
        }
    }
    if !candidate.valid
        && tier == TierKey::Standard
        && source.report.tier == TierKey::Limit
        && ctx.req.scenario == ScenarioMode::Sustained
    {
        candidate = eq.winner(optimize_rotation(
            &eq,
            source.report.program.clone(),
            Vec::new(),
            true,
            sims,
        ));
        if candidate.valid && is_clean_report(&candidate.report) && can_adapt_gear {
            polish_loadout_for_tier(ctx, &mut candidate, sims);
        }
    }
    candidate
}

pub(super) fn retier(
    ctx: &SolveContext<'_>,
    source: &WinningNative,
    tier: TierKey,
    sims: &mut u32,
) -> Option<WinningNative> {
    let candidate = retier_inner(ctx, source, tier, sims);
    (candidate.valid && is_clean_report(&candidate.report)).then_some(candidate)
}

pub(super) fn retier_feasible(
    ctx: &SolveContext<'_>,
    source: &WinningNative,
    tier: TierKey,
    sims: &mut u32,
) -> Option<WinningNative> {
    let candidate = retier_inner(ctx, source, tier, sims);
    candidate.report.feasible.then_some(candidate)
}

fn try_reoptimize_winner<'a>(
    eq: &EquippedFinalist<'a>,
    winner: &mut WinningNative,
    proposal: Option<Vec<Inst>>,
    require_non_decreasing_sustained_dps: bool,
    preserve_easy_periodic: bool,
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
    let periodic_ok = !preserve_easy_periodic || is_periodic_report(&candidate.report);
    let dps_ok = !require_non_decreasing_sustained_dps
        || eq.ctx.req.scenario != ScenarioMode::Sustained
        || candidate.report.elapsed_dps >= winner.report.elapsed_dps;
    if rank(&candidate) > rank(winner) && dps_ok && periodic_ok {
        *winner = candidate;
        Some(next)
    } else {
        None
    }
}

fn extract_periodic_charge_template(program: &[Inst]) -> Option<(usize, usize, usize, u8)> {
    let seam = program
        .iter()
        .position(|p| p.section == Section::BurstPayoff)
        .unwrap_or(program.len());
    let from = program[..seam]
        .iter()
        .position(|p| p.section == Section::ChargeLoop)?;
    if program[from..seam]
        .iter()
        .any(|p| p.section != Section::ChargeLoop || p.loop_round == 0)
    {
        return None;
    }
    let end_r1 = program[from..seam]
        .iter()
        .position(|p| p.loop_round != 1)
        .map_or(seam, |off| from + off);
    if end_r1 <= from {
        return None;
    }
    let max_round = program[from..seam]
        .iter()
        .map(|p| p.loop_round)
        .max()
        .unwrap_or(1);
    Some((from, end_r1, seam, max_round))
}

fn build_periodic_round_variant(
    program: &[Inst],
    from: usize,
    end_r1: usize,
    seam: usize,
    target_rounds: u8,
) -> Vec<Inst> {
    let r1 = &program[from..end_r1];
    let mut out =
        Vec::with_capacity(from + r1.len() * usize::from(target_rounds) + (program.len() - seam));
    out.extend_from_slice(&program[..from]);
    for r in 1..=target_rounds {
        out.extend(r1.iter().cloned().map(|mut step| {
            step.section = Section::ChargeLoop;
            step.loop_round = r;
            step
        }));
    }
    out.extend_from_slice(&program[seam..]);
    out
}

fn prefix_reaches_burst_threshold(
    eq: &EquippedFinalist<'_>,
    prefix: &[Inst],
    min_ratio: f64,
) -> bool {
    let mut moves = MoveList::default();
    let mut sim = SimStepper::new(
        &eq.squad,
        &eq.ctx.req.target,
        eq.ctx.req.scenario,
        eq.ctx.horizon_ms,
        eq.ctrl,
    );
    for (i, inst) in prefix.iter().enumerate() {
        if !sim.step_instruction(i, inst, &mut moves) || sim.any_blocked {
            return false;
        }
    }
    sim.flush_now();
    let mut has_primary = false;
    let mut any_near = false;
    for (i, slot) in eq.squad.iter().enumerate() {
        if slot.role == ResolvedRole::PrimaryCore {
            has_primary = true;
            let sw = &sim.world.active_slots()[i];
            if sw.ult_cost_milli > 0
                && (sim.world.effective_energy_milli(i) as f64)
                    >= (sw.ult_cost_milli as f64) * min_ratio
            {
                any_near = true;
            }
        }
    }
    if has_primary {
        any_near
    } else {
        let sw = &sim.world.active_slots()[0];
        sw.ult_cost_milli > 0
            && (sim.world.effective_energy_milli(0) as f64)
                >= (sw.ult_cost_milli as f64) * min_ratio
    }
}

fn collect_burst_polish_alternatives(
    eq: &EquippedFinalist<'_>,
    program: &[Inst],
    ult_profiles: &[UltimateChargeProfile; 4],
) -> Vec<Vec<Inst>> {
    let req = eq.ctx.req;
    let mut alternatives = Vec::new();
    let mut run_polish = |seed_prog: &[Inst]| {
        if let Some(mut alt) = polish_program_burst_on_squad(&BurstPolishInput {
            squad: &eq.squad,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: eq.ctx.horizon_ms,
            ctrl_slot: eq.ctrl,
            tier: eq.tier,
            derived_policies: &req.derived_policies,
            existing_program: seed_prog,
            allow_inflight_combo_ult: true,
        }) {
            segment(&mut alt, &eq.squad, ult_profiles, req.scenario);
            if alt != program && !alternatives.contains(&alt) {
                alternatives.push(alt);
            }
        }
    };

    // 1. Baseline burst polish from existing burst boundary.
    run_polish(program);

    if req.scenario != ScenarioMode::Sustained {
        return alternatives;
    }

    let seam = program
        .iter()
        .position(|p| p.section == Section::BurstPayoff)
        .unwrap_or(program.len());
    let periodic_info = extract_periodic_charge_template(program);

    // 2. Reopen the burst-entry boundary by 1-2 pre-burst steps so the burst beam
    //    can swap the final charge-phase SP spend or enter burst earlier/later.
    if seam >= 2 && (eq.tier != TierKey::Easy || periodic_info.is_none()) {
        let reopen = if seam >= 3
            && program[seam - 1].action == Action::Combo
            && program[seam - 2].action == Action::Battle
        {
            seam - 2
        } else {
            seam - 1
        };
        let mut reopened = program.to_vec();
        for inst in &mut reopened[reopen..] {
            inst.section = Section::BurstPayoff;
            inst.loop_round = 0;
        }
        run_polish(&reopened);
    }

    // 3. Periodic round-count burst-entry flexibility (`k - 1` or `k + 1` rounds).
    if let Some((from, end_r1, template_seam, cur_rounds)) = periodic_info {
        if cur_rounds >= 2 {
            let shorter =
                build_periodic_round_variant(program, from, end_r1, template_seam, cur_rounds - 1);
            let shorter_seam = from + (end_r1 - from) * usize::from(cur_rounds - 1);
            if prefix_reaches_burst_threshold(eq, &shorter[..shorter_seam], 0.80) {
                run_polish(&shorter);
            }
        }
        if cur_rounds < 5 {
            let missing_primary_ult = eq.squad.iter().any(|s| {
                s.role == ResolvedRole::PrimaryCore
                    && !program.iter().any(|p| p.slot == s.slot && p.is_base_ult())
            });
            if missing_primary_ult || !prefix_reaches_burst_threshold(eq, &program[..seam], 0.99) {
                let longer = build_periodic_round_variant(
                    program,
                    from,
                    end_r1,
                    template_seam,
                    cur_rounds + 1,
                );
                run_polish(&longer);
            }
        }
    }

    alternatives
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
            weapon_copy_limits: req.weapon_copy_limits.as_ref(),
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
    let mut eq = EquippedFinalist::new(ctx, job.tier, job.hyp_idx, job.ctrl_slot, inputs);
    let ult_profiles = ctx.squad_template.ult_profiles_for(&eq.squad, eq.ctrl);
    segment(&mut program, &eq.squad, &ult_profiles, req.scenario);
    // Stage two runs equipped burst polish from the screened seam plus bounded
    // burst-entry prefix and periodic round-count variants before LNS.
    let alternatives = collect_burst_polish_alternatives(&eq, &program, &ult_profiles);
    let mut result = optimize_rotation(&eq, program, alternatives, false, &mut sims);
    let refit = result.refit;
    let proposal = result.proposal.take();
    let repeat_proposals = std::mem::take(&mut result.repeat_proposals);
    let mut winner = eq.winner(result);
    if req.gear_scope != GearScope::LockedOnly || req.auto_consumables {
        if refit
            && let Some(next) = try_reoptimize_winner(
                &eq,
                &mut winner,
                None,
                false,
                false,
                &mut sims,
                &mut used_alt_weapon,
            )
        {
            eq = next;
        }
        if let Some(prop) = proposal
            && let Some(next) = try_reoptimize_winner(
                &eq,
                &mut winner,
                Some(prop),
                false,
                false,
                &mut sims,
                &mut used_alt_weapon,
            )
        {
            eq = next;
        }
        // When a clean, feasible Sustained finalist remains blocked on Cycle-2
        // repeatability because its repair moves require extra charge gear within
        // `charge_ceiling`, refit gear for the best repair proposals and run one
        // bounded repair LNS pass on the newly equipped loadout.
        if !winner.valid
            && winner.report.feasible
            && is_clean_report(&winner.report)
            && !repeat_proposals.is_empty()
        {
            for rp in repeat_proposals {
                let mut borrowed = false;
                let Some(mut rep_eq) = eq.apply_loadout_pass(
                    &rp,
                    |r, s| {
                        let (out, b) = optimize_full_loadout(r, true, s);
                        borrowed |= b;
                        out
                    },
                    &mut sims,
                ) else {
                    continue;
                };
                used_alt_weapon |= borrowed;
                let rep_res = optimize_rotation(&rep_eq, rp, Vec::new(), false, &mut sims);
                let rep_refit = rep_res.refit;
                let mut rep_win = rep_eq.winner(rep_res);
                if rep_refit
                    && let Some(rnext) = try_reoptimize_winner(
                        &rep_eq,
                        &mut rep_win,
                        None,
                        false,
                        false,
                        &mut sims,
                        &mut used_alt_weapon,
                    )
                {
                    rep_eq = rnext;
                }
                if rank(&rep_win) > rank(&winner) {
                    winner = rep_win;
                    eq = rep_eq;
                }
            }
        }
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
    let mut result = optimize_rotation(&eq, winner.report.program.clone(), Vec::new(), true, sims);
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
    if changed
        && refit
        && let Some(next) = try_reoptimize_winner(
            &eq,
            winner,
            None,
            true,
            preserve_easy_periodic,
            sims,
            &mut used_alt_weapon,
        )
    {
        eq = next;
    }
    if let Some(prop) = proposal
        && let Some(next) = try_reoptimize_winner(
            &eq,
            winner,
            Some(prop),
            true,
            preserve_easy_periodic,
            sims,
            &mut used_alt_weapon,
        )
    {
        eq = next;
    }
    if req.gear_scope == GearScope::LockedOnly {
        return FinishLoadoutOutcome {
            used_alt_weapon,
            pre_weapon: None,
        };
    }
    apply_loadout_upgrade(&mut eq, winner, sims, polish_equips);
    let pre_weapon = if req.gear_scope == GearScope::WeaponsAndEquips {
        let before_weapons = winner.clone();
        let upgraded =
            apply_loadout_upgrade(&mut eq, winner, sims, |r, s| upgrade_weapons(r, false, s))
                | apply_loadout_upgrade(&mut eq, winner, sims, |r, s| upgrade_weapons(r, true, s));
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
    repeat_proposals: SmallVec<[Vec<Inst>; 2]>,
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

#[derive(Clone)]
pub(super) struct Trial {
    pub(super) cut: usize,
    program: Vec<Inst>,
    base_score: f64,
    pub(super) score: f64,
    profile: Profile,
    preferred: usize,
    closed: bool,
}

pub(super) struct Selection {
    pub(super) report: TierSolutionReport,
    base_score: f64,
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
    pub(super) setup: [Option<u8>; 4],
    settlements: FxHashSet<&'static str>,
    zero_sp_cancel_forms: SmallVec<[(u8, FormId); 4]>,
    scratch: Option<SimStepper<'a>>,
    pub(super) moves: MoveList,
    pub(super) steps_left: usize,
    sims: u32,
    proposal: Option<Trial>,
    repeat_proposals: [Option<Trial>; 2],
    charge_ceiling: Option<[f64; 4]>,
    pub(super) ult_profiles: [UltimateChargeProfile; 4],
    pub(super) focus: usize,
    pub(super) refine: bool,
    pub(super) visited: FxHashSet<u64>,
}

fn active_staged_combo_mask(squad: &[SquadSlotStatic], policies: &FxHashMap<&str, Policy>) -> u8 {
    let mut mask = staged_combo_mask(squad);
    if mask == 0 || policies.is_empty() {
        return mask;
    }
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(crate::api::Elem::Physical, |s| s.panel.report.element);
    let mut scratch = SimMoveList::default();
    for (i, slot) in squad.iter().enumerate().take(4) {
        if mask & (1 << i) == 0 {
            continue;
        }
        let st = slot.kit.initial_state(StartView { hot_start: false });
        let view = slot.probe_world_view(i as u8, slot0_elem);
        slot.kit.describe_moves_only(&st, view, &mut scratch);
        let any_allowed = scratch.iter().any(|m| {
            m.button == ActionButton::Combo
                && m.form.explicit().is_some()
                && slot
                    .kit
                    .form_policy(&st, 0, m.form)
                    .and_then(|p| policies.get(p.key))
                    != Some(&Policy::Forbid)
        });
        if !any_allowed {
            mask &= !(1 << i);
        }
    }
    mask
}

fn has_unclosed_energy_locked_followup(sim: &SimStepper<'_>, moves: &mut SimMoveList) -> bool {
    let now = sim.world.clock.combat_ms;
    for i in 0..sim.squad().len().min(4) {
        if sim.world.active_slots()[i].energy_lock_until_ms <= now {
            continue;
        }
        sim.describe_slot_moves(i, false, moves);
        if moves.iter().any(|m| {
            m.is_derived_ult()
                && (m.block.is_none()
                    || matches!(m.block, Some(MoveBlock::NeedsFinalStrikes { .. })))
        }) {
            return true;
        }
    }
    false
}

fn zero_sp_non_settling_battle_forms(squad: &[SquadSlotStatic]) -> SmallVec<[(u8, FormId); 4]> {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(crate::api::Elem::Physical, |s| s.panel.report.element);
    let mut forms = SmallVec::new();
    let mut scratch = SimMoveList::default();
    for (i, slot) in squad.iter().enumerate().take(4) {
        let st = slot.kit.initial_state(StartView { hot_start: false });
        let view = slot.probe_world_view(i as u8, slot0_elem);
        slot.kit.describe_moves_only(&st, view, &mut scratch);
        for m in scratch.iter() {
            if m.button == ActionButton::Battle
                && m.form.explicit().is_some()
                && m.sp_cost_milli == 0
                && !m.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
                && !forms.contains(&(slot.slot, m.form))
            {
                forms.push((slot.slot, m.form));
            }
        }
    }
    forms
}

impl<'a> Search<'a> {
    fn new(eq: &'a EquippedFinalist<'a>, program: Vec<Inst>, config: SearchConfig) -> Self {
        let req = eq.ctx.req;
        let ult_profiles = eq.ctx.squad_template.ult_profiles_for(&eq.squad, eq.ctrl);
        let policies = tier_policy_map(&eq.squad, &req.derived_policies, eq.tier);
        let staged = active_staged_combo_mask(&eq.squad, &policies);
        let zero_sp_cancel_forms = zero_sp_non_settling_battle_forms(&eq.squad);
        Self {
            eq,
            tape: PrefixTape::build(
                &eq.squad,
                &req.target,
                req.scenario,
                eq.ctx.horizon_ms,
                eq.ctrl,
                program,
            ),
            policies,
            staged,
            settlements: crate::plan::beam::pool_settlement_policy_keys(&eq.squad, &[]),
            zero_sp_cancel_forms,
            setup: squad_opening_setup_priorities(&eq.squad),
            scratch: None,
            moves: MoveList::default(),
            steps_left: config.step_budget,
            sims: 1,
            proposal: None,
            repeat_proposals: [None, None],
            ult_profiles,
            // Allow charge-relief / gear-refit proposals across Easy, Standard, and Limit
            // whenever gear or consumables can supply additional charge. Keep slots wearing
            // a threshold tactical item at their real equipped charge so virtual energy does
            // not suppress <50% triggers on ordinary LNS neighbors.
            charge_ceiling: (req.gear_scope != GearScope::LockedOnly || req.auto_consumables).then(
                || {
                    let mut ceiling = eq.ctx.prepared_hyps[eq.hyp_idx]
                        .envelopes
                        .map(|e| e.max_eff);
                    for (i, slot) in eq.squad.iter().enumerate().take(4) {
                        if slot.panel.tactical_item.is_some() {
                            ceiling[i] = slot.panel.report.ult_charge_eff;
                        }
                    }
                    ceiling
                },
            ),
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
            if let Some(form_id) = inst.form_id.as_deref() {
                // Non-prefer, non-pool-settling 0-SP derived Battle cancels at the end of
                // BurstPayoff cut off active buffs/finales purely as trailing filler.
                if inst.action == Action::Battle
                    && !self.zero_sp_cancel_forms.is_empty()
                    && self
                        .eq
                        .squad
                        .iter()
                        .find(|s| s.slot == inst.slot)
                        .and_then(|s| s.kit.derived_form(form_id))
                        .is_some_and(|fid| self.zero_sp_cancel_forms.contains(&(inst.slot, fid)))
                {
                    return true;
                }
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
        repeat_repair: bool,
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
        let is_limit = self.eq.tier == TierKey::Limit;
        let cushion = self.eq.tier.charge_cushion();
        let mut weight = 1.0;
        let primary = |slot| {
            sim.squad()
                .iter()
                .any(|s| s.slot == slot && s.role == ResolvedRole::PrimaryCore)
        };
        let carry = program
            .iter()
            .rposition(|p| p.is_base_ult() && primary(p.slot));
        let charges =
            program_charge_intervals(sim.squad(), world, program, scenario, cushion, true);
        let mut explicit_sub_ults = 0usize;
        for (i, (slot, sw, charge)) in charges.enumerate() {
            weight *= slot_charge_risk_factor(
                charge.status,
                charge.actual_eff,
                charge.required_eff,
                cushion,
            );
            if scenario == ScenarioMode::Timed && !is_limit {
                weight /= 1.0 + 0.09 * (charge.required_eff - 1.0).max(0.0);
            }
            let gear_satisfiable = charge.status != ChargeStatusCode::Unreachable
                && self
                    .charge_ceiling
                    .is_some_and(|ceil| charge.required_eff <= ceil[i] + 1e-4);
            needs_gear |= charge.status.is_shortfall();
            feasible &= !charge.status.is_shortfall() || (explore && gear_satisfiable);
            let stats = &sw.stats;
            profile.required[i] = world.slot_peak_required_eff(i);
            profile.share[i] = (stats.direct_damage + stats.reaction_damage + stats.true_damage)
                / world.total_damage.max(1.0);
            if slot.role == ResolvedRole::PrimaryCore && stats.ult_casts == 0 {
                if sustained {
                    feasible = false;
                }
                if !is_limit {
                    weight *= 0.65;
                }
            }
            if stats.ult_casts == 0 {
                if !is_limit {
                    weight *= if sustained { 0.995 } else { 0.80 };
                }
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
                    if !is_limit && Some(last) < carry {
                        weight *= 0.83;
                    }
                }
                if !is_limit
                    && self.ult_profiles[i].short_burst_window_ms.is_some()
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
            && !is_limit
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
        if sustained {
            let mut followup_moves = SimMoveList::default();
            if has_unclosed_energy_locked_followup(sim, &mut followup_moves) {
                closed = false;
            }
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
        let base_score = apply_tier_press_cost(
            self.eq.tier,
            scenario,
            metric * weight,
            sim.button_press_count,
        );
        let score = preference_score(base_score, preferred);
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
            base_score,
            score,
            profile,
            preferred,
            closed,
        };
        if explore && needs_gear {
            if trial.closed {
                if repeat_repair && incumbent.is_some_and(|b| b.blocked.is_some_and(|bi| cut <= bi))
                {
                    if self.repeat_proposals[0]
                        .as_ref()
                        .is_none_or(|p| trial.score > p.score)
                    {
                        self.repeat_proposals[0] = Some(trial.clone());
                    }
                    if self.repeat_proposals[1].as_ref().is_none_or(|p| {
                        (std::cmp::Reverse(trial.program.len()), trial.score)
                            > (std::cmp::Reverse(p.program.len()), p.score)
                    }) {
                        self.repeat_proposals[1] = Some(trial.clone());
                    }
                }
                if self.proposal.as_ref().is_none_or(|p| p.score < trial.score) {
                    self.proposal = Some(trial);
                }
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
        let mut base_score = trial.base_score;
        let mut score = trial.score;
        let scale = |base: &mut f64, s: &mut f64, factor: f64| {
            *base *= factor;
            *s *= factor;
        };
        let mut valid = trial.closed && blocked.is_none() && is_clean_report(&report);
        if self.eq.tier == TierKey::Easy
            && report.charge_repeat_count >= 2
            && report.cues.first().is_some_and(|c| c.press_elapsed_ms > 0)
        {
            scale(&mut base_score, &mut score, 0.9);
        }
        if !is_clean_report(&report) {
            scale(&mut base_score, &mut score, 0.45);
        }
        if blocked.is_some() {
            scale(&mut base_score, &mut score, 0.55);
        }
        if self.eq.tier == TierKey::Easy
            && self.eq.ctx.req.target.conditions.enemy_attacks
            && !counters_attack(&report)
        {
            scale(&mut base_score, &mut score, 0.8);
        }
        let is_core_slot = |slot: u8| {
            report
                .resolved_roles
                .iter()
                .any(|r| r.slot == slot && r.resolved != ResolvedRole::PureSupport)
        };
        let has_core_ally = self
            .eq
            .squad
            .iter()
            .any(|s| s.role != ResolvedRole::PureSupport);
        for (idx, cue) in report.cues.iter().enumerate() {
            if cue.consumed_link_stacks > 0
                && cue.section == Section::BurstPayoff
                && cue.blocked_reason.is_none()
            {
                let has_auto_finisher = cue.is_base_ult()
                    && self
                        .eq
                        .squad
                        .iter()
                        .find(|s| s.slot == cue.slot)
                        .is_some_and(|s| s.kit.build_profile().ult_stance_has_auto_finisher);
                let is_zero_dmg = cue.total_damage <= 1e-6 && !has_auto_finisher;
                let is_pure_support = report
                    .resolved_roles
                    .iter()
                    .any(|r| r.slot == cue.slot && r.resolved == ResolvedRole::PureSupport);
                // Align with `step_wasted_link_penalty`: check whether a core ally
                // could actually cash in the Link instead of this cast.
                let core_can_cash_in = has_core_ally
                    && (report.cues[idx + 1..].iter().any(|later| {
                        later.blocked_reason.is_none()
                            && later.section == Section::BurstPayoff
                            && matches!(later.action, Action::Battle | Action::Ultimate)
                            && is_core_slot(later.slot)
                            && (later.slot != cue.slot || (is_zero_dmg && cue.is_base_ult()))
                    }) || self.eq.squad.iter().any(|s| {
                        s.role != ResolvedRole::PureSupport
                            && (s.slot != cue.slot || (is_zero_dmg && cue.is_base_ult()))
                            && (cue.sp_before >= 75.0
                                || (s.slot != cue.slot
                                    && cue
                                        .ult_pct_after
                                        .get(s.slot as usize)
                                        .is_some_and(|&pct| pct >= 99.9)))
                    }));
                if is_zero_dmg {
                    scale(&mut base_score, &mut score, 0.8);
                }
                if is_pure_support && cue.is_base_ult() && (is_zero_dmg || core_can_cash_in) {
                    scale(&mut base_score, &mut score, 0.5);
                    valid = false;
                }
            }
            if self.eq.tier != TierKey::Limit
                && cue.sp_before >= 150.0
                && cue.wait_before.as_ref().is_some_and(|w| {
                    w.wait_combat_ms > 5000
                        && matches!(
                            w.reason,
                            CueWaitKind::StanceLockout { .. } | CueWaitKind::SkillCooldown { .. }
                        )
                })
            {
                scale(&mut base_score, &mut score, 0.9);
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
                scale(&mut base_score, &mut score, 0.75);
                valid = false;
            }
        }
        // Reject trailing 0-damage non-prefer, non-pool-settling derived Battle cancels
        // at the end of Sustained BurstPayoff after the last payoff anchor.
        if self.eq.ctx.req.scenario == ScenarioMode::Sustained {
            for cue in report.cues.iter().rev() {
                if cue.section != Section::BurstPayoff {
                    break;
                }
                if cue.blocked_reason.is_some()
                    || matches!(cue.action, Action::SwitchController | Action::Hold)
                {
                    continue;
                }
                if matches!(cue.action, Action::Ultimate | Action::Plunge) {
                    break;
                }
                if cue.action == Action::Battle {
                    let is_derived = !cue.form_id.is_empty() && cue.form_id != "battle";
                    if is_derived {
                        let is_prefer_or_settlement = self
                            .eq
                            .squad
                            .iter()
                            .find(|s| s.slot == cue.slot)
                            .and_then(|s| {
                                let fid = s.kit.derived_form(&cue.form_id)?;
                                let st = s.kit.initial_state(StartView { hot_start: false });
                                s.kit.form_policy(&st, 0, fid)
                            })
                            .is_some_and(|meta| {
                                self.policies.get(meta.key) == Some(&Policy::Prefer)
                                    || (!meta.starts_chain && self.settlements.contains(meta.key))
                            });
                        if is_prefer_or_settlement || cue.total_damage > 1e-6 {
                            break;
                        }
                        scale(&mut base_score, &mut score, 0.55);
                        valid = false;
                        break;
                    }
                }
            }
        }
        Selection {
            report,
            base_score,
            score,
            profile: trial.profile,
            preferred: trial.preferred,
            valid,
            blocked,
        }
    }

    fn seed(&mut self) -> Selection {
        let program = self.tape.program.clone();
        let trial = self.score(program.len(), &program, None, false).unwrap();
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
    alternatives: Vec<Vec<Inst>>,
    refine: bool,
    sims: &mut u32,
) -> Outcome {
    let config = SearchConfig::optimize(eq, program.len(), refine);
    let mut search = Search::new(eq, program, config);
    let seed = search.seed();
    let before = seed.profile;
    let result = search.improve(seed, alternatives);
    *sims += search.sims;
    let proposal = search
        .proposal
        .filter(|p| p.score > result.score)
        .map(|p| p.program);
    let mut repeat_proposals: SmallVec<[Vec<Inst>; 2]> = SmallVec::new();
    if !result.valid && is_clean_report(&result.report) {
        for cand in search.repeat_proposals.into_iter().flatten() {
            if !repeat_proposals.contains(&cand.program) {
                repeat_proposals.push(cand.program);
            }
        }
    }
    Outcome {
        proposal,
        repeat_proposals,
        weight: result.base_score,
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
        repeat_proposals: SmallVec::new(),
        weight: result.base_score,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{CombatSolveRequest, CueConditionKind, DerivedPolicyEntry, TargetInput};
    use crate::catalog::CATALOG;

    fn test_slot(op_name: &str, role_intent: RoleIntent) -> SlotLoadoutInput {
        let cat = &*CATALOG;
        let op = cat
            .raw
            .operators
            .values()
            .find(|o| o.id == op_name || o.slug == op_name)
            .expect("operator exists");
        let wpn = cat
            .raw
            .weapons
            .values()
            .find(|w| w.weapon_type == op.weapon_type)
            .expect("weapon exists");
        let eq0 = &cat.raw.t4_equips[cat.equips_by_part[0][0]].id;
        let eq1 = &cat.raw.t4_equips[cat.equips_by_part[1][0]].id;
        let eq2 = &cat.raw.t4_equips[cat.equips_by_part[2][0]].id;
        SlotLoadoutInput {
            operator_id: op.id.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: wpn.id.clone(),
            weapon_level: 90,
            weapon_ranks: [9, 9, 9],
            weapon_pool: None,
            equip_ids: [eq0.clone(), eq1.clone(), eq2.clone(), eq2.clone()],
            equip_forge: 3,
            role_intent,
            weapon_locked: false,
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            equip_locked: [false; 4],
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }
    }

    fn test_inst(slot: u8, op_id: &str, action: Action, section: Section, loop_round: u8) -> Inst {
        Inst {
            slot,
            operator_id: op_id.to_owned(),
            action,
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            form_id: None,
            hold_kind: None,
            hold_ms: None,
            section,
            loop_round,
        }
    }

    #[test]
    fn non_sustained_preference_score_is_not_double_counted() {
        let squad = vec![test_slot("si", RoleIntent::PrimaryCore)];
        let op_id = squad[0].operator_id.clone();
        let req_base = CombatSolveRequest {
            squad: squad.clone(),
            target: TargetInput::default(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 15.0,
            gear_scope: GearScope::LockedOnly,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let ctx_base = SolveContext::build(&req_base).unwrap();
        let policy_key = ctx_base
            .derived_policies
            .first()
            .expect("si exposes derived policy")
            .key
            .clone();
        let mut req_pref = req_base.clone();
        req_pref.derived_policies = vec![DerivedPolicyEntry {
            key: policy_key,
            mode: Policy::Prefer,
        }];
        let ctx_pref = SolveContext::build(&req_pref).unwrap();

        let prog = vec![
            test_inst(0, &op_id, Action::Battle, Section::BurstPayoff, 0),
            Inst {
                form_id: Some("si_ink_open".to_owned()),
                ..test_inst(0, &op_id, Action::Battle, Section::BurstPayoff, 0)
            },
            test_inst(0, &op_id, Action::Ultimate, Section::BurstPayoff, 0),
        ];

        let eq_base = EquippedFinalist::new(
            &ctx_base,
            TierKey::Limit,
            0,
            0,
            ctx_base.hypotheses[0].seed_inputs.clone(),
        );
        let eq_pref = EquippedFinalist::new(
            &ctx_pref,
            TierKey::Limit,
            0,
            0,
            ctx_pref.hypotheses[0].seed_inputs.clone(),
        );
        let mut sims = 0;
        let win_base = eq_base.winner(evaluate(&eq_base, prog.clone(), &mut sims));
        let win_pref = eq_pref.winner(evaluate(&eq_pref, prog, &mut sims));

        assert_eq!(win_base.preferred_count, 0);
        assert_eq!(win_pref.preferred_count, 1);
        assert!(
            (win_base.obj - win_pref.obj).abs() <= 1e-6,
            "WinningNative.obj must not bake in preference_score: base={} pref={}",
            win_base.obj,
            win_pref.obj
        );
        let ratio = rank(&win_pref).3 / rank(&win_base).3;
        assert!(
            (ratio - 1.12).abs() < 1e-6,
            "Prefer multiplier must apply once (1.12x), got {ratio}"
        );
    }

    #[test]
    fn segment_normalizes_misplaced_burst_tag_before_charge_loop() {
        let squad = vec![test_slot("endministrator", RoleIntent::PrimaryCore)];
        let op_id = squad[0].operator_id.clone();
        let req = CombatSolveRequest {
            squad,
            target: TargetInput::default(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::LockedOnly,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let ctx = SolveContext::build(&req).unwrap();
        let eq = EquippedFinalist::new(
            &ctx,
            TierKey::Standard,
            0,
            0,
            ctx.hypotheses[0].seed_inputs.clone(),
        );
        let ult_profiles = ctx.squad_template.ult_profiles_for(&eq.squad, 0);
        let mut prog = vec![
            test_inst(0, &op_id, Action::Battle, Section::ChargeLoop, 1),
            test_inst(0, &op_id, Action::Battle, Section::BurstPayoff, 0),
            test_inst(0, &op_id, Action::Battle, Section::ChargeLoop, 1),
            test_inst(0, &op_id, Action::Ultimate, Section::BurstPayoff, 0),
        ];
        segment(&mut prog, &eq.squad, &ult_profiles, ScenarioMode::Sustained);
        let mut seen_burst = false;
        for step in &prog {
            if step.section == Section::BurstPayoff {
                seen_burst = true;
                assert_eq!(step.loop_round, 0);
            } else {
                assert!(
                    !seen_burst,
                    "ChargeLoop must never follow BurstPayoff after segment(): {prog:?}"
                );
            }
        }
    }

    #[test]
    fn limit_tier_avoids_unused_ult_and_press_cost_distortions() {
        let mut s0 = test_slot("endministrator", RoleIntent::PrimaryCore);
        s0.extra_ult_charge = 250.0;
        let squad = vec![
            s0,
            test_slot("chen_qianyu", RoleIntent::PureSupport),
            test_slot("antal", RoleIntent::PureSupport),
            test_slot("ardelia", RoleIntent::PureSupport),
        ];
        let op0 = squad[0].operator_id.clone();
        let req = CombatSolveRequest {
            squad,
            target: TargetInput::default(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        let ctx = SolveContext::build(&req).unwrap();
        let eq = EquippedFinalist::new(
            &ctx,
            TierKey::Limit,
            0,
            0,
            ctx.hypotheses[0].seed_inputs.clone(),
        );
        let prog = vec![
            test_inst(0, &op0, Action::Battle, Section::ChargeLoop, 1),
            test_inst(0, &op0, Action::Battle, Section::ChargeLoop, 2),
            test_inst(0, &op0, Action::Battle, Section::ChargeLoop, 3),
            test_inst(0, &op0, Action::Battle, Section::ChargeLoop, 4),
            test_inst(0, &op0, Action::Ultimate, Section::BurstPayoff, 0),
        ];
        let mut sims = 0;
        let out = evaluate(&eq, prog, &mut sims);
        assert!(
            out.valid,
            "Limit test program should be valid: feasible={} issues={:?} charge={:?}",
            out.report.feasible, out.report.issues, out.report.charge_by_slot
        );
        let dps = out.report.elapsed_dps;
        assert!(
            (out.weight - dps).abs() <= 1e-2,
            "Limit LNS score ({}) must match raw elapsed DPS ({dps}) without unused-ult/press distortion",
            out.weight
        );
    }
}
