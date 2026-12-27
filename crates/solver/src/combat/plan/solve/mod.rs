mod context;
mod eval;
mod finalize;
mod loadout_opt;

pub(crate) use self::finalize::replay_combat;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatSolveRequest, CombatSolveResponse,
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, Elem, GearScope,
    InstructionActionKind, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode, TargetInput,
    TierKey, TierSolutionReport,
};
use crate::combat::build::domain::SlotChargeEnvelope;
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{MoveList, MoveTacticalRole, StartView, resolve_instruction_slot};
use crate::combat::plan::beam::{
    BurstPolishInput, SynthesizedProgram, polish_program_burst_on_squad,
};
use crate::combat::plan::report_primary_metric;
use crate::par_map;

use self::context::{SolveContext, clear_unlocked_consumables};
use self::eval::{
    DeepFinalistJob, FastScreenJob, ally_ults_after_primary_count, eval_beam_spec,
    eval_deep_finalist, eval_fast_screen, eval_pinned_hypothesis, has_high_sp_non_sp_dead_stall,
    polish_final_winner, try_weapon_upgrade_for_winner,
};
use self::finalize::{
    ALL_TIERS, ProgSigKey, WinningNative, build_final_tier_report, is_clean_report,
    select_tier_solution,
};
use self::loadout_opt::{LoadoutPass, LoadoutScore};

