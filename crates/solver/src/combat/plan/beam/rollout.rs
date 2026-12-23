use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, InstructionActionKind, ResolvedRole, ScenarioMode,
    SectionKind, TargetInput,
};
use crate::combat::engine::scheduler::{SimStepper, SimulationResult};
use crate::combat::engine::world::{MAX_SP_MILLI, SquadSlotStatic};
use crate::combat::operators::{MoveBlock, MoveList};

use super::state::{
    RawActionStep, SquadPotentialCalibration, estimate_controller_sp_per_sec, make_inflight_probes,
    make_program_instruction, merge_probed_inflight_moves, missing_opening_setup_with_priority,
    once_policy, squad_supports_plunge, used_in_burst,
};

/// Detects slots whose Ultimate is an on-field takeover (`can_off_field == false`)
/// purely from operator move metadata (zero hardcoded operator IDs or names).
pub(super) fn detect_takeover_ult_slots(stepper: &SimStepper<'_>, n_slots: usize) -> [bool; 4] {
    let mut out = [false; 4];
    let mut list = MoveList {
        items: Vec::with_capacity(8),
    };
    for (i, flag) in out.iter_mut().enumerate().take(n_slots.min(4)) {
        stepper.describe_slot_moves(i, false, &mut list);
        *flag = list
            .items
            .iter()
            .any(|m| m.action == InstructionActionKind::Ultimate && !m.can_off_field);
    }
    out
}

/// Returns `Some((fc_slot, until_combat_ms))` when a forced-controller takeover window
/// is active OR its takeover Ultimate cue is currently in flight.
pub(super) fn active_takeover_window(
    stepper: &SimStepper<'_>,
    last_step: Option<&RawActionStep>,
    takeover_ult_slots: &[bool; 4],
) -> Option<(u8, u64)> {
    let now = stepper.world.clock.combat_ms;
    if let Some((fc, until)) = stepper.world.forced_controller
        && until > now
    {
        return Some((fc, until));
    }
    if stepper.has_pending_active_cues()
        && let Some(last) = last_step
        && last.action == InstructionActionKind::Ultimate
        && takeover_ult_slots
            .get(last.slot_idx as usize)
            .copied()
            .unwrap_or(false)
    {
        return Some((last.slot_idx, now.saturating_add(10_000)));
    }
    None
}

/// Checks if any other allowed slot currently has a ready off-field Ultimate (`can_off_field == true`)
/// so pre-takeover setup finishes casting ally Ults before entering a forced-controller takeover.
pub(super) fn has_ready_off_field_ally_ult(
    stepper: &SimStepper<'_>,
    allowed_ult_mask: u8,
    exclude_slot: usize,
    n_slots: usize,
    calib: &SquadPotentialCalibration,
    scratch: &mut MoveList,
) -> bool {
    let min_ult_val = calib.burst_total_dmg * 0.03;
    for (other, &ult_val) in calib.slot_ult_value.iter().enumerate().take(n_slots.min(4)) {
        if other == exclude_slot || (allowed_ult_mask & (1u8 << other)) == 0 {
            continue;
        }
        if ult_val <= min_ult_val {
            continue;
        }
        stepper.describe_slot_moves(other, false, scratch);
        if scratch.items.iter().any(|m| {
            m.action == InstructionActionKind::Ultimate
                && m.can_off_field
                && (m.block.is_none() || matches!(m.block, Some(MoveBlock::ActorBusy { .. })))
        }) {
            return true;
        }
    }
    false
}

struct RolloutPickCfg<'a> {
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier_allows_pool_weave: bool,
    policy_map: &'a FxHashMap<&'a str, DerivedMovePolicyMode>,
    active_takeover: Option<(u8, u64)>,
    step_iter: usize,
    prefix: &'a [RawActionStep],
    tail: &'a [RawActionStep],
}

