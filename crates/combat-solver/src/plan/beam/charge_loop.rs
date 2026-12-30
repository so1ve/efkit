use crate::operators::ActionButton;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::api::{
    BuffTarget, CueConditionKind, Elem, InstructionActionKind, ResolvedRole, ScenarioMode,
    SectionKind, TierKey,
};
use crate::build::domain::UltimateChargeProfile;
use crate::engine::scheduler::SimStepper;
use crate::operators::{
    BlockDisposition, BuffStat, MoveBlock, MoveFlags, SimMoveList, StateTags, UnlockEvent,
};

use super::burst::{BurstScratch, run_rollout_burst_beam_with_scratch};
use super::rollout::{RolloutScratch, rollout_burst_completion};
use super::state::{
    ActionSpace, BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, BeamCtx, BeamProbeScratch, ChargeBeamNode,
    CompletedTrajectory, MAX_INFLIGHT_PROBE_MS, RawActionStep, RolloutCtx, SlotChargeEnvelope,
    SquadPotentialCalibration, StepperSlot, SynthesizedProgram, any_primary_core_ready,
    apply_executed_derived_policy, available_link_window, cast_edge, charge_borrow_cost_damage,
    charge_policies_allow, charge_policies_allow_prefix, compute_charge_profile_bucket,
    controller_final_strike_unlocks_combo, copy_stepper, count_active_opening_setups_without_pool,
    current_open_interval_req_eff, current_virtual_req_effs, enumerate_legal_edges,
    finalize_synthesized_programs, find_immediate_precise_followup, impact_states,
    preferred_controller_switch_targets, preferred_steps_bonus, primary_core_max_progress,
    primary_ready_after_inflight_cues, prune_pareto_trajectories, slot_charge_checkpoint_fulfilled,
    slot_has_active_non_pool_chain_continuation, slot_ult_cast_counts, spent_derived_forms_mask,
    squad_combo_setup_mask, squad_participation_counts, step_wasted_link_penalty,
};

pub(super) struct SettledChargeEval {
    pub score: f64,
    pub progress_bucket: u8,
    pub low_charge_viable: bool,
    pub dedup_key: u64,
    pub settled_space: ActionSpace,
    pub settled_links: u8,
    pub settled_dmg: Option<f64>,
}

