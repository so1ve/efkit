mod consumables;
mod context;
mod eval;
mod finalize;
mod lns;
mod loadout_opt;
pub mod prefix_tape;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::api::{
    CombatError, CombatErrorCode, CombatReplayRequest, CombatSolveRequest, CombatSolveResponse,
    GearScope, ProgramInstruction, ResolvedRole, RoleIntent, ScenarioMode, TierKey,
    TierSolutionReport,
};
use crate::par_map;
use crate::plan::beam::SynthesizedProgram;
use crate::report::replay::replay_combat;

use self::context::SolveContext;
use self::eval::{
    DeepFinalistJob, FastScreenJob, eval_beam_spec, eval_deep_finalist, eval_fast_screen,
    eval_pinned_hypothesis,
};
use self::finalize::{
    ALL_TIERS, ProgSigKey, WinningNative, build_final_tier_report, is_clean_report,
};
use self::loadout_opt::LoadoutScore;

#[derive(Clone)]
struct ScreenedCandidate {
    clean: bool,
    repeatable: bool,
    is_primary_ctrl: bool,
    rank_val: f64,
    hyp_idx: usize,
    ctrl_slot: u8,
    program: Vec<ProgramInstruction>,
}

impl ScreenedCandidate {
    fn is_ready(&self) -> bool {
        self.clean && self.repeatable
    }

    fn has_pre_burst(&self) -> bool {
        self.program
            .iter()
            .any(|p| p.section != crate::api::SectionKind::BurstPayoff)
    }

    fn same_pre_burst(&self, other: &Self) -> bool {
        let pre_burst = |p: &&ProgramInstruction| p.section != crate::api::SectionKind::BurstPayoff;
        self.program
            .iter()
            .filter(pre_burst)
            .eq(other.program.iter().filter(pre_burst))
    }

    fn program_key(&self) -> ProgSigKey {
        ProgSigKey::new(self.hyp_idx, self.ctrl_slot, self.program.clone())
    }
}

#[derive(Default)]
struct BeamCandidates {
    branches: FxHashMap<(usize, u8), BeamBranch>,
}

#[derive(Clone)]
struct BeamBranch {
    shared: Vec<SynthesizedProgram>,
    easy: Vec<SynthesizedProgram>,
}

#[derive(Clone)]
struct FastScreenEntry {
    program: Vec<ProgramInstruction>,
    score: f64,
    tier: TierKey,
    clean: bool,
    repeatable: bool,
    countered: bool,
    used_alt_weapon: bool,
    charge_repeat_count: u8,
    has_tail_variation: bool,
}

type FastScreenCache = FxHashMap<ProgSigKey, FastScreenEntry>;

#[derive(Default)]
struct ReusableSearch {
    fast_screen: FxHashMap<(ProgSigKey, TierKey), FastScreenEntry>,
    deep_finalists: FxHashMap<(ProgSigKey, TierKey), WinningNative>,
}

struct TierSearch<'a> {
    beams: &'a BeamCandidates,
    sims_evaluated: u32,
    fast_screen_cache: FastScreenCache,
    reuse: Option<&'a ReusableSearch>,
}

struct TierSolveResult {
    winners: Vec<WinningNative>,
    pre_weapon_winners: Option<Vec<WinningNative>>,
    fast_screen_cache: FastScreenCache,
    deep_finalists: Vec<(TierKey, ProgSigKey, WinningNative)>,
    used_alt_weapon_before_polish: bool,
}

fn same_beam_hypothesis(a: &SolveContext<'_>, ai: usize, b: &SolveContext<'_>, bi: usize) -> bool {
    let (ha, hb) = (&a.hypotheses[ai], &b.hypotheses[bi]);
    let env_eq = |x: [crate::build::domain::SlotChargeEnvelope; 4],
                  y: [crate::build::domain::SlotChargeEnvelope; 4]| {
        x.iter().zip(y).all(|(p, q)| {
            (p.free_0chg_eff - q.free_0chg_eff).abs() < 1e-12
                && (p.max_eff - q.max_eff).abs() < 1e-12
                && (p.max_3pc_eff - q.max_3pc_eff).abs() < 1e-12
        })
    };
    ha.stances == hb.stances
        && ha.roles == hb.roles
        && ha.seed_inputs.iter().zip(&hb.seed_inputs).all(|(sa, sb)| {
            sa.weapon_id == sb.weapon_id
                && sa.equip_ids == sb.equip_ids
                && sa.tactical_item_id == sb.tactical_item_id
                && sa.prebattle_potion_id == sb.prebattle_potion_id
        })
        && a.prepared_hyps[ai].tactical_seed.is_some()
            == b.prepared_hyps[bi].tactical_seed.is_some()
        && env_eq(
            eval::beam_envelopes(a, ai, TierKey::Limit),
            eval::beam_envelopes(b, bi, TierKey::Limit),
        )
        && env_eq(
            eval::beam_envelopes(a, ai, TierKey::Easy),
            eval::beam_envelopes(b, bi, TierKey::Easy),
        )
}