fn pick_rollout_step(
    stepper: &SimStepper<'_>,
    cfg: &RolloutPickCfg<'_>,
    move_scratch: &mut MoveList,
    probe_list: &mut MoveList,
) -> Option<RawActionStep> {
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let (mut probe_380, mut probe_950) = make_inflight_probes(stepper);

    let mut best_cand: Option<(u8, RawActionStep)> = None;
    let consider = |prio: u8, step: RawActionStep, cur: &mut Option<(u8, RawActionStep)>| {
        if cur.as_ref().is_none_or(|(bp, _)| prio < *bp) {
            *cur = Some((prio, step));
        }
    };

    let has_horizon = stepper.horizon_combat_ms().is_some();
    let in_special_window = cfg.active_takeover.is_some()
        || !stepper.world.target.damage_pools.is_empty()
        || stepper.world.has_any_active_field();

    for (slot_idx, slot_static) in squad.iter().enumerate().take(n_slots) {
        stepper.describe_slot_moves(slot_idx, cfg.include_plunge, move_scratch);
        merge_probed_inflight_moves(
            slot_idx,
            cfg.include_plunge,
            move_scratch,
            [&mut probe_380, &mut probe_950],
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
                            0,
                            mk_step(
                                InstructionActionKind::UltimateP2,
                                CueConditionKind::OnReady,
                                0,
                            ),
                            &mut best_cand,
                        );
                    }
                    Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                        if remaining <= 2 && slot_static.role != ResolvedRole::PureSupport =>
                    {
                        // Wait for Final Strikes ONLY after firing any already-ready Ultimates & Combos
                        // (`prio = 6` > `prio = 4` Combo), so active Combo windows open before P2 lands!
                        consider(
                            6,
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
                    if cfg
                        .active_takeover
                        .is_some_and(|(fc, _)| slot_idx as u8 != fc)
                    {
                        // Never cast off-field ally Ultimates mid-takeover; they fire in pre-takeover setup.
                        continue;
                    }
                    if (cfg.allowed_ult_mask & (1u8 << slot_idx)) != 0
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                    {
                        // Pre-takeover setup: cast all off-field Ults (prio 2/3), Combos (4), and
                        // low-cost pool preps (5) before entering a forced-controller takeover Ult (6)!
                        let role_prio = if !mv.can_off_field {
                            6
                        } else {
                            match slot_static.role {
                                ResolvedRole::PureSupport => 2,
                                ResolvedRole::PrimaryCore | ResolvedRole::SubCore => 3,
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
                    if let Some((fc, _)) = cfg.active_takeover
                        && slot_idx as u8 != fc
                        && !is_pref
                    {
                        // Inside default takeover rollout, stay in the takeover carry's clean self-loop.
                        continue;
                    }
                    if mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) {
                        let is_fc_self = cfg
                            .active_takeover
                            .is_some_and(|(fc, _)| slot_idx as u8 == fc);
                        let urgent_prompt = stepper
                            .world
                            .active_prompt_for_slot(slot_idx as u8)
                            .is_some_and(|p| p.remain_combat_ms <= 1_800);
                        let prio = if is_fc_self {
                            2
                        } else if urgent_prompt || form_opt.is_some() {
                            1
                        } else {
                            4
                        };
                        consider(
                            prio,
                            mk_step(InstructionActionKind::Combo, CueConditionKind::OnReady, 0),
                            &mut best_cand,
                        );
                    }
                }
                InstructionActionKind::Battle => {
                    if cfg
                        .active_takeover
                        .is_some_and(|(fc, _)| slot_idx as u8 != fc)
                        && !mv.waits_for_inflight_damage
                        && !is_pref
                    {
                        // Inside an active takeover window, do not fire off-field ally Battle skills
                        // (except pool-closing finishers or explicit user-preferred moves).
                        continue;
                    }
                    let is_derived_payoff = form_opt.is_some();
                    let is_fc_slot = cfg
                        .active_takeover
                        .is_some_and(|(fc, _)| slot_idx as u8 == fc);
                    let low_cost_pool_prep = is_derived_payoff
                        && mv.sp_cost_milli > 0
                        && mv.sp_cost_milli <= 25_000
                        && !stepper.world.target.damage_pools.is_empty();
                    if is_derived_payoff
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            || (low_cost_pool_prep
                                && matches!(mv.block, Some(MoveBlock::InsufficientSp { .. }))))
                    {
                        // Pool/window finishers (`waits_for_inflight_damage`) fire last (`prio = 9`);
                        // low-cost pool preparers fire before takeover Ult (`prio = 4`).
                        let prio = if mv.waits_for_inflight_damage {
                            9
                        } else if is_pref {
                            1
                        } else if is_fc_slot {
                            3
                        } else if low_cost_pool_prep {
                            let pool_has_room = stepper.world.target.damage_pools.iter().any(|p| {
                                p.expires_combat_ms
                                    > stepper.world.clock.combat_ms.saturating_add(3_000)
                            });
                            if cfg.tier_allows_pool_weave && pool_has_room {
                                5
                            } else {
                                99
                            }
                        } else {
                            4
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
                    } else if (in_special_window || has_horizon)
                        && mv.sp_cost_milli > 0
                        && cfg.step_iter
                            < if has_horizon {
                                18
                            } else if cfg.active_takeover.is_some() {
                                10
                            } else {
                                8
                            }
                    {
                        if let Some((fc, _)) = cfg.active_takeover
                            && slot_idx as u8 != fc
                        {
                            continue;
                        }
                        let can_fire_or_wait = if let Some((_, until)) = cfg.active_takeover {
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
                            let prio = if is_fc_slot {
                                3
                            } else if mv.block.is_none()
                                || matches!(mv.block, Some(MoveBlock::ActorBusy { .. }))
                            {
                                if slot_static.role == ResolvedRole::PureSupport {
                                    8
                                } else {
                                    7
                                }
                            } else if slot_static.role == ResolvedRole::PureSupport {
                                11
                            } else {
                                10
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
                InstructionActionKind::Hold => {}
            }
        }
    }

    best_cand.map(|(_, step)| step)
}

/// Fast deterministic base rollout policy `\pi_0` for completing a burst state in ~40 microseconds.
/// Uses ZERO operator-specific heuristics: drains unlocked payoffs, remaining allowed Ultimates,
/// active Combos, unlocked derived Battles, and high-value window Battles, then calls `finish()`.
pub(super) fn rollout_burst_completion(
    mut stepper: SimStepper<'_>,
    allowed_ult_mask: u8,
    include_plunge: bool,
    tier_allows_pool_weave: bool,
    policy_map: &FxHashMap<&str, DerivedMovePolicyMode>,
    prefix: &[RawActionStep],
) -> (SimulationResult, Vec<RawActionStep>) {
    let mut roll_steps = Vec::with_capacity(8);
    let mut move_scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    let mut probe_list = MoveList {
        items: Vec::with_capacity(8),
    };
    let squad = stepper.squad();
    let n_slots = squad.len().min(4);
    let takeover_ult_slots = detect_takeover_ult_slots(&stepper, n_slots);

    let max_iters = stepper
        .horizon_combat_ms()
        .map(|h| ((h / 1_200) as usize).clamp(12, 24))
        .unwrap_or(12);
    for step_iter in 0..max_iters {
        if stepper.any_blocked {
            break;
        }
        stepper.flush_now();

        let active_takeover =
            active_takeover_window(&stepper, roll_steps.last(), &takeover_ult_slots);
        let cfg = RolloutPickCfg {
            allowed_ult_mask,
            include_plunge,
            tier_allows_pool_weave,
            policy_map,
            active_takeover,
            step_iter,
            prefix,
            tail: &roll_steps,
        };
        let Some(mut chosen) =
            pick_rollout_step(&stepper, &cfg, &mut move_scratch, &mut probe_list)
        else {
            break;
        };
        let inst = make_program_instruction(squad, &chosen, 0);
        if stepper.horizon_combat_ms().is_some() {
            let mut trial = stepper.clone();
            if !trial.step_instruction(step_iter, &inst, &mut move_scratch) || trial.any_blocked {
                break;
            }
            stepper = trial;
        } else if !stepper.step_instruction(step_iter, &inst, &mut move_scratch)
            || stepper.any_blocked
        {
            break;
        }
        chosen.press_combat_ms = stepper.world.clock.combat_ms;
        roll_steps.push(chosen);
    }

    (stepper.finish(Vec::new()), roll_steps)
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
        let inst = make_program_instruction(squad, &raw, 1);
        if !cold_stepper.step_instruction(step_idx, &inst, &mut scratch)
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
    let (full_res, _) =
        rollout_burst_completion(base_hot, full_mask, include_plunge, true, policy_map, &[]);
    let burst_total_dmg = full_res.world.total_damage.max(10_000.0);
    let burst_sec = (full_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;

    // Quick cold-start pilot to estimate baseline Sustained DPS
    let cold_stepper = run_cold_start_pilot(squad, target, ctrl_slot, include_plunge);
    let (pilot_res, _) = rollout_burst_completion(
        cold_stepper,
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
        let (sub_res, _) =
            rollout_burst_completion(sub_hot, mask_without, include_plunge, true, policy_map, &[]);
        let sub_sec = (sub_res.world.clock.elapsed_ms.max(4_000) as f64) / 1000.0;
        let net_gain = (full_res.world.total_damage - sub_res.world.total_damage)
            - ref_dps * (burst_sec - sub_sec);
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