#[derive(Clone)]
struct ScreenedCandidate {
    clean: bool,
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

struct DisallowedEasyPoolForms {
    all: [smallvec::SmallVec<[&'static str; 2]>; 4],
    openers: [smallvec::SmallVec<[&'static str; 2]>; 4],
}

impl DisallowedEasyPoolForms {
    fn is_empty(&self) -> bool {
        self.all.iter().all(|v| v.is_empty())
    }
}

fn disallowed_easy_pool_prep_forms(
    squad: &[SquadSlotStatic],
    derived_policies: &[DerivedPolicyEntry],
) -> DisallowedEasyPoolForms {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    let mut all: [smallvec::SmallVec<[&'static str; 2]>; 4] =
        std::array::from_fn(|_| smallvec::SmallVec::new());
    let mut openers: [smallvec::SmallVec<[&'static str; 2]>; 4] =
        std::array::from_fn(|_| smallvec::SmallVec::new());
    for (idx, slot) in squad.iter().enumerate().take(4) {
        slot.kit.describe_moves(
            &slot.kit.initial_state(StartView { hot_start: false }),
            slot.probe_world_view(idx as u8, slot0_elem),
            &mut moves,
        );
        let mut disallowed_keys: smallvec::SmallVec<[&'static str; 2]> = smallvec::SmallVec::new();
        for mv in &moves.items {
            let is_low_cost_pool_prep = mv.action == InstructionActionKind::Battle
                && !matches!(mv.form_id, "" | "battle" | "combo" | "ult")
                && mv.sp_cost_milli > 0
                && mv.sp_cost_milli <= 25_000;
            if !is_low_cost_pool_prep {
                continue;
            }
            let preferred = mv.derived_policy_key.is_some_and(|pk| {
                derived_policies
                    .iter()
                    .rev()
                    .find(|p| p.key == pk)
                    .is_some_and(|p| p.mode == DerivedMovePolicyMode::Prefer)
            });
            if !preferred {
                all[idx].push(mv.form_id);
                openers[idx].push(mv.form_id);
                if let Some(pk) = mv.derived_policy_key {
                    disallowed_keys.push(pk);
                }
            }
        }
        if !disallowed_keys.is_empty() {
            for mv in &moves.items {
                if mv.tactical_role == MoveTacticalRole::ChainContinuation
                    && mv.waits_for_inflight_damage
                    && mv
                        .derived_policy_key
                        .is_some_and(|pk| disallowed_keys.contains(&pk))
                    && !all[idx].contains(&mv.form_id)
                {
                    all[idx].push(mv.form_id);
                }
            }
        }
    }
    DisallowedEasyPoolForms { all, openers }
}

fn program_has_disallowed_easy_pool_prep(
    squad: &[SquadSlotStatic],
    program: &[ProgramInstruction],
    disallowed: &DisallowedEasyPoolForms,
) -> bool {
    if disallowed.is_empty() {
        return false;
    }
    program.iter().any(|inst| {
        inst.action == InstructionActionKind::Battle
            && inst.form_id.as_deref().is_some_and(|fid| {
                resolve_instruction_slot(
                    squad,
                    inst.slot,
                    &inst.operator_id,
                    |s| s.slot,
                    |s| s.operator_id,
                )
                .is_some_and(|idx| idx < 4 && disallowed.all[idx].contains(&fid))
            })
    })
}

fn strip_disallowed_easy_pool_prep(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: &[ProgramInstruction],
    disallowed: &DisallowedEasyPoolForms,
) -> Vec<ProgramInstruction> {
    let mut out = Vec::with_capacity(program.len());
    let mut post_opener_combos: smallvec::SmallVec<[usize; 4]> = smallvec::SmallVec::new();
    let mut after_stripped_opener = false;
    for inst in program {
        if inst.action == InstructionActionKind::Battle
            && let Some(fid) = inst.form_id.as_deref()
            && let Some(idx) = resolve_instruction_slot(
                squad,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
            && idx < 4
            && disallowed.all[idx].contains(&fid)
        {
            if disallowed.openers[idx].contains(&fid) {
                after_stripped_opener = true;
            }
            continue;
        }
        if after_stripped_opener {
            after_stripped_opener = false;
            if inst.action == InstructionActionKind::Combo && inst.cue == CueConditionKind::OnReady
            {
                post_opener_combos.push(out.len());
            }
        }
        out.push(inst.clone());
    }
    if post_opener_combos.is_empty() || out.is_empty() {
        return out;
    }
    let mut stepper = crate::combat::engine::scheduler::SimStepper::new(
        squad, target, scenario, horizon_ms, ctrl_slot,
    );
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut repair_cursor = 0usize;
    for (idx, inst) in out.iter_mut().enumerate() {
        if repair_cursor < post_opener_combos.len() && post_opener_combos[repair_cursor] == idx {
            repair_cursor += 1;
            let mut trial = stepper.clone();
            if trial.step_instruction(idx, inst, &mut scratch) && !trial.any_blocked {
                stepper = trial;
            } else {
                let mut fs_inst = inst.clone();
                fs_inst.cue = CueConditionKind::AfterFinalStrike;
                fs_inst.cue_value = 1;
                let mut fs_trial = stepper.clone();
                if fs_trial.step_instruction(idx, &fs_inst, &mut scratch) && !fs_trial.any_blocked {
                    *inst = fs_inst;
                    stepper = fs_trial;
                } else {
                    stepper = trial;
                }
            }
        } else {
            let _ = stepper.step_instruction(idx, inst, &mut scratch);
        }
        if repair_cursor >= post_opener_combos.len() {
            break;
        }
    }
    out
}

fn program_has_disallowed_zsp_cancel(
    squad: &[SquadSlotStatic],
    program: &[ProgramInstruction],
    derived_policies: &[DerivedPolicyEntry],
) -> bool {
    let slot0_elem = squad
        .iter()
        .find(|s| s.slot == 0)
        .map_or(Elem::Physical, |s| s.panel.report.element);
    let mut moves = MoveList::default();
    let mut cancel_forms: [smallvec::SmallVec<[&'static str; 2]>; 4] =
        std::array::from_fn(|_| smallvec::SmallVec::new());
    for (idx, slot) in squad.iter().enumerate().take(4) {
        slot.kit.describe_moves(
            &slot.kit.initial_state(StartView { hot_start: false }),
            slot.probe_world_view(idx as u8, slot0_elem),
            &mut moves,
        );
        for mv in &moves.items {
            if mv.action == InstructionActionKind::Battle
                && mv.sp_cost_milli == 0
                && mv.ergonomics_cost >= 18
            {
                let allowed = mv.derived_policy_key.is_some_and(|pk| {
                    derived_policies
                        .iter()
                        .rev()
                        .find(|p| p.key == pk)
                        .is_some_and(|p| {
                            matches!(
                                p.mode,
                                DerivedMovePolicyMode::Prefer | DerivedMovePolicyMode::OncePerRound
                            )
                        })
                });
                if !allowed {
                    cancel_forms[idx].push(mv.form_id);
                }
            }
        }
    }
    if cancel_forms.iter().all(|v| v.is_empty()) {
        return false;
    }
    program.iter().any(|inst| {
        inst.action == InstructionActionKind::Battle
            && inst.form_id.as_deref().is_some_and(|fid| {
                resolve_instruction_slot(
                    squad,
                    inst.slot,
                    &inst.operator_id,
                    |s| s.slot,
                    |s| s.operator_id,
                )
                .is_some_and(|idx| idx < 4 && cancel_forms[idx].contains(&fid))
            })
    })
}

impl ScreenedCandidate {
    fn program_key(&self) -> ProgSigKey {
        ProgSigKey {
            hyp_idx: self.hyp_idx as u8,
            ctrl_slot: self.ctrl_slot,
            program: self.program.clone(),
        }
    }
}

fn primary_stance_candidates<'a>(
    ctx: &'a SolveContext<'_>,
    screened: &'a [ScreenedCandidate],
    incumbent_hyp_idx: usize,
    incumbent_ctrl_slot: u8,
) -> impl Iterator<Item = &'a ScreenedCandidate> {
    let mut seen = FxHashSet::default();
    if ctx.prepared_hyps[incumbent_hyp_idx]
        .seed_squad
        .get(usize::from(incumbent_ctrl_slot))
        .is_some_and(|s| s.role == ResolvedRole::PrimaryCore)
    {
        let inc_hyp = &ctx.hypotheses[incumbent_hyp_idx];
        seen.insert((inc_hyp.stances, inc_hyp.roles));
    }
    screened.iter().filter(move |entry| {
        let hyp = &ctx.hypotheses[entry.hyp_idx];
        let min_ok = screened
            .first()
            .is_none_or(|top| !top.clean || entry.rank_val >= top.rank_val * 0.72);
        min_ok
            && ctx.prepared_hyps[entry.hyp_idx].seed_squad[entry.ctrl_slot as usize].role
                == ResolvedRole::PrimaryCore
            && seen.insert((hyp.stances, hyp.roles))
    })
}

#[derive(Clone, Default)]
struct BeamCandidates {
    branches: FxHashMap<(usize, u8, TierKey), BeamBranch>,
}

#[derive(Clone, Default)]
struct BeamBranch {
    programs: Vec<SynthesizedProgram>,
    easy_stripped_programs: Vec<SynthesizedProgram>,
    stripped_std_cursor: usize,
    seed_envelopes_run: Vec<[SlotChargeEnvelope; 4]>,
    consumable_envelopes_run: Vec<[SlotChargeEnvelope; 4]>,
}

type FastScreenCache = FxHashMap<ProgSigKey, (Vec<ProgramInstruction>, f64, bool, bool)>;

#[derive(PartialEq, Eq)]
struct SlotGearSig {
    weapon_id: String,
    equip_ids: [String; 4],
    tactical_item_id: Option<String>,
    prebattle_potion_id: Option<String>,
}

struct TierSearch<'a> {
    beams: &'a BeamCandidates,
    sims_evaluated: u32,
    reusable_screen_cache: Option<&'a FastScreenCache>,
    fast_screen_cache: FastScreenCache,
    deep_finalist_cache: FxHashMap<ProgSigKey, WinningNative>,
}

impl BeamCandidates {
    fn synth_tier_for(ctx: &SolveContext<'_>, tier: TierKey, hyp_idx: usize) -> TierKey {
        if tier == TierKey::Standard && !ctx.prepared_hyps[hyp_idx].has_zsp_cancel {
            TierKey::Limit
        } else {
            tier
        }
    }

    fn candidates_for(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> Vec<&SynthesizedProgram> {
        let prep = &ctx.prepared_hyps[hyp_idx];
        let synth_tier = Self::synth_tier_for(ctx, tier, hyp_idx);
        let bkey = (hyp_idx, ctrl_slot, synth_tier);
        let mut candidates = self
            .branches
            .get(&bkey)
            .map(|branch| branch.programs.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        if tier == TierKey::Easy {
            if let Some(easy_branch) = self.branches.get(&bkey) {
                candidates.extend(&easy_branch.easy_stripped_programs);
            }
            let any_isomorphic_easy = ctx.req.scenario == ScenarioMode::Sustained
                && self.branches.iter().any(|(&(_, _, st), b)| {
                    st == TierKey::Easy
                        && b.programs.iter().chain(&b.easy_stripped_programs).any(|c| {
                            finalize::is_isomorphic_easy_loop(
                                &c.program,
                                c.charge_repeat_count,
                                c.has_tail_variation,
                            )
                        })
                });
            let any_periodic_easy = any_isomorphic_easy
                || (ctx.req.scenario == ScenarioMode::Sustained
                    && self.branches.iter().any(|(&(_, _, st), b)| {
                        st == TierKey::Easy
                            && b.programs.iter().chain(&b.easy_stripped_programs).any(|c| {
                                finalize::is_memorizable_easy_charge(
                                    &c.program,
                                    c.charge_repeat_count,
                                    c.has_tail_variation,
                                )
                            })
                    }));
            let disallowed =
                disallowed_easy_pool_prep_forms(&prep.seed_squad, &ctx.req.derived_policies);
            let std_st = Self::synth_tier_for(ctx, TierKey::Standard, hyp_idx);
            if let Some(std_cands) = self.branches.get(&(hyp_idx, ctrl_slot, std_st)) {
                for c in &std_cands.programs {
                    let qualifies = if any_isomorphic_easy {
                        finalize::is_isomorphic_easy_loop(
                            &c.program,
                            c.charge_repeat_count,
                            c.has_tail_variation,
                        )
                    } else {
                        finalize::is_memorizable_easy_charge(
                            &c.program,
                            c.charge_repeat_count,
                            c.has_tail_variation,
                        )
                    };
                    if (!any_periodic_easy || qualifies || c.preferred_count > 0)
                        && (!c.has_zero_sp_cancel || c.preferred_count > 0)
                        && !program_has_disallowed_easy_pool_prep(
                            &prep.seed_squad,
                            &c.program,
                            &disallowed,
                        )
                    {
                        candidates.push(c);
                    }
                }
            }
            if any_isomorphic_easy {
                candidates.retain(|c| {
                    c.preferred_count > 0
                        || finalize::is_isomorphic_easy_loop(
                            &c.program,
                            c.charge_repeat_count,
                            c.has_tail_variation,
                        )
                });
            } else if any_periodic_easy {
                candidates.retain(|c| {
                    c.preferred_count > 0
                        || finalize::is_memorizable_easy_charge(
                            &c.program,
                            c.charge_repeat_count,
                            c.has_tail_variation,
                        )
                });
            }
        }
        if tier == TierKey::Limit
            && (prep.has_zsp_cancel || ctx.req.scenario == ScenarioMode::Sustained)
            && let Some(std_cands) = self.branches.get(&(hyp_idx, ctrl_slot, TierKey::Standard))
        {
            candidates.extend(&std_cands.programs);
        }
        if matches!(tier, TierKey::Standard | TierKey::Limit)
            && ctx.req.scenario == ScenarioMode::Sustained
            && (prep.seed_squad.len() == 1
                || (ctx.req.gear_scope != GearScope::LockedOnly
                    && prep.seed_squad[ctrl_slot as usize].role != ResolvedRole::PureSupport))
            && let Some(easy_cands) = self.branches.get(&(hyp_idx, ctrl_slot, TierKey::Easy))
        {
            candidates.extend(&easy_cands.programs);
        }
        if ctx.req.auto_consumables {
            candidates.sort_by(|a, b| b.eval_score.total_cmp(&a.eval_score));
            let mut seen = FxHashSet::default();
            candidates.retain(|candidate| seen.insert(candidate.program.as_slice()));
        }
        candidates
    }

    fn ensure_beams_for_tiers(
        &mut self,
        ctx: &SolveContext<'_>,
        fixed: Option<(&SolveContext<'_>, &[WinningNative])>,
    ) {
        let mut specs = Vec::new();
        let mut seen = FxHashSet::default();
        let has_natural_hyp = ctx
            .prepared_hyps
            .iter()
            .any(|p| !p.has_promoted_subcore && !p.ctrl_candidates.is_empty());
        for tier in ALL_TIERS {
            for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = Self::synth_tier_for(ctx, tier, hyp_idx);
                    let bkey = (hyp_idx, ctrl_slot, synth_tier);
                    if !seen.insert(bkey) {
                        continue;
                    }
                    let extending = fixed.is_some() && self.branches.contains_key(&bkey);
                    let is_auto_pure_support_ctrl = ctx.req.gear_scope != GearScope::LockedOnly
                        && ctx.req.pinned_main_control.is_none()
                        && prep.seed_squad.len() > 1
                        && prep.seed_squad[ctrl_slot as usize].role == ResolvedRole::PureSupport;
                    if is_auto_pure_support_ctrl
                        && (fixed.is_some() || (prep.has_promoted_subcore && has_natural_hyp))
                    {
                        continue;
                    }
                    if ctx.req.pinned_main_control.is_none()
                        && prep.seed_squad.len() > 1
                        && let Some((_, base_winners)) = fixed
                    {
                        if prep.has_promoted_subcore
                            && has_natural_hyp
                            && (synth_tier == TierKey::Easy
                                || prep.seed_squad[ctrl_slot as usize].role
                                    != ResolvedRole::PrimaryCore)
                        {
                            continue;
                        }
                        if synth_tier == TierKey::Easy {
                            let is_base_easy_ctrl = base_winners
                                .first()
                                .is_some_and(|w| w.ctrl_slot == ctrl_slot);
                            if prep.seed_squad[ctrl_slot as usize].role != ResolvedRole::PrimaryCore
                                && !is_base_easy_ctrl
                            {
                                continue;
                            }
                        }
                        let has_rejected_auto_subcore_stance = !base_winners.is_empty()
                            && prep
                                .seed_squad
                                .iter()
                                .any(|s| s.role == ResolvedRole::PrimaryCore)
                            && prep.seed_squad.iter().any(|s| {
                                let fslot = s.slot as usize;
                                s.role == ResolvedRole::SubCore
                                    && ctx.req.squad[fslot].role_intent == RoleIntent::Auto
                                    && ctx.squad_template.slots[fslot]
                                        .as_ref()
                                        .is_some_and(|t| t.kits_by_stance.len() > 1)
                                    && !base_winners.iter().any(|w| {
                                        ctx.hypotheses[w.hyp_idx].stances[fslot]
                                            == ctx.hypotheses[hyp_idx].stances[fslot]
                                    })
                            });
                        if has_rejected_auto_subcore_stance {
                            continue;
                        }
                    }
                    if extending
                        && fixed.is_some_and(|(base, _)| {
                            let prev = &base.prepared_hyps[hyp_idx];
                            prep.envelopes == prev.envelopes
                                || ctx.req.scenario == ScenarioMode::HotBurst
                        })
                    {
                        continue;
                    }
                    let branch = self.branches.entry(bkey).or_default();
                    let mut envelopes = Vec::new();
                    // Also explore loops that close without borrowing charge
                    // from a weapon swap or a consumable. Easy already partitions
                    // zero-charge self-funded templates in one pass and does not
                    // consume envelope slope overrides during template search.
                    let run_seed_envelope = fixed.is_none()
                        && synth_tier != TierKey::Easy
                        && ctx.req.scenario == ScenarioMode::Sustained
                        && ((prep.has_promoted_subcore && !ctx.req.auto_consumables)
                            || ((ctx.req.gear_scope == GearScope::LockedOnly
                                || prep.ctrl_candidates.len() == 1
                                || prep.seed_squad[ctrl_slot as usize].role
                                    != ResolvedRole::PureSupport)
                                && prep
                                    .envelopes
                                    .iter()
                                    .zip(prep.seed_envelopes)
                                    .any(|(a, b)| a.max_eff > b.max_eff + 1e-4)));
                    let promoted_subcore_env = (prep.has_promoted_subcore
                        && (fixed.is_none() || !has_natural_hyp)
                        && synth_tier != TierKey::Easy
                        && ctx.req.scenario == ScenarioMode::Sustained
                        && !ctx.req.auto_consumables
                        && ctx.req.gear_scope != GearScope::LockedOnly)
                        .then(|| {
                            let mut env = prep.envelopes;
                            let hyp = &ctx.hypotheses[hyp_idx];
                            for (dense, member) in prep.seed_squad.iter().enumerate() {
                                if hyp.promoted_from_subcore[member.slot as usize] {
                                    env[dense].mild_slope = 0.12;
                                    env[dense].steep_slope = 0.38;
                                }
                            }
                            env
                        });
                    for envelope in std::iter::once(prep.envelopes)
                        .chain(promoted_subcore_env)
                        .chain(run_seed_envelope.then_some(prep.seed_envelopes))
                    {
                        // The unassisted squad is shared across both search phases.
                        if !branch.seed_envelopes_run.contains(&envelope) {
                            branch.seed_envelopes_run.push(envelope);
                            envelopes.push(envelope);
                        }
                    }
                    // Easy already screens Standard's eligible trajectories with its own
                    // charge and safety margins across all scenarios; pure-support
                    // controllers also skip duplicate consumable-seed beam runs when a
                    // core controller candidate is available.
                    let shares_assisted_beam = synth_tier == TierKey::Easy
                        || (prep.ctrl_candidates.len() > 1
                            && prep.seed_squad[ctrl_slot as usize].role
                                == ResolvedRole::PureSupport);
                    let run_consumable_seeds = !shares_assisted_beam
                        && !prep.consumable_seeds.is_empty()
                        && !branch.consumable_envelopes_run.contains(&prep.envelopes);
                    if run_consumable_seeds {
                        branch.consumable_envelopes_run.push(prep.envelopes);
                    }
                    if !envelopes.is_empty() || run_consumable_seeds {
                        specs.push((bkey, envelopes, run_consumable_seeds));
                    }
                }
            }
        }
        let results = par_map(
            &specs,
            |&((hyp_idx, ctrl_slot, synth_tier), ref envelopes, run_consumable_seeds)| {
                eval_beam_spec(
                    ctx,
                    hyp_idx,
                    ctrl_slot,
                    synth_tier,
                    envelopes,
                    run_consumable_seeds,
                )
            },
        );
        for ((bkey, _, _), programs) in specs.into_iter().zip(results) {
            self.branches
                .get_mut(&bkey)
                .unwrap()
                .programs
                .extend(programs);
        }
        // Also populate stripped copies of Standard trajectories that used low-cost pool-prep
        // moves into Easy's branch so Easy can evaluate the clean pool-free route under its own
        // +9% charge cushion and >= 1.0s slack margin without ever emitting pool-prep presses.
        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            let disallowed =
                disallowed_easy_pool_prep_forms(&prep.seed_squad, &ctx.req.derived_policies);
            if disallowed.is_empty() {
                continue;
            }
            let std_st = Self::synth_tier_for(ctx, TierKey::Standard, hyp_idx);
            for &ctrl_slot in &prep.ctrl_candidates {
                let start_cursor = self
                    .branches
                    .get(&(hyp_idx, ctrl_slot, TierKey::Easy))
                    .map_or(0, |b| b.stripped_std_cursor);
                let Some((total_std_len, std_progs)) =
                    self.branches.get(&(hyp_idx, ctrl_slot, std_st)).map(|b| {
                        (
                            b.programs.len(),
                            b.programs.get(start_cursor..).unwrap_or_default().to_vec(),
                        )
                    })
                else {
                    continue;
                };
                let easy_branch = self
                    .branches
                    .entry((hyp_idx, ctrl_slot, TierKey::Easy))
                    .or_default();
                easy_branch.stripped_std_cursor = total_std_len;
                for c in std_progs {
                    if (!c.has_zero_sp_cancel || c.preferred_count > 0)
                        && program_has_disallowed_easy_pool_prep(
                            &prep.seed_squad,
                            &c.program,
                            &disallowed,
                        )
                    {
                        let stripped = strip_disallowed_easy_pool_prep(
                            &prep.seed_squad,
                            &ctx.req.target,
                            ctx.req.scenario,
                            ctx.horizon_ms,
                            ctrl_slot,
                            &c.program,
                            &disallowed,
                        );
                        if !stripped.is_empty()
                            && !easy_branch.programs.iter().any(|p| p.program == stripped)
                            && !easy_branch
                                .easy_stripped_programs
                                .iter()
                                .any(|p| p.program == stripped)
                        {
                            let mut clone = c;
                            clone.program = stripped;
                            clone.eval_score *= 0.96;
                            easy_branch.easy_stripped_programs.push(clone);
                        }
                    }
                }
            }
        }
    }
}

impl TierSearch<'_> {
    fn ensure_fast_screen_for_tier(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        exhaustive: bool,
    ) {
        let mut jobs = Vec::new();
        let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.beams.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && cand.preferred_count == 0
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program.clone(),
                    };
                    if self.fast_screen_cache.contains_key(&skey) {
                        continue;
                    }
                    if queued.insert(skey.clone()) {
                        jobs.push(FastScreenJob {
                            beam_score: cand.eval_score,
                            skey,
                            tier,
                        });
                    }
                }
            }
        }
        if jobs.is_empty() {
            return;
        }
        // All controllers and stance/primary branches have already run a real
        // beam. Adapt the best trajectories globally plus each branch's best
        // before spending the remaining gear search on an infeasible tier.
        if !exhaustive && (ctx.req.gear_scope != GearScope::LockedOnly || ctx.req.auto_consumables)
        {
            jobs.sort_by(|a, b| b.beam_score.total_cmp(&a.beam_score));
            let mut counts = FxHashMap::default();
            let mut seen_role_stance_ctrl = FxHashSet::default();
            let top_beam_score = jobs[0].beam_score;
            let leading_pair = (jobs[0].skey.hyp_idx, jobs[0].skey.ctrl_slot);
            let mut rank = 0;
            let (top_global, lead_cap, prim_cap) = if ctx.req.auto_consumables {
                (3, 4, 2)
            } else if tier == TierKey::Easy {
                (8, 24, 14)
            } else {
                (8, 24, 10)
            };
            jobs.retain(|job| {
                rank += 1;
                let pair = (job.skey.hyp_idx, job.skey.ctrl_slot);
                let count = counts.entry(pair).or_insert(0);
                *count += 1;
                let hyp = &ctx.hypotheses[pair.0 as usize];
                let prep = &ctx.prepared_hyps[pair.0 as usize];
                let ctrl = &prep.seed_squad[pair.1 as usize];
                let first_for_role_stance =
                    seen_role_stance_ctrl.insert((hyp.stances, hyp.roles, pair.1));
                let keep_branch_seed = if ctx.req.auto_consumables {
                    first_for_role_stance
                        && (prep.ctrl_candidates.len() == 1
                            || (ctrl.role == ResolvedRole::PrimaryCore
                                && job.beam_score >= top_beam_score * 0.88)
                            || job.beam_score >= top_beam_score * 0.93)
                } else if tier == TierKey::Easy && ctrl.role != ResolvedRole::PureSupport {
                    *count <= 2
                } else if tier == TierKey::Limit && ctx.req.gear_scope == GearScope::LockedOnly {
                    *count <= 3
                } else {
                    *count == 1
                };
                keep_branch_seed
                    || rank <= top_global
                    || (pair == leading_pair && *count <= lead_cap)
                    || (!ctx.req.auto_consumables
                        && ctrl.role == ResolvedRole::PrimaryCore
                        && *count <= prim_cap)
                    || (ctx.req.auto_consumables
                        && first_for_role_stance
                        && ctrl.role == ResolvedRole::PrimaryCore
                        && *count <= prim_cap
                        && job.beam_score >= top_beam_score * 0.88)
            });
            if ctx.req.auto_consumables && jobs.len() > 6 {
                jobs.truncate(6);
            }
        }
        if let Some(reusable) = self.reusable_screen_cache {
            jobs.retain(|job| {
                if let Some(cached) = reusable.get(&job.skey)
                    && cached.3
                {
                    self.fast_screen_cache
                        .entry(job.skey.clone())
                        .or_insert_with(|| cached.clone());
                    false
                } else {
                    true
                }
            });
            if jobs.is_empty() {
                return;
            }
        }
        let outcomes = par_map(&jobs, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache.entry(out.skey).or_insert((
                out.program,
                out.score,
                out.clean,
                out.reusable_across_weapons,
            ));
        }
    }

    fn rank_screened_for_tier(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
    ) -> Vec<ScreenedCandidate> {
        let req = ctx.req;
        let mut global_screened = Vec::new();

        for (hyp_idx, prep) in ctx.prepared_hyps.iter().enumerate() {
            for &ctrl_slot in &prep.ctrl_candidates {
                for cand in self.beams.candidates_for(ctx, tier, hyp_idx, ctrl_slot) {
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && cand.preferred_count == 0
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        program: cand.program.clone(),
                    };
                    let Some((ad_prog, ad_dps, clean, _)) = self.fast_screen_cache.get(&skey)
                    else {
                        continue;
                    };
                    let ad_dps = *ad_dps;
                    let explicit_sub_ults = if tier == TierKey::Limit {
                        0
                    } else {
                        req.squad
                            .iter()
                            .enumerate()
                            .take(4)
                            .filter(|(si, inp)| {
                                inp.role_intent == RoleIntent::SubCore
                                    && ad_prog.iter().any(|p| {
                                        p.slot as usize == *si
                                            && p.action == InstructionActionKind::Ultimate
                                    })
                            })
                            .count()
                    };
                    let ranked_dps = finalize::preference_score(
                        ad_dps * (1.0 + 0.14 * explicit_sub_ults as f64),
                        cand.preferred_count,
                    );
                    let memorizable = finalize::is_memorizable_easy_charge(
                        ad_prog,
                        cand.charge_repeat_count,
                        cand.has_tail_variation,
                    );
                    let isomorphic = finalize::is_isomorphic_easy_loop(
                        ad_prog,
                        cand.charge_repeat_count,
                        cand.has_tail_variation,
                    );
                    let rank_val = match tier {
                        TierKey::Easy => {
                            let mut mult =
                                if req.scenario == ScenarioMode::Sustained && !memorizable {
                                    0.82
                                } else if req.scenario == ScenarioMode::Sustained && !isomorphic {
                                    0.94
                                } else {
                                    1.0
                                };
                            if req.scenario == ScenarioMode::Sustained {
                                let has_core = prep
                                    .seed_squad
                                    .iter()
                                    .any(|s| s.role != ResolvedRole::PureSupport);
                                if has_core
                                    && req.pinned_main_control.is_none()
                                    && prep.seed_squad[ctrl_slot as usize].role
                                        == ResolvedRole::PureSupport
                                {
                                    mult *= 0.82;
                                }
                                let uncast_sub = prep
                                    .seed_squad
                                    .iter()
                                    .filter(|s| {
                                        (s.role == ResolvedRole::SubCore
                                            || s.kit.build_profile().can_flex_to_core)
                                            && !ad_prog.iter().any(|p| {
                                                p.slot == s.slot
                                                    && p.action == InstructionActionKind::Ultimate
                                            })
                                    })
                                    .count();
                                if uncast_sub > 0 {
                                    mult *= 0.90_f64.powi(uncast_sub as i32);
                                }
                            }
                            ranked_dps * mult - (ad_prog.len() as f64) * 45.0
                        }
                        TierKey::Standard => ranked_dps - (ad_prog.len() as f64) * 18.0,
                        TierKey::Limit => ranked_dps,
                    };
                    global_screened.push(ScreenedCandidate {
                        clean: *clean,
                        rank_val,
                        hyp_idx,
                        ctrl_slot,
                        program: ad_prog.clone(),
                    });
                }
            }
        }
        global_screened.sort_by(|a, b| b.rank_val.total_cmp(&a.rank_val));
        // Compare the strongest primary-controlled route with other controllers.
        if let Some(i) = global_screened.iter().position(|entry| {
            ctx.prepared_hyps[entry.hyp_idx].seed_squad[entry.ctrl_slot as usize].role
                == ResolvedRole::PrimaryCore
        }) && i >= 2
            && global_screened[i].rank_val >= global_screened[0].rank_val * 0.90
        {
            global_screened[1..=i].rotate_right(1);
        }
        global_screened
    }

    fn run_deep_finalists(
        &mut self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        screened: &[ScreenedCandidate],
    ) -> Option<WinningNative> {
        let top_screen_val = screened.first().map(|x| x.rank_val).unwrap_or(0.0);
        // When another controller is effectively tied, leave room for a
        // second route from the leading branch as well as the challenger.
        let competing_controllers = screened
            .get(1)
            .is_some_and(|second| second.ctrl_slot != screened[0].ctrl_slot);
        let close_race = competing_controllers && screened[1].rank_val >= top_screen_val * 0.98;
        let min_rank = top_screen_val
            * if tier == TierKey::Standard && competing_controllers && !close_race {
                0.98
            } else {
                0.90
            };
        let fin_cap = if ctx.req.auto_consumables {
            1
        } else if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
            4
        } else if close_race {
            3
        } else {
            2
        };
        let mut cursor = 0usize;
        let mut order: Vec<_> = screened.iter().collect();
        let mut seen_fin_keys: Vec<ProgSigKey> = Vec::with_capacity(4);
        let mut best_native: Option<WinningNative> = None;
        let mut alternate_stances = Vec::new();
        if ctx.req.gear_scope == GearScope::WeaponsAndEquips
            && let Some(first) = screened.first()
        {
            alternate_stances.extend(
                primary_stance_candidates(ctx, screened, first.hyp_idx, first.ctrl_slot)
                    .map(ScreenedCandidate::program_key),
            );
        }

        loop {
            let mut candidates = Vec::new();
            // If the first finalists cannot provide a clean, warning-free solution,
            // compare up to one additional pair of routes so a clean winner can emerge.
            let recovering = best_native.as_ref().is_some_and(|w| {
                !is_clean_report(&w.report)
                    || w.report.cues.iter().any(|c| c.coverage_warning.is_some())
            });
            while cursor < order.len() {
                let entry = order[cursor];
                if !recovering
                    && (seen_fin_keys.len() >= fin_cap
                        || (!seen_fin_keys.is_empty() && entry.rank_val < min_rank))
                {
                    break;
                }
                if recovering {
                    let max_recovery_fin = if ctx.req.auto_consumables && entry.clean {
                        fin_cap + 4
                    } else {
                        fin_cap + 2
                    };
                    if seen_fin_keys.len() >= max_recovery_fin
                        || (!entry.clean && entry.rank_val < top_screen_val * 0.85)
                    {
                        break;
                    }
                }

                cursor += 1;
                let dkey = entry.program_key();
                if seen_fin_keys.contains(&dkey) {
                    continue;
                }
                seen_fin_keys.push(dkey.clone());

                candidates.push(dkey);

                // Compare a high-scoring repair with a clean fallback.
                if recovering && candidates.len() == 2 {
                    break;
                }
            }

            if candidates.is_empty() {
                break;
            }

            // Other primary stances will get a weapon comparison after this
            // shortlist. Evaluate their routes alongside the first batch.
            let mut queued = FxHashSet::default();
            let batch: Vec<_> = candidates
                .iter()
                .chain(&alternate_stances)
                .filter(|&key| !self.deep_finalist_cache.contains_key(key) && queued.insert(key))
                .collect();
            let outcomes = par_map(&batch, |key| {
                eval_deep_finalist(
                    ctx,
                    &DeepFinalistJob {
                        tier,
                        hyp_idx: key.hyp_idx as usize,
                        ctrl_slot: key.ctrl_slot,
                        cand_prog: &key.program,
                    },
                )
            });
            self.sims_evaluated += outcomes.iter().map(|out| out.sims).sum::<u32>();
            for (key, out) in batch.into_iter().zip(outcomes) {
                self.deep_finalist_cache.insert(key.clone(), out.winner);
            }
            alternate_stances.clear();
            for key in candidates {
                let winner = &self.deep_finalist_cache[&key];
                if best_native.as_ref().is_none_or(|prev| {
                    (
                        winner.report.feasible,
                        finalize::preference_score(winner.obj, winner.preferred_count),
                    ) > (
                        prev.report.feasible,
                        finalize::preference_score(prev.obj, prev.preferred_count),
                    )
                }) {
                    best_native = Some(winner.clone());
                }
            }
            // Advancing an Ultimate can repair an audit on a stronger route.
            // Keep that route in the recovery batch alongside a clean screen.
            if !recovering
                && cursor + 1 < order.len()
                && best_native.as_ref().is_some_and(|w| {
                    !is_clean_report(&w.report)
                        || w.report.cues.iter().any(|c| c.coverage_warning.is_some())
                })
            {
                order[cursor + 1..].sort_by_key(|entry| !entry.clean);
            }
        }

        best_native.map(|winner| eval::refine_finalist(ctx, winner, &mut self.sims_evaluated))
    }
}

fn solve_pinned_program(
    ctx: &SolveContext<'_>,
    sims_evaluated: &mut u32,
) -> Option<TierSolutionReport> {
    let req = ctx.req;
    let program = req.pinned_program.as_ref()?;
    let mut results = Vec::new();
    let panels = crate::combat::build::panel::compute_squad_panels(&req.squad);
    // Keep the user's executable loadout in contention. A stance conflict
    // can prevent search, but never prevents direct manual replay.
    if !req.auto_consumables
        && (ctx.hypotheses.is_empty()
            || req.gear_scope == GearScope::LockedOnly
            || (ctx.hypotheses.iter().any(|hyp| {
                panels.iter().enumerate().take(4).all(|(idx, p)| {
                    p.as_ref()
                        .is_none_or(|p| hyp.stances[idx] == p.report.stance_id)
                })
            }) && req.squad.iter().zip(&panels).all(|(slot, panel)| {
                panel.as_ref().is_none_or(|p| {
                    crate::combat::build::domain::panel_satisfies_suit_lock(slot, p)
                })
            })))
    {
        let (roles, _, _) = crate::combat::build::roles::resolve_squad_roles(&req.squad, &panels);
        let squad = crate::combat::engine::world::compile_squad_static(&req.squad, &panels, &roles);
        for ctrl in crate::combat::plan::contract::select_controller_candidates(
            &squad,
            req.pinned_main_control.as_deref(),
        ) {
            let replay = replay_combat(&CombatReplayRequest {
                tier: None,
                resolved_roles: None,
                squad: req.squad.clone(),
                target: req.target.clone(),
                scenario: req.scenario,
                timed_seconds: req.timed_seconds,
                main_control_operator_id: squad[ctrl as usize].operator_id.to_owned(),
                program: program.clone(),
                benchmark_program: None,
            });
            if let Some(report) = replay.report {
                results.push((report, 1));
            }
        }
    }
    let optimize = |search: &SolveContext<'_>| {
        let jobs: Vec<_> = search
            .prepared_hyps
            .iter()
            .enumerate()
            .flat_map(|(i, prep)| prep.ctrl_candidates.iter().map(move |&ctrl| (i, ctrl)))
            .collect();
        par_map(&jobs, |&(i, ctrl)| {
            eval_pinned_hypothesis(search, &req.squad, i, ctrl)
        })
    };
    if req.gear_scope != GearScope::LockedOnly || req.auto_consumables {
        results.extend(optimize(ctx));
    }
    let mut select = |mut best: Option<TierSolutionReport>,
                      results: Vec<(TierSolutionReport, u32)>| {
        for (rep, sims) in results {
            *sims_evaluated += sims;
            if best.as_ref().is_none_or(|prev| {
                pinned_score(req.scenario, &rep) > pinned_score(req.scenario, prev)
            }) {
                best = Some(rep);
            }
        }
        best
    };
    let best = select(None, results)?;
    if req.gear_scope == GearScope::WeaponsAndEquips
        && best.squad_loadout.iter().any(|s| s.changed_weapon)
        && req
            .squad
            .iter()
            .any(|s| !s.is_empty_slot() && s.equip_locked.contains(&false))
    {
        // The cold start with the winning weapons can converge to a different
        // suit than the warm coordinate search. Compare both on the same axis.
        let mut fixed = req.clone();
        fixed.gear_scope = GearScope::KeepWeapons;
        for slot in &best.squad_loadout {
            fixed.squad[slot.slot as usize]
                .weapon_id
                .clone_from(&slot.weapon_id);
        }
        let fixed_ctx = SolveContext::build(&fixed).expect("the winning squad is nonempty");
        return select(Some(best), optimize(&fixed_ctx));
    }
    Some(best)
}

fn pinned_score(scenario: ScenarioMode, report: &TierSolutionReport) -> LoadoutScore {
    LoadoutScore::from_execution(
        report.feasible,
        report
            .cues
            .iter()
            .filter(|c| c.blocked_reason.is_none())
            .count(),
        &report.charge_by_slot,
        report_primary_metric(scenario, report),
    )
}

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let baseline_req = req.auto_consumables.then(|| {
        let mut baseline = req.clone();
        baseline.auto_consumables = false;
        baseline
            .squad
            .iter_mut()
            .for_each(clear_unlocked_consumables);
        baseline
    });
    let mut ctx = match SolveContext::build(baseline_req.as_ref().unwrap_or(req)) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };

    let mut sims_evaluated = 0;
    let mut pinned_solution = solve_pinned_program(&ctx, &mut sims_evaluated);
    let mut beams = BeamCandidates::default();
    let mut expanded_beams = BeamCandidates::default();
    // Screening and tier objectives can rank a new rotation ahead of the
    // baseline on safety or complexity. Retain each baseline winner so the
    // assisted search can only raise that tier's damage metric.
    let mut winners = search_rotations(&ctx, &mut beams, &mut expanded_beams, &mut sims_evaluated);
    if req.auto_consumables
        && req.squad.iter().take(4).any(|slot| {
            !slot.is_empty_slot() && (!slot.tactical_item_locked || !slot.prebattle_potion_locked)
        })
    {
        ctx.enable_consumables(req);
        if let Some(assisted) = solve_pinned_program(&ctx, &mut sims_evaluated)
            && pinned_solution.as_ref().is_none_or(|base| {
                pinned_score(req.scenario, &assisted) > pinned_score(req.scenario, base)
            })
        {
            pinned_solution = Some(assisted);
        }
        let assisted = if req.gear_scope == GearScope::WeaponsAndEquips {
            // The expanded screen can favor rotations which depend on a
            // weapon swap. Keep the best assisted incumbent loadouts in
            // contention for the final weapon comparison.
            let mut fixed_request = req.clone();
            fixed_request.gear_scope = GearScope::KeepWeapons;
            let fixed = ctx.keep_weapons(&fixed_request);
            beams.ensure_beams_for_tiers(&fixed, None);
            let mut incumbent = solve_tiers(&fixed, &beams, &[], None, &mut sims_evaluated).0;
            for (candidate, expanded) in incumbent.iter_mut().zip(&winners) {
                if better_winner(req.scenario, expanded, candidate) {
                    candidate.clone_from(expanded);
                }
            }
            expanded_beams.clone_from(&beams);
            expanded_beams.ensure_beams_for_tiers(&ctx, Some((&fixed, &incumbent)));
            solve_tiers(&ctx, &expanded_beams, &incumbent, None, &mut sims_evaluated).0
        } else {
            beams.ensure_beams_for_tiers(&ctx, None);
            solve_tiers(&ctx, &beams, &winners, None, &mut sims_evaluated).0
        };
        for (idx, candidate) in assisted.into_iter().enumerate() {
            if let Some(base) = winners.get_mut(idx) {
                if better_winner_checked(&ctx, &candidate, base, &mut sims_evaluated) {
                    *base = candidate;
                }
            } else {
                winners.push(candidate);
            }
        }
        enforce_upward_tier_monotonicity(&ctx, &mut winners, &mut sims_evaluated);
    }
    let mut tiers_out = if winners.len() == ALL_TIERS.len() {
        par_map(&winners, |spec| build_final_tier_report(&ctx, spec))
    } else {
        Vec::new()
    };