impl BeamCandidates {
    fn search(ctx: &SolveContext<'_>) -> Self {
        Self::search_reusing(ctx, None)
    }

    fn search_reusing(
        ctx: &SolveContext<'_>,
        reuse: Option<(&SolveContext<'_>, &BeamCandidates)>,
    ) -> Self {
        let mut jobs = Vec::new();
        let mut seen = FxHashSet::default();
        for (idx, hyp) in ctx.hypotheses.iter().enumerate() {
            if !seen.insert(hyp.stances) {
                continue;
            }
            let prep = &ctx.prepared_hyps[idx];
            let mut controllers = Vec::new();
            for &ctrl in &prep.ctrl_candidates {
                // Prefer the role assignment that lets this controller fund its own burst.
                let hyp_idx = ctx
                    .hypotheses
                    .iter()
                    .enumerate()
                    .find(|(i, h)| {
                        h.stances == hyp.stances
                            && ctx.prepared_hyps[*i].seed_squad[ctrl as usize].role
                                == ResolvedRole::PrimaryCore
                    })
                    .map_or(idx, |(i, _)| i);
                let sq = &ctx.prepared_hyps[hyp_idx].seed_squad;
                let primary = sq[ctrl as usize].role == ResolvedRole::PrimaryCore;
                let score = if prep.ctrl_candidates.len() == 1 {
                    0.0
                } else {
                    crate::plan::beam::controller_probe(
                        sq,
                        &ctx.req.target,
                        ctrl,
                        ctx.req.gear_scope == GearScope::LockedOnly,
                    )
                };
                let controls_field =
                    ctx.squad_template.ult_profiles_for(sq, ctrl)[ctrl as usize].plunge_field;
                controllers.push((hyp_idx, ctrl, primary, score, controls_field));
            }
            controllers.sort_by(|a, b| b.3.total_cmp(&a.3));
            if ctx.req.gear_scope != GearScope::LockedOnly
                && let Some(i) = controllers.iter().position(|c| c.2)
            {
                controllers[..=i].rotate_right(1);
            }
            if controllers.len() > 2
                && !controllers[0].4
                && let Some(i) = controllers.iter().position(|c| c.4)
            {
                controllers[1..=i].rotate_right(1);
            }
            // A short probe misses late payoffs. Keep every primary, and
            // compare one more controller when every slot can carry damage.
            let limit = if prep
                .seed_squad
                .iter()
                .any(|s| s.role == ResolvedRole::PureSupport)
            {
                2
            } else {
                3
            };
            jobs.extend(
                controllers
                    .into_iter()
                    .enumerate()
                    .filter(|(rank, (_, _, primary, ..))| *rank < limit || *primary)
                    .map(|(_, (i, ctrl, ..))| (i, ctrl)),
            );
        }
        let mut branches = FxHashMap::default();
        let mut to_run = Vec::new();
        for &(hyp_idx, ctrl_slot) in &jobs {
            if let Some((prev_ctx, prev_beams)) = reuse
                && let Some(branch) = prev_beams.branches.iter().find_map(|(&(pi, pc), br)| {
                    (pc == ctrl_slot && same_beam_hypothesis(prev_ctx, pi, ctx, hyp_idx))
                        .then_some(br)
                })
            {
                branches.insert((hyp_idx, ctrl_slot), branch.clone());
            } else {
                to_run.push((hyp_idx, ctrl_slot));
            }
        }
        let results = par_map(&to_run, |&(hyp_idx, ctrl_slot)| {
            let shared = eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Limit);
            let easy = if ctx.req.scenario == ScenarioMode::Sustained {
                eval_beam_spec(ctx, hyp_idx, ctrl_slot, TierKey::Easy)
            } else {
                Vec::new()
            };
            BeamBranch { shared, easy }
        });
        branches.extend(to_run.into_iter().zip(results));
        Self { branches }
    }

