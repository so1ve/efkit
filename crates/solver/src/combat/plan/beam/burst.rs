use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, DerivedPolicyEntry, HoldKind, InstructionActionKind,
    ProgramInstruction, ResolvedRole, ScenarioMode, SectionKind, TargetInput, TierKey,
};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::SquadSlotStatic;
use crate::combat::operators::{BuffStat, BuffTarget, MoveBlock, MoveList, MoveTacticalRole};
use crate::combat::plan::scenario_primary_metric;

use super::rollout::{
    RolloutScratch, active_takeover_window, calibrate_squad_potential, detect_takeover_ult_slots,
    enhanced_form_until, rollout_burst_completion,
};
use super::state::{
    BurstBeamNode, CompletedTrajectory, RawActionStep, RolloutCtx, SlotChargeEnvelope,
    allows_burst_ultimate_with_probes, append_sustained_controller_closure, available_link_window,
    build_policy_map, charge_borrow_cost_damage, compute_charge_profile_bucket,
    controller_final_strike_unlocks_combo, copy_stepper, find_immediate_precise_followup,
    has_unclosed_energy_locked_p2, make_inflight_probes, make_program_instruction,
    merge_probed_inflight_moves, once_policy, preferred_controller_switch_targets,
    preferred_steps_bonus, prune_pareto_trajectories, slot_has_active_non_pool_chain_continuation,
    squad_supports_plunge, squad_zero_sp_cancel_forms, step_wasted_link_penalty,
    sustained_controller_closed, used_in_burst,
};

fn burst_state_dedup_key(stepper: &SimStepper<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let squad = stepper.squad();
    let now_ms = stepper.world.clock.combat_ms;
    let mut h = rustc_hash::FxHasher::default();
    (now_ms / 250).hash(&mut h);
    stepper.world.current_controller_slot().hash(&mut h);
    (stepper.world.sp_milli / 20_000).hash(&mut h);
    stepper.world.link_stacks.hash(&mut h);
    (stepper.world.refunded_sp_milli / 1_000).hash(&mut h);
    stepper.world.target.primary.inflict_elem.hash(&mut h);
    stepper.world.target.primary.inflict_stacks.hash(&mut h);
    stepper.world.target.break_stacks.hash(&mut h);
    stepper.world.target.primary.is_frozen(now_ms).hash(&mut h);
    for f in &stepper.world.active_fields {
        if f.expires_combat_ms > now_ms {
            f.key.hash(&mut h);
        }
    }
    for a in &stepper.world.target.attachments {
        a.key.hash(&mut h);
    }
    stepper.world.target.damage_pools.len().hash(&mut h);
    for (i, sw) in stepper.world.active_slots().iter().enumerate() {
        sw.stats.battle_casts.hash(&mut h);
        sw.stats.combo_casts.hash(&mut h);
        sw.stats.ult_casts.hash(&mut h);
        if let Some(items) = stepper.world.tactical_items()
            && squad[i].panel.tactical_item.is_some()
        {
            let rt = &items[i];
            (
                rt.charges_left,
                rt.in_flight,
                u64::from(rt.cooldown_until_ms) > now_ms,
                rt.recover_at_ms > 0,
            )
                .hash(&mut h);
        }
        squad[i]
            .kit
            .state_dedup_hash(&sw.local_state, now_ms, &mut h);
    }
    h.finish()
}

fn short_window_team_buff_area(stepper: &SimStepper<'_>) -> f64 {
    let now_ms = stepper.world.clock.combat_ms;
    let mut area = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms > now_ms
            && b.duration_combat_ms > 0
            && b.duration_combat_ms <= 8_000
            && matches!(
                b.target,
                BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
            )
            && matches!(
                b.stat,
                BuffStat::Amp | BuffStat::Vuln | BuffStat::IgnoreRes | BuffStat::BurstTaken
            )
        {
            area += b.value.abs() * ((b.expires_combat_ms - now_ms) as f64 / 1000.0);
        }
    }
    area
}

fn score_burst_sim(
    ctx: &RolloutCtx<'_>,
    sim_stepper_after: &SimStepper<'_>,
    steps: &[RawActionStep],
    sim: &SimStepper<'_>,
) -> (f64, [f64; 4]) {
    let squad = sim_stepper_after.squad();
    let n_slots = squad.len().min(4);
    let mut req_effs = [1.0; 4];
    for (i, slot_req) in req_effs.iter_mut().enumerate().take(n_slots) {
        *slot_req = sim
            .world
            .slot_peak_required_eff(i)
            .max(sim_stepper_after.world.slot_peak_required_eff(i));
    }
    let cushion = ctx.tier.charge_cushion();
    let mut tight_cnt = 0u8;
    if ctx.scenario == ScenarioMode::Sustained && ctx.tier == TierKey::Easy {
        for (i, &req) in req_effs.iter().enumerate().take(n_slots) {
            if sim.world.active_slots()[i].stats.ult_casts > 0
                && crate::combat::report::energy::charge_target(req, cushion)
                    > ctx.envelopes[i].max_eff + 1e-4
            {
                tight_cnt += 1;
            }
        }
    }
    let borrow_pen =
        charge_borrow_cost_damage(squad, ctx.envelopes, &req_effs, sim.world.total_damage);
    let pref_bonus = preferred_steps_bonus(steps, ctx.calib.ref_dps) * 10.0;
    let eff_dmg = (sim.world.total_damage + pref_bonus - borrow_pen).max(0.0);
    let mut obj = scenario_primary_metric(ctx.scenario, eff_dmg, sim.world.clock.elapsed_ms);
    if tight_cnt > 0 {
        obj *= crate::combat::report::energy::tight_charge_factor(tight_cnt, cushion);
    }
    (obj, req_effs)
}

fn primary_ult_requirement_met(
    ctx: &RolloutCtx<'_>,
    squad: &[SquadSlotStatic],
    world: &crate::combat::engine::world::WorldState,
) -> bool {
    if ctx.scenario != ScenarioMode::Sustained {
        return true;
    }
    let n_slots = squad.len().min(4);
    let mut has_allowed_primary = false;
    for (idx, s) in squad.iter().enumerate().take(n_slots) {
        if (ctx.allowed_ult_mask & (1u8 << idx)) != 0 && s.role == ResolvedRole::PrimaryCore {
            has_allowed_primary = true;
            if world.active_slots()[idx].stats.ult_casts > 0 {
                return true;
            }
        }
    }
    !has_allowed_primary
}