/// Advances a preview stepper across pending active cues (including chained delayed
/// detonations / multi-stage hits) bounded cleanly by `max_preview_ms`, then ensures
/// at least `min_preview_ms` elapsed for non-HotBurst comparison fairness.
pub(super) fn advance_preview_through_active_cues(
    preview: &mut SimStepper<'_>,
    min_preview_ms: u64,
    max_preview_ms: u64,
) {
    let start_cb = preview.world.clock.combat_ms;
    let max_end = start_cb.saturating_add(max_preview_ms);
    for _ in 0..4 {
        if !preview.has_pending_active_cues() {
            break;
        }
        let rem = max_end.saturating_sub(preview.world.clock.combat_ms);
        if rem == 0 {
            break;
        }
        let Some(&last_off) = preview.pending_active_cue_offsets_ms(rem).last() else {
            break;
        };
        preview.advance_by_combat_ms(last_off);
    }
    if preview.scenario() != ScenarioMode::HotBurst {
        let target_end = start_cb.saturating_add(min_preview_ms).min(max_end);
        let now = preview.world.clock.combat_ms;
        if now < target_end {
            preview.advance_by_combat_ms(target_end - now);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn evaluate_settled_charge_node<'a>(
    stepper: &SimStepper<'a>,
    scratch: &mut StepperSlot<'a>,
    move_scratch: &mut SimMoveList,
    min_preview_ms: u64,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
    ult_profiles: &[UltimateChargeProfile; 4],
    combo_setup_mask: u8,
) -> SettledChargeEval {
    // Always compute the dedup key on the ACTUAL retained pre-preview state so two
    // distinct pre-preview states with different insert windows never overwrite each other.
    let retained_space = ActionSpace::at(stepper, move_scratch);
    let dedup_key = charge_state_dedup_key(stepper, &retained_space);

    if stepper.has_pending_active_cues() {
        let preview = copy_stepper(scratch, stepper);
        advance_preview_through_active_cues(preview, min_preview_ms, MAX_INFLIGHT_PROBE_MS);
        let preview_space = ActionSpace::at(preview, move_scratch);
        let settled_space = retained_space.union_with(preview_space);
        let (score, progress_bucket, low_charge_viable) =
            evaluate_charge_node(preview, envelopes, calib, ult_profiles, combo_setup_mask);
        SettledChargeEval {
            score,
            progress_bucket,
            low_charge_viable,
            dedup_key,
            settled_space,
            settled_links: preview.world.link_stacks,
            settled_dmg: (!preview.has_pending_active_cues()).then_some(preview.world.total_damage),
        }
    } else {
        let (score, progress_bucket, low_charge_viable) =
            evaluate_charge_node(stepper, envelopes, calib, ult_profiles, combo_setup_mask);
        SettledChargeEval {
            score,
            progress_bucket,
            low_charge_viable,
            dedup_key,
            settled_space: retained_space,
            settled_links: stepper.world.link_stacks,
            settled_dmg: Some(stepper.world.total_damage),
        }
    }
}

fn charge_state_dedup_key(stepper: &SimStepper<'_>, retained_space: &ActionSpace) -> u64 {
    use std::hash::{Hash, Hasher};
    let squad = stepper.squad();
    let now_ms = stepper.world.clock.combat_ms;
    let mut h = rustc_hash::FxHasher::default();
    (now_ms / 250).hash(&mut h);
    stepper.world.current_controller_slot().hash(&mut h);
    (stepper.world.sp_milli / 10_000).hash(&mut h);
    stepper.world.link_stacks.hash(&mut h);
    (stepper.world.refunded_sp_milli / 1_000).hash(&mut h);
    retained_space.hash(&mut h);
    stepper
        .pending_active_cue_offsets_ms(MAX_INFLIGHT_PROBE_MS)
        .hash(&mut h);
    let t = &stepper.world.target;
    (
        t.primary.inflict_elem,
        t.primary.inflict_stacks,
        t.break_stacks,
        t.primary.is_burning(now_ms),
        if t.primary.is_conduct(now_ms) {
            t.primary.conduct_level
        } else {
            0
        },
        t.primary.is_corrupt(now_ms),
        t.primary.is_frozen(now_ms),
        t.fracture_until_ms > now_ms,
        t.stagger_until_ms > now_ms,
    )
        .hash(&mut h);
    for f in &stepper.world.active_fields {
        if f.expires_combat_ms > now_ms {
            (f.owner_slot, f.key, (f.expires_combat_ms - now_ms) / 1_000).hash(&mut h);
        }
    }
    for a in &t.attachments {
        if a.expires_combat_ms > now_ms {
            (a.owner_slot, a.key, (a.expires_combat_ms - now_ms) / 1_000).hash(&mut h);
        }
    }
    for p in &t.damage_pools {
        if p.expires_combat_ms > now_ms {
            (
                p.owner_slot,
                p.key,
                (p.expires_combat_ms - now_ms) / 1_000,
                (p.accumulated / 5_000.0) as i64,
            )
                .hash(&mut h);
        }
    }
    for b in &stepper.world.buffs {
        if b.expires_combat_ms > now_ms {
            (
                b.owner_slot,
                b.key,
                b.stacks,
                b.value.to_bits(),
                (b.expires_combat_ms - now_ms) / 1_000,
            )
                .hash(&mut h);
        }
    }
    for (i, sw) in stepper.world.active_slots().iter().enumerate() {
        (
            sw.stats.battle_casts,
            sw.stats.combo_casts,
            sw.stats.ult_casts,
            sw.spend_acc.total_base_milli() / 2_500,
            sw.spend_acc.flat_milli / 2_500,
            stepper.world.combo_cd_remain_ms(i) / 1_000,
            sw.ult_cd_until_ms.saturating_sub(now_ms) / 1_000,
            sw.energy_lock_until_ms > now_ms,
            stepper
                .world
                .active_prompt_for_slot(i as u8)
                .map(|p| (p.consumed_stacks, p.remain_combat_ms / 500)),
        )
            .hash(&mut h);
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

pub(super) fn evaluate_charge_node(
    stepper: &SimStepper<'_>,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
    ult_profiles: &[UltimateChargeProfile; 4],
    combo_setup_mask: u8,
) -> (f64, u8, bool) {
    let squad = stepper.squad();
    let scenario = stepper.scenario();
    let n = squad.len().min(4);
    let now = stepper.world.clock.combat_ms;

    let pool_pending: f64 = stepper
        .world
        .target
        .damage_pools
        .iter()
        .filter(|p| p.expires_combat_ms > now)
        .map(|p| {
            let rem_sec = ((p.expires_combat_ms - now) as f64 / 1000.0).min(7.0);
            p.accumulated + p.rate * calib.ref_dps * rem_sec * 0.75
        })
        .sum();
    let realized_dmg = stepper.world.total_damage + pool_pending;

    // Ultimate energy progress valued by measured leave-one-out burst payoff across ALL squad slots
    let mut energy_val = 0.0;
    let mut weighted_prog_num = 0.0;
    let mut weighted_prog_den = 0.0;
    let mut all_core_within_3pc = true;
    let mut armed_fs_bonus = 0.0;
    let min_slot_weight = (calib.burst_total_dmg * 0.14).max(1.0);
    let mut mlist = SimMoveList::default();
    let p_prog = primary_core_max_progress(stepper, squad, envelopes);
    let est_burst_end_ms = match scenario {
        ScenarioMode::Timed => stepper.horizon_combat_ms().unwrap_or(now + 15_000),
        ScenarioMode::Sustained | ScenarioMode::HotBurst => {
            let est_rem_charge_ms = if now > 0 && p_prog > 0.15 {
                (((now as f64) * (1.0 - p_prog) / p_prog).round() as u64).min(45_000)
            } else {
                25_000
            };
            now.saturating_add(est_rem_charge_ms).saturating_add(8_000)
        }
    };

    for i in 0..n {
        let sw = &stepper.world.active_slots()[i];
        let slot_w = calib.slot_ult_value[i].max(min_slot_weight);
        weighted_prog_den += slot_w;
        let mut slot_prog_3pc = 1.0;
        let slot_cost = sw.ult_cost_milli.max(1) as f64;
        let check_armed_combo = stepper.world.combo_cd_remain_ms(i) <= 2_500
            && stepper.world.active_prompt_for_slot(i as u8).is_none();
        if check_armed_combo {
            stepper.describe_slot_moves(i, false, &mut mlist);
        }
        if sw.stats.ult_casts > 0 {
            let can_second_ult = ult_profiles[i].self_energy_lock_ms == 0
                && sw.ult_cd_until_ms.saturating_add(1_000) <= est_burst_end_ms;
            let next_prog = if can_second_ult && sw.ult_cost_milli > 0 {
                let eff = envelopes[i].max_3pc_eff;
                let e = (i64::from(sw.spend_acc.start_milli) + i64::from(sw.spend_acc.flat_milli))
                    as f64
                    + (sw.spend_acc.total_base_milli() as f64) * eff;
                (e / slot_cost).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let reserved_mult = if scenario == ScenarioMode::Timed {
                0.85 + 0.45 * next_prog
            } else {
                next_prog
            };
            energy_val += calib.slot_ult_value[i] * reserved_mult;
            weighted_prog_num += slot_w * 1.0;
            if stepper.world.slot_peak_required_eff(i) > envelopes[i].max_3pc_eff + 0.005 {
                all_core_within_3pc = false;
            }
        } else {
            let e_3pc = (i64::from(sw.spend_acc.start_milli) + i64::from(sw.spend_acc.flat_milli))
                as f64
                + (sw.spend_acc.total_base_milli() as f64) * envelopes[i].max_3pc_eff;
            let prog_3pc = (e_3pc / slot_cost).clamp(0.0, 1.0);
            slot_prog_3pc = prog_3pc;
            energy_val += calib.slot_ult_value[i] * prog_3pc;
            weighted_prog_num += slot_w * prog_3pc;

            if calib.slot_ult_value[i] > calib.burst_total_dmg * 0.08 && prog_3pc < 0.995 {
                all_core_within_3pc = false;
            }
        }

        // Credit combos already armed to fire via final strikes OR via non-final-strike
        // setup triggers (zones, devices, control, infliction, detonation) so 0-immediate-damage
        // setup moves are not evicted before their payoff lands.
        if check_armed_combo
            && let Some(combo_mv) = mlist.iter().find(|mv| mv.button == ActionButton::Combo)
        {
            if let Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes,
                ..
            }) = combo_mv.block
                && unlock_by_final_strikes > 0
            {
                let fs = unlock_by_final_strikes as f64;
                armed_fs_bonus += (calib.ref_dps * 0.22) / fs;
                if sw.stats.ult_casts == 0 && slot_prog_3pc < 0.995 {
                    let pending_combo_e = 10_000.0 * envelopes[i].max_3pc_eff;
                    let delta_prog = (pending_combo_e / slot_cost).min(1.0 - slot_prog_3pc);
                    energy_val += calib.slot_ult_value[i] * delta_prog * 0.65;
                }
            } else if controller_final_strike_unlocks_combo(stepper, i, combo_mv.block) {
                armed_fs_bonus += calib.ref_dps * 0.22;
                if sw.stats.ult_casts == 0 && slot_prog_3pc < 0.995 {
                    let pending_combo_e = 10_000.0 * envelopes[i].max_3pc_eff;
                    let delta_prog = (pending_combo_e / slot_cost).min(1.0 - slot_prog_3pc);
                    energy_val += calib.slot_ult_value[i] * delta_prog * 0.60;
                }
            } else if (combo_setup_mask & (1u8 << i)) != 0
                && !matches!(
                    combo_mv.block,
                    Some(
                        MoveBlock::NeedsPriorState { .. }
                            | MoveBlock::NeedsField { .. }
                            | MoveBlock::NeedsDamagePool
                            | MoveBlock::AlreadyInStance { .. }
                            | MoveBlock::SkillCooldown { .. }
                            | MoveBlock::StanceSwitchCooldown { .. }
                            | MoveBlock::DummyUnsupportedTrigger { .. }
                    )
                )
            {
                // A setup-gated combo has cleared its prerequisite (e.g. deployed device/zone
                // now awaiting control/infliction/detonation trigger).
                armed_fs_bonus += calib.ref_dps * 0.30;
                if sw.stats.ult_casts == 0 && slot_prog_3pc < 0.995 {
                    let pending_combo_e = 10_000.0 * envelopes[i].max_3pc_eff;
                    let delta_prog = (pending_combo_e / slot_cost).min(1.0 - slot_prog_3pc);
                    energy_val += calib.slot_ult_value[i] * delta_prog * 0.55;
                }
            }
        }
    }

    // Banked SP + Link + currently open Combo prompts + active reaction stacks + live zones/traps
    let sp_bank_val =
        ((stepper.world.sp_milli - 50_000).max(0) as f64) * calib.sp_unit_value_per_milli;
    let has_core = squad.iter().any(|s| s.role != ResolvedRole::PureSupport);
    let link_bank_val = if has_core && stepper.world.link_stacks > 0 {
        f64::from(1 + stepper.world.link_stacks) * (calib.ref_dps * 0.45)
    } else {
        0.0
    };
    let open_prompts = stepper.world.active_prompt_count() as f64;
    let active_anom = stepper.world.target.primary.active_anomaly_count(now);
    let live_fields = stepper
        .world
        .active_fields
        .iter()
        .filter(|f| f.expires_combat_ms > now + 1_000)
        .count()
        .min(3) as f64;
    let live_attachments = stepper
        .world
        .target
        .attachments
        .iter()
        .filter(|a| a.expires_combat_ms > now + 500)
        .count()
        .min(3) as f64;
    let stack_bonus = ((stepper.world.target.primary.inflict_stacks
        + stepper.world.target.break_stacks) as f64)
        * (calib.ref_dps * 0.14)
        + (active_anom as f64) * (calib.ref_dps * 0.28)
        + open_prompts * (calib.ref_dps * 0.35)
        + (live_fields + live_attachments) * (calib.ref_dps * 0.30)
        + link_bank_val;

    // Bonus for having an open DamageRecordingPool and unlocked derived continuations
    // across ALL roles (including PureSupport derived continuations).
    let mut active_pool_bonus = 0.0;
    let mut has_accumulated_pool = false;
    for p in &stepper.world.target.damage_pools {
        if p.expires_combat_ms > now + 2_000 {
            active_pool_bonus += calib.ref_dps * 2.2;
        }
        if p.expires_combat_ms > now && p.accumulated > 0.0 {
            has_accumulated_pool = true;
        }
    }
    for (i, slot) in squad.iter().enumerate().take(n) {
        stepper.describe_slot_moves(i, false, &mut mlist);
        let has_ready_continuation = mlist.iter().any(|m| {
            let settles_pool = m.flags.contains(MoveFlags::SETTLES_DAMAGE_POOL);
            (!settles_pool || has_accumulated_pool)
                && stepper
                    .form_policy(i, m.form)
                    .is_some_and(|p| !p.starts_chain)
                && !m.block.is_some_and(MoveBlock::is_prerequisite)
                && !matches!(m.disposition(), BlockDisposition::External)
        });
        if has_ready_continuation {
            let mult = if slot.role == ResolvedRole::PureSupport {
                0.55
            } else {
                0.85
            };
            active_pool_bonus += calib.ref_dps * mult;
        }
    }

    let active_stance_bonus =
        (count_active_opening_setups_without_pool(stepper, squad) as f64) * (calib.ref_dps * 1.8);

    let team_prog = (weighted_prog_num / weighted_prog_den.max(1.0)).clamp(0.0, 1.0);

    // Value active team buffs, core-slot buffs, and enemy debuffs (Vuln / IgnoreRes / BurstTaken)
    // scaled by remaining duration and burst readiness so 0-damage setup moves aren't evicted.
    let mut primary_elem_mask = 0u8;
    let mut subcore_elem_mask = 0u8;
    let elem_bit = |e: Elem| 1u8 << (e as u8).min(7);
    for s in squad.iter().take(n) {
        match s.role {
            ResolvedRole::PrimaryCore => primary_elem_mask |= elem_bit(s.panel.report.element),
            ResolvedRole::SubCore => subcore_elem_mask |= elem_bit(s.panel.report.element),
            ResolvedRole::PureSupport => {}
        }
    }
    if primary_elem_mask == 0 {
        if let Some(s0) = squad.first() {
            primary_elem_mask |= elem_bit(s0.panel.report.element);
        } else {
            primary_elem_mask |= elem_bit(Elem::Physical);
        }
    }
    let mut active_buff_weight = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms <= now + 1_000 {
            continue;
        }
        let matches_primary = squad.iter().take(n).any(|s| {
            (primary_elem_mask & elem_bit(s.panel.report.element)) != 0
                && b.elem_filter.matches(s.panel.report.element)
        });
        let matches_subcore = !matches_primary
            && squad.iter().take(n).any(|s| {
                (subcore_elem_mask & elem_bit(s.panel.report.element)) != 0
                    && b.elem_filter.matches(s.panel.report.element)
            });
        let elem_scale = if matches_primary {
            1.0
        } else if matches_subcore {
            0.55
        } else {
            continue;
        };
        let kind_scale = match (b.target, b.stat) {
            (BuffTarget::Enemy, BuffStat::IgnoreRes) => 1.1,
            (BuffTarget::Enemy, BuffStat::Vuln) => 1.0,
            (BuffTarget::Enemy, BuffStat::BurstTaken) => 0.9,
            (BuffTarget::AllAllies | BuffTarget::OtherAllies, BuffStat::Amp) => 1.0,
            (
                BuffTarget::AllAllies | BuffTarget::OtherAllies,
                BuffStat::AtkPct | BuffStat::DmgBonus(_),
            ) => 0.65,
            (
                BuffTarget::AllAllies | BuffTarget::OtherAllies,
                BuffStat::CritRate
                | BuffStat::CritDmg
                | BuffStat::AllAttrPct
                | BuffStat::ArtsIntensity
                | BuffStat::CrushScale,
            ) => 0.50,
            (BuffTarget::Slot(target_slot), stat)
                if squad
                    .get(usize::from(target_slot))
                    .is_some_and(|s| s.role != ResolvedRole::PureSupport) =>
            {
                let role_w = if squad[usize::from(target_slot)].role == ResolvedRole::PrimaryCore {
                    0.90
                } else {
                    0.50
                };
                match stat {
                    BuffStat::Amp => role_w,
                    BuffStat::AtkPct
                    | BuffStat::DmgBonus(_)
                    | BuffStat::CritRate
                    | BuffStat::CritDmg => role_w * 0.65,
                    _ => 0.0,
                }
            }
            _ => 0.0,
        };
        if kind_scale <= 0.0 {
            continue;
        }
        let coverage = ((b.expires_combat_ms - now) as f64 / 12_000.0).clamp(0.0, 1.0);
        let eff_val = (b.value.abs() * (b.stacks.max(1) as f64)).min(0.85);
        active_buff_weight += eff_val * kind_scale * elem_scale * coverage;
    }
    let active_buff_bonus =
        active_buff_weight.min(0.90) * calib.burst_total_dmg * 0.30 * (0.35 + 0.65 * team_prog);

    let reqs = current_virtual_req_effs(stepper);
    let borrow_pen = charge_borrow_cost_damage(
        squad,
        envelopes,
        &reqs,
        calib.burst_total_dmg + realized_dmg,
    );

    let elapsed_sec = (stepper.world.clock.elapsed_ms as f64) / 1000.0;
    let score = realized_dmg
        + energy_val
        + sp_bank_val
        + stack_bonus
        + armed_fs_bonus
        + active_buff_bonus
        + active_pool_bonus
        + active_stance_bonus
        - borrow_pen
        - calib.ref_dps * elapsed_sec;

    let prog_bucket = ((team_prog * 7.0).floor() as u8).min(7);
    (score, prog_bucket, all_core_within_3pc)
}

pub(super) fn select_stratified_charge_beam<'a>(
    mut layer: Vec<ChargeBeamNode<'a>>,
    total_cap: usize,
    n_slots: usize,
) -> Vec<ChargeBeamNode<'a>> {
    if layer.len() <= total_cap {
        layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));
        return layer;
    }
    layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));

    let mut chosen_indices: Vec<usize> = Vec::with_capacity(total_cap);
    let mut used = vec![false; layer.len()];

    // 0. Always protect the top-scoring node.
    if total_cap > 0 {
        used[0] = true;
        chosen_indices.push(0);
    }

    // 1. Protect branches with distinct newly unlocked actions / ready states / armed combos
    //    (including delayed-cue setup unlocks) before greedy truncation can evict them.
    let unlock_cap = (total_cap / 4).clamp(1, 4);
    let mut signatures = FxHashSet::default();
    for (idx, nd) in layer.iter().enumerate() {
        if chosen_indices.len() >= total_cap || signatures.len() >= unlock_cap {
            break;
        }
        if !used[idx] && nd.delta.has_unlock() && signatures.insert(nd.delta) {
            chosen_indices.push(idx);
            used[idx] = true;
        }
    }

    // 2. Reserve slots for higher squad participation starting early (not gated on 7/8!)
    //    when the greedy leader leaves slots idle, so deferred setup chains survive early depths.
    let top_pop = layer[0].participation_score;
    let max_pop = layer
        .iter()
        .map(|nd| nd.participation_score)
        .max()
        .unwrap_or(0);
    if n_slots > 1 && max_pop > top_pop && chosen_indices.len() < total_cap {
        let div_cap = (total_cap / 5)
            .clamp(1, 3)
            .min(total_cap - chosen_indices.len());
        let mut div_cnt = 0usize;
        let mut seen_pair = FxHashSet::default();
        for target_pop in (top_pop + 1..=max_pop).rev() {
            for (idx, nd) in layer.iter().enumerate() {
                if div_cnt >= div_cap {
                    break;
                }
                if !used[idx]
                    && nd.participation_score == target_pop
                    && seen_pair.insert((target_pop, nd.progress_bucket))
                {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                }
            }
            if div_cnt >= div_cap {
                break;
            }
        }
        if div_cnt < div_cap {
            for (idx, nd) in layer.iter().enumerate() {
                if div_cnt >= div_cap {
                    break;
                }
                if !used[idx] && nd.participation_score == max_pop {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                }
            }
        }
    }

    // 3. Reserve slots per (progress_bucket, low_charge_viable) iterating HIGH-to-LOW
    //    so early low-progress buckets never starve high-progress or low-charge branches.
    let per_stratum = (total_cap / 12).max(1);
    'strata: for lc in [true, false] {
        for pb in (0..=7u8).rev() {
            let mut count = 0usize;
            for (idx, nd) in layer.iter().enumerate() {
                if chosen_indices.len() >= total_cap {
                    break 'strata;
                }
                if !used[idx] && nd.progress_bucket == pb && nd.low_charge_viable == lc {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    count += 1;
                    if count >= per_stratum {
                        break;
                    }
                }
            }
        }
    }

    // 4. Fill remaining capacity in potential_score order.
    for (idx, slot_used) in used.iter_mut().enumerate() {
        if chosen_indices.len() >= total_cap {
            break;
        }
        if !*slot_used {
            *slot_used = true;
            chosen_indices.push(idx);
        }
    }

    let mut ranked: Vec<_> = chosen_indices.into_iter().enumerate().collect();
    ranked.sort_unstable_by_key(|&(_, index)| index);
    let mut nodes = layer.into_iter();
    let mut cursor = 0;
    let mut selected = Vec::with_capacity(ranked.len());
    for (rank, index) in ranked {
        selected.push((rank, nodes.nth(index - cursor).unwrap()));
        cursor = index + 1;
    }
    selected.sort_unstable_by_key(|&(rank, _)| rank);
    selected.into_iter().map(|(_, node)| node).collect()
}

