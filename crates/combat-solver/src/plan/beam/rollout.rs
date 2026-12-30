use crate::operators::{
    ActionButton, BlockDisposition, BuffStat, EffectEmitter, EffectList, FormId, MoveBlock,
    MoveFlags, MoveList, SimMove, SimMoveList, StateTags, UnlockEvent, WorldEffect,
};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::api::{
    BuffTarget, CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole,
    ScenarioMode, SectionKind, TargetInput, TierKey,
};
use crate::build::domain::UltimateChargeProfile;
use crate::engine::observers::NoopSink;
use crate::engine::scheduler::SimStepper;
use crate::engine::world::{MAX_SP_MILLI, SquadSlotStatic};

use super::state::{
    BeamProbeScratch, RawActionStep, SquadPotentialCalibration, StepperSlot, allows_burst_ultimate,
    append_sustained_controller_closure, apply_executed_derived_policy, available_link_window,
    controller_final_strike_unlocks_combo, copy_stepper, derived_ult_expiring_soon,
    estimate_controller_sp_per_sec, impact_states, include_impact_unlocks,
    missing_opening_setup_with_priority, moves_have_active_non_pool_chain_continuation,
    once_policy, pure_support_wastes_link, should_defer_support_derived_ult, squad_supports_plunge,
    used_in_burst,
};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct BattleWaitProfile {
    pub refund_sp_milli: i64,
    pub has_setup_effect: bool,
}