fn push_finished_trajectory(
    ctx: &RolloutCtx<'_>,
    traj_steps: Vec<RawActionStep>,
    sim: &SimStepper<'_>,
    (eval_score, req_effs): (f64, [f64; 4]),
    out: &mut Vec<CompletedTrajectory>,
) {
    let n_slots = sim.squad().len().min(4);
    let bucket = compute_charge_profile_bucket(&req_effs, ctx.envelopes, n_slots);
    let ult_cnt = sim
        .world
        .active_slots()
        .iter()
        .filter(|s| s.stats.ult_casts > 0)
        .count() as u8;
    out.push(CompletedTrajectory {
        steps: traj_steps,
        eval_score,
        charge_profile_bucket: bucket,
        ult_cast_count: ult_cnt,
    });
}

fn record_burst_terminal<'a>(
    ctx: &RolloutCtx<'_>,
    st: &SimStepper<'a>,
    steps: &[RawActionStep],
    out: &mut Vec<CompletedTrajectory>,
    scratch: &mut Option<SimStepper<'a>>,
) {
    let squad = st.squad();
    if !primary_ult_requirement_met(ctx, squad, &st.world) {
        return;
    }
    let term = copy_stepper(scratch, st);
    let mut closed_steps = steps.to_vec();
    if ctx.scenario == ScenarioMode::Sustained {
        let mut mscratch = MoveList {
            items: Vec::with_capacity(8),
        };
        if has_unclosed_energy_locked_p2(st, &mut mscratch) {
            return;
        }
        if !append_sustained_controller_closure(
            term,
            closed_steps.len(),
            |s| closed_steps.push(s),
            &mut mscratch,
        ) {
            return;
        }
    }
    term.finish_in_place(&mut SimObservers::none());
    if !term.any_blocked
        && (ctx.scenario != ScenarioMode::Sustained || sustained_controller_closed(&term.world))
    {
        let score = score_burst_sim(ctx, st, &closed_steps, term);
        push_finished_trajectory(ctx, closed_steps, term, score, out);
    }
}

fn record_burst_rollout(
    ctx: &RolloutCtx<'_>,
    full_steps: Vec<RawActionStep>,
    sim: &SimStepper<'_>,
    mut score: (f64, [f64; 4]),
    out: &mut Vec<CompletedTrajectory>,
) {
    if sim.any_blocked
        || !primary_ult_requirement_met(ctx, sim.squad(), &sim.world)
        || (ctx.scenario == ScenarioMode::Sustained && !sustained_controller_closed(&sim.world))
    {
        return;
    }
    if ctx.scenario == ScenarioMode::Sustained {
        let mut mscratch = MoveList {
            items: Vec::with_capacity(8),
        };
        if has_unclosed_energy_locked_p2(sim, &mut mscratch) {
            score.0 *= 0.65;
        }
    }
    push_finished_trajectory(ctx, full_steps, sim, score, out);
}

struct BurstScratch<'a> {
    probes: [Option<SimStepper<'a>>; 3],
    avail_link: (u8, u64),
    preview: Option<SimStepper<'a>>,
    child: Option<SimStepper<'a>>,
    rollout: RolloutScratch<'a>,
    steps: Vec<RawActionStep>,
    candidates: Vec<(RawActionStep, bool, u16)>,
    seen_states: FxHashMap<u64, (usize, f64, f64)>,
    move_scratch: MoveList,
    probe_list: MoveList,
    exec_scratch: MoveList,
}

impl BurstScratch<'_> {
    fn new() -> Self {
        Self {
            probes: [None, None, None],
            avail_link: (0, 0),
            preview: None,
            child: None,
            rollout: RolloutScratch::default(),
            steps: Vec::new(),
            candidates: Vec::new(),
            seen_states: FxHashMap::default(),
            move_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
            probe_list: MoveList {
                items: Vec::with_capacity(8),
            },
            exec_scratch: MoveList {
                items: Vec::with_capacity(8),
            },
        }
    }
}