#[derive(Default)]
struct ChargeScratch<'a> {
    probe: BeamProbeScratch<'a>,
    avail_link: (u8, u64),
    steps: Vec<RawActionStep>,
    candidates: Vec<RawActionStep>,
    seen: FxHashMap<u64, usize>,
}

impl ChargeScratch<'_> {
    fn new() -> Self {
        Self::default()
    }
}

fn has_early_ally_ultimate(stepper: &SimStepper<'_>) -> bool {
    stepper
        .world
        .active_slots()
        .iter()
        .zip(stepper.squad())
        .any(|(sw, slot)| sw.stats.ult_casts > 0 && slot.role != ResolvedRole::PrimaryCore)
}

type CheckpointKey = (u16, u16, bool, ActionSpace, u16);

fn maybe_record_checkpoint<'a>(
    ctx: &BeamCtx<'a>,
    cur_st: &SimStepper<'a>,
    node: &ChargeBeamNode<'a>,
    burst_checkpoints: &mut FxHashMap<CheckpointKey, ChargeBeamNode<'a>>,
    earliest_any_cp_ms: &mut Option<u64>,
    earliest_full_cp_ms: &mut Option<u64>,
) {
    if !ctx.policy_map.is_empty()
        && !charge_policies_allow(&node.steps, &ctx.opening_priorities, ctx.scenario)
    {
        return;
    }
    let now_cb = cur_st.world.clock.combat_ms;
    let settled_ready = primary_ready_after_inflight_cues(cur_st, ctx.squad, ctx.envelopes);
    let primaries_ready =
        any_primary_core_ready(cur_st, ctx.squad, ctx.envelopes) || settled_ready.is_some();
    let near_timed_end = ctx
        .horizon_ms
        .is_some_and(|h| now_cb + 11_000 >= h && now_cb >= h / 3);
    if !primaries_ready && !near_timed_end {
        return;
    }

    // Score checkpoint readiness on the in-flight-settled energy when pending cues finish
    // charging, while retaining the unadvanced `node` so replay remains 100% faithful.
    let eval_st = settled_ready.as_ref().unwrap_or(cur_st);
    let mut open_reqs = [1.0; 4];
    let mut fulfilled_cnt = 0u16;
    for (i, slot_req) in open_reqs.iter_mut().enumerate().take(ctx.n_slots) {
        let r = current_open_interval_req_eff(eval_st, i);
        if slot_charge_checkpoint_fulfilled(
            eval_st,
            i,
            ctx.envelopes[i].max_eff,
            &ctx.ult_profiles[i],
        ) {
            fulfilled_cnt += 1;
        }
        let eff_req = if eval_st.world.active_slots()[i].stats.ult_casts > 0
            && r > ctx.envelopes[i].max_eff
        {
            eval_st.world.slot_peak_required_eff(i)
        } else {
            r
        };
        *slot_req = eff_req.min(ctx.envelopes[i].max_eff + 0.5);
    }

    let cp_cb = eval_st.world.clock.combat_ms;
    *earliest_any_cp_ms = Some(earliest_any_cp_ms.map_or(cp_cb, |prev| prev.min(cp_cb)));
    if usize::from(fulfilled_cnt) == ctx.n_slots {
        *earliest_full_cp_ms = Some(earliest_full_cp_ms.map_or(cp_cb, |prev| prev.min(cp_cb)));
    }

    let early_ult = if ctx.scenario == ScenarioMode::Sustained {
        has_early_ally_ultimate(eval_st)
    } else {
        node.steps.iter().any(|s| s.is_base_ult())
    };
    let c_bucket = compute_charge_profile_bucket(&open_reqs, ctx.envelopes, ctx.n_slots)
        | (fulfilled_cnt << 12)
        | ((early_ult as u16) << 11);
    let t_band = (cp_cb / 4_500) as u16;
    let all_combo_active = node.combo_active_count as usize == ctx.n_slots;
    let cp_key = (
        t_band,
        c_bucket,
        all_combo_active,
        node.space,
        cur_st.world.combo_precedence.after_bits(),
    );
    let replace = burst_checkpoints
        .get(&cp_key)
        .is_none_or(|prev| node.potential_score > prev.potential_score);
    if replace {
        burst_checkpoints.insert(cp_key, node.clone());
    }
}

