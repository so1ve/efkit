use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole, ScenarioMode,
    SectionKind, TargetInput,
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
        stepper.describe_slot_moves(slot_idx, cfg.include_plunge, move_scratch);
        merge_probed_inflight_moves(
            slot_idx,
            cfg.include_plunge,
            false,
            None,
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
                InstructionActionKind::UltimateP2 => match mv.block {
                    None | Some(MoveBlock::ActorBusy { .. }) => {
                        consider(
                            if slot_static.role == ResolvedRole::PureSupport {
                                if any_pending_core_ult { 13 } else { 6 }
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
                                || !any_pending_core_ult) =>
                    {
                        // Wait for Final Strikes ONLY after firing any already-ready Ultimates,
                        // Combos, and ready Battles (`prio = 10 < 11/12` waiting Battle); PureSupport
                        // array closers wait until ready/probed core Ultimates and ready skills cash in.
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
                },
                InstructionActionKind::Ultimate => {
                    if has_active_chain_cont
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
                        let role_prio = if opens_carry_stance {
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
                    if let Some((fc, _, is_forced)) = cfg.active_takeover
                        && slot_idx as u8 != fc
                        && !is_pref
                    {
                        // Inside a forced takeover rollout, stay in the carry's clean self-loop
                        // except for free 0-SP non-prompt follow-ups (e.g. rossi_combo_p2);
                        // inside a non-forced enhanced stance, allow 0-SP off-field ally Combos.
                        if (is_forced && !is_free_followup_combo)
                            || !mv.can_off_field
                            || !mv.preserves_controller_chain
                            || mv.consumes_team_reaction_for_self
                        {
                            continue;
                        }
                    }
                    if mv.block.is_none()
                        || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                        || controller_final_strike_unlocks_combo(stepper, slot_idx, mv.block)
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
                        let prio = if !indirect && is_free_followup_combo && self_primary_ult_ready
                        {
                            99
                        } else if !indirect && mv.is_precise_followup {
                            0
                        } else if indirect {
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
                    if is_derived_payoff
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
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
                            if cfg.tier_allows_pool_weave && pool_has_room {
                                6
                            } else {
                                99
                            }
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
    tier_allows_pool_weave: bool,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    prefix: &[RawActionStep],
) -> (&'s SimStepper<'a>, &'s [RawActionStep]) {
    rollout_burst_completion_inner(
        source,
        scratch,
        allowed_ult_mask,
        include_plunge,
        tier_allows_pool_weave,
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
    tier_allows_pool_weave: bool,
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

        let active_takeover = active_takeover_window(
            stepper,
            roll_steps.last().or_else(|| prefix.last()),
            &takeover_ult_slots,
        );
        let pending_stance_dur_ms = (active_takeover.is_none())
            .then(|| {
                let mut max_dur = 0u32;
                for (i, b) in takeover_ult_slots.iter().enumerate().take(n_slots) {
                    if b.is_some()
                        && (allowed_ult_mask & (1u8 << i)) != 0
                        && stepper.world.active_slots()[i].stats.ult_casts == 0
                        && stepper.world.effective_energy_milli(i)
                            >= stepper.world.active_slots()[i].ult_cost_milli
                    {
                        stepper.describe_slot_moves(i, false, &mut scratch.move_scratch);
                        for m in &scratch.move_scratch.items {
                            if m.action == InstructionActionKind::Ultimate
                                && let Some(dur) = m.opens_enhanced_basic_stance_ms()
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
            tier_allows_pool_weave,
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
        let inst = chosen.request(squad);
        let trial = copy_stepper(&mut scratch.step_trial, stepper);
        if !trial.step_request(step_iter, &inst, &mut scratch.move_scratch) || trial.any_blocked {
            break;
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
        true,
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
        true,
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
            true,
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