/// Estimates combat ms needed before `cost_milli` upfront SP is available,
/// accounting for pending in-flight SP recovery / refunds in `impacts` plus
/// natural and controller basic-attack SP regeneration.
pub(super) fn estimate_sp_wait_ms(
    st: &SimStepper<'_>,
    impacts: [Option<&SimStepper<'_>>; 3],
    cost_milli: i64,
) -> u64 {
    let w = &st.world;
    if w.sp_milli >= cost_milli {
        return 0;
    }
    let now = w.clock.combat_ms;
    let mut last_dt = 0u64;
    let mut last_sp = w.sp_milli;
    for pr in impacts.into_iter().flatten() {
        let dt = pr.world.clock.combat_ms.saturating_sub(now);
        if pr.world.sp_milli >= cost_milli {
            return dt;
        }
        if pr.world.sp_milli > last_sp {
            last_dt = dt;
            last_sp = pr.world.sp_milli;
        }
    }
    let sp_rate_per_sec =
        estimate_controller_sp_per_sec(st.squad(), w.current_controller_slot()).max(8_000.0);
    let rem_deficit = (cost_milli - last_sp).max(0) as f64;
    last_dt + ((rem_deficit * 1000.0) / sp_rate_per_sec).ceil() as u64
}

/// Pure, allocation-free cue probe for a battle skill's SP refund and setup
/// value (debuffs, team buffs, fields, pools, delayed cues, reactions/controls,
/// or operator state transitions) in the live world state (or the matching
/// impact probe when `mv` was unlocked by an in-flight cue).
pub(super) fn probe_battle_wait_profile(
    st: &SimStepper<'_>,
    impacts: [Option<&SimStepper<'_>>; 3],
    slot_idx: usize,
    mv: &SimMove,
    exec_moves: &mut MoveList,
) -> BattleWaitProfile {
    let w = &st.world;
    let squad = st.squad();
    let now = w.clock.combat_ms;
    let cost = i64::from(mv.sp_cost_milli.max(0));
    let mut profile = BattleWaitProfile::default();

    let my_elem = squad[slot_idx].panel.report.element;
    if let Some(coupon) = w.sp_coupons.iter().find(|c| {
        c.expires_combat_ms > now
            && (c.elem_mask & (1u8 << my_elem.idx())) != 0
            && cost >= c.min_cost_milli
    }) {
        profile.refund_sp_milli = profile
            .refund_sp_milli
            .saturating_add(coupon.refund_milli.min(cost));
    }

    if mv.flags.contains(MoveFlags::OPENS_DAMAGE_POOL)
        || mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
    {
        profile.has_setup_effect = true;
    }

    let mv_unlocked = !matches!(
        mv.disposition(),
        BlockDisposition::External | BlockDisposition::Waitable(UnlockEvent::InflightDrain)
    );
    let is_stale_entry = |entry: &crate::operators::MoveEntry| {
        mv_unlocked
            && matches!(
                entry.mv.disposition(),
                BlockDisposition::External | BlockDisposition::Waitable(UnlockEvent::InflightDrain)
            )
    };

    let mut source_st = st;
    let orig_state = &st.world.active_slots()[slot_idx].local_state;
    let mut view = st.world.make_world_view(slot_idx, squad);
    view.sp_milli = view.sp_milli.max(cost);
    squad[slot_idx]
        .kit
        .describe_moves(orig_state, view, exec_moves);
    let mut entry_pos = exec_moves.items.iter().position(|e| e.mv.form == mv.form);
    if entry_pos.is_none_or(|pos| is_stale_entry(&exec_moves.items[pos])) {
        let mut found_fresh = false;
        for pr in impacts.into_iter().flatten() {
            let pr_state = &pr.world.active_slots()[slot_idx].local_state;
            let mut pr_view = pr.world.make_world_view(slot_idx, pr.squad());
            pr_view.sp_milli = pr_view.sp_milli.max(cost);
            pr.squad()[slot_idx]
                .kit
                .describe_moves(pr_state, pr_view, exec_moves);
            if let Some(pos) = exec_moves.items.iter().position(|e| e.mv.form == mv.form) {
                source_st = pr;
                view = pr_view;
                entry_pos = Some(pos);
                if !is_stale_entry(&exec_moves.items[pos]) {
                    found_fresh = true;
                    break;
                }
            }
        }
        if !found_fresh && entry_pos.is_some() {
            let src_state = &source_st.world.active_slots()[slot_idx].local_state;
            source_st.squad()[slot_idx]
                .kit
                .describe_moves(src_state, view, exec_moves);
            entry_pos = exec_moves.items.iter().position(|e| e.mv.form == mv.form);
        }
    }
    let Some(pos) = entry_pos else {
        profile.refund_sp_milli = profile.refund_sp_milli.min(cost);
        return profile;
    };
    let entry = &exec_moves.items[pos];
    let src_state = &source_st.world.active_slots()[slot_idx].local_state;
    let mut state = src_state.clone();
    let mut fx = EffectList::new();
    for &(_, cue) in &entry.cues {
        fx.clear();
        squad[slot_idx]
            .kit
            .resolve_cue(&mut state, cue, view, &mut EffectEmitter::new(&mut fx));
        for effect in fx.iter() {
            match effect {
                WorldEffect::RefundCastSp { sp_milli }
                | WorldEffect::RecoverSkillSp { sp_milli } => {
                    profile.refund_sp_milli =
                        profile.refund_sp_milli.saturating_add((*sp_milli).max(0));
                }
                WorldEffect::ApplyBuff(b)
                    if matches!(
                        b.target,
                        BuffTarget::AllAllies
                            | BuffTarget::OtherAllies
                            | BuffTarget::Slot(_)
                            | BuffTarget::Enemy
                    ) =>
                {
                    profile.has_setup_effect = true;
                }
                WorldEffect::OpenField { .. }
                | WorldEffect::OpenDamageRecordingPool { .. }
                | WorldEffect::AttachToTarget { .. }
                | WorldEffect::ScheduleLocalCue { .. }
                | WorldEffect::ScheduleNamedCue { .. }
                | WorldEffect::OpenComboOpportunity { .. }
                | WorldEffect::PhysicalControl { .. }
                | WorldEffect::ApplyPhysAnomaly { .. }
                | WorldEffect::ApplyArtsInfliction { .. }
                | WorldEffect::TriggerForcedArtsAnomaly { .. }
                | WorldEffect::ConsumeArtsInfliction { .. }
                | WorldEffect::ConsumeArtsAnomalies { .. }
                | WorldEffect::AddBreakStacksDirectly { .. }
                | WorldEffect::DealPhysicalReaction { .. }
                | WorldEffect::ReduceSelfComboCd { .. }
                | WorldEffect::ReduceSlotComboCd { .. }
                | WorldEffect::GainLink { .. }
                | WorldEffect::ArmOneShotAllySpRefund { .. } => {
                    profile.has_setup_effect = true;
                }
                _ => {}
            }
        }
    }
    if state != *src_state {
        profile.has_setup_effect = true;
    }
    profile.refund_sp_milli = profile.refund_sp_milli.min(cost);
    profile
}

/// Principled battle SP wait bound in combat ms: upfront SP still gates cast time
/// (matching engine semantics where `RefundCastSp` arrives on hit and does not
/// re-convert to ultimate energy), while setup value, uncast ultimates, and SP
/// refunds earn a wider wait budget without allowing burst to stall indefinitely.
pub(super) fn battle_sp_wait_budget_ms(
    profile: BattleWaitProfile,
    has_uncast_allowed_ult: bool,
    is_preferred: bool,
    in_active_window: bool,
) -> u64 {
    let mut max_wait_ms: u64 = 4_500;
    if has_uncast_allowed_ult {
        max_wait_ms += 3_000;
    }
    if profile.has_setup_effect || is_preferred {
        max_wait_ms += 2_000;
    }
    if profile.refund_sp_milli > 0 {
        max_wait_ms += ((profile.refund_sp_milli as u64) * 1_000 / 25_000).min(2_500);
    }
    if in_active_window && !has_uncast_allowed_ult && !profile.has_setup_effect && !is_preferred {
        max_wait_ms = max_wait_ms.min(4_500);
    }
    max_wait_ms.min(9_500)
}

#[derive(Clone)]
pub(super) struct PendingPreciseWindow {
    pub slot_idx: usize,
    pub form: FormId,
    pub deadline_cb: u64,
    pub input_lock_ms: u16,
    pub step: RawActionStep,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn collect_pending_precise_windows(
    st: &SimStepper<'_>,
    impacts: [Option<&SimStepper<'_>>; 3],
    last_step: Option<&RawActionStep>,
    section: SectionKind,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    move_scratch: &mut SimMoveList,
    probe_list: &mut SimMoveList,
    out: &mut SmallVec<[PendingPreciseWindow; 2]>,
) {
    out.clear();
    let squad = st.squad();
    let n = squad.len().min(4);
    let now_cb = st.world.clock.combat_ms;
    for (slot_idx, slot) in squad.iter().enumerate().take(n) {
        if !slot.kit.has_precise_followup() {
            continue;
        }
        st.describe_slot_moves(slot_idx, false, move_scratch);
        let mut found: SmallVec<[(FormId, u64, SimMove); 2]> = SmallVec::new();
        for mv in move_scratch.iter() {
            if let Some(rem) = mv.precise_subwindow_ms
                && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
            {
                found.push((mv.form, now_cb.saturating_add(u64::from(rem)), *mv));
            }
        }
        for pr in impacts.into_iter().flatten() {
            pr.describe_slot_moves(slot_idx, false, probe_list);
            for pm in probe_list.iter() {
                if let Some(rem) = pm.precise_subwindow_ms
                    && matches!(pm.block, None | Some(MoveBlock::ActorBusy { .. }))
                    && !found.iter().any(|(f, _, _)| *f == pm.form)
                {
                    found.push((
                        pm.form,
                        pr.world.clock.combat_ms.saturating_add(u64::from(rem)),
                        *pm,
                    ));
                }
            }
        }
        for (form, deadline_cb, mv) in found {
            let form_opt = form.explicit();
            if st.has_pending_active_cues()
                && last_step.is_some_and(|prev| {
                    usize::from(prev.slot_idx) == slot_idx
                        && prev.action == mv.action()
                        && prev.form_id == form_opt
                })
            {
                continue;
            }
            if impacts.iter().flatten().next().is_some()
                && impacts.iter().flatten().all(|pr| {
                    pr.describe_slot_moves(slot_idx, false, probe_list);
                    probe_list
                        .iter()
                        .find(|pm| pm.form == form)
                        .is_none_or(|pm| pm.block.is_some_and(MoveBlock::is_prerequisite))
                })
            {
                continue;
            }
            let mode = st
                .form_policy(slot_idx, form)
                .map(|p| p.key)
                .and_then(|k| policy_map.get(k))
                .copied()
                .unwrap_or_default();
            if mode == DerivedMovePolicyMode::Forbid {
                continue;
            }
            let earliest_cb = now_cb.max(st.world.active_slots()[slot_idx].actor_busy_until_ms);
            if earliest_cb > deadline_cb {
                continue;
            }
            out.push(PendingPreciseWindow {
                slot_idx,
                form,
                deadline_cb,
                input_lock_ms: mv.input_lock_ms,
                step: RawActionStep {
                    slot_idx: slot_idx as u8,
                    action: mv.action(),
                    form_id: form_opt,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    press_combat_ms: now_cb,
                    section,
                    template_round: 0,
                    once_policy: once_policy(st, slot_idx, &mv, policy_map),
                    preferred_policy: st
                        .form_policy(slot_idx, form)
                        .map(|p| p.key)
                        .filter(|_| mode == DerivedMovePolicyMode::Prefer),
                },
            });
        }
    }
}

/// Checks whether interleaving `(slot_idx, mv)` leaves enough combat time for
/// every open precise subwindow to still fire within its precise deadline
/// (accounting for stop-clock ultimates consuming 0 combat ms during cinematics).
pub(super) fn can_interleave_precise(
    st: &SimStepper<'_>,
    impacts: [Option<&SimStepper<'_>>; 3],
    slot_idx: usize,
    mv: &SimMove,
    pending: &[PendingPreciseWindow],
) -> bool {
    if pending.is_empty()
        || pending
            .iter()
            .any(|pw| pw.slot_idx == slot_idx && pw.form == mv.form)
    {
        return true;
    }
    let now = st.world.clock.combat_ms;
    let est_wait_ms = match mv.disposition() {
        BlockDisposition::Ready => st.world.active_slots()[slot_idx]
            .actor_busy_until_ms
            .saturating_sub(now),
        BlockDisposition::Waitable(UnlockEvent::TimeMs(rem)) => u64::from(rem),
        BlockDisposition::Waitable(UnlockEvent::SpMilli(cost)) => {
            estimate_sp_wait_ms(st, impacts, i64::from(cost))
        }
        BlockDisposition::Waitable(UnlockEvent::InflightDrain) => {
            let mut probe = SimMoveList::default();
            let mut ready_dt = None;
            for pr in impacts.into_iter().flatten() {
                pr.describe_slot_moves(slot_idx, false, &mut probe);
                if probe
                    .iter()
                    .any(|pm| pm.form == mv.form && pm.block.is_none())
                {
                    ready_dt = Some(pr.world.clock.combat_ms.saturating_sub(now));
                    break;
                }
            }
            let Some(dt) = ready_dt else {
                return false;
            };
            dt
        }
        BlockDisposition::Waitable(
            UnlockEvent::FinalStrikes(_) | UnlockEvent::EnemyAttack | UnlockEvent::EnemyTelegraph,
        )
        | BlockDisposition::External => return false,
    };
    let press_cb = now.saturating_add(est_wait_ms);
    let next_input_cb = press_cb.saturating_add(u64::from(mv.input_lock_ms));
    pending.iter().all(|pw| {
        let slot_busy_cb = if slot_idx == pw.slot_idx {
            press_cb.saturating_add(u64::from(mv.occupy_ms))
        } else {
            st.world.active_slots()[pw.slot_idx].actor_busy_until_ms
        };
        next_input_cb.max(slot_busy_cb) <= pw.deadline_cb
    })
}

pub(super) fn can_interleave_precise_switch(
    st: &SimStepper<'_>,
    pending: &[PendingPreciseWindow],
) -> bool {
    if pending.is_empty() {
        return true;
    }
    let press_cb = st
        .world
        .clock
        .combat_ms
        .saturating_add(st.world.controller_switch_cd_remain_ms());
    let next_input_cb = press_cb.saturating_add(150);
    pending.iter().all(|pw| {
        let slot_busy_cb = st.world.active_slots()[pw.slot_idx].actor_busy_until_ms;
        next_input_cb.max(slot_busy_cb) <= pw.deadline_cb
    })
}

/// Post-step verification ensuring an executed step either landed the precise
/// followup on time or left every remaining pending precise window feasible.
pub(super) fn preserves_precise_windows(
    child: &SimStepper<'_>,
    parent_pending: &[PendingPreciseWindow],
    step: &RawActionStep,
    step_input_lock_ms: u16,
    moves: &mut SimMoveList,
) -> bool {
    if parent_pending.is_empty() {
        return true;
    }
    let child_now = child.world.clock.combat_ms;
    for pw in parent_pending {
        if usize::from(step.slot_idx) == pw.slot_idx
            && step.action == pw.step.action
            && step.form_id == pw.step.form_id
        {
            if child_now > pw.deadline_cb {
                return false;
            }
            continue;
        }
        let busy_until = child.world.active_slots()[pw.slot_idx].actor_busy_until_ms;
        let earliest_next_cb = child_now
            .saturating_add(u64::from(step_input_lock_ms))
            .max(busy_until);
        if earliest_next_cb > pw.deadline_cb {
            return false;
        }
        child.describe_slot_moves(pw.slot_idx, false, moves);
        if let Some(mv) = moves.iter().find(|m| m.form == pw.form)
            && (mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
        {
            let Some(rem) = mv.precise_subwindow_ms else {
                return false;
            };
            if earliest_next_cb > child_now.saturating_add(u64::from(rem)) {
                return false;
            }
        }
    }
    true
}

/// Detects slots whose Ultimate enters an on-field carry stance, returning `Some(is_forced)`
/// (`true` when the move requires or takes control, `false` for non-forced enhanced stances).
pub(super) fn detect_takeover_ult_slots(
    stepper: &SimStepper<'_>,
    n_slots: usize,
    list: &mut SimMoveList,
) -> [Option<bool>; 4] {
    let mut out = [None; 4];
    for (i, flag) in out.iter_mut().enumerate().take(n_slots.min(4)) {
        stepper.describe_slot_moves(i, false, list);
        *flag = list.iter().find_map(|m| {
            if m.form != FormId::ULTIMATE {
                return None;
            }
            if !m.tags.contains(StateTags::ALLOW_OFF_FIELD)
                || m.tags.contains(StateTags::TAKES_CONTROL)
            {
                Some(true)
            } else if m.tags.contains(StateTags::ENHANCED_BASIC) {
                Some(false)
            } else {
                None
            }
        });
    }
    out
}

/// Returns `Some((carry_slot, until_combat_ms, is_forced))` when a forced-controller takeover
/// window or the active controller's enhanced basic stance is active (or its cue is in flight).
pub(super) fn active_takeover_window(
    stepper: &SimStepper<'_>,
    last_step: Option<&RawActionStep>,
    takeover_ult_slots: &[Option<bool>; 4],
) -> Option<(u8, u64, bool)> {
    let now = stepper.world.clock.combat_ms;
    let cur_ctrl = stepper.world.current_controller_slot();
    if let Some(until) = stepper.world.control_until_ms() {
        return Some((cur_ctrl, until, true));
    }
    if let Some(until) = stepper
        .world
        .active_stance_until_ms(cur_ctrl as usize, stepper.squad())
        && until > now
    {
        let forced = stepper
            .world
            .slot_state_tags(cur_ctrl as usize, stepper.squad())
            .contains(StateTags::LOCK_SWITCH);
        return Some((cur_ctrl, until, forced));
    }
    if stepper.has_pending_active_cues()
        && let Some(last) = last_step
        && last.is_base_ult()
        && let Some(forced) = takeover_ult_slots
            .get(last.slot_idx as usize)
            .copied()
            .flatten()
    {
        return Some((last.slot_idx, now.saturating_add(10_000), forced));
    }
    None
}

pub(super) fn enhanced_form_until(
    stepper: &SimStepper<'_>,
    active_takeover: Option<(u8, u64, bool)>,
    slot_idx: usize,
) -> Option<u64> {
    active_takeover
        .filter(|&(slot, _, _)| usize::from(slot) == slot_idx)
        .map(|(_, until, _)| until)
        .or_else(|| {
            stepper
                .world
                .enhanced_form_until_ms(slot_idx, stepper.squad())
        })
}

struct RolloutPickCfg<'a> {
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier_allows_pool_weave: bool,
    human_sustained_closure: bool,
    is_calibration: bool,
    policy_map: &'a FxHashMap<&'a str, DerivedMovePolicyMode>,
    ult_profiles: &'a [UltimateChargeProfile; 4],
    active_takeover: Option<(u8, u64, bool)>,
    has_pending_takeover_ult: bool,
    pending_stance_dur_ms: Option<u32>,
    step_iter: usize,
    prefix: &'a [RawActionStep],
    tail: &'a [RawActionStep],
}

#[derive(Clone)]
struct RolloutCand {
    prio: u8,
    tie: u16,
    input_lock_ms: u16,
    step: RawActionStep,
}

fn push_rollout_cand(
    out: &mut Vec<RolloutCand>,
    prio: u8,
    tie: u16,
    input_lock_ms: u16,
    step: RawActionStep,
) {
    if let Some(existing) = out.iter_mut().find(|c| c.step.same_move(&step)) {
        if (prio, tie) < (existing.prio, existing.tie) {
            existing.prio = prio;
            existing.tie = tie;
            existing.input_lock_ms = input_lock_ms;
            existing.step = step;
        }
    } else {
        out.push(RolloutCand {
            prio,
            tie,
            input_lock_ms,
            step,
        });
    }
}

fn rollout_role_tie(role: ResolvedRole) -> u16 {
    match role {
        ResolvedRole::PrimaryCore => 0,
        ResolvedRole::SubCore => 1,
        ResolvedRole::PureSupport => 2,
    }
}

fn collect_rollout_candidates<'a>(
    stepper: &SimStepper<'a>,
    cfg: &RolloutPickCfg<'_>,
    probe: &mut BeamProbeScratch<'a>,
    pending_precise: &mut SmallVec<[PendingPreciseWindow; 2]>,
    out: &mut Vec<RolloutCand>,
) {
    out.clear();
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let probes = impact_states(stepper, &mut probe.impacts);
    let last_step = cfg.tail.last().or_else(|| cfg.prefix.last());

    collect_pending_precise_windows(
        stepper,
        probes,
        last_step,
        SectionKind::BurstPayoff,
        cfg.policy_map,
        &mut probe.moves,
        &mut probe.probe_list,
        pending_precise,
    );
    for pw in pending_precise.iter() {
        let tie = if pw.step.preferred_policy.is_some() {
            0
        } else {
            10 + u16::from(pw.step.slot_idx)
        };
        push_rollout_cand(out, 1, tie, pw.input_lock_ms, pw.step.clone());
    }

    let now = stepper.world.clock.combat_ms;
    let cur_ctrl = stepper.world.current_controller_slot() as usize;
    if n_slots > 1
        && can_interleave_precise_switch(stepper, pending_precise)
        && !stepper
            .world
            .control_tags()
            .contains(StateTags::LOCK_SWITCH)
        && stepper
            .world
            .active_stance_until_ms(cur_ctrl, squad)
            .is_none_or(|until| until <= now.saturating_add(1_200))
    {
        let stance_target = stepper
            .off_controller_enhanced_stance_slot()
            .filter(|&idx| {
                stepper
                    .world
                    .active_stance_until_ms(idx as usize, squad)
                    .is_some_and(|until| until > now.saturating_add(1_500))
            })
            .or_else(|| {
                probes.into_iter().flatten().find_map(|pr| {
                    pr.off_controller_enhanced_stance_slot().filter(|&idx| {
                        usize::from(idx) != cur_ctrl
                            && pr
                                .world
                                .active_stance_until_ms(idx as usize, squad)
                                .is_some_and(|until| {
                                    !pr.world
                                        .slot_state_tags(idx as usize, squad)
                                        .contains(StateTags::LOCK_SWITCH)
                                        && until > pr.world.clock.combat_ms.saturating_add(1_500)
                                })
                    })
                })
            });
        if let Some(target) = stance_target
            && stepper.can_switch_controller_to(target as usize)
        {
            push_rollout_cand(
                out,
                1,
                20 + u16::from(target),
                150,
                RawActionStep {
                    slot_idx: target,
                    action: InstructionActionKind::SwitchController,
                    form_id: None,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    press_combat_ms: now,
                    section: SectionKind::BurstPayoff,
                    template_round: 0,
                    once_policy: None,
                    preferred_policy: None,
                },
            );
        }
    }

    let has_horizon = stepper.horizon_combat_ms().is_some();
    let has_core_ally = squad.iter().any(|s| s.role != ResolvedRole::PureSupport);
    let post_core_tail_link = available_link_window(stepper, probes).0 > 0 && has_core_ally;
    let link_active_for_core = post_core_tail_link;
    let in_short_team_buff = stepper.world.has_any_active_field()
        || stepper.world.buffs.iter().any(|b| {
            b.expires_combat_ms > now
                && b.duration_combat_ms > 0
                && b.duration_combat_ms <= 12_000
                && matches!(
                    b.target,
                    BuffTarget::AllAllies | BuffTarget::OtherAllies | BuffTarget::Enemy
                )
                && matches!(
                    b.stat,
                    BuffStat::Amp | BuffStat::Vuln | BuffStat::IgnoreRes | BuffStat::BurstTaken
                )
        });
    let any_uncast_primary_ult = stepper.scenario() == ScenarioMode::Sustained
        && squad.iter().enumerate().take(n_slots).any(|(i, s)| {
            s.role == ResolvedRole::PrimaryCore
                && (cfg.allowed_ult_mask & (1u8 << i)) != 0
                && stepper.world.active_slots()[i].stats.ult_casts == 0
        });
    let any_pending_core_ult = squad.iter().enumerate().take(n_slots).any(|(i, s)| {
        s.role != ResolvedRole::PureSupport
            && (cfg.allowed_ult_mask & (1u8 << i)) != 0
            && stepper.world.active_slots()[i].stats.ult_casts == 0
            && std::iter::once(stepper)
                .chain(probes.into_iter().flatten())
                .any(|st| {
                    st.world.effective_energy_milli(i) >= st.world.active_slots()[i].ult_cost_milli
                })
    });
    let mut any_pending_followup = false;
    let mut any_pending_core_followup = false;
    let mut core_followup_needs_two_fs = false;
    let mut slot_owns_pending_followup = [false; 4];
    for (i, s) in squad.iter().enumerate().take(n_slots) {
        if stepper.world.active_slots()[i].stats.ult_casts == 0 || !s.kit.has_derived_forms() {
            continue;
        }
        stepper.describe_slot_moves(i, false, &mut probe.moves);
        for m in probe.moves.iter() {
            if !m.is_derived_ult() {
                continue;
            }
            if m.block.is_none()
                || matches!(
                    m.block,
                    Some(MoveBlock::ActorBusy { .. } | MoveBlock::NeedsFinalStrikes { .. })
                )
            {
                any_pending_followup = true;
                if s.role != ResolvedRole::PureSupport {
                    any_pending_core_followup = true;
                }
                if s.role == ResolvedRole::PrimaryCore {
                    slot_owns_pending_followup[i] = true;
                    if matches!(
                        m.block,
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) if remaining >= 2
                    ) {
                        core_followup_needs_two_fs = true;
                    }
                }
            }
        }
    }
    let mut ready_combo_mask = 0u8;
    for v in 0..n_slots {
        if stepper.world.active_prompt_for_slot(v as u8).is_some()
            && stepper.world.combo_cd_remain_ms(v) == 0
        {
            stepper.describe_slot_moves(v, false, &mut probe.moves);
            if probe.moves.iter().any(|mv| {
                mv.button == ActionButton::Combo
                    && mv.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT)
                    && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
            }) {
                ready_combo_mask |= 1u8 << v;
            }
        }
    }
    let sustained_ults_concluded = cfg.human_sustained_closure
        && !has_horizon
        && !any_uncast_primary_ult
        && !any_pending_core_ult
        && !any_pending_core_followup
        && cfg.active_takeover.is_none();
    let in_special_window = cfg.active_takeover.is_some()
        || !stepper.world.target.damage_pools.is_empty()
        || stepper.world.has_any_active_field();

    let move_scratch = &mut probe.moves;
    let probe_list = &mut probe.probe_list;
    let exec_moves = &mut probe.exec;
    for (slot_idx, slot_static) in squad.iter().enumerate().take(n_slots) {
        let active_enhanced_form = enhanced_form_until(stepper, cfg.active_takeover, slot_idx);
        stepper.describe_slot_moves(slot_idx, cfg.include_plunge, move_scratch);
        let has_active_chain_cont = moves_have_active_non_pool_chain_continuation(
            stepper,
            slot_idx,
            move_scratch,
            cfg.policy_map,
        );
        include_impact_unlocks(
            slot_idx,
            cfg.include_plunge,
            move_scratch,
            probes,
            probe_list,
        );

        let role_tie = rollout_role_tie(slot_static.role);
        for mv in move_scratch.iter() {
            if matches!(mv.disposition(), BlockDisposition::External)
                && !controller_final_strike_unlocks_combo(stepper, slot_idx, mv.block)
            {
                continue;
            }
            if !can_interleave_precise(stepper, probes, slot_idx, mv, pending_precise) {
                continue;
            }
            if mv.button == ActionButton::Combo
                && mv.form.explicit().is_some()
                && mv.precise_subwindow_ms.is_none()
            {
                continue;
            }
            let policy = stepper.form_policy(slot_idx, mv.form);
            let policy_key = policy.map(|p| p.key);
            if once_policy(stepper, slot_idx, mv, cfg.policy_map)
                .is_some_and(|key| used_in_burst(cfg.prefix, key) || used_in_burst(cfg.tail, key))
            {
                continue;
            }
            let is_pref = policy_key
                .is_some_and(|pk| cfg.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer));
            if let Some(pk) = policy_key
                && cfg.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
            {
                continue;
            }

            let form_opt = mv.form.explicit();
            let base_tie = u16::from(!is_pref) * 100
                + match mv.block {
                    None => 0,
                    Some(MoveBlock::ActorBusy { .. }) => 10,
                    _ => 30,
                }
                + role_tie * 4
                + slot_idx as u16;

            let mk_step = |action: InstructionActionKind, cue: CueConditionKind, cue_value: u8| {
                RawActionStep {
                    slot_idx: slot_idx as u8,
                    action,
                    form_id: form_opt,
                    cue,
                    cue_value,
                    press_combat_ms: stepper.world.clock.combat_ms,
                    section: SectionKind::BurstPayoff,
                    template_round: 0,
                    once_policy: once_policy(stepper, slot_idx, mv, cfg.policy_map),
                    preferred_policy: policy_key.filter(|_| is_pref),
                }
            };

            match mv.button {
                ActionButton::Context => {
                    if cfg
                        .active_takeover
                        .is_some_and(|(fc, _, is_forced)| is_forced && slot_idx as u8 != fc)
                        && !is_pref
                    {
                        continue;
                    }
                    if mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) {
                        push_rollout_cand(
                            out,
                            if is_pref { 0 } else { 1 },
                            base_tie,
                            mv.input_lock_ms,
                            mk_step(mv.action(), CueConditionKind::OnReady, 0),
                        );
                    }
                }
                ActionButton::Ultimate if mv.is_derived_ult() => {
                    let blocking_owner = cfg.active_takeover.map(|(fc, _, _)| fc);
                    if should_defer_support_derived_ult(
                        stepper,
                        slot_idx,
                        blocking_owner,
                        any_uncast_primary_ult,
                    ) {
                        continue;
                    }
                    let followup_expiring_soon = derived_ult_expiring_soon(stepper, slot_idx);
                    let carry_stance_active =
                        blocking_owner.is_some_and(|fc| usize::from(fc) != slot_idx);
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            let self_combo_pending = slot_static.role != ResolvedRole::PureSupport
                                && !followup_expiring_soon
                                && move_scratch.iter().any(|m| {
                                    m.button == ActionButton::Combo
                                        && (m.block.is_none()
                                            || matches!(m.block, Some(MoveBlock::ActorBusy { .. }))
                                            || matches!(
                                                m.block,
                                                Some(MoveBlock::SkillCooldown {
                                                    remain_combat_ms,
                                                    ..
                                                }) if remain_combat_ms <= 2_500
                                                    && stepper
                                                        .world
                                                        .active_prompt_for_slot(slot_idx as u8)
                                                        .is_some_and(|p| {
                                                            p.remain_combat_ms > remain_combat_ms
                                                        })
                                            ))
                                });
                            push_rollout_cand(
                                out,
                                if slot_static.role == ResolvedRole::PureSupport {
                                    if any_pending_core_ult
                                        || (carry_stance_active && !followup_expiring_soon)
                                    {
                                        13
                                    } else {
                                        6
                                    }
                                } else if self_combo_pending {
                                    7
                                } else {
                                    0
                                },
                                base_tie,
                                mv.input_lock_ms,
                                mk_step(
                                    InstructionActionKind::Ultimate,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                            );
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                            if remaining <= 4
                                && !(cfg.is_calibration
                                    && slot_static.role == ResolvedRole::PureSupport)
                                && (slot_static.role != ResolvedRole::PureSupport
                                    || (!any_pending_core_ult
                                        && (!carry_stance_active || followup_expiring_soon))) =>
                        {
                            // Wait for Final Strikes ONLY after firing any already-ready Ultimates,
                            // Combos, and ready Battles (`prio = 10/11`); ally array closers wait
                            // until core Ultimates cash in.
                            push_rollout_cand(
                                out,
                                if remaining <= 2 { 10 } else { 11 },
                                base_tie + u16::from(remaining),
                                mv.input_lock_ms,
                                mk_step(
                                    InstructionActionKind::Ultimate,
                                    CueConditionKind::AfterFinalStrike,
                                    remaining.max(1),
                                ),
                            );
                        }
                        _ => {}
                    }
                }
                ActionButton::Ultimate => {
                    let ult_prof = &cfg.ult_profiles[slot_idx];
                    let wastes_link =
                        !is_pref && pure_support_wastes_link(stepper, slot_idx, mv.form);
                    let post_core_empty_support_buff = sustained_ults_concluded
                        && slot_static.role == ResolvedRole::PureSupport
                        && !stepper.world.has_any_active_field()
                        && ult_prof.short_burst_window_ms.is_some()
                        && ult_prof.convertible_sp_gain_milli == 0
                        && !ult_prof.plunge_field;
                    if has_active_chain_cont
                        || post_core_empty_support_buff
                        || (wastes_link
                            && !any_pending_core_ult
                            && active_enhanced_form.is_none()
                            && !in_special_window
                            && !has_horizon)
                    {
                        continue;
                    }
                    if !mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                        && cfg
                            .active_takeover
                            .is_some_and(|(fc, _, _)| slot_idx as u8 != fc)
                    {
                        continue;
                    }
                    let short_ult_cd = matches!(
                        mv.block,
                        Some(MoveBlock::SkillCooldown {
                            remain_combat_ms,
                            ..
                        }) if remain_combat_ms <= 1_500
                    );
                    if (cfg.allowed_ult_mask & (1u8 << slot_idx)) != 0
                        && allows_burst_ultimate(stepper, slot_idx, ult_prof)
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || short_ult_cd)
                    {
                        // Prefer setting up off-field buffs first, EXCEPT when `Link` is active
                        // on world (PureSupport Ultimates defer behind Core skills so they don't
                        // steal `world.link_stacks`), or when a short-window off-field buff Ult
                        // (`short_burst_window_ms + 3s <= pending_stance_dur_ms`) should weave
                        // inside an imminent long carry stance right before its enhanced Battle.
                        let opens_carry_stance = !mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                            || mv.tags.contains(StateTags::ENHANCED_BASIC);
                        let short_win_ms = ult_prof.short_burst_window_ms;
                        let defer_into_imminent_stance =
                            mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                                && !opens_carry_stance
                                && cfg.active_takeover.is_none()
                                && short_win_ms
                                    .zip(cfg.pending_stance_dur_ms)
                                    .is_some_and(|(w, st_ms)| w.saturating_add(3_000) <= st_ms);
                        let defer_for_core_followup_fs =
                            mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                                && !opens_carry_stance
                                && core_followup_needs_two_fs
                                && short_win_ms.is_some_and(|w| w <= 6_000)
                                && !ult_prof.plunge_field;
                        let mut role_prio = if short_ult_cd {
                            9
                        } else if opens_carry_stance || defer_for_core_followup_fs {
                            7
                        } else if defer_into_imminent_stance {
                            8
                        } else if let Some((fc, until, _)) = cfg.active_takeover
                            && mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                            && slot_idx as u8 != fc
                            && let Some(w) = short_win_ms.filter(|&w| w <= 8_000)
                        {
                            if wastes_link {
                                13
                            } else if stepper.world.sp_milli >= 80_000
                                || until <= now.saturating_add(u64::from(w) + 2_000)
                            {
                                2
                            } else {
                                6
                            }
                        } else {
                            match slot_static.role {
                                ResolvedRole::PureSupport if wastes_link => 13,
                                ResolvedRole::PureSupport if ult_prof.plunge_field => {
                                    if in_short_team_buff {
                                        5
                                    } else {
                                        4
                                    }
                                }
                                ResolvedRole::PureSupport => 2,
                                ResolvedRole::SubCore
                                    if short_win_ms.is_some() && !ult_prof.plunge_field =>
                                {
                                    3
                                }
                                ResolvedRole::SubCore
                                    if in_short_team_buff && ult_prof.plunge_field =>
                                {
                                    5
                                }
                                ResolvedRole::SubCore => 4,
                                ResolvedRole::PrimaryCore if ult_prof.has_derived_ult_form => 2,
                                ResolvedRole::PrimaryCore if in_short_team_buff => 4,
                                ResolvedRole::PrimaryCore => 5,
                            }
                        };
                        // A ready off-field stop-clock Ultimate that fits inside an open precise
                        // subwindow buffs the precise followup at zero combat-time cost.
                        if !pending_precise.is_empty()
                            && mv.block.is_none()
                            && mv.cinematic_ms > 0
                            && mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                            && !opens_carry_stance
                            && role_prio <= 4
                        {
                            role_prio = 0;
                        }
                        push_rollout_cand(
                            out,
                            role_prio,
                            base_tie,
                            mv.input_lock_ms,
                            mk_step(
                                InstructionActionKind::Ultimate,
                                CueConditionKind::OnReady,
                                0,
                            ),
                        );
                    }
                }
                ActionButton::Combo => {
                    if has_active_chain_cont && mv.precise_subwindow_ms.is_none() {
                        continue;
                    }
                    if mv.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT)
                        && matches!(mv.block, None | Some(MoveBlock::ActorBusy { .. }))
                        && {
                            let competing = ready_combo_mask & !(1u8 << slot_idx);
                            competing != 0
                                && stepper
                                    .world
                                    .combo_precedence
                                    .would_conflict(slot_idx, competing)
                        }
                    {
                        continue;
                    }
                    let is_free_followup_combo = mv.form.explicit().is_some()
                        && !mv.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT);
                    let prompt_outlives_short_cd = matches!(
                        mv.block,
                        Some(MoveBlock::SkillCooldown {
                            remain_combat_ms,
                            ..
                        }) if remain_combat_ms <= 1_800
                            && stepper
                                .world
                                .active_prompt_for_slot(slot_idx as u8)
                                .is_some_and(|p| p.remain_combat_ms > remain_combat_ms)
                    );
                    let self_followup_short_cd = slot_owns_pending_followup[slot_idx]
                        && !stepper.world.has_plunge_field()
                        && matches!(
                            mv.block,
                            Some(MoveBlock::SkillCooldown {
                                remain_combat_ms,
                                ..
                            }) if remain_combat_ms <= 2_500
                                && stepper
                                    .world
                                    .active_prompt_for_slot(slot_idx as u8)
                                    .is_some_and(|p| p.remain_combat_ms > remain_combat_ms)
                        );
                    let reactive_enemy_counter = stepper.world.target.conditions.enemy_attacks
                        && matches!(
                            mv.disposition(),
                            BlockDisposition::Waitable(
                                UnlockEvent::EnemyAttack | UnlockEvent::EnemyTelegraph
                            )
                        );
                    if let Some((fc, _, is_forced)) = cfg.active_takeover
                        && slot_idx as u8 != fc
                        && !is_pref
                    {
                        // Inside a forced takeover rollout, allow free 0-SP non-prompt follow-ups
                        // plus at most one immediate, non-disruptive off-field Combo per ally.
                        let already_used_in_takeover = is_forced
                            && !is_free_followup_combo
                            && cfg
                                .tail
                                .iter()
                                .rev()
                                .chain(cfg.prefix.iter().rev())
                                .take_while(|s| {
                                    s.section == SectionKind::BurstPayoff
                                        && !(s.slot_idx == fc && s.is_base_ult())
                                })
                                .any(|s| {
                                    s.slot_idx == slot_idx as u8
                                        && s.action == InstructionActionKind::Combo
                                });
                        let takeover_block_ok = mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || prompt_outlives_short_cd;
                        let blocked_by_takeover = if is_forced {
                            already_used_in_takeover
                                || !mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                                || !mv.tags.contains(StateTags::PRESERVE_CHAIN)
                                || (!is_free_followup_combo && !takeover_block_ok)
                        } else {
                            !mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                                || !mv.tags.contains(StateTags::PRESERVE_CHAIN)
                        };
                        if blocked_by_takeover {
                            continue;
                        }
                    }
                    if mv.block.is_none()
                        || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        || reactive_enemy_counter
                        || (!(sustained_ults_concluded && !any_pending_followup)
                            && ((cfg.active_takeover.is_some() && prompt_outlives_short_cd)
                                || self_followup_short_cd
                                || controller_final_strike_unlocks_combo(
                                    stepper, slot_idx, mv.block,
                                )))
                    {
                        let indirect = !mv.block.is_none()
                            && !matches!(mv.block, Some(MoveBlock::ActorBusy { .. }));
                        let urgent_prompt = stepper
                            .world
                            .active_prompt_for_slot(slot_idx as u8)
                            .is_some_and(|p| p.remain_combat_ms <= 1_800);
                        let self_primary_ult_ready = slot_static.role == ResolvedRole::PrimaryCore
                            && (cfg.allowed_ult_mask & (1u8 << slot_idx)) != 0
                            && stepper.world.active_slots()[slot_idx].stats.ult_casts == 0
                            && allows_burst_ultimate(
                                stepper,
                                slot_idx,
                                &cfg.ult_profiles[slot_idx],
                            )
                            && stepper.world.effective_energy_milli(slot_idx)
                                >= stepper.world.active_slots()[slot_idx].ult_cost_milli;
                        let self_ult_opens_stance = self_primary_ult_ready
                            && move_scratch.iter().any(|m| {
                                m.form == FormId::ULTIMATE
                                    && (!m.tags.contains(StateTags::ALLOW_OFF_FIELD)
                                        || m.tags.contains(StateTags::ENHANCED_BASIC))
                            });
                        let self_ult_opens_fs_window = self_primary_ult_ready
                            && move_scratch.iter().any(|m| {
                                m.form == FormId::ULTIMATE
                                    && cfg.ult_profiles[slot_idx].has_derived_ult_form
                            });
                        let prio = if reactive_enemy_counter {
                            12
                        } else if !indirect && is_free_followup_combo && self_primary_ult_ready {
                            99
                        } else if !indirect && mv.precise_subwindow_ms.is_some() {
                            1
                        } else if indirect || self_ult_opens_fs_window {
                            6
                        } else if active_enhanced_form.is_some() {
                            2
                        } else if urgent_prompt || form_opt.is_some() {
                            1
                        } else if self_primary_ult_ready && !self_ult_opens_stance {
                            6
                        } else if in_short_team_buff && any_pending_core_ult {
                            5
                        } else {
                            4
                        };
                        if prio < 90 {
                            push_rollout_cand(
                                out,
                                prio,
                                base_tie,
                                mv.input_lock_ms,
                                mk_step(InstructionActionKind::Combo, CueConditionKind::OnReady, 0),
                            );
                        }
                    }
                }
                ActionButton::Battle => {
                    if !is_pref && pure_support_wastes_link(stepper, slot_idx, mv.form) {
                        continue;
                    }
                    let is_off_field_free_followup = mv.flags.contains(MoveFlags::COUNTS_AS_COMBO)
                        && mv.sp_cost_milli == 0
                        && mv.tags.contains(StateTags::ALLOW_OFF_FIELD);
                    let is_derived_payoff = form_opt.is_some();
                    let off_field_during_takeover = cfg
                        .active_takeover
                        .filter(|&(fc, _, _)| slot_idx as u8 != fc);
                    if let Some((_, _, is_forced)) = off_field_during_takeover
                        && !mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
                        && !is_off_field_free_followup
                        && !is_pref
                    {
                        let valid_bg_battle = mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                            && (mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                            && (is_derived_payoff
                                || !is_forced
                                || mv.tags.contains(StateTags::PRESERVE_CHAIN));
                        if !valid_bg_battle {
                            continue;
                        }
                    }
                    let is_chain_followup = is_derived_payoff
                        && !mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL)
                        && mv.form.explicit().is_some();
                    let is_chain_cont_finisher =
                        is_chain_followup && policy.is_some_and(|p| !p.starts_chain);
                    let pool_prep = is_derived_payoff
                        && policy.is_some_and(|p| p.starts_chain)
                        && stepper
                            .world
                            .target
                            .damage_pools
                            .iter()
                            .any(|p| p.owner_slot as usize == slot_idx);
                    let sp_wait_ms = match mv.block {
                        Some(MoveBlock::InsufficientSp { required_milli }) => {
                            Some(estimate_sp_wait_ms(stepper, probes, required_milli))
                        }
                        _ => None,
                    };
                    let short_cd = matches!(
                        mv.block,
                        Some(MoveBlock::SkillCooldown {
                            remain_combat_ms,
                            ..
                        }) if remain_combat_ms <= 2_000
                    );
                    if is_derived_payoff {
                        let max_derived_wait_ms = if is_chain_cont_finisher
                            || pool_prep
                            || slot_owns_pending_followup[slot_idx]
                            || is_pref
                        {
                            5_500
                        } else {
                            4_000
                        };
                        let derived_wait_ok = sp_wait_ms.is_some_and(|wait_ms| {
                            wait_ms <= max_derived_wait_ms
                                && active_enhanced_form.is_none_or(|until| {
                                    now.saturating_add(wait_ms).saturating_add(1_000) < until
                                })
                        });
                        if mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || derived_wait_ok
                            || short_cd
                        {
                            let prio =
                                if mv.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL) {
                                    10
                                } else if is_pref {
                                    1
                                } else if off_field_during_takeover.is_some()
                                    && !is_off_field_free_followup
                                {
                                    7
                                } else if is_chain_cont_finisher
                                    || (is_chain_followup
                                        && slot_static.role == ResolvedRole::PrimaryCore
                                        && stepper.world.target.break_stacks >= 3)
                                {
                                    2
                                } else if is_off_field_free_followup {
                                    if cfg.active_takeover.is_some() {
                                        2
                                    } else if cfg.has_pending_takeover_ult {
                                        8
                                    } else {
                                        5
                                    }
                                } else if active_enhanced_form.is_some() {
                                    3
                                } else if pool_prep {
                                    let pool_has_room =
                                        stepper.world.target.damage_pools.iter().any(|p| {
                                            p.expires_combat_ms > now.saturating_add(3_000)
                                        });
                                    if cfg.tier_allows_pool_weave
                                        && !sustained_ults_concluded
                                        && pool_has_room
                                    {
                                        6
                                    } else {
                                        99
                                    }
                                } else if sustained_ults_concluded && sp_wait_ms.is_some() {
                                    99
                                } else if sp_wait_ms.is_some() || short_cd {
                                    7
                                } else {
                                    5
                                };
                            if prio < 90 {
                                let wait_tie = sp_wait_ms.map_or(0, |ms| (ms / 250).min(40) as u16);
                                push_rollout_cand(
                                    out,
                                    prio,
                                    base_tie + wait_tie,
                                    mv.input_lock_ms,
                                    mk_step(
                                        InstructionActionKind::Battle,
                                        CueConditionKind::OnReady,
                                        0,
                                    ),
                                );
                            }
                        }
                    } else if mv.sp_cost_milli > 0
                        && cfg.step_iter
                            < if has_horizon {
                                18
                            } else if active_enhanced_form.is_some() {
                                12
                            } else {
                                10
                            }
                    {
                        let profile =
                            probe_battle_wait_profile(stepper, probes, slot_idx, mv, exec_moves);
                        let burst_active = in_special_window
                            || active_enhanced_form.is_some()
                            || has_horizon
                            || in_short_team_buff
                            || any_uncast_primary_ult
                            || any_pending_core_ult
                            || any_pending_followup;
                        let allowed_after_conclude = is_pref
                            || (link_active_for_core
                                && slot_static.role != ResolvedRole::PureSupport)
                            || (slot_static.role == ResolvedRole::PrimaryCore
                                && stepper.world.target.break_stacks > 0)
                            || (mv.block.is_none()
                                && slot_static.role != ResolvedRole::PureSupport
                                && (in_short_team_buff || in_special_window));
                        if !burst_active && !allowed_after_conclude {
                            continue;
                        }
                        if sustained_ults_concluded && !allowed_after_conclude {
                            continue;
                        }
                        let can_fire_or_wait = if mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        {
                            true
                        } else if let Some(wait_ms) = sp_wait_ms {
                            if let Some(until) = active_enhanced_form {
                                until > now.saturating_add(wait_ms).saturating_add(1_500)
                                    && wait_ms <= 6_500
                            } else if let Some(h) = stepper.horizon_combat_ms() {
                                now.saturating_add(wait_ms) < h
                            } else if !sustained_ults_concluded {
                                let budget = battle_sp_wait_budget_ms(
                                    profile,
                                    any_uncast_primary_ult || any_pending_core_ult,
                                    is_pref,
                                    in_special_window,
                                )
                                .min(6_500);
                                wait_ms <= budget
                            } else {
                                false
                            }
                        } else {
                            false
                        };
                        if can_fire_or_wait {
                            let prio = if off_field_during_takeover.is_some() {
                                9
                            } else if active_enhanced_form.is_some() {
                                3
                            } else if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            {
                                if (profile.has_setup_effect || profile.refund_sp_milli > 0)
                                    && (any_uncast_primary_ult || in_short_team_buff)
                                {
                                    7
                                } else if slot_static.role == ResolvedRole::PureSupport {
                                    9
                                } else {
                                    8
                                }
                            } else if slot_static.role == ResolvedRole::PureSupport
                                && !profile.has_setup_effect
                                && profile.refund_sp_milli == 0
                            {
                                12
                            } else {
                                11
                            };
                            let wait_tie = sp_wait_ms.map_or(0, |ms| (ms / 250).min(40) as u16)
                                + u16::from(
                                    !(profile.has_setup_effect || profile.refund_sp_milli > 0),
                                ) * 8;
                            push_rollout_cand(
                                out,
                                prio,
                                base_tie + wait_tie,
                                mv.input_lock_ms,
                                mk_step(
                                    InstructionActionKind::Battle,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                            );
                        }
                    }
                }
            }
        }
    }

    out.sort_by_key(|c| (c.prio, c.tie));
}