    // Preserve pre-selected unlocked consumables in contention so enabling
    // `auto_consumables` can never drop below solving with those consumables kept.
    let has_unlocked_preselected = req.auto_consumables
        && req.squad.iter().take(4).any(|slot| {
            !slot.is_empty_slot()
                && ((!slot.tactical_item_locked && slot.tactical_item_id.is_some())
                    || (!slot.prebattle_potion_locked && slot.prebattle_potion_id.is_some()))
        });
    if has_unlocked_preselected {
        let mut incumbent_req = req.clone();
        incumbent_req.auto_consumables = false;
        if let Ok(inc_ctx) = SolveContext::build(&incumbent_req) {
            if let Some(inc_pinned) = solve_pinned_program(&inc_ctx, &mut sims_evaluated)
                && pinned_solution.as_ref().is_none_or(|cur| {
                    pinned_score(req.scenario, &inc_pinned) > pinned_score(req.scenario, cur)
                })
            {
                pinned_solution = Some(inc_pinned);
            }
            let mut inc_beams = BeamCandidates::default();
            let mut inc_expanded = BeamCandidates::default();
            let inc_winners = search_rotations(
                &inc_ctx,
                &mut inc_beams,
                &mut inc_expanded,
                &mut sims_evaluated,
            );
            if inc_winners.len() == ALL_TIERS.len() {
                if tiers_out.len() != ALL_TIERS.len() {
                    tiers_out =
                        par_map(&inc_winners, |spec| build_final_tier_report(&inc_ctx, spec));
                } else {
                    let mut adopted_inc: [Option<usize>; 3] = [None; 3];
                    for (idx, inc_win) in inc_winners.iter().enumerate() {
                        if better_report(req.scenario, &inc_win.report, &tiers_out[idx]) {
                            tiers_out[idx] = build_final_tier_report(&inc_ctx, inc_win);
                            adopted_inc[idx] = Some(idx);
                        }
                    }
                    for hi in 1..ALL_TIERS.len() {
                        if better_report(req.scenario, &tiers_out[hi - 1], &tiers_out[hi]) {
                            if let Some(src_idx) = adopted_inc[hi - 1] {
                                let mut copy = inc_winners[src_idx].clone();
                                copy.report.tier = ALL_TIERS[hi];
                                tiers_out[hi] = build_final_tier_report(&inc_ctx, &copy);
                                adopted_inc[hi] = Some(src_idx);
                            } else if winners.len() == ALL_TIERS.len() {
                                let mut copy = winners[hi - 1].clone();
                                copy.report.tier = ALL_TIERS[hi];
                                tiers_out[hi] = build_final_tier_report(&ctx, &copy);
                            }
                        }
                    }
                }
            }
        }
    }