fn maybe_record_timed_terminal(
    ctx: &BeamCtx<'_>,
    cur_st: &SimStepper<'_>,
    node: &ChargeBeamNode<'_>,
    time_cap_ms: u64,
    timed_terminals: &mut Vec<CompletedTrajectory>,
) {
    if ctx.scenario != ScenarioMode::Timed || cur_st.world.clock.combat_ms + 4_000 < time_cap_ms {
        return;
    }
    if !ctx.policy_map.is_empty()
        && !charge_policies_allow(&node.steps, &ctx.opening_priorities, ctx.scenario)
    {
        return;
    }
    let term = cur_st.clone().finish(Vec::new());
    if term.any_blocked || term.world.combo_precedence.has_conflict() {
        return;
    }
    let reqs = current_virtual_req_effs(cur_st);
    let pen = charge_borrow_cost_damage(ctx.squad, ctx.envelopes, &reqs, term.world.total_damage);
    let pref_b = preferred_steps_bonus(&node.steps, ctx.calib.ref_dps) * 10.0;
    timed_terminals.push(CompletedTrajectory {
        peak_requirements: reqs,
        form_signature: spent_derived_forms_mask(&node.steps),
        eval_score: (term.world.total_damage + pref_b - pen).max(0.0),
        charge_profile_bucket: compute_charge_profile_bucket(&reqs, ctx.envelopes, ctx.n_slots),
        ult_cast_counts: slot_ult_cast_counts(&term.world),
        steps: node.steps.clone(),
    });
}