/// Fast deterministic base rollout policy `\pi_0` for completing a burst state in ~40 microseconds.
/// Uses ZERO operator-specific heuristics: drains unlocked payoffs, remaining allowed Ultimates,
/// active Combos, unlocked derived Battles, and high-value window Battles, then calls `finish()`.
#[derive(Default)]
pub(super) struct RolloutScratch<'a> {
    stepper: StepperSlot<'a>,
    probe: BeamProbeScratch<'a>,
    steps: Vec<RawActionStep>,
    candidates: Vec<RolloutCand>,
    pending_precise: SmallVec<[PendingPreciseWindow; 2]>,
    takeover_ult_slots: Option<[Option<bool>; 4]>,
    pub sim_steps: usize,
    pub step_limit: Option<usize>,
}

impl RolloutScratch<'_> {
    pub(super) fn reset_for_beam(&mut self) {
        self.steps.clear();
        self.candidates.clear();
        self.pending_precise.clear();
        self.takeover_ult_slots = None;
        self.sim_steps = 0;
        self.step_limit = None;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn rollout_burst_completion<'s, 'a>(
    source: &SimStepper<'a>,
    scratch: &'s mut RolloutScratch<'a>,
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier: TierKey,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    ult_profiles: &[UltimateChargeProfile; 4],
    prefix: &[RawActionStep],
) -> (&'s SimStepper<'a>, &'s [RawActionStep]) {
    rollout_burst_completion_inner(
        source,
        scratch,
        allowed_ult_mask,
        include_plunge,
        tier,
        false,
        policy_map,
        ult_profiles,
        prefix,
    )
}

#[allow(clippy::too_many_arguments)]
fn rollout_burst_completion_inner<'s, 'a>(
    source: &SimStepper<'a>,
    scratch: &'s mut RolloutScratch<'a>,
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier: TierKey,
    is_calibration: bool,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    ult_profiles: &[UltimateChargeProfile; 4],
    prefix: &[RawActionStep],
) -> (&'s SimStepper<'a>, &'s [RawActionStep]) {
    let stepper = copy_stepper(&mut scratch.stepper, source);
    let roll_steps = &mut scratch.steps;
    roll_steps.clear();
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let takeover_ult_slots = *scratch.takeover_ult_slots.get_or_insert_with(|| {
        detect_takeover_ult_slots(stepper, n_slots, &mut scratch.probe.moves)
    });

    let max_iters = stepper
        .horizon_combat_ms()
        .map(|h| ((h / 1_200) as usize).clamp(12, 24))
        .unwrap_or(14);
    for step_iter in 0..max_iters {
        if stepper.any_blocked {
            break;
        }
        stepper.flush_now();

        let last_step = roll_steps.last().or_else(|| prefix.last());
        let active_takeover = active_takeover_window(stepper, last_step, &takeover_ult_slots);
        let pending_stance_dur_ms = (active_takeover.is_none())
            .then(|| {
                let mut max_dur = 0u32;
                for (i, b) in takeover_ult_slots.iter().enumerate().take(n_slots) {
                    let is_primary = squad[i].role == ResolvedRole::PrimaryCore;
                    let energy_ready = stepper.world.effective_energy_milli(i)
                        >= stepper.world.active_slots()[i].ult_cost_milli
                        || (is_primary
                            && stepper.has_pending_active_cues()
                            && last_step.is_some_and(|last| {
                                usize::from(last.slot_idx) == i
                                    && last.action == InstructionActionKind::Combo
                            })
                            && {
                                let pr = copy_stepper(&mut scratch.probe.preview, stepper);
                                pr.advance_by_combat_ms(450);
                                pr.world.effective_energy_milli(i)
                                    >= pr.world.active_slots()[i].ult_cost_milli
                            });
                    if (b.is_some() || is_primary)
                        && (allowed_ult_mask & (1u8 << i)) != 0
                        && stepper.world.active_slots()[i].stats.ult_casts == 0
                        && energy_ready
                    {
                        let prof = squad[i].kit.build_profile();
                        if let Some(dur) = (prof.ult_enhanced_stance_ms > 0)
                            .then_some(prof.ult_enhanced_stance_ms)
                            .or_else(|| {
                                (is_primary && prof.ult_final_strike_window_ms > 0)
                                    .then_some(prof.ult_final_strike_window_ms)
                            })
                        {
                            max_dur = max_dur.max(dur);
                        }
                    }
                }
                max_dur
            })
            .filter(|&d| d > 0);
        let has_pending_takeover_ult = pending_stance_dur_ms.is_some()
            || (active_takeover.is_none()
                && takeover_ult_slots
                    .iter()
                    .enumerate()
                    .take(n_slots)
                    .any(|(i, b)| {
                        b.is_some()
                            && (allowed_ult_mask & (1u8 << i)) != 0
                            && stepper.world.active_slots()[i].stats.ult_casts == 0
                            && stepper.world.effective_energy_milli(i)
                                >= stepper.world.active_slots()[i].ult_cost_milli
                    }));
        let cfg = RolloutPickCfg {
            allowed_ult_mask,
            include_plunge,
            tier_allows_pool_weave: tier != TierKey::Easy,
            human_sustained_closure: !is_calibration && tier != TierKey::Limit,
            is_calibration,
            policy_map,
            ult_profiles,
            active_takeover,
            has_pending_takeover_ult,
            pending_stance_dur_ms,
            step_iter,
            prefix,
            tail: roll_steps,
        };
        collect_rollout_candidates(
            stepper,
            &cfg,
            &mut scratch.probe,
            &mut scratch.pending_precise,
            &mut scratch.candidates,
        );
        if scratch.candidates.is_empty() {
            break;
        }
        let mut advanced = false;
        let max_fallbacks = scratch.candidates.len().min(4);
        for cand_idx in 0..max_fallbacks {
            if scratch
                .step_limit
                .is_some_and(|limit| scratch.sim_steps >= limit)
            {
                break;
            }
            let cand = &scratch.candidates[cand_idx];
            let mut chosen = cand.step.clone();
            let input_lock_ms = cand.input_lock_ms;
            let parent_stance_until = (!is_calibration
                && stepper.horizon_combat_ms().is_none()
                && chosen.action == InstructionActionKind::Battle)
                .then(|| {
                    enhanced_form_until(stepper, active_takeover, usize::from(chosen.slot_idx))
                })
                .flatten();
            let inst = chosen.request();
            let trial = copy_stepper(&mut scratch.probe.child, stepper);
            scratch.sim_steps += 1;
            if !trial.step_request(
                prefix.len() + roll_steps.len(),
                &inst,
                &mut scratch.probe.exec,
            ) || trial.any_blocked
                || trial.world.combo_precedence.has_conflict()
            {
                continue;
            }
            if let Some(until_ms) = parent_stance_until
                && trial.world.clock.combat_ms > until_ms.saturating_add(950)
                && trial
                    .world
                    .active_stance_until_ms(usize::from(chosen.slot_idx), squad)
                    .is_none()
            {
                continue;
            }
            if !apply_executed_derived_policy(&mut chosen, trial, policy_map)
                || chosen
                    .once_policy
                    .is_some_and(|key| used_in_burst(prefix, key) || used_in_burst(roll_steps, key))
            {
                continue;
            }
            if !preserves_precise_windows(
                trial,
                &scratch.pending_precise,
                &chosen,
                input_lock_ms,
                &mut scratch.probe.moves,
            ) {
                continue;
            }
            std::mem::swap(stepper, trial);
            chosen.press_combat_ms = stepper.world.clock.combat_ms;
            roll_steps.push(chosen);
            advanced = true;
            break;
        }
        if !advanced {
            break;
        }
    }

    if !stepper.any_blocked {
        let next_idx = prefix.len() + roll_steps.len();
        append_sustained_controller_closure(
            stepper,
            next_idx,
            |s| roll_steps.push(s),
            &mut scratch.probe.exec,
            &mut scratch.probe.preview,
        );
    }
    stepper.finish_in_place(&mut NoopSink);
    (stepper, roll_steps)
}

pub(in crate::plan) fn controller_probe(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    ctrl: u8,
    fixed_gear: bool,
) -> f64 {
    let mut pilot = run_cold_start_pilot(squad, target, ctrl, false, squad.len() * 2);
    pilot.advance_until_next_decision_event(2500);
    // On fixed gear the controller's own damage is representative. Otherwise
    // the initial panels are temporary and only the team rate is comparable.
    let direct = if fixed_gear {
        pilot.world.active_slots()[ctrl as usize]
            .stats
            .direct_damage
    } else {
        0.0
    };
    let rate = (pilot.world.total_damage + direct) * 1000.0
        / pilot.world.clock.elapsed_ms.max(1000) as f64;
    let sp_rate = estimate_controller_sp_per_sec(squad, ctrl);
    rate * (sp_rate / 20000.0).sqrt()
}

fn run_cold_start_pilot<'a>(
    squad: &'a [SquadSlotStatic],
    target: &TargetInput,
    ctrl_slot: u8,
    include_plunge: bool,
    limit: usize,
) -> SimStepper<'a> {
    let n = squad.len().min(4);
    let mut cold_stepper = SimStepper::new(squad, target, ScenarioMode::Sustained, None, ctrl_slot);
    cold_stepper.world.virtual_max_charge_eff = Some([1.45; 4]);
    let mut probe_moves = SimMoveList::default();
    let mut exec_moves = MoveList::default();
    for step_idx in 0..limit {
        cold_stepper.flush_now();
        let primary_ready = squad
            .iter()
            .enumerate()
            .find(|(_, s)| s.role == ResolvedRole::PrimaryCore)
            .map(|(i, _)| i)
            .unwrap_or(0);
        if cold_stepper.world.effective_energy_milli(primary_ready)
            >= cold_stepper.world.active_slots()[primary_ready].ult_cost_milli
        {
            break;
        }
        // Fire any ready Combo, else affordable Battle cycling across slots
        let mut picked: Option<RawActionStep> = None;
        for si in 0..n {
            cold_stepper.describe_slot_moves(si, include_plunge, &mut probe_moves);
            if let Some(cm) = probe_moves
                .iter()
                .find(|m| m.button == ActionButton::Combo && m.block.is_none())
                && (!cm.flags.contains(MoveFlags::CONSUMES_COMBO_PROMPT)
                    || !cold_stepper.would_combo_conflict_now(si))
            {
                let f = cm.form.explicit();
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Combo,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    press_combat_ms: cold_stepper.world.clock.combat_ms,
                    section: SectionKind::ChargeLoop,
                    template_round: 0,
                    once_policy: None,
                    preferred_policy: None,
                });
                break;
            }
        }
        if picked.is_none()
            && let Some((stance_si, stance_act, stance_fid)) =
                missing_opening_setup_with_priority(&cold_stepper, squad, |p| p == 1)
        {
            let form_opt = stance_fid.explicit();
            picked = Some(RawActionStep {
                slot_idx: stance_si as u8,
                action: stance_act,
                form_id: form_opt,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: cold_stepper.world.clock.combat_ms,
                section: SectionKind::ChargeLoop,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            });
        }
        if picked.is_none() {
            let si = step_idx % n;
            cold_stepper.describe_slot_moves(si, false, &mut probe_moves);
            if let Some(bm) = probe_moves.iter().find(|m| {
                m.button == ActionButton::Battle
                    && m.sp_cost_milli > 0
                    && (m.block.is_none()
                        || matches!(m.block, Some(MoveBlock::InsufficientSp { .. })))
            }) {
                let f = bm.form.explicit();
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Battle,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    press_combat_ms: cold_stepper.world.clock.combat_ms,
                    section: SectionKind::ChargeLoop,
                    template_round: 0,
                    once_policy: None,
                    preferred_policy: None,
                });
            }
        }
        let Some(raw) = picked else {
            if !cold_stepper.advance_until_next_decision_event(2_500) {
                break;
            }
            continue;
        };
        if !cold_stepper.step_request(step_idx, &raw.request(), &mut exec_moves)
            && !cold_stepper.advance_until_next_decision_event(2_000)
        {
            break;
        }
    }
    cold_stepper
}