    if tiers_out.len() != ALL_TIERS.len() {
        return CombatSolveResponse {
            pinned_solution,
            sims_evaluated,
            derived_policies: ctx.derived_policies,
            ..CombatSolveResponse::err(CombatError::simple(CombatErrorCode::NoFeasibleSolution))
        };
    }
    CombatSolveResponse {
        ok: true,
        error: None,
        tiers: tiers_out,
        pinned_solution,
        derived_policies: ctx.derived_policies,
        sims_evaluated,
        search_complete: true,
    }
}

fn better_report(
    scenario: ScenarioMode,
    candidate: &TierSolutionReport,
    incumbent: &TierSolutionReport,
) -> bool {
    (
        finalize::is_structurally_valid(scenario, candidate),
        candidate.feasible,
        report_primary_metric(scenario, candidate),
    ) > (
        finalize::is_structurally_valid(scenario, incumbent),
        incumbent.feasible,
        report_primary_metric(scenario, incumbent),
    )
}

fn better_winner(
    scenario: ScenarioMode,
    candidate: &WinningNative,
    incumbent: &WinningNative,
) -> bool {
    better_report(scenario, &candidate.report, &incumbent.report)
}

fn better_winner_checked(
    ctx: &SolveContext<'_>,
    candidate: &WinningNative,
    incumbent: &WinningNative,
    sims_evaluated: &mut u32,
) -> bool {
    let cand_unclosed = eval::winner_has_unclosed_energy_locked_p2(ctx, candidate);
    let inc_unclosed = eval::winner_has_unclosed_energy_locked_p2(ctx, incumbent);
    if cand_unclosed && !inc_unclosed {
        return false;
    }
    let closes_p2 = !cand_unclosed
        && inc_unclosed
        && finalize::is_structurally_valid(ctx.req.scenario, &candidate.report)
        && candidate.report.feasible;
    (closes_p2 || better_winner(ctx.req.scenario, candidate, incumbent))
        && (!eval::winner_has_round2_controller_block(ctx, candidate, sims_evaluated)
            || eval::winner_has_round2_controller_block(ctx, incumbent, sims_evaluated))
}