fn collect_burst_candidates<'a>(
    ctx: &RolloutCtx<'_>,
    cur_st: &SimStepper<'a>,
    node: &BurstBeamNode<'_>,
    depth: usize,
    include_plunge: bool,
    active_takeover: Option<(u8, u64, bool)>,
    scratch: &mut BurstScratch<'a>,
) {
    let squad = cur_st.squad();
    let n_slots = squad.len().min(4);
    let probes = make_inflight_probes(cur_st, &mut scratch.probes);
    scratch.avail_link = available_link_window(cur_st, probes);
    let uncast_primary_ult_imminent = ctx.allow_inflight_combo_ult
        && node
            .steps
            .last()
            .is_some_and(|last| last.action == InstructionActionKind::Combo)
        && (0..n_slots).any(|i| {
            squad[i].role == ResolvedRole::PrimaryCore
                && cur_st.world.active_slots()[i].stats.ult_casts == 0
                && std::iter::once(cur_st)
                    .chain(probes.into_iter().flatten())
                    .any(|st| {
                        st.describe_slot_moves(i, false, &mut scratch.move_scratch);
                        scratch.move_scratch.items.iter().any(|m| {
                            m.action == InstructionActionKind::Ultimate
                                && matches!(m.block, None | Some(MoveBlock::ActorBusy { .. }))
                        })
                    })
        });
    let cand_steps = &mut scratch.candidates;
    cand_steps.clear();
    if let Some(precise_step) = find_immediate_precise_followup(
        cur_st,
        probes,
        node.steps.last(),
        SectionKind::BurstPayoff,
        ctx.policy_map,
        &mut scratch.move_scratch,
        &mut scratch.probe_list,
    ) {
        cand_steps.push((precise_step, false, 14));
        return;
    }

    let now_ms = cur_st.world.clock.combat_ms;
    let human_sustained_closure =
        ctx.scenario == ScenarioMode::Sustained && ctx.tier != TierKey::Limit;
    let post_primary_stance_idle = ctx.scenario == ScenarioMode::Sustained
        && primary_ult_requirement_met(ctx, squad, &cur_st.world)
        && active_takeover.is_none();
    let any_ready_ult = (0..n_slots).any(|i| {
        (ctx.allowed_ult_mask & (1u8 << i)) != 0
            && cur_st.world.active_slots()[i].stats.ult_casts == 0
            && allows_burst_ultimate_with_probes(cur_st, probes, i, None)
            && std::iter::once(cur_st)
                .chain(probes.into_iter().flatten())
                .any(|st| {
                    st.world.effective_energy_milli(i) >= st.world.active_slots()[i].ult_cost_milli
                        && now_ms >= st.world.active_slots()[i].ult_cd_until_ms
                })
    });
    let any_ready_core_ult = (0..n_slots).any(|i| {
        squad[i].role != ResolvedRole::PureSupport
            && (ctx.allowed_ult_mask & (1u8 << i)) != 0
            && cur_st.world.active_slots()[i].stats.ult_casts == 0
            && allows_burst_ultimate_with_probes(cur_st, probes, i, None)
            && std::iter::once(cur_st)
                .chain(probes.into_iter().flatten())
                .any(|st| {
                    st.world.effective_energy_milli(i) >= st.world.active_slots()[i].ult_cost_milli
                        && now_ms >= st.world.active_slots()[i].ult_cd_until_ms
                })
    });
    let any_imminent_uncast_ult = !(post_primary_stance_idle && ctx.tier == TierKey::Easy)
        && (0..n_slots).any(|i| {
            (ctx.allowed_ult_mask & (1u8 << i)) != 0
                && cur_st.world.active_slots()[i].stats.ult_casts == 0
                && (!post_primary_stance_idle || squad[i].role != ResolvedRole::PureSupport)
                && (squad[i].role != ResolvedRole::PureSupport || ctx.calib.slot_ult_value[i] > 1.0)
                && {
                    let sw = &cur_st.world.active_slots()[i];
                    let e_max = (i64::from(sw.spend_acc.start_milli)
                        + i64::from(sw.spend_acc.flat_milli))
                        as f64
                        + (sw.spend_acc.total_base_milli() as f64) * ctx.envelopes[i].max_eff;
                    sw.ult_cost_milli > 0 && e_max >= (sw.ult_cost_milli as f64) * 0.78
                }
        });
    let has_active_plunge_field = post_primary_stance_idle
        && (cur_st
            .world
            .active_fields
            .iter()
            .any(|f| f.consume_on_plunge && f.expires_combat_ms > now_ms)
            || probes.into_iter().flatten().any(|pr| {
                pr.world
                    .active_fields
                    .iter()
                    .any(|f| f.consume_on_plunge && f.expires_combat_ms > pr.world.clock.combat_ms)
            }));
    let mut any_unblocked_p2 = false;
    let mut any_waiting_fs_p2 = false;
    if post_primary_stance_idle {
        any_waiting_fs_p2 = has_unclosed_energy_locked_p2(cur_st, &mut scratch.probe_list);
        for i in 0..n_slots {
            if cur_st.world.active_slots()[i].stats.ult_casts == 0 {
                continue;
            }
            cur_st.describe_slot_moves(i, false, &mut scratch.move_scratch);
            for m in &scratch.move_scratch.items {
                if m.action == InstructionActionKind::UltimateP2 {
                    if m.block.is_none() || matches!(m.block, Some(MoveBlock::ActorBusy { .. })) {
                        any_unblocked_p2 = true;
                    } else if matches!(m.block, Some(MoveBlock::NeedsFinalStrikes { .. })) {
                        any_waiting_fs_p2 = true;
                    }
                }
            }
            if !any_unblocked_p2 {
                for pr in probes.into_iter().flatten() {
                    pr.describe_slot_moves(i, false, &mut scratch.probe_list);
                    if scratch.probe_list.items.iter().any(|m| {
                        m.action == InstructionActionKind::UltimateP2
                            && (m.block.is_none()
                                || matches!(m.block, Some(MoveBlock::ActorBusy { .. })))
                    }) {
                        any_unblocked_p2 = true;
                        break;
                    }
                }
            }
        }
    }
    let all_burst_ults_done =
        post_primary_stance_idle && !any_ready_ult && !any_imminent_uncast_ult;
    let all_ults_and_p2_done =
        all_burst_ults_done && !any_unblocked_p2 && !any_waiting_fs_p2 && !has_active_plunge_field;
    let any_armed_payoff_pending = human_sustained_closure
        && all_ults_and_p2_done
        && (0..n_slots).any(|i| {
            cur_st.describe_slot_moves(i, false, &mut scratch.move_scratch);
            scratch
                .move_scratch
                .items
                .iter()
                .any(|m| m.action == InstructionActionKind::Battle && m.is_armed_payoff)
                || probes.into_iter().flatten().any(|pr| {
                    pr.describe_slot_moves(i, false, &mut scratch.probe_list);
                    scratch
                        .probe_list
                        .items
                        .iter()
                        .any(|m| m.action == InstructionActionKind::Battle && m.is_armed_payoff)
                })
        });
    let burst_payoff_concluded =
        human_sustained_closure && all_ults_and_p2_done && !any_armed_payoff_pending;

    for (slot_idx, slot_static) in squad.iter().enumerate().take(n_slots) {
        let active_enhanced_form = enhanced_form_until(cur_st, active_takeover, slot_idx).is_some();
        let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
            cur_st,
            slot_idx,
            &mut scratch.probe_list,
            ctx.policy_map,
        );
        let self_just_comboed = (uncast_primary_ult_imminent
            || slot_static.role == ResolvedRole::PrimaryCore)
            && node.steps.last().is_some_and(|last| {
                usize::from(last.slot_idx) == slot_idx
                    && (slot_static.role != ResolvedRole::PrimaryCore
                        || last.action == InstructionActionKind::Combo)
            });
        let max_3pc_eff = ctx.envelopes[slot_idx].max_3pc_eff;
        cur_st.describe_slot_moves(slot_idx, include_plunge, &mut scratch.move_scratch);
        merge_probed_inflight_moves(
            slot_idx,
            include_plunge,
            false,
            self_just_comboed.then_some((cur_st.world.clock.combat_ms, max_3pc_eff)),
            &mut scratch.move_scratch,
            probes,
            &mut scratch.probe_list,
        );

        for mv in &scratch.move_scratch.items {
            if slot_static.role == ResolvedRole::PureSupport && mv.consumes_team_reaction_for_self {
                continue;
            }
            let mode = mv
                .derived_policy_key
                .and_then(|k| ctx.policy_map.get(k))
                .copied()
                .unwrap_or_default();
            if mode == DerivedMovePolicyMode::Forbid
                || once_policy(mv, ctx.policy_map)
                    .is_some_and(|key| used_in_burst(&node.steps, key))
            {
                continue;
            }
            let is_pref = mode == DerivedMovePolicyMode::Prefer;
            let is_once_per_round = mode == DerivedMovePolicyMode::OncePerRound;
            let is_zero_sp_battle =
                mv.action == InstructionActionKind::Battle && mv.sp_cost_milli == 0;
            let is_cancel_toggle = is_zero_sp_battle && mv.ergonomics_cost >= 18;
            if is_cancel_toggle {
                if !is_pref && !is_once_per_round && ctx.tier != TierKey::Limit {
                    continue;
                }
                if cur_st.world.clock.combat_ms
                    < node.last_zero_sp_ms[slot_idx].saturating_add(4_000)
                {
                    continue;
                }
            }

            let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                None
            } else {
                Some(mv.form_id)
            };
            let is_low_cost_pool_prep = mv.action == InstructionActionKind::Battle
                && form_opt.is_some()
                && mv.sp_cost_milli > 0
                && mv.sp_cost_milli <= 25_000;
            if is_low_cost_pool_prep && !is_pref {
                if ctx.tier == TierKey::Easy
                    || all_ults_and_p2_done
                    || (human_sustained_closure && all_burst_ults_done)
                {
                    continue;
                }
                if !cur_st.world.target.damage_pools.is_empty()
                    && !cur_st.world.target.damage_pools.iter().any(|p| {
                        p.expires_combat_ms > cur_st.world.clock.combat_ms.saturating_add(3_000)
                    })
                {
                    continue;
                }
            }

            let push_unique =
                |mut step: RawActionStep,
                 zsp: bool,
                 ergo: u16,
                 list: &mut Vec<(RawActionStep, bool, u16)>| {
                    step.preferred_policy = mv.derived_policy_key.filter(|_| is_pref);
                    if !list.iter().any(|(x, _, _)| {
                        x.slot_idx == step.slot_idx
                            && x.action == step.action
                            && x.form_id == step.form_id
                            && x.cue == step.cue
                            && x.cue_value == step.cue_value
                    }) {
                        list.push((step, zsp, ergo));
                    }
                };

            let mk_bstep = |action: InstructionActionKind, cue: CueConditionKind, cue_value: u8| {
                RawActionStep {
                    slot_idx: slot_idx as u8,
                    action,
                    form_id: form_opt,
                    cue,
                    cue_value,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: cur_st.world.clock.combat_ms,
                    section: SectionKind::BurstPayoff,
                    template_round: 0,
                    once_policy: once_policy(mv, ctx.policy_map),
                    preferred_policy: mv.derived_policy_key.filter(|_| is_pref),
                }
            };

            match mv.action {
                InstructionActionKind::Ultimate => {
                    let post_core_empty_support_buff = human_sustained_closure
                        && post_primary_stance_idle
                        && slot_static.role == ResolvedRole::PureSupport
                        && !any_ready_core_ult
                        && !any_imminent_uncast_ult
                        && !any_unblocked_p2
                        && !any_waiting_fs_p2
                        && !has_active_plunge_field
                        && slot_static
                            .ult_charge_profile
                            .short_burst_window_ms
                            .is_some()
                        && slot_static.ult_charge_profile.convertible_sp_gain_milli == 0
                        && mv.tactical_role != MoveTacticalRole::PlungeEnabler;
                    if has_active_chain_cont || post_core_empty_support_buff {
                        continue;
                    }
                    // A takeover reserves the controller, but leaves off-field casts available.
                    if !mv.can_off_field
                        && active_takeover.is_some_and(|(fc, _, _)| slot_idx as u8 != fc)
                    {
                        continue;
                    }
                    if (ctx.allowed_ult_mask & (1u8 << slot_idx)) != 0
                        && allows_burst_ultimate_with_probes(
                            cur_st,
                            probes,
                            slot_idx,
                            self_just_comboed.then_some(max_3pc_eff),
                        )
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                    {
                        push_unique(
                            mk_bstep(
                                InstructionActionKind::Ultimate,
                                CueConditionKind::OnReady,
                                0,
                            ),
                            false,
                            mv.ergonomics_cost,
                            cand_steps,
                        );
                    }
                }
                InstructionActionKind::UltimateP2 => {
                    let p2_expiring_soon = mv
                        .followup_window
                        .and_then(|(_, rem)| rem)
                        .is_some_and(|rem| rem <= 3_800);
                    let carry_stance_active =
                        active_takeover.is_some_and(|(fc, _, _)| usize::from(fc) != slot_idx);
                    if ctx.scenario == ScenarioMode::Sustained
                        && slot_static.role == ResolvedRole::PureSupport
                        && (!primary_ult_requirement_met(ctx, squad, &cur_st.world)
                            || carry_stance_active)
                        && !p2_expiring_soon
                    {
                        continue;
                    }
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                            if remaining <= 2
                                && (slot_static.role != ResolvedRole::PureSupport
                                    || !uncast_primary_ult_imminent) =>
                        {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::AfterFinalStrike,
                                    remaining.max(1),
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        _ => {}
                    }
                }
                InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                    if active_takeover
                        .is_some_and(|(fc, _, is_forced)| is_forced && slot_idx as u8 != fc)
                        && !is_pref
                    {
                        continue;
                    }
                    if mv.block.is_none()
                        || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        || cur_st.has_pending_active_cues()
                    {
                        push_unique(
                            mk_bstep(mv.action, CueConditionKind::OnReady, 0),
                            false,
                            mv.ergonomics_cost,
                            cand_steps,
                        );
                    }
                }
                InstructionActionKind::Combo => {
                    if has_active_chain_cont && !mv.is_precise_followup {
                        continue;
                    }
                    let is_free_followup_combo =
                        mv.followup_window.is_some() && !mv.consumes_combo_prompt;
                    if let Some((fc, _, is_forced)) = active_takeover
                        && slot_idx as u8 != fc
                    {
                        // Inside a forced takeover window, only allow at most one immediate,
                        // non-disruptive off-field reaction-sustaining Combo per non-support ally,
                        // while always allowing free 0-SP non-prompt follow-ups (e.g. rossi_combo_p2).
                        // Non-forced enhanced stances allow 0-SP off-field ally Combos freely.
                        let already_used = !is_free_followup_combo
                            && (node.ally_takeover_combo_mask & (1u8 << slot_idx)) != 0;
                        let takeover_block_ok = mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || matches!(
                                mv.block,
                                Some(MoveBlock::SkillCooldown {
                                    remain_combat_ms,
                                    ..
                                }) if remain_combat_ms <= 1_800
                                    && cur_st
                                        .world
                                        .active_prompt_for_slot(slot_idx as u8)
                                        .is_some_and(|p| p.remain_combat_ms > remain_combat_ms)
                            );
                        let blocked_by_takeover = if is_forced {
                            already_used
                                || !mv.can_off_field
                                || !mv.preserves_controller_chain
                                || mv.consumes_team_reaction_for_self
                                || (slot_static.role == ResolvedRole::PureSupport
                                    && !is_free_followup_combo)
                                || (!is_free_followup_combo && !takeover_block_ok)
                        } else {
                            !mv.can_off_field
                                || !mv.preserves_controller_chain
                                || mv.consumes_team_reaction_for_self
                        };
                        if !is_pref && blocked_by_takeover {
                            continue;
                        }
                    }
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            if is_free_followup_combo
                                && slot_static.role == ResolvedRole::PrimaryCore
                                && cur_st.world.active_slots()[slot_idx].stats.ult_casts == 0
                                && (ctx.allowed_ult_mask & (1u8 << slot_idx)) != 0
                                && cur_st.world.effective_energy_milli(slot_idx)
                                    >= cur_st.world.active_slots()[slot_idx].ult_cost_milli
                                && (short_window_team_buff_area(cur_st) > 0.0
                                    || probes
                                        .into_iter()
                                        .flatten()
                                        .any(|pr| short_window_team_buff_area(pr) > 0.0))
                            {
                                continue;
                            }
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        Some(
                            MoveBlock::SkillCooldown {
                                remain_combat_ms, ..
                            }
                            | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                        ) if !burst_payoff_concluded
                            && remain_combat_ms <= 2_500
                            && cur_st
                                .world
                                .active_prompt_for_slot(slot_idx as u8)
                                .is_some() =>
                        {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::MissingComboPrompt {
                            unlock_by_final_strikes,
                            ..
                        }) if !burst_payoff_concluded
                            && unlock_by_final_strikes > 0
                            && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_000 =>
                        {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::AfterFinalStrike,
                                    unlock_by_final_strikes.min(2),
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::MissingComboPrompt { .. })
                            if !burst_payoff_concluded
                                && cur_st.has_pending_active_cues()
                                && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                        {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        blk if !burst_payoff_concluded
                            && controller_final_strike_unlocks_combo(cur_st, slot_idx, blk) =>
                        {
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                        _ => {}
                    }
                }
                InstructionActionKind::Battle => {
                    // Once all burst Ultimates and enhanced stances have concluded in Sustained
                    // Easy/Standard, do not start next-cycle paid base Battles just to dump
                    // leftover banked SP (allowing only armed payoffs, active Link cash-ins,
                    // PrimaryCore Crush cash-ins, or PrimaryCore controller freeze/heavy arming
                    // while an UltimateP2 still needs Final Strikes).
                    let post_core_ult_next_cycle_setup = human_sustained_closure
                        && all_burst_ults_done
                        && (matches!(mv.tactical_role, MoveTacticalRole::OpeningSetup { .. })
                            || (slot_static.role == ResolvedRole::PureSupport
                                && mv.opens_final_strike_window.is_some()));
                    let cashes_burst_link =
                        scratch.avail_link.0 > 0 && slot_static.role != ResolvedRole::PureSupport;
                    let cashes_primary_break = slot_static.role == ResolvedRole::PrimaryCore
                        && mv.consumes_team_reaction_for_self
                        && (cur_st.world.target.break_stacks > 0
                            || probes
                                .into_iter()
                                .flatten()
                                .any(|pr| pr.world.target.break_stacks > 0));
                    let owns_waiting_p2 = scratch.move_scratch.items.iter().any(|m| {
                        m.action == InstructionActionKind::UltimateP2
                            && matches!(m.block, Some(MoveBlock::NeedsFinalStrikes { .. }))
                    });
                    let arms_controller_fs_for_p2 = any_waiting_fs_p2
                        && !any_unblocked_p2
                        && slot_static.role == ResolvedRole::PrimaryCore
                        && (usize::from(cur_st.world.current_controller_slot()) == slot_idx
                            || owns_waiting_p2)
                        && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }));
                    if !active_enhanced_form
                        && form_opt.is_none()
                        && mv.sp_cost_milli > 0
                        && !mv.is_armed_payoff
                        && !cashes_burst_link
                        && !cashes_primary_break
                        && !arms_controller_fs_for_p2
                        && !is_pref
                        && ((human_sustained_closure && all_burst_ults_done)
                            || post_core_ult_next_cycle_setup)
                    {
                        continue;
                    }
                    // Inside (or immediately after pressing) a takeover / enhanced stance Ultimate,
                    // isolate Battle actions to the carry (except pool-closing finishers,
                    // 0-SP combo-counted follow-ups, or explicit user-preferred derived moves).
                    let is_off_field_free_followup =
                        mv.counts_as_combo && mv.sp_cost_milli == 0 && mv.can_off_field;
                    if active_takeover.is_some_and(|(fc, _, _)| slot_idx as u8 != fc)
                        && !mv.waits_for_inflight_damage
                        && !is_off_field_free_followup
                        && !is_pref
                    {
                        continue;
                    }
                    let sp_wait_ok = match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => true,
                        Some(
                            MoveBlock::SkillCooldown {
                                remain_combat_ms, ..
                            }
                            | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                        ) => remain_combat_ms <= 2_500,
                        Some(MoveBlock::InsufficientSp { required_milli }) => {
                            let max_sp_wait = if cur_st.horizon_combat_ms().is_some() {
                                100_000
                            } else if active_enhanced_form || is_low_cost_pool_prep {
                                95_000
                            } else if depth == 0 {
                                60_000
                            } else if depth <= 2 {
                                35_000
                            } else {
                                18_000
                            };
                            required_milli - cur_st.world.sp_milli <= max_sp_wait
                        }
                        Some(MoveBlock::AlreadyInStance { .. })
                            if ctx.scenario == ScenarioMode::Sustained
                                && active_takeover.is_none()
                                && !primary_ult_requirement_met(ctx, squad, &cur_st.world)
                                && matches!(
                                    mv.tactical_role,
                                    MoveTacticalRole::OpeningSetup {
                                        priority,
                                        active: true
                                    } if priority >= 2
                                )
                                && !cur_st.world.target.damage_pools.is_empty() =>
                        {
                            let max_pool_wait = if cur_st.world.sp_milli >= 115_000 {
                                3_950
                            } else {
                                4_800
                            };
                            let now_cb = cur_st.world.clock.combat_ms;
                            cur_st.world.target.damage_pools.iter().all(|p| {
                                p.expires_combat_ms <= now_cb.saturating_add(max_pool_wait)
                            })
                        }
                        _ => cur_st.has_pending_active_cues() && form_opt.is_some(),
                    };
                    if sp_wait_ok {
                        push_unique(
                            mk_bstep(InstructionActionKind::Battle, CueConditionKind::OnReady, 0),
                            is_zero_sp_battle,
                            mv.ergonomics_cost,
                            cand_steps,
                        );
                        let already_cast_stance_battle = active_enhanced_form
                            && node
                                .steps
                                .iter()
                                .rev()
                                .take_while(|s| {
                                    s.section == SectionKind::BurstPayoff
                                        && !(usize::from(s.slot_idx) == slot_idx
                                            && s.action == InstructionActionKind::Ultimate)
                                })
                                .any(|s| {
                                    usize::from(s.slot_idx) == slot_idx
                                        && s.action == InstructionActionKind::Battle
                                });
                        if already_cast_stance_battle
                            && form_opt.is_none()
                            && mv.sp_cost_milli > 0
                            && !mv.is_armed_payoff
                            && usize::from(cur_st.world.current_controller_slot()) == slot_idx
                            && enhanced_form_until(cur_st, active_takeover, slot_idx).is_some_and(
                                |until| until > cur_st.world.clock.combat_ms.saturating_add(4_500),
                            )
                        {
                            let sp_deficit = mv
                                .sp_cost_milli
                                .saturating_sub(cur_st.world.sp_milli)
                                .max(0);
                            let base_fs = ((sp_deficit / 35_000) as u8).clamp(0, 2);
                            let target_fs = (base_fs + 2).min(3);
                            push_unique(
                                mk_bstep(
                                    InstructionActionKind::Battle,
                                    CueConditionKind::AfterFinalStrike,
                                    target_fs,
                                ),
                                false,
                                mv.ergonomics_cost,
                                cand_steps,
                            );
                        }
                    }
                }
                InstructionActionKind::Hold | InstructionActionKind::SwitchController => {}
            }
        }
    }

    for target_ctrl in preferred_controller_switch_targets(cur_st, probes, &node.steps) {
        cand_steps.push((
            RawActionStep {
                slot_idx: target_ctrl,
                action: InstructionActionKind::SwitchController,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                press_combat_ms: cur_st.world.clock.combat_ms,
                section: SectionKind::BurstPayoff,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            },
            false,
            4,
        ));
    }

    // Allow one hold to advance enhanced attacks and SP when the carry has no Battle or Combo.
    if !node
        .steps
        .iter()
        .any(|s| s.section == SectionKind::BurstPayoff && s.action == InstructionActionKind::Hold)
        && let Some(slot_idx) = (0..n_slots).find(|&i| {
            enhanced_form_until(cur_st, active_takeover, i)
                .is_some_and(|until| until > cur_st.world.clock.combat_ms.saturating_add(2_200))
                && !cand_steps.iter().any(|(s, _, _)| {
                    usize::from(s.slot_idx) == i
                        && matches!(
                            s.action,
                            InstructionActionKind::Battle | InstructionActionKind::Combo
                        )
                })
        })
    {
        cand_steps.push((
            RawActionStep {
                slot_idx: slot_idx as u8,
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(HoldKind::CustomDuration),
                hold_ms: Some(2_500),
                press_combat_ms: cur_st.world.clock.combat_ms,
                section: SectionKind::BurstPayoff,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            },
            false,
            0,
        ));
    }
}