    fn candidates_for(
        &self,
        ctx: &SolveContext<'_>,
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
    ) -> Vec<&SynthesizedProgram> {
        let Some(branch) = self.branches.get(&(hyp_idx, ctrl_slot)) else {
            return Vec::new();
        };
        let mut candidates = Vec::new();
        if tier == TierKey::Easy && ctx.req.scenario == ScenarioMode::Sustained {
            let periodic = self.branches.values().any(|b| {
                b.easy.iter().any(|c| {
                    finalize::is_isomorphic_easy_loop(
                        &c.program,
                        c.charge_repeat_count,
                        c.has_tail_variation,
                    )
                })
            });
            candidates.extend(branch.easy.iter().filter(|c| {
                !periodic
                    || c.preferred_count > 0
                    || finalize::is_isomorphic_easy_loop(
                        &c.program,
                        c.charge_repeat_count,
                        c.has_tail_variation,
                    )
            }));
            if !periodic && candidates.is_empty() {
                candidates.extend(&branch.shared);
            }
        } else {
            candidates.extend(&branch.shared);
            candidates.extend(&branch.easy);
        }
        candidates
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
                    let skey = ProgSigKey::new(hyp_idx, ctrl_slot, cand.program.clone());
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
                (6, 9, 4)
            } else if tier == TierKey::Easy {
                (8, 16, 10)
            } else {
                (8, 16, 8)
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
                let keep_branch_seed = if ctx.req.auto_consumables
                    && ctx.req.scenario == ScenarioMode::Sustained
                {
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
            if ctx.req.auto_consumables
                && ctx.req.scenario == ScenarioMode::Sustained
                && jobs.len() > 12
            {
                jobs.truncate(12);
            }
        }
        let mut to_eval = Vec::new();
        for job in jobs {
            if let Some(cached) = self
                .reuse
                .and_then(|reuse| reuse.fast_screen.get(&(job.skey.clone(), job.tier)))
            {
                self.fast_screen_cache
                    .entry(job.skey)
                    .or_insert_with(|| cached.clone());
            } else {
                to_eval.push(job);
            }
        }
        let outcomes = par_map(&to_eval, |job| eval_fast_screen(ctx, job));
        for out in outcomes {
            self.sims_evaluated += out.sims;
            self.fast_screen_cache
                .entry(out.skey)
                .or_insert(FastScreenEntry {
                    program: out.program,
                    score: out.score,
                    tier: out.tier,
                    clean: out.clean,
                    repeatable: out.repeatable,
                    countered: out.countered,
                    used_alt_weapon: out.used_alt_weapon,
                    charge_repeat_count: out.charge_repeat_count,
                    has_tail_variation: out.has_tail_variation,
                });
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
                    let skey = ProgSigKey::new(hyp_idx, ctrl_slot, cand.program.clone());
                    let Some(entry) = self.fast_screen_cache.get(&skey) else {
                        continue;
                    };
                    let ad_prog = &entry.program;
                    let ad_dps = entry.score;
                    let clean = &entry.clean;
                    let countered = &entry.countered;
                    let explicit_sub_ults = req
                        .squad
                        .iter()
                        .enumerate()
                        .take(4)
                        .filter(|(si, inp)| {
                            inp.role_intent == RoleIntent::SubCore
                                && ad_prog
                                    .iter()
                                    .any(|p| p.slot as usize == *si && p.is_base_ult())
                        })
                        .count();
                    let ranked_dps = finalize::preference_score(
                        ad_dps * finalize::explicit_subcore_multiplier(tier, explicit_sub_ults),
                        cand.preferred_count,
                    );
                    let rank_val = match tier {
                        TierKey::Easy => {
                            let mult = if req.scenario == ScenarioMode::Sustained {
                                let has_core = prep
                                    .seed_squad
                                    .iter()
                                    .any(|s| s.role != ResolvedRole::PureSupport);
                                let ctrl_is_pure_support_uncountered = has_core
                                    && !countered
                                    && req.pinned_main_control.is_none()
                                    && prep.seed_squad[ctrl_slot as usize].role
                                        == ResolvedRole::PureSupport;
                                let uncast_sub = prep
                                    .seed_squad
                                    .iter()
                                    .filter(|s| {
                                        (s.role == ResolvedRole::SubCore
                                            || s.kit.build_profile().can_flex_to_core)
                                            && !ad_prog
                                                .iter()
                                                .any(|p| p.slot == s.slot && p.is_base_ult())
                                    })
                                    .count();
                                finalize::easy_sustained_tier_multiplier(
                                    ad_prog,
                                    entry.charge_repeat_count,
                                    entry.has_tail_variation,
                                    ctrl_is_pure_support_uncountered,
                                    uncast_sub,
                                )
                            } else {
                                1.0
                            };
                            ranked_dps * mult - (ad_prog.len() as f64) * 45.0
                        }
                        TierKey::Standard => ranked_dps - (ad_prog.len() as f64) * 18.0,
                        TierKey::Limit => ranked_dps,
                    };
                    global_screened.push(ScreenedCandidate {
                        clean: *clean,
                        repeatable: entry.repeatable,
                        is_primary_ctrl: prep.seed_squad[ctrl_slot as usize].role
                            == ResolvedRole::PrimaryCore,
                        rank_val,
                        hyp_idx,
                        ctrl_slot,
                        program: ad_prog.clone(),
                    });
                }
            }
        }
        global_screened.sort_by(|a, b| b.rank_val.total_cmp(&a.rank_val));
        let mut seen = FxHashSet::default();
        global_screened.retain(|c| seen.insert(c.program_key()));
        global_screened
    }

    /// Select up to `limit` finalists from the deduplicated `rank_val`-sorted
    /// screening table:
    /// 1. Slot 0 is always the top-ranked screened route.
    /// 2. Standard and Easy keep at least one clean & repeatable anchor when
    ///    available, preferring a distinct pre-burst prefix so a failing loop
    ///    never consumes all finalist slots.
    /// 3. Remaining slots balance controller competition (PrimaryCore within 10%,
    ///    Standard Sustained alternate controller within 15%) and pre-burst
    ///    prefix diversity.
    fn finalists(&self, ctx: &SolveContext<'_>, tier: TierKey) -> Vec<ScreenedCandidate> {
        let ranked = self.rank_screened_for_tier(ctx, tier);
        if ranked.is_empty() {
            return Vec::new();
        }
        let limit = if tier == TierKey::Limit
            || tier == TierKey::Standard && ctx.req.gear_scope == GearScope::LockedOnly
        {
            2
        } else {
            3
        }
        .min(ranked.len());

        let mut chosen: Vec<usize> = Vec::with_capacity(limit);
        chosen.push(0);
        let top = &ranked[0];

        let find_next = |chosen: &[usize], pred: &dyn Fn(&ScreenedCandidate) -> bool| {
            ranked
                .iter()
                .enumerate()
                .position(|(i, c)| !chosen.contains(&i) && pred(c))
        };
        let distinct_loop = |chosen: &[usize], c: &ScreenedCandidate| {
            chosen
                .iter()
                .all(|&j| !ranked[j].has_pre_burst() || !ranked[j].same_pre_burst(c))
        };
        let find_ready_anchor = |chosen: &[usize]| {
            find_next(chosen, &|c| c.is_ready() && distinct_loop(chosen, c))
                .or_else(|| find_next(chosen, &ScreenedCandidate::is_ready))
        };

        // Slot 1: preserve controller competition (PrimaryCore within 10%,
        // Standard Sustained alternate controller within 15%), guarantee a
        // ready anchor for Standard LockedOnly (`limit == 2`) when slot 0 is
        // not ready, or take the runner-up `ranked[1]`.
        if chosen.len() < limit {
            let need_slot1_ready = limit == 2 && tier == TierKey::Standard && !top.is_ready();
            let slot1 = if need_slot1_ready {
                find_ready_anchor(&chosen)
            } else if !top.is_primary_ctrl {
                find_next(&chosen, &|c| {
                    c.is_primary_ctrl && c.rank_val >= top.rank_val * 0.90
                })
            } else {
                None
            }
            .or_else(|| {
                (tier == TierKey::Standard
                    && ctx.req.scenario == ScenarioMode::Sustained
                    && !need_slot1_ready)
                    .then(|| {
                        find_next(&chosen, &|c| {
                            c.ctrl_slot != top.ctrl_slot && c.rank_val >= top.rank_val * 0.85
                        })
                    })
                    .flatten()
            })
            .or_else(|| find_next(&chosen, &|_| true));
            if let Some(idx) = slot1 {
                chosen.push(idx);
            }
        }

        // Slot 2 (`limit == 3`): clean repeatable anchor if neither top-2 is ready;
        // otherwise diversify when Slots 0-1 share a pre-burst prefix, or when
        // top is already PrimaryCore and the next candidate duplicates an already-
        // chosen pre-burst prefix.
        if chosen.len() < limit {
            let need_ready = !chosen.iter().any(|&i| ranked[i].is_ready());
            let default_next = find_next(&chosen, &|_| true);
            let duplicates_loop = top.has_pre_burst()
                && (chosen
                    .get(1)
                    .is_some_and(|&j| top.same_pre_burst(&ranked[j]))
                    || (top.is_primary_ctrl
                        && default_next.is_some_and(|idx| !distinct_loop(&chosen, &ranked[idx]))));
            let slot2 = if need_ready {
                find_ready_anchor(&chosen)
            } else if duplicates_loop {
                find_next(&chosen, &|c| c.is_ready() && distinct_loop(&chosen, c))
                    .or_else(|| find_next(&chosen, &|c| distinct_loop(&chosen, c)))
            } else {
                default_next
            }
            .or(default_next);
            if let Some(idx) = slot2 {
                chosen.push(idx);
            }
        }

        chosen.into_iter().map(|i| ranked[i].clone()).collect()
    }

    fn has_finalists(&self, ctx: &SolveContext<'_>, tier: TierKey) -> bool {
        !self.rank_screened_for_tier(ctx, tier).is_empty()
    }
}