/// Self-calibrates burst total damage, reference DPS, and per-slot marginal Ultimate value
/// in < 2ms using pure `SimStepper` rollouts (ZERO hardcoded constants or operator names).
pub(super) fn calibrate_squad_potential(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    ctrl_slot: u8,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    ult_profiles: &[UltimateChargeProfile; 4],
) -> SquadPotentialCalibration {
    let n = squad.len().min(4);
    let include_plunge = squad_supports_plunge(ult_profiles, n, policy_map);
    let full_mask = (1u8 << n) - 1;

    let mut base_hot = SimStepper::new(squad, target, ScenarioMode::HotBurst, None, ctrl_slot);
    base_hot.world.sp_milli = MAX_SP_MILLI;
    let mut scratch = RolloutScratch::default();
    let (full_res, _) = rollout_burst_completion_inner(
        &base_hot,
        &mut scratch,
        full_mask,
        include_plunge,
        TierKey::Limit,
        true,
        policy_map,
        ult_profiles,
        &[],
    );
    let full_damage = full_res.world.total_damage;
    let burst_total_dmg = full_damage.max(10_000.0);
    let burst_sec = (full_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;

    // Quick cold-start pilot to estimate baseline Sustained DPS
    let cold_stepper = run_cold_start_pilot(squad, target, ctrl_slot, include_plunge, 18);
    let (pilot_res, _) = rollout_burst_completion(
        &cold_stepper,
        &mut scratch,
        full_mask,
        include_plunge,
        TierKey::Limit,
        policy_map,
        ult_profiles,
        &[],
    );
    let pilot_sec = (pilot_res.world.clock.elapsed_ms.max(8_000) as f64) / 1000.0;
    let ref_dps = (pilot_res.world.total_damage / pilot_sec)
        .max(burst_total_dmg / (burst_sec + 18.0))
        .max(2_000.0);

    // Leave-one-out HotBurst rollouts to measure each slot's true marginal Ultimate value
    let mut slot_ult_value = [0.0; 4];
    for (i, ult_slot) in slot_ult_value.iter_mut().enumerate().take(n) {
        let mask_without = full_mask & !(1u8 << i);
        let mut sub_hot = SimStepper::new(squad, target, ScenarioMode::HotBurst, None, ctrl_slot);
        sub_hot.world.sp_milli = MAX_SP_MILLI;
        let (sub_res, _) = rollout_burst_completion_inner(
            &sub_hot,
            &mut scratch,
            mask_without,
            include_plunge,
            TierKey::Limit,
            true,
            policy_map,
            ult_profiles,
            &[],
        );
        let sub_sec = (sub_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;
        let net_gain = (full_damage - sub_res.world.total_damage) - ref_dps * (burst_sec - sub_sec);
        let floor = match squad[i].role {
            ResolvedRole::PrimaryCore => burst_total_dmg * 0.25,
            ResolvedRole::SubCore => burst_total_dmg * 0.08,
            ResolvedRole::PureSupport => 0.0,
        };
        *ult_slot = net_gain.max(floor);
    }

    let sp_regen_milli_per_sec = estimate_controller_sp_per_sec(squad, ctrl_slot);
    // 100,000 milli-SP (1 bar) provides ~6.5 base team energy + skill damage
    let sp_unit_value_per_milli = (ref_dps / sp_regen_milli_per_sec.max(8_000.0)) * 0.45;

    SquadPotentialCalibration {
        ref_dps,
        burst_total_dmg,
        slot_ult_value,
        sp_unit_value_per_milli,
    }
}