struct BurstExpandCfg {
    depth: usize,
    include_plunge: bool,
    takeover_ult_slots: [Option<bool>; 4],
}

fn expand_burst_layer<'a>(
    ctx: &RolloutCtx<'_>,
    beam: &[BurstBeamNode<'a>],
    cfg: &BurstExpandCfg,
    scratch: &mut BurstScratch<'a>,
    completed: &mut Vec<CompletedTrajectory>,
) -> Vec<BurstBeamNode<'a>> {
    let mut next_layer: Vec<BurstBeamNode<'a>> = Vec::with_capacity(beam.len() * 6);
    scratch.seen_states.clear();
    let mut current = None;

    for node in beam {
        let cur_st = copy_stepper(&mut current, &node.stepper);
        cur_st.flush_now();
        let squad = cur_st.squad();

        let active_takeover =
            active_takeover_window(cur_st, node.steps.last(), &cfg.takeover_ult_slots);
        collect_burst_candidates(
            ctx,
            cur_st,
            node,
            cfg.depth,
            cfg.include_plunge,
            active_takeover,
            scratch,
        );

        for (mut raw_step, is_zsp, _ergo) in scratch.candidates.drain(..) {
            let parent_stance_until = (ctx.scenario == ScenarioMode::Sustained
                && ctx.tier != TierKey::Limit
                && raw_step.action == InstructionActionKind::Battle)
                .then(|| {
                    enhanced_form_until(cur_st, active_takeover, usize::from(raw_step.slot_idx))
                })
                .flatten();
            let child_st = copy_stepper(&mut scratch.child, cur_st);
            let prog_idx = node.steps.len();
            if !child_st.step_request(
                prog_idx,
                &raw_step.request(squad),
                &mut scratch.exec_scratch,
            ) || child_st.any_blocked
            {
                continue;
            }
            if let Some(until_ms) = parent_stance_until
                && child_st.world.clock.combat_ms > until_ms.saturating_add(950)
                && child_st
                    .world
                    .slot_active_enhanced_stance(usize::from(raw_step.slot_idx), squad)
                    .is_none()
            {
                continue;
            }
            raw_step.press_combat_ms = child_st.world.clock.combat_ms;

            // Let pending hits resolve for 950 ms before comparing burst prefixes.
            let (sig, partial_val, buff_area, settled_links, settled_dmg) = if child_st
                .has_pending_active_cues()
            {
                let bprev = copy_stepper(&mut scratch.preview, child_st);
                bprev.advance_by_combat_ms(950);
                (
                    burst_state_dedup_key(bprev),
                    bprev.world.total_damage
                        - ctx.calib.ref_dps * ((bprev.world.clock.elapsed_ms as f64) / 1000.0),
                    short_window_team_buff_area(bprev),
                    bprev.world.link_stacks,
                    (!bprev.has_pending_active_cues()).then_some(bprev.world.total_damage),
                )
            } else {
                (
                    burst_state_dedup_key(child_st),
                    child_st.world.total_damage
                        - ctx.calib.ref_dps * ((child_st.world.clock.elapsed_ms as f64) / 1000.0),
                    short_window_team_buff_area(child_st),
                    child_st.world.link_stacks,
                    Some(child_st.world.total_damage),
                )
            };
            if let Some(&(_existing_idx, prev_partial, prev_buff_area)) =
                scratch.seen_states.get(&sig)
                && partial_val <= prev_partial + 1.0
                && buff_area <= prev_buff_area + 0.30
            {
                continue;
            }

            let link_pen_dmg = step_wasted_link_penalty(
                cur_st,
                scratch.avail_link,
                settled_links,
                settled_dmg,
                raw_step.press_combat_ms,
                &raw_step,
                ctx.calib.ref_dps,
            ) * 0.25;

            // Score partial burst node via fast base-policy rollout `\pi_0` and record its completed trajectory directly!
            let child_steps = &mut scratch.steps;
            child_steps.clone_from(&node.steps);
            child_steps.push(raw_step);
            let (roll, rsteps) = rollout_burst_completion(
                child_st,
                &mut scratch.rollout,
                ctx.allowed_ult_mask,
                cfg.include_plunge,
                ctx.tier,
                ctx.policy_map,
                child_steps,
            );
            let mut full_roll_steps = Vec::with_capacity(child_steps.len() + rsteps.len());
            full_roll_steps.extend_from_slice(child_steps);
            full_roll_steps.extend_from_slice(rsteps);
            let score = score_burst_sim(ctx, child_st, &full_roll_steps, roll);
            let link_pen =
                scenario_primary_metric(ctx.scenario, link_pen_dmg, roll.world.clock.elapsed_ms);
            let roll_score = (score.0 - link_pen).max(0.0);
            record_burst_rollout(ctx, full_roll_steps, roll, (roll_score, score.1), completed);

            let mut next_zsp = node.last_zero_sp_ms;
            if is_zsp {
                next_zsp[child_steps.last().unwrap().slot_idx as usize] =
                    child_st.world.clock.combat_ms;
            }
            let mut next_ally_tc_mask = node.ally_takeover_combo_mask;
            if let Some((fc, _, true)) = active_takeover
                && let Some(last) = child_steps.last()
                && last.action == InstructionActionKind::Combo
                && last.form_id.is_none()
                && last.slot_idx != fc
            {
                next_ally_tc_mask |= 1u8 << last.slot_idx;
            }

            let cand_node = || BurstBeamNode {
                stepper: child_st.clone(),
                steps: child_steps.clone(),
                rollout_score: roll_score,
                terminal_dmg: roll.world.total_damage,
                last_zero_sp_ms: next_zsp,
                ally_takeover_combo_mask: next_ally_tc_mask,
            };

            if let Some(&(existing_idx, prev_partial, prev_buff_area)) =
                scratch.seen_states.get(&sig)
            {
                if roll_score > next_layer[existing_idx].rollout_score {
                    next_layer[existing_idx] = cand_node();
                }
                scratch.seen_states.insert(
                    sig,
                    (
                        existing_idx,
                        prev_partial.max(partial_val),
                        prev_buff_area.max(buff_area),
                    ),
                );
            } else {
                scratch
                    .seen_states
                    .insert(sig, (next_layer.len(), partial_val, buff_area));
                next_layer.push(cand_node());
            }
        }
    }

    next_layer.sort_by(|a, b| {
        b.rollout_score
            .total_cmp(&a.rollout_score)
            .then_with(|| b.terminal_dmg.total_cmp(&a.terminal_dmg))
    });
    next_layer.truncate(ctx.beam_width);
    // Only evaluate early-stop terminal drains on the surviving beam nodes (`beam_width` instead of 10x)!
    for surv in &next_layer {
        record_burst_terminal(
            ctx,
            &surv.stepper,
            &surv.steps,
            completed,
            &mut scratch.preview,
        );
    }
    next_layer
}