fn collect_charge_candidates<'a>(
    ctx: &BeamCtx<'_>,
    cur_st: &SimStepper<'a>,
    node: &ChargeBeamNode<'_>,
    scratch: &mut ChargeScratch<'a>,
) {
    let now_cb = cur_st.world.clock.combat_ms;
    let charging_primary = ctx.scenario == ScenarioMode::Sustained
        && !any_primary_core_ready(cur_st, ctx.squad, ctx.envelopes);
    let primary_prog = primary_core_max_progress(cur_st, ctx.squad, ctx.envelopes);
    let probes = impact_states(cur_st, &mut scratch.probe.impacts);
    scratch.avail_link = available_link_window(cur_st, probes);

    let cand_steps = &mut scratch.candidates;
    cand_steps.clear();
    let has_precise_followup = if let Some(precise_step) = find_immediate_precise_followup(
        cur_st,
        probes,
        node.steps.last(),
        SectionKind::ChargeLoop,
        &ctx.policy_map,
        &mut scratch.probe.moves,
        &mut scratch.probe.probe_list,
    ) {
        cand_steps.push(precise_step);
        true
    } else {
        false
    };

    let has_armed_non_fs_combo =
        (0..ctx.n_slots).any(|s| ((node.space.combo_stages >> (s * 2)) & 0b11) == 1);

    for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
            cur_st,
            slot_idx,
            &mut scratch.probe.probe_list,
            &ctx.policy_map,
        );
        enumerate_legal_edges(
            cur_st,
            slot_idx,
            ctx.include_plunge,
            probes,
            &mut scratch.probe.moves,
            &mut scratch.probe.probe_list,
        );

        for mv in scratch.probe.moves.iter() {
            // When a precise subwindow follow-up is open, still allow interleaving stop-clock /
            // ready Ultimates rather than hard-forbidding all other moves.
            if has_precise_followup && mv.button != ActionButton::Ultimate {
                continue;
            }
            let Some(edge) = cast_edge(
                cur_st,
                slot_idx,
                mv,
                SectionKind::ChargeLoop,
                &ctx.policy_map,
            ) else {
                if !has_precise_followup
                    && mv.button == ActionButton::Combo
                    && controller_final_strike_unlocks_combo(cur_st, slot_idx, mv.block)
                {
                    let mut pending = *mv;
                    pending.block = Some(MoveBlock::MissingComboPrompt {
                        trigger: slot_static.kit.combo_trigger(),
                        unlock_by_final_strikes: 1,
                    });
                    if let Some(step) = cast_edge(
                        cur_st,
                        slot_idx,
                        &pending,
                        SectionKind::ChargeLoop,
                        &ctx.policy_map,
                    ) {
                        cand_steps.push(step);
                    }
                }
                continue;
            };
            if cand_steps
                .first()
                .is_some_and(|first| first.same_move(&edge))
            {
                continue;
            }
            match mv.button {
                ActionButton::Combo => {
                    if has_active_chain_cont && mv.precise_subwindow_ms.is_none() {
                        continue;
                    }
                    if let BlockDisposition::Waitable(UnlockEvent::TimeMs(ms)) = mv.disposition()
                        && (ms > 3500
                            || cur_st
                                .world
                                .active_prompt_for_slot(slot_idx as u8)
                                .is_none())
                    {
                        continue;
                    }
                    cand_steps.push(edge);
                }
                ActionButton::Context => cand_steps.push(edge),
                ActionButton::Ultimate if mv.is_derived_ult() => {
                    if !charging_primary || slot_static.role != ResolvedRole::PureSupport {
                        cand_steps.push(edge);
                    }
                }
                ActionButton::Ultimate => {
                    if has_active_chain_cont {
                        continue;
                    }
                    let slot_req = current_open_interval_req_eff(cur_st, slot_idx);
                    let lock_free = !cur_st.world.control_tags().contains(StateTags::LOCK_SWITCH);
                    let is_takeover_primary = slot_static.role == ResolvedRole::PrimaryCore
                        && !mv.tags.contains(StateTags::ALLOW_OFF_FIELD)
                        && lock_free
                        && ctx
                            .squad
                            .iter()
                            .filter(|s| s.role == ResolvedRole::PrimaryCore)
                            .count()
                            > 1;
                    let ally_casts = cur_st.world.active_slots()[slot_idx].stats.ult_casts;
                    let ult_cd_ms = u64::from(mv.cd_ms);
                    let est_rem_ms = if now_cb > 0 && primary_prog > 0.12 {
                        ((now_cb as f64) * (1.0 - primary_prog) / primary_prog).round() as u64
                    } else {
                        0
                    };
                    // Allow mid-charge ally ults when static probe reports acceleration OR
                    // when runtime state permits lead-in / recharge / triggering an armed combo
                    // (isolated into the `early` sub-beam so saved-ult paths are never crowded out).
                    let min_lead_prog = if ctx.ult_profiles[slot_idx]
                        .dual_purpose_lead_in_window_ms()
                        .is_some()
                    {
                        BURST_LEAD_IN_MIN_PRIMARY_PROGRESS * 0.85
                    } else {
                        BURST_LEAD_IN_MIN_PRIMARY_PROGRESS
                    };
                    let lead_in_or_trigger_ok = ally_casts == 0
                        && (primary_prog >= min_lead_prog
                            || (est_rem_ms >= ult_cd_ms
                                && est_rem_ms >= now_cb.saturating_mul(85) / 100)
                            || has_armed_non_fs_combo);
                    let ally_ready = charging_primary
                        && slot_static.role != ResolvedRole::PrimaryCore
                        && lock_free
                        && (ctx.ult_profiles[slot_idx].can_accelerate_mid_charge()
                            || lead_in_or_trigger_ok);
                    if (ctx.scenario == ScenarioMode::Timed || is_takeover_primary || ally_ready)
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                        && slot_req <= ctx.envelopes[slot_idx].max_eff + 1e-4
                    {
                        cand_steps.push(edge);
                    }
                }
                ActionButton::Battle => {
                    if matches!(
                        mv.disposition(),
                        BlockDisposition::Waitable(UnlockEvent::InflightDrain)
                    ) && !cur_st.has_pending_active_cues()
                    {
                        continue;
                    }
                    cand_steps.push(edge);
                }
            }
        }
    }

    if !has_precise_followup {
        for target_ctrl in preferred_controller_switch_targets(cur_st, probes, &node.steps) {
            cand_steps.push(RawActionStep {
                slot_idx: target_ctrl,
                action: InstructionActionKind::SwitchController,
                form_id: None,
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                press_combat_ms: now_cb,
                section: SectionKind::ChargeLoop,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn expand_charge_layer<'a>(
    ctx: &BeamCtx<'a>,
    beam: &[ChargeBeamNode<'a>],
    time_cap_ms: u64,
    combo_setup_mask: u8,
    scratch: &mut ChargeScratch<'a>,
    burst_checkpoints: &mut FxHashMap<CheckpointKey, ChargeBeamNode<'a>>,
    earliest_any_cp_ms: &mut Option<u64>,
    earliest_full_cp_ms: &mut Option<u64>,
    timed_terminals: &mut Vec<CompletedTrajectory>,
) -> Vec<ChargeBeamNode<'a>> {
    let mut next_layer: Vec<ChargeBeamNode<'a>> = Vec::with_capacity(beam.len() * 6);
    scratch.seen.clear();
    let mut current = None;

    for node in beam {
        let cur_st = copy_stepper(&mut current, &node.stepper);
        cur_st.flush_now();
        if cur_st.world.clock.combat_ms >= time_cap_ms {
            continue;
        }

        maybe_record_checkpoint(
            ctx,
            cur_st,
            node,
            burst_checkpoints,
            earliest_any_cp_ms,
            earliest_full_cp_ms,
        );
        maybe_record_timed_terminal(ctx, cur_st, node, time_cap_ms, timed_terminals);

        // Stop expanding charging further once every slot with a meaningful ult is charged at 100% eff.
        if ctx.scenario == ScenarioMode::Sustained
            && (0..ctx.n_slots).all(|i| {
                let optional_support = ctx.squad[i].role == ResolvedRole::PureSupport
                    && ctx.calib.slot_ult_value[i] <= 1.0
                    && ctx.ult_profiles[i].short_burst_window_ms.is_none()
                    && !ctx.ult_profiles[i].plunge_field
                    && !ctx.ult_profiles[i].can_accelerate_mid_charge();
                optional_support || current_open_interval_req_eff(cur_st, i) <= 1.001
            })
        {
            continue;
        }

        collect_charge_candidates(ctx, cur_st, node, scratch);
        for mut raw_step in scratch.candidates.drain(..) {
            let child_st = copy_stepper(&mut scratch.probe.child, cur_st);
            let prog_idx = node.steps.len();
            if !child_st.step_request(prog_idx, &raw_step.request(), &mut scratch.probe.exec)
                || child_st.any_blocked
                || child_st.world.combo_precedence.has_conflict()
            {
                continue;
            }
            if !apply_executed_derived_policy(&mut raw_step, child_st, &ctx.policy_map) {
                continue;
            }
            if raw_step.is_base_ult() {
                let sidx = usize::from(raw_step.slot_idx);
                if child_st.world.slot_peak_required_eff(sidx) > ctx.envelopes[sidx].max_eff + 1e-4
                {
                    continue;
                }
            }
            let after_cb = child_st.world.clock.combat_ms;
            raw_step.press_combat_ms = after_cb;

            let child_steps = &mut scratch.steps;
            child_steps.clone_from(&node.steps);
            child_steps.push(raw_step);
            if !ctx.policy_map.is_empty()
                && !charge_policies_allow_prefix(child_steps, &ctx.opening_priorities, ctx.scenario)
            {
                continue;
            }

            let eval = evaluate_settled_charge_node(
                child_st,
                &mut scratch.probe.preview,
                &mut scratch.probe.moves,
                1_000,
                ctx.envelopes,
                &ctx.calib,
                &ctx.ult_profiles,
                combo_setup_mask,
            );
            let link_pen = node.link_waste_penalty
                + step_wasted_link_penalty(
                    cur_st,
                    scratch.avail_link,
                    eval.settled_links,
                    eval.settled_dmg,
                    after_cb,
                    child_steps.last().unwrap(),
                    ctx.calib.ref_dps,
                );
            let sc = eval.score + preferred_steps_bonus(child_steps, ctx.calib.ref_dps) - link_pen;
            let existing = scratch.seen.get(&eval.dedup_key).copied();
            if existing.is_some_and(|idx| {
                sc.partial_cmp(&next_layer[idx].potential_score)
                    != Some(std::cmp::Ordering::Greater)
            }) {
                continue;
            }
            let (ps, cc) = squad_participation_counts(child_st);
            let space = eval.settled_space;
            let cnode = ChargeBeamNode {
                stepper: child_st.clone(),
                steps: child_steps.clone(),
                potential_score: sc,
                link_waste_penalty: link_pen,
                progress_bucket: eval.progress_bucket,
                low_charge_viable: eval.low_charge_viable,
                participation_score: ps,
                combo_active_count: cc,
                space,
                delta: space.unlocked_since(node.space),
            };

            if let Some(eidx) = existing {
                next_layer[eidx] = cnode;
            } else {
                scratch.seen.insert(eval.dedup_key, next_layer.len());
                next_layer.push(cnode);
            }
        }
    }

    next_layer
}

fn rank_and_select_checkpoints<'a>(
    ctx: &BeamCtx<'a>,
    burst_checkpoints: FxHashMap<CheckpointKey, ChargeBeamNode<'a>>,
) -> Vec<ChargeBeamNode<'a>> {
    // Rank all candidate charging checkpoints by TRUE full-cycle simulated DPS via `\pi_0` rollout
    // (~25 checkpoints * 40us = ~1.0ms total!), so 1-round partial bursts NEVER evict 3-round full-team sync bursts!
    let mut scratch = RolloutScratch::default();
    let mut ranked_cps: Vec<(f64, f64, u8, u8, ChargeBeamNode<'a>)> = burst_checkpoints
        .into_values()
        .map(|cp| {
            let settled_ready =
                primary_ready_after_inflight_cues(&cp.stepper, ctx.squad, ctx.envelopes);
            let eval_st = settled_ready.as_ref().unwrap_or(&cp.stepper);
            let mut fulfilled_cnt = 0u8;
            let mut burst_ready_cnt = 0u8;
            for (i, env) in ctx.envelopes.iter().enumerate().take(ctx.n_slots) {
                if current_open_interval_req_eff(eval_st, i) <= env.max_eff + 1e-4 {
                    burst_ready_cnt += 1;
                    fulfilled_cnt += 1;
                } else if slot_charge_checkpoint_fulfilled(
                    eval_st,
                    i,
                    env.max_eff,
                    &ctx.ult_profiles[i],
                ) {
                    fulfilled_cnt += 1;
                }
            }
            let (roll, _) = rollout_burst_completion(
                &cp.stepper,
                &mut scratch,
                ctx.full_mask,
                ctx.include_plunge,
                ctx.tier,
                &ctx.policy_map,
                &ctx.ult_profiles,
                &cp.steps,
            );
            let mut req_effs = [1.0; 4];
            for (i, slot_req) in req_effs.iter_mut().enumerate().take(ctx.n_slots) {
                *slot_req = roll
                    .world
                    .slot_peak_required_eff(i)
                    .max(cp.stepper.world.slot_peak_required_eff(i));
            }
            let pen = charge_borrow_cost_damage(
                ctx.squad,
                ctx.envelopes,
                &req_effs,
                roll.world.total_damage,
            );
            let eff_dmg = (roll.world.total_damage - pen).max(0.0);
            let elapsed_sec = (roll.world.clock.elapsed_ms.max(1000) as f64) / 1000.0;
            let (roll_obj, raw_obj) = if ctx.scenario == ScenarioMode::Timed {
                (eff_dmg, roll.world.total_damage)
            } else {
                (eff_dmg / elapsed_sec, roll.world.total_damage / elapsed_sec)
            };
            (roll_obj, raw_obj, fulfilled_cnt, burst_ready_cnt, cp)
        })
        .collect();
    ranked_cps.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.3.cmp(&a.3)));

    let mut selected_cps = Vec::with_capacity(12);
    let mut signatures = FxHashSet::default();
    let mut picked = FxHashSet::default();
    let mut keep = |idx: usize| {
        if picked.len() < 12 && picked.insert(idx) {
            selected_cps.push(ranked_cps[idx].4.clone());
        }
    };
    for early in [false, true] {
        let full = ranked_cps
            .iter()
            .enumerate()
            .filter(|(_, (_, _, count, _, cp))| {
                *count as usize == ctx.n_slots && has_early_ally_ultimate(&cp.stepper) == early
            });
        if let Some((idx, _)) = full.clone().next() {
            keep(idx);
        }
        if let Some((idx, _)) = full.max_by(|a, b| a.1.1.total_cmp(&b.1.1)) {
            keep(idx);
        }
    }
    for (idx, (_, _, _, _, cp)) in ranked_cps.iter().enumerate() {
        let reqs = std::array::from_fn(|i| current_open_interval_req_eff(&cp.stepper, i));
        let band = compute_charge_profile_bucket(&reqs, ctx.envelopes, ctx.n_slots);
        if signatures.insert((band, cp.space)) {
            keep(idx);
        }
    }
    for idx in 0..ranked_cps.len().min(12) {
        keep(idx);
    }
    selected_cps
}