fn solve_pinned_program(
    ctx: &SolveContext<'_>,
    sims_evaluated: &mut u32,
) -> Option<TierSolutionReport> {
    let req = ctx.req;
    let program = req.pinned_program.as_ref()?;
    let mut results = Vec::new();
    let panels = crate::build::panel::compute_squad_panels(&req.squad);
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
                panel
                    .as_ref()
                    .is_none_or(|p| crate::build::domain::panel_satisfies_suit_lock(slot, p))
            })))
    {
        let (roles, _, _) = crate::build::roles::resolve_squad_roles(&req.squad, &panels);
        let plain_roles: Vec<ResolvedRole> = roles.into_iter().map(|(r, _)| r).collect();
        let squad = crate::engine::world::compile_squad_static(&req.squad, &panels, &plain_roles);
        for ctrl in crate::plan::contract::select_controller_candidates(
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
        let manual = search.squad_template.for_manual_program();
        let jobs: Vec<_> = search
            .prepared_hyps
            .iter()
            .enumerate()
            .flat_map(|(i, prep)| prep.ctrl_candidates.iter().map(move |&ctrl| (i, ctrl)))
            .collect();
        par_map(&jobs, |&(i, ctrl)| {
            eval_pinned_hypothesis(search, &manual, &req.squad, i, ctrl)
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
        scenario.report_primary_metric(report),
    )
}

pub(crate) fn solve_combat(req: &CombatSolveRequest) -> CombatSolveResponse {
    let ctx = match SolveContext::build(req) {
        Ok(c) => c,
        Err(msg) => return CombatSolveResponse::err(msg),
    };
    let mut sims_evaluated = 0;
    let pinned_solution = solve_pinned_program(&ctx, &mut sims_evaluated);
    let beams = BeamCandidates::search(&ctx);
    let primary = solve_tiers(&ctx, &beams, None, &mut sims_evaluated);
    let winners = primary.winners;
    let mut tiers_out = par_map(&winners, |spec| build_final_tier_report(&ctx, spec));

    // Extra weapon roles or borrowed charge weapons can displace an incumbent
    // finalist. When that happens, re-evaluate the KeepWeapons space while
    // reusing matching beams and non-borrowed screen/finalist results.
    if req.gear_scope == GearScope::WeaponsAndEquips
        && req
            .squad
            .iter()
            .any(|s| !s.is_empty_slot() && !s.weapon_locked)
    {
        let mut fixed = req.clone();
        fixed.gear_scope = GearScope::KeepWeapons;
        if let Ok(incumbent) = SolveContext::build(&fixed) {
            let identical_hyps = ctx.hypotheses.len() == incumbent.hypotheses.len()
                && (0..ctx.hypotheses.len()).all(|i| same_beam_hypothesis(&ctx, i, &incumbent, i));
            let skip_incumbent = identical_hyps
                && !primary.used_alt_weapon_before_polish
                && winners.len() == ALL_TIERS.len()
                && winners.iter().all(is_valid_clean);
            if skip_incumbent {
                // Reconcile the exact pre-weapon snapshot so a post-polish weapon
                // upgrade on one tier cannot skip a higher-DPS tier adoption that
                // KeepWeapons would take.
                if let Some(mut pre_winners) = primary.pre_weapon_winners {
                    reconcile_tiers(&incumbent, &mut pre_winners, &mut sims_evaluated);
                    for (i, win) in pre_winners.iter().enumerate() {
                        if is_valid_clean(win)
                            && req.scenario.report_primary_metric(&win.report)
                                > req.scenario.report_primary_metric(&tiers_out[i])
                        {
                            tiers_out[i] = build_final_tier_report(&incumbent, win);
                        }
                    }
                }
            } else {
                let fixed_beams = BeamCandidates::search_reusing(&incumbent, Some((&ctx, &beams)));
                let mut reuse = ReusableSearch::default();
                let mut matched_hyps: Vec<Vec<usize>> = Vec::with_capacity(ctx.hypotheses.len());
                for src_hyp in 0..ctx.hypotheses.len() {
                    matched_hyps.push(
                        (0..incumbent.hypotheses.len())
                            .filter(|&inc_hyp| {
                                same_beam_hypothesis(&ctx, src_hyp, &incumbent, inc_hyp)
                            })
                            .collect(),
                    );
                }
                for (skey, entry) in &primary.fast_screen_cache {
                    if entry.used_alt_weapon {
                        continue;
                    }
                    for &inc_hyp in &matched_hyps[skey.hyp_idx as usize] {
                        let mapped = ProgSigKey::new(inc_hyp, skey.ctrl_slot, skey.program.clone());
                        reuse
                            .fast_screen
                            .insert((mapped, entry.tier), entry.clone());
                    }
                }
                for (tier, skey, winner) in &primary.deep_finalists {
                    for &inc_hyp in &matched_hyps[skey.hyp_idx as usize] {
                        let mapped = ProgSigKey::new(inc_hyp, skey.ctrl_slot, skey.program.clone());
                        let mut remapped = winner.clone();
                        remapped.hyp_idx = inc_hyp;
                        reuse.deep_finalists.insert((mapped, *tier), remapped);
                    }
                }
                let fixed_winners =
                    solve_tiers(&incumbent, &fixed_beams, Some(&reuse), &mut sims_evaluated)
                        .winners;
                if tiers_out.is_empty() {
                    tiers_out = par_map(&fixed_winners, |w| build_final_tier_report(&incumbent, w));
                } else {
                    for (i, win) in fixed_winners.iter().enumerate() {
                        if is_valid_clean(win)
                            && (!winners[i].valid
                                || req.scenario.report_primary_metric(&win.report)
                                    > req.scenario.report_primary_metric(&tiers_out[i]))
                        {
                            tiers_out[i] = build_final_tier_report(&incumbent, win);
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

fn solve_tiers(
    ctx: &SolveContext<'_>,
    beams: &BeamCandidates,
    reuse: Option<&ReusableSearch>,
    sims: &mut u32,
) -> TierSolveResult {
    let mut search = TierSearch {
        beams,
        sims_evaluated: 0,
        fast_screen_cache: FxHashMap::default(),
        reuse,
    };
    search.ensure_fast_screen_for_tier(ctx, TierKey::Standard, false);
    if ctx.req.scenario == ScenarioMode::Sustained {
        search.ensure_fast_screen_for_tier(ctx, TierKey::Easy, false);
    }
    if ALL_TIERS
        .iter()
        .any(|&tier| !search.has_finalists(ctx, tier))
    {
        search.ensure_fast_screen_for_tier(ctx, TierKey::Standard, true);
    }
    *sims += search.sims_evaluated;
    let mut used_alt_weapon_before_polish =
        search.fast_screen_cache.values().any(|e| e.used_alt_weapon);
    let record_finalists = ctx.req.gear_scope == GearScope::WeaponsAndEquips;
    let native = par_map(&ALL_TIERS, |&tier| {
        let finalists = search.finalists(ctx, tier);
        let results = par_map(&finalists, |route| {
            let skey = route.program_key();
            if let Some(cached) = reuse.and_then(|r| r.deep_finalists.get(&(skey.clone(), tier))) {
                return (
                    skey,
                    eval::DeepFinalistOutcome {
                        winner: cached.clone(),
                        used_alt_weapon: false,
                        sims: 0,
                    },
                );
            }
            let out = eval_deep_finalist(
                ctx,
                &DeepFinalistJob {
                    tier,
                    hyp_idx: route.hyp_idx,
                    ctrl_slot: route.ctrl_slot,
                    cand_prog: &route.program,
                },
            );
            (skey, out)
        });
        let cost: u32 = results.iter().map(|(_, out)| out.sims).sum();
        let any_alt = results.iter().any(|(_, out)| out.used_alt_weapon);
        let mut reusable = Vec::new();
        let mut best: Option<WinningNative> = None;
        for (skey, out) in results {
            if record_finalists && !out.used_alt_weapon {
                reusable.push((tier, skey, out.winner.clone()));
            }
            if best
                .as_ref()
                .is_none_or(|cur| eval::rank(&out.winner) >= eval::rank(cur))
            {
                best = Some(out.winner);
            }
        }
        (best, cost, any_alt, reusable)
    });
    let mut winners = Vec::new();
    let mut deep_finalists = Vec::new();
    for (win, cost, any_alt, reusable) in native {
        *sims += cost;
        used_alt_weapon_before_polish |= any_alt;
        deep_finalists.extend(reusable);
        if let Some(win) = win {
            winners.push(win);
        }
    }
    if winners.len() != ALL_TIERS.len() {
        return TierSolveResult {
            winners: Vec::new(),
            pre_weapon_winners: None,
            fast_screen_cache: search.fast_screen_cache,
            deep_finalists,
            used_alt_weapon_before_polish,
        };
    }
    let refined = par_map(&winners, |w| {
        let mut winner = w.clone();
        let mut cost = 0;
        if w.report.tier != TierKey::Easy {
            adopt_stronger_same_controller(ctx, &winners, &mut winner, &mut cost);
        }
        let finish = eval::finish_loadout(ctx, &mut winner, &mut cost);
        (winner, cost, finish)
    });
    let mut pre_weapon_slots: Vec<Option<WinningNative>> = Vec::with_capacity(winners.len());
    for (place, (w, cost, finish)) in winners.iter_mut().zip(refined) {
        *place = w;
        *sims += cost;
        used_alt_weapon_before_polish |= finish.used_alt_weapon;
        pre_weapon_slots.push(finish.pre_weapon);
    }
    let pre_weapon_winners = pre_weapon_slots.iter().any(Option::is_some).then(|| {
        winners
            .iter()
            .zip(pre_weapon_slots)
            .map(|(w, pre)| pre.unwrap_or_else(|| w.clone()))
            .collect()
    });
    reconcile_tiers(ctx, &mut winners, sims);
    TierSolveResult {
        winners,
        pre_weapon_winners,
        fast_screen_cache: search.fast_screen_cache,
        deep_finalists,
        used_alt_weapon_before_polish,
    }
}

fn is_valid_clean(w: &WinningNative) -> bool {
    w.valid && is_clean_report(&w.report)
}

/// Before final polish, let Standard/Limit adopt a higher-DPS peer on the same
/// controller without discarding a distinct longer-cycle candidate (which the
/// peer is not polishing and which `reconcile_tiers` will still compare after
/// polish).
fn adopt_stronger_same_controller(
    ctx: &SolveContext<'_>,
    all: &[WinningNative],
    winner: &mut WinningNative,
    cost: &mut u32,
) {
    let tier = winner.report.tier;
    for other in all {
        if other.report.tier == tier || !other.valid || other.ctrl_slot != winner.ctrl_slot {
            continue;
        }
        if tier == TierKey::Limit
            && winner.valid
            && other.report.charge_repeat_count < winner.report.charge_repeat_count
        {
            continue;
        }
        let cur_metric = ctx.req.scenario.report_primary_metric(&winner.report);
        let other_metric = ctx.req.scenario.report_primary_metric(&other.report);
        if other_metric <= cur_metric {
            continue;
        }
        if let Some(adapted) = eval::retier(ctx, other, tier, cost)
            && eval::rank(&adapted) > eval::rank(winner)
        {
            *winner = adapted;
        }
    }
}

fn easy_adoption_floor(easy: &WinningNative, std: &WinningNative) -> f64 {
    if !finalize::is_periodic_report(&easy.report) {
        return 1.0;
    }
    let same_opener = easy.report.program.first().map(|p| p.section)
        == std.report.program.first().map(|p| p.section);
    let std_is_periodic = finalize::is_periodic_report(&std.report);
    let std_is_simpler_periodic =
        std_is_periodic && std.report.button_press_count <= easy.report.button_press_count;
    let std_is_equally_simple = !std.report.has_tail_variation
        && std.report.charge_repeat_count >= easy.report.charge_repeat_count
        && same_opener;
    let easy_has_extra_presses = easy.report.button_press_count > std.report.button_press_count + 2;
    if std_is_simpler_periodic
        || std_is_equally_simple
        || (easy_has_extra_presses
            && easy.report.charge_repeat_count > std.report.charge_repeat_count)
    {
        1.0
    } else if (!easy_has_extra_presses
        || easy.report.charge_repeat_count < std.report.charge_repeat_count)
        && (std.report.has_tail_variation
            || (easy.ctrl_slot != std.ctrl_slot
                && easy.report.button_press_count <= std.report.button_press_count))
    {
        finalize::EASY_PERIODIC_DPS_FLOOR
    } else {
        finalize::EASY_DPS_FLOOR
    }
}

fn reconcile_tiers(ctx: &SolveContext<'_>, winners: &mut [WinningNative], sims: &mut u32) {
    let metric = |w: &WinningNative| ctx.req.scenario.report_primary_metric(&w.report);

    // 1. Standard adopts Limit when Limit retiers cleanly at higher DPS,
    //    unless Standard already holds a clean periodic alternative in LockedOnly.
    if is_valid_clean(&winners[2]) {
        let std_cur = &winners[1];
        let lim = &winners[2];
        let preserve_locked_periodic = is_valid_clean(std_cur)
            && ctx.req.gear_scope == GearScope::LockedOnly
            && std_cur.ctrl_slot != lim.ctrl_slot
            && finalize::is_periodic_report(&std_cur.report)
            && lim.report.has_tail_variation;
        let floor = if preserve_locked_periodic { 0.90 } else { 1.0 };
        let keeps_counter =
            !finalize::counters_attack(&std_cur.report) || finalize::counters_attack(&lim.report);
        if keeps_counter
            && (!is_valid_clean(std_cur) || metric(std_cur) < metric(lim) * floor)
            && let Some(adapted) = eval::retier(ctx, lim, TierKey::Standard, sims)
            && (!is_valid_clean(std_cur)
                || (metric(&adapted) > metric(std_cur)
                    && (ctx.req.scenario == ScenarioMode::Sustained
                        || eval::rank(&adapted) > eval::rank(std_cur))))
        {
            winners[1] = adapted;
        }
    }

    // 2. Easy adopts Standard when Easy is invalid or falls below its simplicity floor.
    if is_valid_clean(&winners[1]) {
        let easy = &winners[0];
        let std_win = &winners[1];
        let periodic = finalize::is_periodic_report(&easy.report);
        let preserves_immediate_start = !is_valid_clean(easy)
            || !periodic
            || easy
                .report
                .cues
                .first()
                .is_none_or(|c| c.press_elapsed_ms > 0)
            || std_win
                .report
                .cues
                .first()
                .is_some_and(|c| c.press_elapsed_ms == 0);
        let keeps_counter =
            !finalize::counters_attack(&easy.report) || finalize::counters_attack(&std_win.report);
        let floor = easy_adoption_floor(easy, std_win);
        if preserves_immediate_start
            && keeps_counter
            && (!is_valid_clean(easy) || metric(easy) < metric(std_win) * floor)
            && let Some(adapted) = eval::retier(ctx, std_win, TierKey::Easy, sims)
            && (!is_valid_clean(easy)
                || (metric(&adapted) > metric(easy)
                    && (ctx.req.scenario == ScenarioMode::Sustained
                        || eval::rank(&adapted) > eval::rank(easy))))
        {
            winners[0] = adapted;
        }
    }

    // 3. Upward monotonicity: a looser tier always inherits a stricter clean winner.
    for i in 1..3 {
        if is_valid_clean(&winners[i - 1])
            && (!is_valid_clean(&winners[i]) || metric(&winners[i - 1]) > metric(&winners[i]))
        {
            winners[i] = winners[i - 1].clone();
            winners[i].report.tier = ALL_TIERS[i];
        }
    }
}