/// Runs Bertsekas Rollout Beam Search over the burst / payoff window starting from `entry_stepper`.
pub(super) fn run_rollout_burst_beam<'a>(
    entry_stepper: SimStepper<'a>,
    prefix_steps: Vec<RawActionStep>,
    ctx: &RolloutCtx<'_>,
) -> Vec<CompletedTrajectory> {
    let squad = entry_stepper.squad();
    let n_slots = squad.len().min(4);
    let include_plunge = squad_supports_plunge(squad, ctx.policy_map);

    let mut completed: Vec<CompletedTrajectory> = Vec::new();
    let mut scratch = BurstScratch::new();
    let (init_roll, init_rsteps) = rollout_burst_completion(
        &entry_stepper,
        &mut scratch.rollout,
        ctx.allowed_ult_mask,
        include_plunge,
        ctx.tier,
        ctx.policy_map,
        &prefix_steps,
    );
    let mut init_full = prefix_steps.clone();
    init_full.extend_from_slice(init_rsteps);
    let score = score_burst_sim(ctx, &entry_stepper, &init_full, init_roll);
    record_burst_rollout(ctx, init_full, init_roll, score, &mut completed);
    if !init_rsteps.is_empty() || init_roll.any_blocked {
        record_burst_terminal(
            ctx,
            &entry_stepper,
            &prefix_steps,
            &mut completed,
            &mut scratch.preview,
        );
    }

    let takeover_ult_slots =
        detect_takeover_ult_slots(&entry_stepper, n_slots, &mut scratch.move_scratch);

    let mut beam = vec![BurstBeamNode {
        stepper: entry_stepper,
        steps: prefix_steps,
        rollout_score: score.0,
        terminal_dmg: init_roll.world.total_damage,
        last_zero_sp_ms: [0; 4],
        ally_takeover_combo_mask: 0,
    }];

    let eff_max_burst_steps = if takeover_ult_slots.iter().any(|b| b.is_some()) {
        ctx.max_burst_steps.saturating_add(2)
    } else {
        ctx.max_burst_steps
    };

    for depth in 0..eff_max_burst_steps {
        if beam.is_empty() {
            break;
        }
        let cfg = BurstExpandCfg {
            depth,
            include_plunge,
            takeover_ult_slots,
        };
        beam = expand_burst_layer(ctx, &beam, &cfg, &mut scratch, &mut completed);
    }

    let zsp_forms = squad_zero_sp_cancel_forms(squad);
    prune_pareto_trajectories(completed, 8, &zsp_forms)
}