fn finish_checkpoints_with_burst_beam<'a>(
    ctx: &BeamCtx<'a>,
    selected_cps: Vec<ChargeBeamNode<'a>>,
    timed_terminals: Vec<CompletedTrajectory>,
) -> Vec<SynthesizedProgram> {
    let burst_bw = match ctx.tier {
        TierKey::Easy => 6,
        TierKey::Standard | TierKey::Limit => 8,
    };
    let full_ctx = RolloutCtx {
        beam: ctx,
        beam_width: burst_bw,
        max_burst_steps: 24,
        allowed_ult_mask: ctx.full_mask,
        allow_inflight_combo_ult: true,
    };
    let core_ctx = RolloutCtx {
        beam: ctx,
        beam_width: 6,
        max_burst_steps: 24,
        allowed_ult_mask: ctx.core_mask,
        allow_inflight_combo_ult: true,
    };
    // Checkpoints are independent. Merge in beam order to preserve tie breaks.
    let mut jobs = Vec::new();
    for (i, cp) in selected_cps.iter().enumerate() {
        jobs.push((cp, &full_ctx));
        if ctx.core_mask != ctx.full_mask && i < 3 {
            jobs.push((cp, &core_ctx));
        }
    }
    let results = crate::par_map_with_init(
        jobs,
        || Box::new(BurstScratch::default()),
        |scratch, (cp, rollout)| {
            (
                rollout.allowed_ult_mask == ctx.full_mask,
                run_rollout_burst_beam_with_scratch(
                    cp.stepper.clone(),
                    cp.steps.clone(),
                    rollout,
                    scratch,
                ),
            )
        },
    );
    let mut all_completed = timed_terminals;
    let mut best_per_cp = Vec::with_capacity(selected_cps.len());
    for (is_full, bursts) in results {
        if is_full
            && let Some(best) = bursts
                .iter()
                .max_by(|a, b| a.eval_score.total_cmp(&b.eval_score))
        {
            best_per_cp.push(best.clone());
        }
        all_completed.extend(bursts);
    }

    let mut frontier = prune_pareto_trajectories(all_completed, 12);
    for cp_best in best_per_cp {
        let dup = frontier.iter().any(|x| {
            x.ult_cast_counts == cp_best.ult_cast_counts
                && x.form_signature == cp_best.form_signature
                && x.steps.len() == cp_best.steps.len()
                && x.steps
                    .iter()
                    .zip(&cp_best.steps)
                    .all(|(a, b)| a.same_move(b))
        });
        if !dup {
            frontier.push(cp_best);
        }
    }
    finalize_synthesized_programs(ctx.squad, ctx.scenario, frontier)
}

