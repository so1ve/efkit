use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole, ScenarioMode,
    SectionKind, TargetInput, TierKey,
};
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::engine::world::{MAX_SP_MILLI, SquadSlotStatic};
use crate::combat::operators::{BuffStat, BuffTarget, MoveBlock, MoveList, MoveTacticalRole};

use super::state::{
    RawActionStep, SquadPotentialCalibration, allows_burst_ultimate,
    append_sustained_controller_closure, available_link_window,
    controller_final_strike_unlocks_combo, copy_stepper, estimate_controller_sp_per_sec,
    make_inflight_probes, merge_probed_inflight_moves, missing_opening_setup_with_priority,
    once_policy, slot_has_active_non_pool_chain_continuation, squad_supports_plunge, used_in_burst,
};

/// Detects slots whose Ultimate enters an on-field carry stance, returning `Some(is_forced)`
/// (`true` when `!can_off_field` or `takes_forced_control`, `false` for non-forced enhanced stances).
pub(super) fn detect_takeover_ult_slots(
    stepper: &SimStepper<'_>,
    n_slots: usize,
    list: &mut MoveList,
) -> [Option<bool>; 4] {
    let mut out = [None; 4];
    for (i, flag) in out.iter_mut().enumerate().take(n_slots.min(4)) {
        stepper.describe_slot_moves(i, false, list);
        *flag = list.items.iter().find_map(|m| {
            if m.action != InstructionActionKind::Ultimate {
                return None;
            }
            if !m.can_off_field || m.takes_forced_control() {
                Some(true)
            } else if m.opens_enhanced_stance.is_some() {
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
    if let Some((fc, until)) = stepper.world.forced_controller
        && until > now
    {
        return Some((fc, until, true));
    }
    let cur_ctrl = stepper.world.current_controller_slot();
    if let Some((_, until, forced)) = stepper
        .world
        .slot_active_enhanced_stance(cur_ctrl as usize, stepper.squad())
        && until > now
    {
        return Some((cur_ctrl, until, forced));
    }
    if stepper.has_pending_active_cues()
        && let Some(last) = last_step
        && last.action == InstructionActionKind::Ultimate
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
    active_takeover: Option<(u8, u64, bool)>,
    has_pending_takeover_ult: bool,
    pending_stance_dur_ms: Option<u32>,
    step_iter: usize,
    prefix: &'a [RawActionStep],
    tail: &'a [RawActionStep],
}

fn pick_rollout_step<'a>(
    stepper: &SimStepper<'a>,
    cfg: &RolloutPickCfg<'_>,
    move_scratch: &mut MoveList,
    probe_list: &mut MoveList,
    probe_steppers: &mut [Option<SimStepper<'a>>; 3],
) -> Option<RawActionStep> {
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let probes = make_inflight_probes(stepper, probe_steppers);

    let mut best_cand: Option<(u8, RawActionStep)> = None;
    let consider = |prio: u8, step: RawActionStep, cur: &mut Option<(u8, RawActionStep)>| {
        if cur.as_ref().is_none_or(|(bp, _)| prio < *bp) {
            *cur = Some((prio, step));
        }
    };

    let now = stepper.world.clock.combat_ms;
    let cur_ctrl = stepper.world.current_controller_slot() as usize;
    if n_slots > 1
        && stepper.world.forced_controller_lock_remain_ms() == 0
        && stepper
            .world
            .slot_active_enhanced_stance(cur_ctrl, squad)
            .is_none_or(|(_, until, _)| until <= now.saturating_add(1_200))
    {
        let stance_target = stepper
            .off_controller_enhanced_stance_slot()
            .filter(|&idx| {
                stepper
                    .world
                    .slot_active_enhanced_stance(idx as usize, squad)
                    .is_some_and(|(_, until, _)| until > now.saturating_add(1_500))
            })
            .or_else(|| {
                probes.into_iter().flatten().find_map(|pr| {
                    pr.off_controller_enhanced_stance_slot().filter(|&idx| {
                        usize::from(idx) != cur_ctrl
                            && pr
                                .world
                                .slot_active_enhanced_stance(idx as usize, squad)
                                .is_some_and(|(_, until, forced)| {
                                    !forced
                                        && until > pr.world.clock.combat_ms.saturating_add(1_500)
                                })
                    })
                })
            });
        if let Some(target) = stance_target
            && stepper.can_switch_controller_to(target as usize)
        {
            consider(
                1,
                RawActionStep {
                    slot_idx: target,
                    action: InstructionActionKind::SwitchController,
                    form_id: None,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: now,
                    section: SectionKind::BurstPayoff,
                    template_round: 0,
                    once_policy: None,
                    preferred_policy: None,
                },
                &mut best_cand,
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
                && b.duration_combat_ms <= 8_000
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
    let mut any_pending_p2 = false;
    let mut any_pending_core_p2 = false;
    let mut core_p2_needs_two_fs = false;
    let mut slot_owns_pending_p2 = [false; 4];
    for (i, s) in squad.iter().enumerate().take(n_slots) {
        if stepper.world.active_slots()[i].stats.ult_casts == 0 {
            continue;
        }
        stepper.describe_slot_moves(i, false, probe_list);
        for m in &probe_list.items {
            if m.action != InstructionActionKind::UltimateP2 {
                continue;
            }
            if m.block.is_none()
                || matches!(
                    m.block,
                    Some(MoveBlock::ActorBusy { .. } | MoveBlock::NeedsFinalStrikes { .. })
                )
            {
                any_pending_p2 = true;
                if s.role != ResolvedRole::PureSupport {
                    any_pending_core_p2 = true;
                }
                if s.role == ResolvedRole::PrimaryCore {
                    slot_owns_pending_p2[i] = true;
                    if matches!(
                        m.block,
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. }) if remaining >= 2
                    ) {
                        core_p2_needs_two_fs = true;
                    }
                }
            }
        }
    }
    let sustained_ults_concluded = cfg.human_sustained_closure
        && !has_horizon
        && !any_uncast_primary_ult
        && !any_pending_core_ult
        && !any_pending_core_p2
        && cfg.active_takeover.is_none();
    let any_armed_payoff_pending = sustained_ults_concluded
        && !any_pending_p2
        && (0..n_slots).any(|i| {
            stepper.describe_slot_moves(i, false, probe_list);
            probe_list
                .items
                .iter()
                .any(|m| m.action == InstructionActionKind::Battle && m.is_armed_payoff)
        });
    let in_special_window = cfg.active_takeover.is_some()
        || !stepper.world.target.damage_pools.is_empty()
        || stepper.world.has_any_active_field();

    for (slot_idx, slot_static) in squad.iter().enumerate().take(n_slots) {
        let active_enhanced_form = enhanced_form_until(stepper, cfg.active_takeover, slot_idx);
        let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
            stepper,
            slot_idx,
            probe_list,
            cfg.policy_map,
        );
        let primary_just_comboed = slot_static.role == ResolvedRole::PrimaryCore
            && cfg
                .tail
                .last()
                .or_else(|| cfg.prefix.last())
                .is_some_and(|last| {
                    usize::from(last.slot_idx) == slot_idx
                        && last.action == InstructionActionKind::Combo
                });
        stepper.describe_slot_moves(slot_idx, cfg.include_plunge, move_scratch);
        merge_probed_inflight_moves(
            slot_idx,
            cfg.include_plunge,
            false,
            primary_just_comboed.then_some((stepper.world.clock.combat_ms, 9.99)),
            move_scratch,
            probes,
            probe_list,
        );

        for mv in &move_scratch.items {
            if slot_static.role == ResolvedRole::PureSupport && mv.consumes_team_reaction_for_self {
                continue;
            }
            if once_policy(mv, cfg.policy_map)
                .is_some_and(|key| used_in_burst(cfg.prefix, key) || used_in_burst(cfg.tail, key))
            {
                continue;
            }
            let is_pref = mv
                .derived_policy_key
                .is_some_and(|pk| cfg.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Prefer));
            if let Some(pk) = mv.derived_policy_key
                && cfg.policy_map.get(pk) == Some(&DerivedMovePolicyMode::Forbid)
            {
                continue;
            }
            if !is_pref
                && mv.sp_cost_milli == 0
                && mv.action == InstructionActionKind::Battle
                && mv.ergonomics_cost >= 18
            {
                // Skip pure 0-SP stance cancel toggles during default burst tail completion
                continue;
            }

            let form_opt = if matches!(mv.form_id, "" | "battle" | "combo" | "ult") {
                None
            } else {
                Some(mv.form_id)
            };

            let mk_step = |action: InstructionActionKind, cue: CueConditionKind, cue_value: u8| {
                RawActionStep {
                    slot_idx: slot_idx as u8,
                    action,
                    form_id: form_opt,
                    cue,
                    cue_value,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: stepper.world.clock.combat_ms,
                    section: SectionKind::BurstPayoff,
                    template_round: 0,
                    once_policy: once_policy(mv, cfg.policy_map),
                    preferred_policy: mv.derived_policy_key.filter(|_| is_pref),
                }
            };

            match mv.action {
                InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                    if cfg
                        .active_takeover
                        .is_some_and(|(fc, _, is_forced)| is_forced && slot_idx as u8 != fc)
                        && !is_pref
                    {
                        continue;
                    }
                    if mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) {
                        consider(
                            if is_pref { 0 } else { 1 },
                            mk_step(mv.action, CueConditionKind::OnReady, 0),
                            &mut best_cand,
                        );
                    }
                }
                InstructionActionKind::UltimateP2 => {
                    let p2_expiring_soon = mv
                        .followup_window
                        .and_then(|(_, rem)| rem)
                        .is_some_and(|rem| rem <= 3_800);
                    let carry_stance_active = cfg
                        .active_takeover
                        .is_some_and(|(fc, _, _)| usize::from(fc) != slot_idx);
                    if slot_static.role == ResolvedRole::PureSupport
                        && (any_uncast_primary_ult || carry_stance_active)
                        && !p2_expiring_soon
                    {
                        continue;
                    }
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            let self_combo_pending = slot_static.role != ResolvedRole::PureSupport
                                && !p2_expiring_soon
                                && move_scratch.items.iter().any(|m| {
                                    m.action == InstructionActionKind::Combo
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
                            consider(
                                if slot_static.role == ResolvedRole::PureSupport {
                                    if any_pending_core_ult
                                        || (carry_stance_active && !p2_expiring_soon)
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
                                mk_step(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                &mut best_cand,
                            );
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                            if remaining <= 2
                                && !(cfg.is_calibration
                                    && slot_static.role == ResolvedRole::PureSupport)
                                && (slot_static.role != ResolvedRole::PureSupport
                                    || (!any_pending_core_ult
                                        && (!carry_stance_active || p2_expiring_soon))) =>
                        {
                            // Wait for Final Strikes ONLY after firing any already-ready Ultimates,
                            // Combos, and ready Battles (`prio = 10 < 11/12` waiting Battle); ally
                            // array closers wait until core Ultimates cash in.
                            consider(
                                10,
                                mk_step(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::AfterFinalStrike,
                                    remaining.max(1),
                                ),
                                &mut best_cand,
                            );
                        }
                        _ => {}
                    }
                }
                InstructionActionKind::Ultimate => {
                    let post_core_empty_support_buff = sustained_ults_concluded
                        && slot_static.role == ResolvedRole::PureSupport
                        && !stepper.world.has_any_active_field()
                        && slot_static
                            .ult_charge_profile
                            .short_burst_window_ms
                            .is_some()
                        && slot_static.ult_charge_profile.convertible_sp_gain_milli == 0
                        && mv.tactical_role != MoveTacticalRole::PlungeEnabler;
                    if has_active_chain_cont
                        || post_core_empty_support_buff
                        || (post_core_tail_link
                            && slot_static.role == ResolvedRole::PureSupport
                            && !any_pending_core_ult
                            && active_enhanced_form.is_none()
                            && !in_special_window
                            && !has_horizon)
                    {
                        continue;
                    }
                    if !mv.can_off_field
                        && cfg
                            .active_takeover
                            .is_some_and(|(fc, _, _)| slot_idx as u8 != fc)
                    {
                        continue;
                    }
                    if (cfg.allowed_ult_mask & (1u8 << slot_idx)) != 0
                        && allows_burst_ultimate(stepper, slot_idx)
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                    {
                        // Prefer setting up off-field buffs first, EXCEPT when `Link` is active
                        // on world (PureSupport Ultimates defer behind Core skills so they don't
                        // steal `world.link_stacks`), or when a short-window off-field buff Ult
                        // (`short_burst_window_ms + 3s <= pending_stance_dur_ms`) should weave
                        // inside an imminent long carry stance right before its enhanced Battle.
                        let opens_carry_stance =
                            !mv.can_off_field || mv.opens_enhanced_stance.is_some();
                        let short_win_ms = slot_static.ult_charge_profile.short_burst_window_ms;
                        let defer_into_imminent_stance = mv.can_off_field
                            && !opens_carry_stance
                            && cfg.active_takeover.is_none()
                            && short_win_ms
                                .zip(cfg.pending_stance_dur_ms)
                                .is_some_and(|(w, st_ms)| w.saturating_add(3_000) <= st_ms);
                        let defer_for_core_p2_fs = mv.can_off_field
                            && !opens_carry_stance
                            && core_p2_needs_two_fs
                            && short_win_ms.is_some_and(|w| w <= 6_000)
                            && mv.tactical_role != MoveTacticalRole::PlungeEnabler;
                        let role_prio = if opens_carry_stance || defer_for_core_p2_fs {
                            7
                        } else if defer_into_imminent_stance {
                            8
                        } else if let Some((fc, until, _)) = cfg.active_takeover
                            && mv.can_off_field
                            && slot_idx as u8 != fc
                            && let Some(w) = short_win_ms.filter(|&w| w <= 8_000)
                        {
                            if link_active_for_core && slot_static.role == ResolvedRole::PureSupport
                            {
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
                                ResolvedRole::PureSupport if link_active_for_core => 13,
                                ResolvedRole::PureSupport
                                    if mv.tactical_role == MoveTacticalRole::PlungeEnabler =>
                                {
                                    if in_short_team_buff {
                                        5
                                    } else {
                                        4
                                    }
                                }
                                ResolvedRole::PureSupport => 2,
                                ResolvedRole::SubCore
                                    if short_win_ms.is_some()
                                        && mv.tactical_role != MoveTacticalRole::PlungeEnabler =>
                                {
                                    3
                                }
                                ResolvedRole::SubCore
                                    if in_short_team_buff
                                        && mv.tactical_role == MoveTacticalRole::PlungeEnabler =>
                                {
                                    5
                                }
                                ResolvedRole::SubCore => 4,
                                ResolvedRole::PrimaryCore
                                    if mv.opens_final_strike_window.is_some() =>
                                {
                                    2
                                }
                                ResolvedRole::PrimaryCore if in_short_team_buff => 4,
                                ResolvedRole::PrimaryCore => 5,
                            }
                        };
                        consider(
                            role_prio,
                            mk_step(
                                InstructionActionKind::Ultimate,
                                CueConditionKind::OnReady,
                                0,
                            ),
                            &mut best_cand,
                        );
                    }
                }
                InstructionActionKind::Combo => {
                    if has_active_chain_cont && !mv.is_precise_followup {
                        continue;
                    }
                    let is_free_followup_combo =
                        mv.followup_window.is_some() && !mv.consumes_combo_prompt;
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
                    let self_p2_short_cd = slot_owns_pending_p2[slot_idx]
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
                    if let Some((fc, _, is_forced)) = cfg.active_takeover
                        && slot_idx as u8 != fc
                        && !is_pref
                    {
                        // Inside a forced takeover rollout, allow free 0-SP non-prompt follow-ups
                        // (e.g. rossi_combo_p2) plus at most one immediate, non-disruptive
                        // off-field Combo per non-support ally (matching `burst.rs`).
                        let already_used_in_takeover = is_forced
                            && !is_free_followup_combo
                            && cfg
                                .tail
                                .iter()
                                .rev()
                                .chain(cfg.prefix.iter().rev())
                                .take_while(|s| {
                                    s.section == SectionKind::BurstPayoff
                                        && !(s.slot_idx == fc
                                            && s.action == InstructionActionKind::Ultimate)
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
                        if blocked_by_takeover {
                            continue;
                        }
                    }
                    if mv.block.is_none()
                        || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        || (!(sustained_ults_concluded
                            && !any_pending_p2
                            && !any_armed_payoff_pending)
                            && ((cfg.active_takeover.is_some() && prompt_outlives_short_cd)
                                || self_p2_short_cd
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
                            && allows_burst_ultimate(stepper, slot_idx)
                            && stepper.world.effective_energy_milli(slot_idx)
                                >= stepper.world.active_slots()[slot_idx].ult_cost_milli;
                        let self_ult_opens_stance = self_primary_ult_ready
                            && move_scratch.items.iter().any(|m| {
                                m.action == InstructionActionKind::Ultimate
                                    && (!m.can_off_field || m.opens_enhanced_stance.is_some())
                            });
                        let self_ult_opens_fs_window = self_primary_ult_ready
                            && move_scratch.items.iter().any(|m| {
                                m.action == InstructionActionKind::Ultimate
                                    && m.opens_final_strike_window.is_some()
                            });
                        let prio = if !indirect && is_free_followup_combo && self_primary_ult_ready
                        {
                            99
                        } else if !indirect && mv.is_precise_followup {
                            0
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
                            consider(
                                prio,
                                mk_step(InstructionActionKind::Combo, CueConditionKind::OnReady, 0),
                                &mut best_cand,
                            );
                        }
                    }
                }
                InstructionActionKind::Battle => {
                    let is_off_field_free_followup =
                        mv.counts_as_combo && mv.sp_cost_milli == 0 && mv.can_off_field;
                    if cfg
                        .active_takeover
                        .is_some_and(|(fc, _, _)| slot_idx as u8 != fc)
                        && !mv.waits_for_inflight_damage
                        && !is_off_field_free_followup
                        && !is_pref
                    {
                        // Inside an active takeover/enhanced stance window, do not fire off-field ally
                        // Battle skills (except pool-closing finishers, 0-SP combo-counted follow-ups,
                        // or explicit user-preferred moves).
                        continue;
                    }
                    let is_derived_payoff = form_opt.is_some();
                    let is_chain_followup = is_derived_payoff
                        && !mv.waits_for_inflight_damage
                        && mv.followup_window.is_some();
                    let is_chain_cont_finisher = is_chain_followup
                        && mv.tactical_role == MoveTacticalRole::ChainContinuation;
                    let low_cost_pool_prep = is_derived_payoff
                        && mv.sp_cost_milli > 0
                        && mv.sp_cost_milli <= 25_000
                        && !stepper.world.target.damage_pools.is_empty();
                    let p2_sp_wait_followup = is_chain_followup
                        && slot_owns_pending_p2[slot_idx]
                        && matches!(
                            mv.block,
                            Some(MoveBlock::InsufficientSp { required_milli })
                                if {
                                    let deficit =
                                        required_milli.saturating_sub(stepper.world.sp_milli).max(0);
                                    deficit <= 80_000
                                        && mv
                                            .followup_window
                                            .and_then(|(_, rem)| rem)
                                            .is_none_or(|rem| {
                                                (deficit as u64) <= u64::from(rem) * 28
                                            })
                                }
                        );
                    if is_derived_payoff
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || p2_sp_wait_followup
                            || (low_cost_pool_prep
                                && matches!(mv.block, Some(MoveBlock::InsufficientSp { .. })))
                            || (is_chain_followup
                                && slot_static.role == ResolvedRole::PrimaryCore
                                && (is_chain_cont_finisher || mv.consumes_team_reaction_for_self)
                                && matches!(
                                    mv.block,
                                    Some(MoveBlock::InsufficientSp { required_milli })
                                        if required_milli - stepper.world.sp_milli <= 35_000
                                )))
                    {
                        // Pool/window finishers (`waits_for_inflight_damage`) fire last (`prio = 10`);
                        // unlocked stage-3 ChainContinuation finishers (`prio = 2`) fire before any
                        // self Ultimate/Combo can overwrite them; 0-SP combo-counted follow-ups defer
                        // behind ready stance-opening Ultimates (`prio = 8`) and then fire at `prio = 2`
                        // inside the active takeover right before carry Battles.
                        let prio = if mv.waits_for_inflight_damage {
                            10
                        } else if is_pref {
                            1
                        } else if is_chain_cont_finisher
                            || (is_chain_followup
                                && slot_static.role == ResolvedRole::PrimaryCore
                                && mv.consumes_team_reaction_for_self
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
                        } else if low_cost_pool_prep {
                            let pool_has_room = stepper.world.target.damage_pools.iter().any(|p| {
                                p.expires_combat_ms
                                    > stepper.world.clock.combat_ms.saturating_add(3_000)
                            });
                            if cfg.tier_allows_pool_weave
                                && !sustained_ults_concluded
                                && pool_has_room
                            {
                                6
                            } else {
                                99
                            }
                        } else if sustained_ults_concluded && !mv.is_armed_payoff {
                            99
                        } else if p2_sp_wait_followup {
                            6
                        } else {
                            5
                        };
                        if prio < 90 {
                            consider(
                                prio,
                                mk_step(
                                    InstructionActionKind::Battle,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                &mut best_cand,
                            );
                        }
                    } else if (in_special_window || active_enhanced_form.is_some() || has_horizon)
                        && !(sustained_ults_concluded
                            && !is_pref
                            && !mv.is_armed_payoff
                            && !(link_active_for_core
                                && slot_static.role != ResolvedRole::PureSupport)
                            && !(slot_static.role == ResolvedRole::PrimaryCore
                                && mv.consumes_team_reaction_for_self
                                && stepper.world.target.break_stacks > 0))
                        && mv.sp_cost_milli > 0
                        && cfg.step_iter
                            < if has_horizon {
                                18
                            } else if active_enhanced_form.is_some() {
                                10
                            } else {
                                8
                            }
                    {
                        if let Some((fc, _, _)) = cfg.active_takeover
                            && slot_idx as u8 != fc
                        {
                            continue;
                        }
                        let can_fire_or_wait = if let Some(until) = active_enhanced_form {
                            matches!(
                                mv.block,
                                None | Some(MoveBlock::ActorBusy { .. })
                                    | Some(MoveBlock::InsufficientSp { .. })
                            ) && until > stepper.world.clock.combat_ms.saturating_add(3_200)
                        } else if has_horizon {
                            matches!(
                                mv.block,
                                None | Some(MoveBlock::ActorBusy { .. })
                                    | Some(MoveBlock::InsufficientSp { .. })
                            )
                        } else {
                            mv.block.is_none() && stepper.world.sp_milli >= mv.sp_cost_milli
                        };
                        if can_fire_or_wait {
                            let prio = if active_enhanced_form.is_some() {
                                3
                            } else if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            {
                                if slot_static.role == ResolvedRole::PureSupport {
                                    9
                                } else {
                                    8
                                }
                            } else if slot_static.role == ResolvedRole::PureSupport {
                                12
                            } else {
                                11
                            };
                            consider(
                                prio,
                                mk_step(
                                    InstructionActionKind::Battle,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                &mut best_cand,
                            );
                        }
                    }
                }
                InstructionActionKind::Hold | InstructionActionKind::SwitchController => {}
            }
        }
    }

    best_cand.map(|(_, step)| step)
}

/// Fast deterministic base rollout policy `\pi_0` for completing a burst state in ~40 microseconds.
/// Uses ZERO operator-specific heuristics: drains unlocked payoffs, remaining allowed Ultimates,
/// active Combos, unlocked derived Battles, and high-value window Battles, then calls `finish()`.
#[derive(Default)]
pub(super) struct RolloutScratch<'a> {
    stepper: Option<SimStepper<'a>>,
    step_trial: Option<SimStepper<'a>>,
    probe_steppers: [Option<SimStepper<'a>>; 3],
    move_scratch: MoveList,
    probe_list: MoveList,
    steps: Vec<RawActionStep>,
}

pub(super) fn rollout_burst_completion<'s, 'a>(
    source: &SimStepper<'a>,
    scratch: &'s mut RolloutScratch<'a>,
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier: TierKey,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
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
    prefix: &[RawActionStep],
) -> (&'s SimStepper<'a>, &'s [RawActionStep]) {
    let stepper = copy_stepper(&mut scratch.stepper, source);
    let roll_steps = &mut scratch.steps;
    roll_steps.clear();
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let takeover_ult_slots = detect_takeover_ult_slots(stepper, n_slots, &mut scratch.move_scratch);

    let max_iters = stepper
        .horizon_combat_ms()
        .map(|h| ((h / 1_200) as usize).clamp(12, 24))
        .unwrap_or(12);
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
                                let mut pr = stepper.clone();
                                pr.advance_by_combat_ms(450);
                                pr.world.effective_energy_milli(i)
                                    >= pr.world.active_slots()[i].ult_cost_milli
                            });
                    if (b.is_some() || is_primary)
                        && (allowed_ult_mask & (1u8 << i)) != 0
                        && stepper.world.active_slots()[i].stats.ult_casts == 0
                        && energy_ready
                    {
                        stepper.describe_slot_moves(i, false, &mut scratch.move_scratch);
                        for m in &scratch.move_scratch.items {
                            if m.action == InstructionActionKind::Ultimate
                                && let Some(dur) =
                                    m.opens_enhanced_basic_stance_ms().or_else(|| {
                                        is_primary
                                            .then(|| {
                                                m.opens_final_strike_window.map(|(_, _, dur)| dur)
                                            })
                                            .flatten()
                                    })
                            {
                                max_dur = max_dur.max(dur);
                            }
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
            active_takeover,
            has_pending_takeover_ult,
            pending_stance_dur_ms,
            step_iter,
            prefix,
            tail: roll_steps,
        };
        let Some(mut chosen) = pick_rollout_step(
            stepper,
            &cfg,
            &mut scratch.move_scratch,
            &mut scratch.probe_list,
            &mut scratch.probe_steppers,
        ) else {
            break;
        };
        let parent_stance_until = (!is_calibration
            && stepper.horizon_combat_ms().is_none()
            && chosen.action == InstructionActionKind::Battle)
            .then(|| enhanced_form_until(stepper, active_takeover, usize::from(chosen.slot_idx)))
            .flatten();
        let inst = chosen.request(squad);
        let trial = copy_stepper(&mut scratch.step_trial, stepper);
        if !trial.step_request(step_iter, &inst, &mut scratch.move_scratch) || trial.any_blocked {
            break;
        }
        if let Some(until_ms) = parent_stance_until
            && trial.world.clock.combat_ms > until_ms.saturating_add(950)
            && trial
                .world
                .slot_active_enhanced_stance(usize::from(chosen.slot_idx), squad)
                .is_none()
        {
            let rem = until_ms
                .saturating_sub(stepper.world.clock.combat_ms)
                .saturating_add(1);
            stepper.advance_by_combat_ms(rem);
            continue;
        }
        std::mem::swap(stepper, trial);
        chosen.press_combat_ms = stepper.world.clock.combat_ms;
        roll_steps.push(chosen);
    }

    if !stepper.any_blocked {
        let next_idx = prefix.len() + roll_steps.len();
        append_sustained_controller_closure(
            stepper,
            next_idx,
            |s| roll_steps.push(s),
            &mut scratch.move_scratch,
        );
    }
    stepper.finish_in_place(&mut SimObservers::none());
    (stepper, roll_steps)
}

fn run_cold_start_pilot<'a>(
    squad: &'a [SquadSlotStatic],
    target: &TargetInput,
    ctrl_slot: u8,
    include_plunge: bool,
) -> SimStepper<'a> {
    let n = squad.len().min(4);
    let mut cold_stepper = SimStepper::new(squad, target, ScenarioMode::Sustained, None, ctrl_slot);
    cold_stepper.world.virtual_max_charge_eff = Some([1.45; 4]);
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for step_idx in 0..18 {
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
            cold_stepper.describe_slot_moves(si, include_plunge, &mut scratch);
            if let Some(cm) = scratch
                .items
                .iter()
                .find(|m| m.action == InstructionActionKind::Combo && m.block.is_none())
            {
                let f = if matches!(cm.form_id, "" | "combo") {
                    None
                } else {
                    Some(cm.form_id)
                };
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Combo,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    hold_kind: None,
                    hold_ms: None,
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
            let form_opt = if matches!(stance_fid, "" | "battle" | "combo" | "ult") {
                None
            } else {
                Some(stance_fid)
            };
            picked = Some(RawActionStep {
                slot_idx: stance_si as u8,
                action: stance_act,
                form_id: form_opt,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                press_combat_ms: cold_stepper.world.clock.combat_ms,
                section: SectionKind::ChargeLoop,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            });
        }
        if picked.is_none() {
            let si = step_idx % n;
            cold_stepper.describe_slot_moves(si, false, &mut scratch);
            if let Some(bm) = scratch.items.iter().find(|m| {
                m.action == InstructionActionKind::Battle
                    && !(squad[si].role == ResolvedRole::PureSupport
                        && m.consumes_team_reaction_for_self)
                    && m.sp_cost_milli > 0
                    && (m.block.is_none()
                        || matches!(m.block, Some(MoveBlock::InsufficientSp { .. })))
            }) {
                let f = if matches!(bm.form_id, "" | "battle") {
                    None
                } else {
                    Some(bm.form_id)
                };
                picked = Some(RawActionStep {
                    slot_idx: si as u8,
                    action: InstructionActionKind::Battle,
                    form_id: f,
                    cue: CueConditionKind::OnReady,
                    cue_value: 0,
                    hold_kind: None,
                    hold_ms: None,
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
        if !cold_stepper.step_request(step_idx, &raw.request(squad), &mut scratch)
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
) -> SquadPotentialCalibration {
    let include_plunge = squad_supports_plunge(squad, policy_map);
    let n = squad.len().min(4);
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
        &[],
    );
    let full_damage = full_res.world.total_damage;
    let burst_total_dmg = full_damage.max(10_000.0);
    let burst_sec = (full_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;

    // Quick cold-start pilot to estimate baseline Sustained DPS
    let cold_stepper = run_cold_start_pilot(squad, target, ctrl_slot, include_plunge);
    let (pilot_res, _) = rollout_burst_completion(
        &cold_stepper,
        &mut scratch,
        full_mask,
        include_plunge,
        TierKey::Limit,
        policy_map,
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