pub struct BurstPolishInput<'a> {
    pub squad: &'a [SquadSlotStatic],
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub ctrl_slot: u8,
    pub tier: TierKey,
    pub derived_policies: &'a [DerivedPolicyEntry],
    pub existing_program: &'a [ProgramInstruction],
    pub allow_inflight_combo_ult: bool,
}

/// Rebuild the burst on the equipped squad. The finalist search also tries
/// local edits on the incumbent, even if this beam has no better completion.
pub fn polish_program_burst_on_squad(
    input: &BurstPolishInput<'_>,
) -> Option<Vec<ProgramInstruction>> {
    let squad = input.squad;
    let existing_program = input.existing_program;
    if squad.is_empty() || existing_program.is_empty() {
        return None;
    }
    let policy_map = build_policy_map(input.derived_policies);
    let calib = calibrate_squad_potential(squad, input.target, input.ctrl_slot, &policy_map);
    let n_slots = squad.len().min(4);

    // Envelopes locked to the actual equipped charge efficiency of `squad`!
    let mut locked_envelopes = [SlotChargeEnvelope::default(); 4];
    let mut exact_effs = [1.0; 4];
    for (i, slot) in squad.iter().enumerate().take(n_slots) {
        let eff = slot.panel.report.ult_charge_eff;
        exact_effs[i] = eff;
        locked_envelopes[i] = SlotChargeEnvelope {
            free_0chg_eff: eff,
            max_eff: eff,
            max_3pc_eff: eff,
            mild_slope: 0.0,
            steep_slope: 0.0,
        };
    }

    let first_burst = existing_program.partition_point(|p| p.section != SectionKind::BurstPayoff);
    let first_burst =
        if input.scenario == ScenarioMode::Timed && first_burst == existing_program.len() {
            // A timed terminal can reach the horizon without entering the burst beam.
            // Reopen its final charging Battle and follow-ups on the equipped squad.
            existing_program
                .iter()
                .rposition(|p| p.action == InstructionActionKind::Battle)
                .unwrap_or(0)
        } else {
            first_burst
        };

    let mut stepper = SimStepper::new(
        squad,
        input.target,
        input.scenario,
        input.horizon_ms,
        input.ctrl_slot,
    );
    stepper.world.virtual_max_charge_eff = Some(exact_effs);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut prefix_raw: Vec<RawActionStep> = Vec::with_capacity(first_burst);

    for (idx, inst) in existing_program[..first_burst].iter().enumerate() {
        let slot_idx = crate::combat::operators::resolve_instruction_slot(
            squad,
            inst.slot,
            &inst.operator_id,
            |s| s.slot,
            |s| s.operator_id,
        )
        .unwrap_or(0);
        if !stepper.step_instruction(idx, inst, &mut scratch) || stepper.any_blocked {
            return None;
        }
        // Preserve prefix `ProgramInstruction`s verbatim
        prefix_raw.push(RawActionStep {
            slot_idx: slot_idx as u8,
            action: inst.action,
            form_id: None,
            cue: inst.cue,
            cue_value: inst.cue_value,
            hold_kind: inst.hold_kind,
            hold_ms: inst.hold_ms,
            press_combat_ms: stepper.world.clock.combat_ms,
            section: inst.section,
            template_round: 0,
            once_policy: None,
            preferred_policy: None,
        });
    }

    let full_mask = (1u8 << n_slots) - 1;
    let rollout_ctx = RolloutCtx {
        scenario: input.scenario,
        tier: input.tier,
        beam_width: 12,
        max_burst_steps: if input.scenario == ScenarioMode::HotBurst {
            input
                .horizon_ms
                .map(|h| ((h / 1_300) as usize).clamp(10, 24))
                .unwrap_or(14)
        } else if input.scenario == ScenarioMode::Sustained {
            (existing_program.len().saturating_sub(first_burst) + 2).clamp(12, 17)
        } else {
            12
        },
        allowed_ult_mask: full_mask,
        allow_inflight_combo_ult: input.allow_inflight_combo_ult,
        envelopes: &locked_envelopes,
        calib: &calib,
        policy_map: &policy_map,
    };
    let trajs = run_rollout_burst_beam(stepper, prefix_raw.clone(), &rollout_ctx);
    let best = trajs.into_iter().next()?;
    if best.steps.len() <= prefix_raw.len() && first_burst > 0 {
        return None;
    }

    let mut new_prog = Vec::with_capacity(best.steps.len());
    for inst in &existing_program[..first_burst] {
        new_prog.push(inst.clone());
    }
    for raw in &best.steps[prefix_raw.len()..] {
        let mut b = raw.clone();
        b.section = SectionKind::BurstPayoff;
        new_prog.push(make_program_instruction(squad, &b, 0));
    }
    Some(new_prog)
}