pub(super) fn run_stratified_charge_beam<'a>(ctx: &BeamCtx<'a>) -> Vec<SynthesizedProgram> {
    let mut root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    root.world.virtual_max_charge_eff = Some(ctx.max_effs);
    let combo_setup_mask = squad_combo_setup_mask(ctx.squad);
    let (r_sc, r_pb, r_lc) = evaluate_charge_node(
        &root,
        ctx.envelopes,
        &ctx.calib,
        &ctx.ult_profiles,
        combo_setup_mask,
    );
    let (r_ps, r_cc) = squad_participation_counts(&root);

    let charge_beam_width: usize = match ctx.tier {
        TierKey::Easy => 10,
        TierKey::Standard => 12,
        TierKey::Limit if ctx.scenario == ScenarioMode::Timed => 24,
        TierKey::Limit => 14,
    };
    let max_charge_depth: usize = match ctx.tier {
        TierKey::Easy => 25,
        TierKey::Standard => 30,
        TierKey::Limit => 31,
    };

    let mut beam = vec![ChargeBeamNode {
        space: ActionSpace::at(&root, &mut SimMoveList::default()),
        stepper: root,
        steps: Vec::new(),
        potential_score: r_sc,
        link_waste_penalty: 0.0,
        progress_bucket: r_pb,
        low_charge_viable: r_lc,
        participation_score: r_ps,
        combo_active_count: r_cc,
        delta: Default::default(),
    }];

    // Collect diverse Burst entry checkpoints stratified by (combat_time_band, charge_tier)
    let mut burst_checkpoints: FxHashMap<CheckpointKey, ChargeBeamNode<'a>> = FxHashMap::default();
    let mut earliest_any_cp_ms: Option<u64> = None;
    let mut earliest_full_cp_ms: Option<u64> = None;
    let mut timed_terminals: Vec<CompletedTrajectory> = Vec::new();
    let mut scratch = ChargeScratch::new();
    // A single persistent opener has a delayed payoff. With competing
    // setups, keep their relative order open in the general beam.
    let separate_stance = ctx.scenario == ScenarioMode::Sustained
        && ctx.opening_priorities.iter().flatten().copied().eq([1]);
    for _depth in 0..max_charge_depth {
        if beam.is_empty() {
            break;
        }
        // Gradual horizon bound: never slash straight from 115s to 52s on the first partial
        // checkpoint; preserve margin above full-team (or earliest partial) readiness.
        let time_cap_ms = ctx.horizon_ms.unwrap_or_else(|| {
            if ctx.n_slots <= 1 {
                115_000
            } else if let Some(full_ms) = earliest_full_cp_ms {
                full_ms.saturating_add(24_000).clamp(68_000, 105_000)
            } else if let Some(any_ms) = earliest_any_cp_ms {
                any_ms.saturating_add(45_000).clamp(78_000, 115_000)
            } else {
                115_000
            }
        });
        let next_layer = expand_charge_layer(
            ctx,
            &beam,
            time_cap_ms,
            combo_setup_mask,
            &mut scratch,
            &mut burst_checkpoints,
            &mut earliest_any_cp_ms,
            &mut earliest_full_cp_ms,
            &mut timed_terminals,
        );
        // Spending energy changes the progress heuristic. Rank these paths
        // independently until the burst rollout can compare full-cycle DPS.
        let (early, saved): (Vec<_>, Vec<_>) = next_layer.into_iter().partition(|n| {
            ctx.scenario == ScenarioMode::Sustained && has_early_ally_ultimate(&n.stepper)
        });
        if separate_stance {
            let (setup, direct) = saved.into_iter().partition(|n| {
                let first = &n.steps[0];
                first.action == InstructionActionKind::Battle
                    && first.form_id.is_none()
                    && ctx.opening_priorities[first.slot_idx as usize] == Some(1)
            });
            beam = select_stratified_charge_beam(setup, charge_beam_width, ctx.n_slots);
            beam.extend(select_stratified_charge_beam(direct, 3, ctx.n_slots));
        } else {
            beam = select_stratified_charge_beam(saved, charge_beam_width, ctx.n_slots);
        }
        beam.extend(select_stratified_charge_beam(early, 3, ctx.n_slots));
    }

    let selected_cps = rank_and_select_checkpoints(ctx, burst_checkpoints);
    finish_checkpoints_with_burst_beam(ctx, selected_cps, timed_terminals)
}