fn enforce_upward_tier_monotonicity(
    ctx: &SolveContext<'_>,
    winners: &mut [WinningNative],
    sims_evaluated: &mut u32,
) {
    if winners.len() != ALL_TIERS.len() {
        return;
    }
    for hi in 1..ALL_TIERS.len() {
        if better_winner_checked(ctx, &winners[hi - 1], &winners[hi], sims_evaluated)
            && let Some(carried) = select_tier_solution(
                ctx,
                ALL_TIERS[hi],
                ALL_TIERS[hi].charge_cushion(),
                Some(winners[hi].clone()),
                &winners[..hi],
                sims_evaluated,
            )
        {
            let mut polished = carried.clone();
            polish_final_winner(ctx, &mut polished, sims_evaluated);
            let carried_r2_bad =
                eval::winner_has_round2_controller_block(ctx, &carried, sims_evaluated);
            let polished_r2_bad = carried_r2_bad
                && eval::winner_has_round2_controller_block(ctx, &polished, sims_evaluated);
            let best_carry = if (carried_r2_bad && !polished_r2_bad)
                || ((!carried_r2_bad || polished_r2_bad)
                    && better_winner(ctx.req.scenario, &polished, &carried))
            {
                polished
            } else {
                carried
            };
            if better_winner_checked(ctx, &best_carry, &winners[hi], sims_evaluated) {
                winners[hi] = best_carry;
            }
        }
    }
}

fn adapt_winner_to_simpler_tier(
    ctx: &SolveContext<'_>,
    target_tier: TierKey,
    source: &WinningNative,
    program: &[ProgramInstruction],
    sims_evaluated: &mut u32,
) -> WinningNative {
    let req = ctx.req;
    let hyp = &ctx.hypotheses[source.hyp_idx];
    let adapt_scope = if req.gear_scope == GearScope::LockedOnly {
        GearScope::LockedOnly
    } else {
        GearScope::KeepWeapons
    };
    let mut warm_hyp = hyp.clone();
    warm_hyp.seed_inputs.clone_from(&source.inputs);
    let (mut opt_inputs, opt_prog, _) = self::loadout_opt::optimize_loadout_for_program(
        &self::loadout_opt::LoadoutOptRequest {
            squad_template: &ctx.squad_template,
            hyp: &warm_hyp,
            gear_scope: adapt_scope,
            auto_consumables: req.auto_consumables,
            target: &req.target,
            scenario: req.scenario,
            horizon_ms: ctx.horizon_ms,
            controller_slot: source.ctrl_slot,
            raw_program: program,
            charge_cushion: target_tier.charge_cushion(),
            pass: if req.auto_consumables {
                LoadoutPass::Reoptimize
            } else {
                LoadoutPass::Finalist
            },
        },
        sims_evaluated,
    );
    let opt_panels = crate::combat::build::panel::compute_squad_panels(&opt_inputs);
    let opt_squad = ctx
        .squad_template
        .instantiate_with_roles(&opt_panels, &hyp.roles);
    let opt_role_reports = finalize::role_reports_for_squad(&opt_squad, &opt_inputs);
    let mut report = crate::combat::report::trace::build_tier_solution_report(
        crate::combat::report::trace::TierReportInput {
            tier: target_tier,
            squad: &opt_squad,
            incumbent_inputs: &req.squad,
            chosen_inputs: &opt_inputs,
            role_reports: &opt_role_reports,
            target: &req.target,
            scenario: req.scenario,
            horizon_combat_ms: ctx.horizon_ms,
            controller_slot: source.ctrl_slot,
            program: opt_prog,
            include_details: false,
            require_primary_ult_closure: true,
        },
    );
    *sims_evaluated += 1;
    let source_after = ally_ults_after_primary_count(&opt_squad, &source.report.program);
    if !is_clean_report(&report)
        || report.cues.iter().any(|c| c.coverage_warning.is_some())
        || program != source.report.program
    {
        let polished_opt = [false, true].into_iter().find_map(|allow_inflight| {
            polish_program_burst_on_squad(&BurstPolishInput {
                squad: &opt_squad,
                target: &req.target,
                scenario: req.scenario,
                horizon_ms: ctx.horizon_ms,
                ctrl_slot: source.ctrl_slot,
                tier: target_tier,
                derived_policies: &req.derived_policies,
                existing_program: &report.program,
                allow_inflight_combo_ult: allow_inflight,
            })
            .filter(|p| {
                *p != report.program && ally_ults_after_primary_count(&opt_squad, p) <= source_after
            })
        });
        if let Some(polished_prog) = polished_opt {
            let mut pol_hyp = hyp.clone();
            pol_hyp.seed_inputs.clone_from(&opt_inputs);
            let (pol_inputs, pol_clean_prog, _) = self::loadout_opt::optimize_loadout_for_program(
                &self::loadout_opt::LoadoutOptRequest {
                    squad_template: &ctx.squad_template,
                    hyp: &pol_hyp,
                    gear_scope: adapt_scope,
                    auto_consumables: req.auto_consumables,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_ms: ctx.horizon_ms,
                    controller_slot: source.ctrl_slot,
                    raw_program: &polished_prog,
                    charge_cushion: target_tier.charge_cushion(),
                    pass: LoadoutPass::Reoptimize,
                },
                sims_evaluated,
            );
            let pol_panels = crate::combat::build::panel::compute_squad_panels(&pol_inputs);
            let pol_squad = ctx
                .squad_template
                .instantiate_with_roles(&pol_panels, &hyp.roles);
            let pol_role_reports = finalize::role_reports_for_squad(&pol_squad, &pol_inputs);
            let pol_report = crate::combat::report::trace::build_tier_solution_report(
                crate::combat::report::trace::TierReportInput {
                    tier: target_tier,
                    squad: &pol_squad,
                    incumbent_inputs: &req.squad,
                    chosen_inputs: &pol_inputs,
                    role_reports: &pol_role_reports,
                    target: &req.target,
                    scenario: req.scenario,
                    horizon_combat_ms: ctx.horizon_ms,
                    controller_slot: source.ctrl_slot,
                    program: pol_clean_prog,
                    include_details: false,
                    require_primary_ult_closure: true,
                },
            );
            *sims_evaluated += 1;
            let base_ok = is_clean_report(&report)
                && report.cues.iter().all(|c| c.coverage_warning.is_none());
            let pol_ok = is_clean_report(&pol_report)
                && pol_report.cues.iter().all(|c| c.coverage_warning.is_none());
            let base_obj = finalize::tier_objective_score(target_tier, req.scenario, &report);
            let pol_obj = finalize::tier_objective_score(target_tier, req.scenario, &pol_report);
            if (pol_ok && !base_ok) || (pol_ok == base_ok && pol_obj > base_obj + 1e-3) {
                opt_inputs = pol_inputs;
                report = pol_report;
            }
        }
    }
    let obj = finalize::tier_objective_score(target_tier, req.scenario, &report);
    let mut adapted = WinningNative {
        preferred_count: source.preferred_count,
        obj,
        report,
        hyp_idx: source.hyp_idx,
        ctrl_slot: source.ctrl_slot,
        inputs: opt_inputs,
    };
    if program != source.report.program
        || !is_clean_report(&adapted.report)
        || adapted
            .report
            .cues
            .iter()
            .any(|c| c.coverage_warning.is_some())
        || eval::winner_has_round2_controller_block(ctx, &adapted, sims_evaluated)
        || (source.report.tier != target_tier
            && !eval::report_burst_tail_unconditionally_anchored(&adapted.report))
    {
        polish_final_winner(ctx, &mut adapted, sims_evaluated);
    }
    adapted
}

fn search_rotations(
    ctx: &SolveContext<'_>,
    beams: &mut BeamCandidates,
    expanded_beams: &mut BeamCandidates,
    sims_evaluated: &mut u32,
) -> Vec<WinningNative> {
    if ctx.req.gear_scope == GearScope::WeaponsAndEquips {
        let mut fixed_request = ctx.req.clone();
        fixed_request.gear_scope = GearScope::KeepWeapons;
        let fixed = ctx.keep_weapons(&fixed_request);
        beams.ensure_beams_for_tiers(&fixed, None);
        let (baseline, seed_screens) = solve_tiers(&fixed, beams, &[], None, sims_evaluated);
        expanded_beams.clone_from(beams);
        expanded_beams.ensure_beams_for_tiers(ctx, Some((&fixed, &baseline)));
        let seed_ref = (!ctx.req.auto_consumables).then_some(seed_screens.as_slice());
        solve_tiers(ctx, expanded_beams, &baseline, seed_ref, sims_evaluated).0
    } else {
        beams.ensure_beams_for_tiers(ctx, None);
        solve_tiers(ctx, beams, &[], None, sims_evaluated).0
    }
}

fn solve_tiers(
    ctx: &SolveContext<'_>,
    beams: &BeamCandidates,
    baseline: &[WinningNative],
    seed_screens: Option<&[FastScreenCache]>,
    sims_evaluated: &mut u32,
) -> (Vec<WinningNative>, Vec<FastScreenCache>) {
    let req = ctx.req;
    // Each tier ranks and adapts its own trajectories. Only the final
    // comparison with simpler tiers needs to run in order.
    let tier_indices: [usize; 3] = [0, 1, 2];
    let native = par_map(&tier_indices, |&t_idx| {
        let tier = ALL_TIERS[t_idx];
        let mut state = TierSearch {
            beams,
            sims_evaluated: 0,
            reusable_screen_cache: seed_screens.and_then(|s| s.get(t_idx)),
            fast_screen_cache: FxHashMap::default(),
            deep_finalist_cache: FxHashMap::default(),
        };
        state.ensure_fast_screen_for_tier(ctx, tier, false);
        let mut screened = state.rank_screened_for_tier(ctx, tier);
        // Locked finalists only need burst polishing. Finish each branch
        // separately so a clean leader cannot stop another branch's recovery.
        let mut best_native = if tier == TierKey::Limit && req.gear_scope == GearScope::LockedOnly {
            screened.sort_by_key(|c| (c.hyp_idx, c.ctrl_slot));
            screened
                .chunk_by(|a, b| (a.hyp_idx, a.ctrl_slot) == (b.hyp_idx, b.ctrl_slot))
                .filter_map(|branch| {
                    let mut fin = state.run_deep_finalists(ctx, tier, branch)?;
                    polish_final_winner(ctx, &mut fin, &mut state.sims_evaluated);
                    Some(fin)
                })
                .max_by(|a, b| {
                    a.report.feasible.cmp(&b.report.feasible).then_with(|| {
                        finalize::preference_score(a.obj, a.preferred_count)
                            .total_cmp(&finalize::preference_score(b.obj, b.preferred_count))
                    })
                })
        } else {
            state.run_deep_finalists(ctx, tier, &screened)
        };
        if req.gear_scope != GearScope::LockedOnly
            && best_native.as_ref().is_none_or(|b| !b.report.feasible)
        {
            state.ensure_fast_screen_for_tier(ctx, tier, true);
            screened = state.rank_screened_for_tier(ctx, tier);
            best_native = state.run_deep_finalists(ctx, tier, &screened);
        }
        if req.gear_scope != GearScope::LockedOnly
            && let Some(ref mut winner) = best_native
        {
            if req.gear_scope == GearScope::WeaponsAndEquips {
                try_weapon_upgrade_for_winner(
                    ctx,
                    LoadoutPass::UpgradeWeapons,
                    winner,
                    &mut state.sims_evaluated,
                );
            }

            // Screening uses seed panels and unclosed P2 trajectories. Compare
            // primary-controlled paths in other reachable stances after full
            // finalist adaptation and weapon upgrade (plus UltimateP2 / gear
            // polish when an energy-locked PrimaryCore P2 or unclean candidate
            // requires post-finalist closure).
            let primary_has_energy_locked_p2 = ctx.prepared_hyps[winner.hyp_idx]
                .seed_squad
                .iter()
                .any(|s| {
                    s.role == ResolvedRole::PrimaryCore
                        && s.ult_charge_profile.self_energy_lock_ms > 0
                });
            let winner_is_primary = ctx.prepared_hyps[winner.hyp_idx]
                .seed_squad
                .get(usize::from(winner.ctrl_slot))
                .is_some_and(|s| s.role == ResolvedRole::PrimaryCore);
            if !req.auto_consumables && !winner_is_primary {
                let inc_hyp_idx = winner.hyp_idx;
                let primary_branch: Vec<ScreenedCandidate> = screened
                    .iter()
                    .filter(|c| {
                        c.hyp_idx == inc_hyp_idx
                            && ctx.prepared_hyps[c.hyp_idx].seed_squad[c.ctrl_slot as usize].role
                                == ResolvedRole::PrimaryCore
                    })
                    .cloned()
                    .collect();
                if !primary_branch.is_empty()
                    && let Some(mut other) = state.run_deep_finalists(ctx, tier, &primary_branch)
                {
                    if req.gear_scope == GearScope::WeaponsAndEquips {
                        try_weapon_upgrade_for_winner(
                            ctx,
                            LoadoutPass::UpgradeWeapons,
                            &mut other,
                            &mut state.sims_evaluated,
                        );
                    }
                    let needs_polish_cmp = primary_has_energy_locked_p2
                        || !is_clean_report(&winner.report)
                        || !is_clean_report(&other.report);
                    let cmp_winner = if needs_polish_cmp {
                        let mut pw = winner.clone();
                        polish_final_winner(ctx, &mut pw, &mut state.sims_evaluated);
                        polish_final_winner(ctx, &mut other, &mut state.sims_evaluated);
                        pw
                    } else {
                        winner.clone()
                    };
                    if is_clean_report(&other.report)
                        && (!is_clean_report(&cmp_winner.report)
                            || finalize::preference_score(other.obj, other.preferred_count)
                                > finalize::preference_score(
                                    cmp_winner.obj,
                                    cmp_winner.preferred_count,
                                ))
                    {
                        *winner = other;
                    }
                }
            }
            if req.gear_scope == GearScope::WeaponsAndEquips {
                let cur_hyp_idx = winner.hyp_idx;
                let alt_cands: Vec<ScreenedCandidate> =
                    primary_stance_candidates(ctx, &screened, cur_hyp_idx, winner.ctrl_slot)
                        .filter(|c| c.hyp_idx != cur_hyp_idx)
                        .cloned()
                        .collect();
                let mut polished_inc: Option<WinningNative> = None;
                for candidate in &alt_cands {
                    let Some(mut other) =
                        state.run_deep_finalists(ctx, tier, std::slice::from_ref(candidate))
                    else {
                        continue;
                    };
                    try_weapon_upgrade_for_winner(
                        ctx,
                        LoadoutPass::UpgradeWeapons,
                        &mut other,
                        &mut state.sims_evaluated,
                    );
                    let needs_polish_alt = primary_has_energy_locked_p2
                        || !is_clean_report(&winner.report)
                        || !is_clean_report(&other.report);
                    if needs_polish_alt {
                        if polished_inc.is_none() {
                            let mut pw = winner.clone();
                            polish_final_winner(ctx, &mut pw, &mut state.sims_evaluated);
                            polished_inc = Some(pw);
                        }
                        polish_final_winner(ctx, &mut other, &mut state.sims_evaluated);
                    }
                    let cmp_ref = if needs_polish_alt {
                        polished_inc.as_ref().unwrap_or(&*winner)
                    } else {
                        &*winner
                    };
                    if is_clean_report(&other.report)
                        && (!is_clean_report(&cmp_ref.report)
                            || finalize::preference_score(other.obj, other.preferred_count)
                                > finalize::preference_score(cmp_ref.obj, cmp_ref.preferred_count))
                    {
                        if needs_polish_alt {
                            polished_inc = Some(other.clone());
                        }
                        *winner = other;
                    }
                }
            }
        }

        if req.gear_scope != GearScope::LockedOnly
            && let Some(ref mut winner) = best_native
        {
            if req.gear_scope == GearScope::WeaponsAndEquips
                && winner
                    .inputs
                    .iter()
                    .zip(&req.squad)
                    .any(|(a, s)| a.weapon_id != s.weapon_id)
            {
                try_weapon_upgrade_for_winner(
                    ctx,
                    LoadoutPass::RecheckWeapons,
                    winner,
                    &mut state.sims_evaluated,
                );
            }
            polish_final_winner(ctx, winner, &mut state.sims_evaluated);
        }

        (best_native, state.sims_evaluated, state.fast_screen_cache)
    });
    // Reconcile Easy after all tiers have finished gear upgrades and final burst/Ult polish,
    // so if Easy falls below EASY_DPS_FLOOR, misses an explicit SubCore Ult, or has unrecoverable
    // warnings, it adapts from the fully polished Standard/Limit winner rather than an unpolished draft.
    let mut winners = Vec::with_capacity(ALL_TIERS.len());
    let mut screen_caches = Vec::with_capacity(ALL_TIERS.len());
    for (tier, (mut best, sims, screen_cache)) in ALL_TIERS.into_iter().zip(native) {
        *sims_evaluated += sims;
        screen_caches.push(screen_cache);
        if req.gear_scope == GearScope::LockedOnly
            && !winners.is_empty()
            && let Some(ref mut b) = best
            && !is_clean_report(&b.report)
        {
            polish_final_winner(ctx, b, sims_evaluated);
        }
        let best_was_prepolished =
            req.gear_scope != GearScope::LockedOnly || tier == TierKey::Limit;
        let orig_best_sig = best_was_prepolished
            .then(|| {
                best.as_ref().map(|b| {
                    let gear: Vec<SlotGearSig> = b
                        .inputs
                        .iter()
                        .map(|i| SlotGearSig {
                            weapon_id: i.weapon_id.clone(),
                            equip_ids: i.equip_ids.clone(),
                            tactical_item_id: i.tactical_item_id.clone(),
                            prebattle_potion_id: i.prebattle_potion_id.clone(),
                        })
                        .collect();
                    (b.hyp_idx, b.ctrl_slot, gear, b.report.program.clone())
                })
            })
            .flatten();
        let Some(mut winner) = select_tier_solution(
            ctx,
            tier,
            tier.charge_cushion(),
            best,
            &winners,
            sims_evaluated,
        ) else {
            break;
        };
        // Keep the full incumbent through shortlist pruning, gear adaptation
        // and cross-tier carry. A wider search must never lower achievable DPS.
        if let Some(fixed) = baseline.get(winners.len())
            && better_winner_checked(ctx, fixed, &winner, sims_evaluated)
        {
            winner = fixed.clone();
        }
        let unchanged_from_polished_best =
            orig_best_sig.as_ref().is_some_and(|(hi, cs, gear, prg)| {
                *hi == winner.hyp_idx
                    && *cs == winner.ctrl_slot
                    && *prg == winner.report.program
                    && gear.len() == winner.inputs.len()
                    && gear.iter().zip(&winner.inputs).all(|(g, inp)| {
                        g.weapon_id == inp.weapon_id
                            && g.equip_ids == inp.equip_ids
                            && g.tactical_item_id == inp.tactical_item_id
                            && g.prebattle_potion_id == inp.prebattle_potion_id
                    })
            });
        if !unchanged_from_polished_best {
            if req.gear_scope == GearScope::WeaponsAndEquips {
                try_weapon_upgrade_for_winner(
                    ctx,
                    LoadoutPass::RecheckWeapons,
                    &mut winner,
                    sims_evaluated,
                );
            }
            polish_final_winner(ctx, &mut winner, sims_evaluated);
            if !winners.is_empty()
                && let Some(mut carried) = select_tier_solution(
                    ctx,
                    tier,
                    tier.charge_cushion(),
                    Some(winner.clone()),
                    &winners,
                    sims_evaluated,
                )
            {
                let unpolished = carried.clone();
                let inputs_differ = carried.inputs.iter().zip(&winner.inputs).any(|(a, b)| {
                    a.weapon_id != b.weapon_id
                        || a.equip_ids != b.equip_ids
                        || a.tactical_item_id != b.tactical_item_id
                        || a.prebattle_potion_id != b.prebattle_potion_id
                });
                if carried.report.program != winner.report.program || inputs_differ {
                    polish_final_winner(ctx, &mut carried, sims_evaluated);
                    let unpolished_anchored =
                        eval::report_burst_tail_unconditionally_anchored(&unpolished.report);
                    let carried_anchored =
                        eval::report_burst_tail_unconditionally_anchored(&carried.report);
                    if (unpolished_anchored || !carried_anchored)
                        && better_winner_checked(ctx, &unpolished, &carried, sims_evaluated)
                    {
                        carried = unpolished;
                    }
                }
                if better_winner_checked(ctx, &carried, &winner, sims_evaluated) {
                    winner = carried;
                }
            }
            if let Some(fixed) = baseline.get(winners.len())
                && better_winner_checked(ctx, fixed, &winner, sims_evaluated)
            {
                winner = fixed.clone();
            }
        }
        winners.push(winner);
    }
    // Reconcile downward when a higher tier discovered a clean non-cancel rotation
    // that also satisfies the simpler tier's charge cushion and outperforms a
    // shortlist-evicted incumbent on that simpler tier's own objective.
    if req.scenario == ScenarioMode::Sustained
        && winners.len() == ALL_TIERS.len()
        && req.gear_scope != GearScope::LockedOnly
    {
        let lim_squad = &ctx.prepared_hyps[winners[2].hyp_idx].seed_squad;
        let std_metric = report_primary_metric(req.scenario, &winners[1].report);
        let lim_metric = report_primary_metric(req.scenario, &winners[2].report);
        let std_has_cov_warn = winners[1]
            .report
            .cues
            .iter()
            .any(|c| c.coverage_warning.is_some())
            || eval::winner_has_unclosed_energy_locked_p2(ctx, &winners[1]);
        let std_cleanly_trimmed_vs_lim =
            eval::report_burst_tail_unconditionally_anchored(&winners[1].report)
                && !eval::report_burst_tail_unconditionally_anchored(&winners[2].report);
        let std_vs_lim_floor = if std_cleanly_trimmed_vs_lim {
            0.93
        } else {
            0.98
        };
        if is_clean_report(&winners[2].report)
            && !eval::winner_has_unclosed_energy_locked_p2(ctx, &winners[2])
            && winners[2]
                .report
                .cues
                .iter()
                .all(|c| c.coverage_warning.is_none())
            && !has_high_sp_non_sp_dead_stall(&winners[2].report)
            && (!is_clean_report(&winners[1].report)
                || std_has_cov_warn
                || std_metric < std_vs_lim_floor * lim_metric)
            && (!ctx.prepared_hyps[winners[2].hyp_idx].has_zsp_cancel
                || !program_has_disallowed_zsp_cancel(
                    lim_squad,
                    &winners[2].report.program,
                    &req.derived_policies,
                ))
        {
            let adapted_std = adapt_winner_to_simpler_tier(
                ctx,
                TierKey::Standard,
                &winners[2],
                &winners[2].report.program,
                sims_evaluated,
            );
            let adapted_obj = finalize::tier_objective_score(
                TierKey::Standard,
                req.scenario,
                &adapted_std.report,
            );
            let cur_std_obj =
                finalize::tier_objective_score(TierKey::Standard, req.scenario, &winners[1].report);
            if is_clean_report(&adapted_std.report)
                && !eval::winner_has_unclosed_energy_locked_p2(ctx, &adapted_std)
                && adapted_std
                    .report
                    .cues
                    .iter()
                    .all(|c| c.coverage_warning.is_none())
                && !has_high_sp_non_sp_dead_stall(&adapted_std.report)
                && (!ctx.prepared_hyps[adapted_std.hyp_idx].has_zsp_cancel
                    || !program_has_disallowed_zsp_cancel(
                        &ctx.prepared_hyps[adapted_std.hyp_idx].seed_squad,
                        &adapted_std.report.program,
                        &req.derived_policies,
                    ))
                && (!eval::winner_has_round2_controller_block(ctx, &adapted_std, sims_evaluated)
                    || eval::winner_has_round2_controller_block(ctx, &winners[1], sims_evaluated))
                && (!is_clean_report(&winners[1].report)
                    || std_has_cov_warn
                    || (report_primary_metric(req.scenario, &adapted_std.report) > std_metric
                        && (finalize::preference_score(adapted_obj, adapted_std.preferred_count)
                            > finalize::preference_score(cur_std_obj, winners[1].preferred_count)
                            || (adapted_std.preferred_count >= winners[1].preferred_count
                                && report_primary_metric(req.scenario, &adapted_std.report)
                                    >= std_metric * 1.05))))
            {
                winners[1] = adapted_std;
                if let Some(fixed) = baseline.get(1)
                    && better_winner_checked(ctx, fixed, &winners[1], sims_evaluated)
                {
                    winners[1] = fixed.clone();
                }
            }
        }

        for src_idx in [1usize, 2] {
            if !is_clean_report(&winners[src_idx].report)
                || eval::winner_has_unclosed_energy_locked_p2(ctx, &winners[src_idx])
                || (src_idx == 2 && winners[2].report.program == winners[1].report.program)
            {
                continue;
            }
            let easy_metric = report_primary_metric(req.scenario, &winners[0].report);
            let src_metric = report_primary_metric(req.scenario, &winners[src_idx].report);
            let easy_is_iso = finalize::is_isomorphic_easy_loop(
                &winners[0].report.program,
                winners[0].report.charge_repeat_count,
                winners[0].report.has_tail_variation,
            );
            let easy_floor = if easy_is_iso {
                finalize::EASY_PERIODIC_DPS_FLOOR
            } else {
                finalize::EASY_DPS_FLOOR
            };
            let easy_below_floor = src_idx == 1 && easy_metric < easy_floor * src_metric;
            let easy_missing_sub_ult = src_idx == 1
                && finalize::explicit_subcore_ult_count(&winners[1].report)
                    > finalize::explicit_subcore_ult_count(&winners[0].report);
            let easy_has_cov_warn = winners[0]
                .report
                .cues
                .iter()
                .any(|c| c.coverage_warning.is_some())
                || eval::winner_has_unclosed_energy_locked_p2(ctx, &winners[0]);
            let src_squad = &ctx.prepared_hyps[winners[src_idx].hyp_idx].seed_squad;
            if (easy_below_floor
                || easy_missing_sub_ult
                || easy_has_cov_warn
                || !is_clean_report(&winners[0].report))
                && (!ctx.prepared_hyps[winners[src_idx].hyp_idx].has_zsp_cancel
                    || !program_has_disallowed_zsp_cancel(
                        src_squad,
                        &winners[src_idx].report.program,
                        &req.derived_policies,
                    ))
            {
                let src_panels =
                    crate::combat::build::panel::compute_squad_panels(&winners[src_idx].inputs);
                let src_opt_squad = ctx.squad_template.instantiate_with_roles(
                    &src_panels,
                    &ctx.hypotheses[winners[src_idx].hyp_idx].roles,
                );
                let disallowed =
                    disallowed_easy_pool_prep_forms(&src_opt_squad, &req.derived_policies);
                let stripped_prog = if program_has_disallowed_easy_pool_prep(
                    &src_opt_squad,
                    &winners[src_idx].report.program,
                    &disallowed,
                ) {
                    strip_disallowed_easy_pool_prep(
                        &src_opt_squad,
                        &req.target,
                        req.scenario,
                        ctx.horizon_ms,
                        winners[src_idx].ctrl_slot,
                        &winners[src_idx].report.program,
                        &disallowed,
                    )
                } else {
                    winners[src_idx].report.program.clone()
                };
                if !stripped_prog.is_empty() {
                    let adapted_easy = adapt_winner_to_simpler_tier(
                        ctx,
                        TierKey::Easy,
                        &winners[src_idx],
                        &stripped_prog,
                        sims_evaluated,
                    );
                    let adapted_obj = finalize::tier_objective_score(
                        TierKey::Easy,
                        req.scenario,
                        &adapted_easy.report,
                    );
                    let cur_easy_obj = finalize::tier_objective_score(
                        TierKey::Easy,
                        req.scenario,
                        &winners[0].report,
                    );
                    let adapted_metric = report_primary_metric(req.scenario, &adapted_easy.report);
                    if is_clean_report(&adapted_easy.report)
                        && adapted_easy
                            .report
                            .cues
                            .iter()
                            .all(|c| c.coverage_warning.is_none())
                        && !has_high_sp_non_sp_dead_stall(&adapted_easy.report)
                        && !program_has_disallowed_easy_pool_prep(
                            src_squad,
                            &adapted_easy.report.program,
                            &disallowed,
                        )
                        && (!ctx.prepared_hyps[adapted_easy.hyp_idx].has_zsp_cancel
                            || !program_has_disallowed_zsp_cancel(
                                src_squad,
                                &adapted_easy.report.program,
                                &req.derived_policies,
                            ))
                        && (!eval::winner_has_round2_controller_block(
                            ctx,
                            &adapted_easy,
                            sims_evaluated,
                        ) || eval::winner_has_round2_controller_block(
                            ctx,
                            &winners[0],
                            sims_evaluated,
                        ))
                        && (!is_clean_report(&winners[0].report)
                            || easy_has_cov_warn
                            || (adapted_metric > easy_metric
                                && (easy_below_floor
                                    || easy_missing_sub_ult
                                    || ((!finalize::is_isomorphic_easy_loop(
                                        &winners[0].report.program,
                                        winners[0].report.charge_repeat_count,
                                        winners[0].report.has_tail_variation,
                                    ) || finalize::is_isomorphic_easy_loop(
                                        &adapted_easy.report.program,
                                        adapted_easy.report.charge_repeat_count,
                                        adapted_easy.report.has_tail_variation,
                                    )) && finalize::preference_score(
                                        adapted_obj,
                                        adapted_easy.preferred_count,
                                    ) > finalize::preference_score(
                                        cur_easy_obj,
                                        winners[0].preferred_count,
                                    )))))
                    {
                        winners[0] = adapted_easy;
                        if let Some(fixed) = baseline.first()
                            && better_winner_checked(ctx, fixed, &winners[0], sims_evaluated)
                        {
                            winners[0] = fixed.clone();
                        }
                        break;
                    }
                }
            }
        }
    }
    enforce_upward_tier_monotonicity(ctx, &mut winners, sims_evaluated);
    (winners, screen_caches)
}
