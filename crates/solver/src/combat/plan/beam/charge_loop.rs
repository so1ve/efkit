use rustc_hash::FxHashMap;

use crate::combat::api::{
    CueConditionKind, DerivedMovePolicyMode, Elem, HoldKind, InstructionActionKind, ResolvedRole,
    ScenarioMode, SectionKind, TierKey,
};
use crate::combat::engine::scheduler::SimStepper;
use crate::combat::operators::{BuffStat, BuffTarget, MoveBlock, MoveList, MoveTacticalRole};
use crate::combat::plan::{slot_can_accelerate_mid_charge, slot_dual_purpose_lead_in_ms};

use super::burst::run_rollout_burst_beam;
use super::rollout::{RolloutScratch, rollout_burst_completion};
use super::state::{
    BURST_LEAD_IN_MIN_PRIMARY_PROGRESS, BeamCtx, ChargeBeamNode, CompletedTrajectory,
    RawActionStep, RolloutCtx, SlotChargeEnvelope, SquadPotentialCalibration, SynthesizedProgram,
    any_primary_core_ready, available_link_window, charge_borrow_cost_damage,
    charge_policies_allow, compute_charge_profile_bucket, controller_final_strike_unlocks_combo,
    copy_stepper, count_active_opening_setups_without_pool, current_open_interval_req_eff,
    current_virtual_req_effs, finalize_synthesized_programs, find_immediate_precise_followup,
    make_inflight_probes, merge_probed_inflight_moves, once_policy,
    preferred_controller_switch_targets, preferred_steps_bonus, primary_core_max_progress,
    prune_pareto_trajectories, slot_charge_checkpoint_fulfilled,
    slot_has_active_non_pool_chain_continuation, squad_participation_counts,
    step_wasted_link_penalty,
};

/// Evaluates `(score, prog_bucket, low_charge_viable, dedup_sig)` after letting any just-pressed
/// in-flight skill cue (+420ms) land on a light preview clone, while keeping `stepper` itself
/// un-advanced so off-field concurrent skills can still fire without artificial wait gaps!
pub(super) fn evaluate_settled_charge_node<'a>(
    stepper: &SimStepper<'a>,
    scratch: &mut Option<SimStepper<'a>>,
    envelopes: &[SlotChargeEnvelope; 4],
    calib: &SquadPotentialCalibration,
) -> (f64, u8, bool, u64, u8, Option<f64>) {
    if stepper.has_pending_active_cues() {
        let preview = copy_stepper(scratch, stepper);
        preview.advance_by_combat_ms(950);
        let (sc, pb, lc) = evaluate_charge_node(preview, envelopes, calib);
        let sig = charge_state_dedup_key(preview);
        (
            sc,
            pb,
            lc,
            sig,
            preview.world.link_stacks,
            (!preview.has_pending_active_cues()).then_some(preview.world.total_damage),
        )
    } else {
        let (sc, pb, lc) = evaluate_charge_node(stepper, envelopes, calib);
        let sig = charge_state_dedup_key(stepper);
        (
            sc,
            pb,
            lc,
            sig,
            stepper.world.link_stacks,
            Some(stepper.world.total_damage),
        )
    }
}

fn charge_state_dedup_key(stepper: &SimStepper<'_>) -> u64 {
    use std::hash::{Hash, Hasher};
    let squad = stepper.squad();
    let now_ms = stepper.world.clock.combat_ms;
    let mut h = rustc_hash::FxHasher::default();
    (now_ms / 400).hash(&mut h);
    stepper.world.current_controller_slot().hash(&mut h);
    (stepper.world.sp_milli / 25_000).hash(&mut h);
    stepper.world.link_stacks.hash(&mut h);
    (stepper.world.refunded_sp_milli / 1_000).hash(&mut h);
    stepper.world.target.primary.inflict_elem.hash(&mut h);
    stepper.world.target.primary.inflict_stacks.hash(&mut h);
    stepper.world.target.break_stacks.hash(&mut h);
    for f in &stepper.world.active_fields {
        if f.expires_combat_ms > now_ms {
            f.key.hash(&mut h);
        }
    }
    for a in &stepper.world.target.attachments {
        a.key.hash(&mut h);
    }
    for (i, sw) in stepper.world.active_slots().iter().enumerate() {
        sw.stats.battle_casts.hash(&mut h);
        sw.stats.combo_casts.hash(&mut h);
        sw.stats.ult_casts.hash(&mut h);
        (sw.spend_acc.total_base_milli() / 5_000).hash(&mut h);
        (sw.spend_acc.flat_milli / 5_000).hash(&mut h);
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
    let mut mlist = MoveList {
        items: Vec::with_capacity(6),
    };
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
        let slot = &squad[i];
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
            let can_second_ult = slot.ult_charge_profile.self_energy_lock_ms == 0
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

        // Credit combos already armed to fire after `unlock_by_final_strikes` heavy attacks
        // (e.g. Xaihi Battle arming crystal charges -> Combo energy & amp) so 0-immediate-damage
        // setup moves aren't evicted before the heavy strikes land.
        if check_armed_combo
            && let Some(unlock_fs) = mlist.items.iter().find_map(|mv| {
                if mv.action == InstructionActionKind::Combo
                    && let Some(MoveBlock::MissingComboPrompt {
                        unlock_by_final_strikes,
                        ..
                    }) = mv.block
                    && unlock_by_final_strikes > 0
                {
                    Some(unlock_by_final_strikes)
                } else {
                    None
                }
            })
        {
            let fs = unlock_fs as f64;
            armed_fs_bonus += (calib.ref_dps * 0.22) / fs;
            if sw.stats.ult_casts == 0 && slot_prog_3pc < 0.995 {
                let pending_combo_e = 10_000.0 * envelopes[i].max_3pc_eff;
                let delta_prog = (pending_combo_e / slot_cost).min(1.0 - slot_prog_3pc);
                energy_val += calib.slot_ult_value[i] * delta_prog * 0.65;
            }
        }
    }

    // Banked SP + Link + currently open Combo prompts + active reaction stacks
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
    let stack_bonus = ((stepper.world.target.primary.inflict_stacks
        + stepper.world.target.break_stacks) as f64)
        * (calib.ref_dps * 0.14)
        + (active_anom as f64) * (calib.ref_dps * 0.28)
        + open_prompts * (calib.ref_dps * 0.35)
        + link_bank_val;

    // Bonus for having an open DamageRecordingPool (without rewarding unclosed pool-prep stages)
    let mut active_pool_bonus = 0.0;
    for p in &stepper.world.target.damage_pools {
        if p.expires_combat_ms > now + 2_000 {
            active_pool_bonus += calib.ref_dps * 2.2;
        }
    }
    for (i, slot) in squad.iter().enumerate().take(n) {
        if slot.role == ResolvedRole::PureSupport {
            continue;
        }
        stepper.describe_slot_moves(i, false, &mut mlist);
        if mlist.items.iter().any(|m| {
            !m.waits_for_inflight_damage
                && m.tactical_role == MoveTacticalRole::ChainContinuation
                && m.followup_window.is_some()
                && !m.block.is_some_and(MoveBlock::is_prerequisite)
        }) {
            active_pool_bonus += calib.ref_dps * 0.85;
        }
    }

    let active_stance_bonus =
        (count_active_opening_setups_without_pool(stepper, squad) as f64) * (calib.ref_dps * 1.8);

    let team_prog = (weighted_prog_num / weighted_prog_den.max(1.0)).clamp(0.0, 1.0);

    // Value active team buffs and enemy debuffs scaled by remaining duration and burst readiness
    // so 0-damage support setup moves aren't systematically evicted before burst.
    let primary_elem = squad
        .iter()
        .find(|s| s.role == ResolvedRole::PrimaryCore)
        .or_else(|| squad.first())
        .map(|s| s.panel.report.element)
        .unwrap_or(Elem::Physical);
    let mut active_buff_weight = 0.0;
    for b in &stepper.world.buffs {
        if b.expires_combat_ms <= now + 2_000 || !b.elem_filter.matches(primary_elem) {
            continue;
        }
        let kind_scale = match (b.target, b.stat) {
            (BuffTarget::AllAllies, BuffStat::Amp) => 1.0,
            (
                BuffTarget::AllAllies | BuffTarget::OtherAllies,
                BuffStat::AtkPct | BuffStat::DmgBonus(_),
            ) => 0.65,
            _ => 0.0,
        };
        if kind_scale <= 0.0 {
            continue;
        }
        let coverage = ((b.expires_combat_ms - now) as f64 / 14_000.0).clamp(0.0, 1.0);
        let eff_val = (b.value * (b.stacks.max(1) as f64)).min(0.80);
        active_buff_weight += eff_val * kind_scale * coverage;
    }
    let active_buff_bonus =
        active_buff_weight.min(0.60) * calib.burst_total_dmg * 0.30 * (0.35 + 0.65 * team_prog);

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

fn select_stratified_charge_beam<'a>(
    mut layer: Vec<ChargeBeamNode<'a>>,
    total_cap: usize,
    n_slots: usize,
) -> Vec<ChargeBeamNode<'a>> {
    if layer.len() <= total_cap {
        return layer;
    }
    layer.sort_by(|a, b| b.potential_score.total_cmp(&a.potential_score));

    let mut chosen_indices: Vec<usize> = Vec::with_capacity(total_cap);
    let mut used = vec![false; layer.len()];

    // Reserve slots for branches that activate more squad members when the greedy leader
    // leaves slots idle (`battle_casts == 0 && combo_casts == 0`), so deferred setup kits
    // compete fairly in `ranked_cps` and `FastScreen` on true simulated DPS.
    let top_pop = layer[0].participation_score;
    let max_pop = layer
        .iter()
        .map(|nd| nd.participation_score)
        .max()
        .unwrap_or(0);
    let full_pop_threshold = (n_slots as u8).saturating_mul(2).saturating_sub(1);
    if max_pop >= full_pop_threshold && max_pop > top_pop {
        let div_cap = 2.min(total_cap);
        let max_pop_cap = if max_pop >= top_pop + 2 {
            1.min(div_cap)
        } else {
            div_cap
        };
        let mut div_cnt = 0usize;
        let mut seen_pb = 0u16;
        for (idx, nd) in layer.iter().enumerate() {
            if nd.participation_score == max_pop {
                let pb_bit = 1u16 << (nd.progress_bucket.min(15));
                if (seen_pb & pb_bit) == 0 {
                    seen_pb |= pb_bit;
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                    if div_cnt >= max_pop_cap {
                        break;
                    }
                }
            }
        }
        if div_cnt < max_pop_cap {
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.participation_score == max_pop {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    div_cnt += 1;
                    if div_cnt >= max_pop_cap {
                        break;
                    }
                }
            }
        }
        if max_pop >= top_pop + 2 && div_cnt < div_cap {
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.participation_score == max_pop - 1 {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    break;
                }
            }
        }
    }

    // Reserve slots per (progress_bucket 0..=7, low_charge_viable) stratum
    let per_stratum = (total_cap / 12).max(1);
    'strata: for pb in 0..=7u8 {
        for lc in [true, false] {
            let mut count = 0usize;
            for (idx, nd) in layer.iter().enumerate() {
                if !used[idx] && nd.progress_bucket == pb && nd.low_charge_viable == lc {
                    used[idx] = true;
                    chosen_indices.push(idx);
                    count += 1;
                    if chosen_indices.len() >= total_cap {
                        break 'strata;
                    }
                    if count >= per_stratum {
                        break;
                    }
                }
            }
        }
    }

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

struct ChargeScratch<'a> {
    probes: [Option<SimStepper<'a>>; 3],
    avail_link: (u8, u64),
    preview: Option<SimStepper<'a>>,
    child: Option<SimStepper<'a>>,
    steps: Vec<RawActionStep>,
    candidates: Vec<(RawActionStep, bool)>,
    seen: FxHashMap<u64, usize>,
    move_scratch: MoveList,
    probe_list: MoveList,
    exec_scratch: MoveList,
}

impl ChargeScratch<'_> {
    fn new() -> Self {
        Self {
            probes: [None, None, None],
            avail_link: (0, 0),
            preview: None,
            child: None,
            steps: Vec::new(),
            candidates: Vec::new(),
            seen: FxHashMap::default(),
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

fn has_early_ally_ultimate(stepper: &SimStepper<'_>) -> bool {
    stepper
        .world
        .active_slots()
        .iter()
        .zip(stepper.squad())
        .any(|(sw, slot)| sw.stats.ult_casts > 0 && slot.role != ResolvedRole::PrimaryCore)
}

fn maybe_record_checkpoint<'a>(
    ctx: &BeamCtx<'a>,
    cur_st: &SimStepper<'a>,
    node: &ChargeBeamNode<'a>,
    burst_checkpoints: &mut FxHashMap<(u16, u16, bool), ChargeBeamNode<'a>>,
) {
    let now_cb = cur_st.world.clock.combat_ms;
    let primaries_ready = any_primary_core_ready(cur_st, ctx.squad, ctx.envelopes);
    let near_timed_end = ctx
        .horizon_ms
        .is_some_and(|h| now_cb + 11_000 >= h && now_cb >= h / 3);
    if !primaries_ready && !near_timed_end {
        return;
    }

    let mut open_reqs = [1.0; 4];
    let mut fulfilled_cnt = 0u16;
    for (i, slot_req) in open_reqs.iter_mut().enumerate().take(ctx.n_slots) {
        let r = current_open_interval_req_eff(cur_st, i);
        if slot_charge_checkpoint_fulfilled(cur_st, i, ctx.envelopes[i].max_eff) {
            fulfilled_cnt += 1;
        }
        let eff_req =
            if cur_st.world.active_slots()[i].stats.ult_casts > 0 && r > ctx.envelopes[i].max_eff {
                cur_st.world.slot_peak_required_eff(i)
            } else {
                r
            };
        *slot_req = eff_req.min(ctx.envelopes[i].max_eff + 0.5);
    }
    let has_cancel = node.steps.iter().any(|s| {
        let zf = ctx.zsp_forms[s.slot_idx as usize];
        !zf.is_empty() && s.form_id == Some(zf)
    });
    let early_ult = if ctx.scenario == ScenarioMode::Sustained {
        has_early_ally_ultimate(cur_st)
    } else {
        node.steps
            .iter()
            .any(|s| s.action == InstructionActionKind::Ultimate)
    };
    let c_bucket = compute_charge_profile_bucket(&open_reqs, ctx.envelopes, ctx.n_slots)
        | (fulfilled_cnt << 12)
        | ((early_ult as u16) << 11)
        | ((has_cancel as u16) << 15);
    let t_band = (now_cb / 4_500) as u16;
    let all_combo_active = node.combo_active_count as usize == ctx.n_slots;
    let cp_key = (t_band, c_bucket, all_combo_active);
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
    let term = cur_st.clone().finish(Vec::new());
    if term.any_blocked {
        return;
    }
    let reqs = current_virtual_req_effs(cur_st);
    let pen = charge_borrow_cost_damage(ctx.squad, ctx.envelopes, &reqs, term.world.total_damage);
    let pref_b = preferred_steps_bonus(&node.steps, ctx.calib.ref_dps) * 10.0;
    timed_terminals.push(CompletedTrajectory {
        steps: node.steps.clone(),
        eval_score: (term.world.total_damage + pref_b - pen).max(0.0),
        charge_profile_bucket: compute_charge_profile_bucket(&reqs, ctx.envelopes, ctx.n_slots),
        ult_cast_count: term
            .world
            .active_slots()
            .iter()
            .filter(|s| s.stats.ult_casts > 0)
            .count() as u8,
    });
}

fn collect_charge_candidates<'a>(
    ctx: &BeamCtx<'_>,
    cur_st: &SimStepper<'a>,
    node: &ChargeBeamNode<'_>,
    scratch: &mut ChargeScratch<'a>,
) {
    let now_cb = cur_st.world.clock.combat_ms;
    let (ctrl_stage, ctrl_total, _) = cur_st.controller_chain_progress();
    let near_final_strike = ctrl_stage + 2 >= ctrl_total;
    let charging_primary = ctx.scenario == ScenarioMode::Sustained
        && !any_primary_core_ready(cur_st, ctx.squad, ctx.envelopes);
    let primary_prog = primary_core_max_progress(cur_st, ctx.squad, ctx.envelopes);
    let probes = make_inflight_probes(cur_st, &mut scratch.probes);
    scratch.avail_link = available_link_window(cur_st, probes);

    let cand_steps = &mut scratch.candidates;
    cand_steps.clear();
    if let Some(precise_step) = find_immediate_precise_followup(
        cur_st,
        probes,
        node.steps.last(),
        SectionKind::ChargeLoop,
        &ctx.policy_map,
        &mut scratch.move_scratch,
        &mut scratch.probe_list,
    ) {
        cand_steps.push((precise_step, false));
        return;
    }

    let ready_plunge_on_ctrl = ctx.include_plunge && {
        let ctrl = usize::from(cur_st.world.current_controller_slot());
        cur_st.describe_slot_moves(ctrl, true, &mut scratch.move_scratch);
        merge_probed_inflight_moves(
            ctrl,
            true,
            false,
            None,
            &mut scratch.move_scratch,
            probes,
            &mut scratch.probe_list,
        );
        scratch.move_scratch.items.iter().any(|m| {
            m.action == InstructionActionKind::Plunge
                && matches!(m.block, None | Some(MoveBlock::ActorBusy { .. }))
        })
    };

    for (slot_idx, slot_static) in ctx.squad.iter().enumerate().take(ctx.n_slots) {
        let has_active_chain_cont = slot_has_active_non_pool_chain_continuation(
            cur_st,
            slot_idx,
            &mut scratch.probe_list,
            &ctx.policy_map,
        );
        cur_st.describe_slot_moves(slot_idx, ctx.include_plunge, &mut scratch.move_scratch);
        let unlock_inflight_stance =
            cur_st.has_pending_active_cues() && node.last_zero_sp_ms[slot_idx] == now_cb;
        merge_probed_inflight_moves(
            slot_idx,
            ctx.include_plunge,
            unlock_inflight_stance,
            None,
            &mut scratch.move_scratch,
            probes,
            &mut scratch.probe_list,
        );

        for mv in &scratch.move_scratch.items {
            if slot_static.role == ResolvedRole::PureSupport && mv.consumes_team_reaction_for_self {
                continue;
            }
            let mut is_pref = false;
            let mut is_once_per_round = false;
            if let Some(pk) = mv.derived_policy_key {
                match ctx
                    .policy_map
                    .get(pk)
                    .copied()
                    .unwrap_or(DerivedMovePolicyMode::Auto)
                {
                    DerivedMovePolicyMode::Forbid => continue,
                    DerivedMovePolicyMode::OncePerRound => {
                        is_once_per_round = true;
                    }
                    DerivedMovePolicyMode::Auto => {
                        if ctx.tier == TierKey::Easy
                            && mv.sp_cost_milli == 0
                            && mv.ergonomics_cost >= 18
                        {
                            continue;
                        }
                    }
                    DerivedMovePolicyMode::Prefer => {
                        is_pref = true;
                    }
                }
            }

            let is_zsp = mv.action == InstructionActionKind::Battle && mv.sp_cost_milli == 0;
            let is_cancel_toggle = is_zsp && mv.ergonomics_cost >= 18;
            if is_cancel_toggle {
                if now_cb < node.last_zero_sp_ms[slot_idx].saturating_add(3_500) {
                    continue;
                }
                if !is_pref && !is_once_per_round && ctx.tier != TierKey::Limit {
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
                if ctx.tier == TierKey::Easy {
                    continue;
                }
                if !cur_st.world.target.damage_pools.is_empty()
                    && !cur_st
                        .world
                        .target
                        .damage_pools
                        .iter()
                        .any(|p| p.expires_combat_ms > now_cb.saturating_add(3_000))
                {
                    continue;
                }
            }

            let push_c =
                |mut step: RawActionStep, zsp: bool, list: &mut Vec<(RawActionStep, bool)>| {
                    step.preferred_policy = mv.derived_policy_key.filter(|_| is_pref);
                    if !list.iter().any(|(x, _)| {
                        x.slot_idx == step.slot_idx
                            && x.action == step.action
                            && x.form_id == step.form_id
                            && x.cue == step.cue
                            && x.cue_value == step.cue_value
                    }) {
                        list.push((step, zsp));
                    }
                };

            let mk_cstep = |action: InstructionActionKind, cue: CueConditionKind, cue_value: u8| {
                RawActionStep {
                    slot_idx: slot_idx as u8,
                    action,
                    form_id: form_opt,
                    cue,
                    cue_value,
                    hold_kind: None,
                    hold_ms: None,
                    press_combat_ms: now_cb,
                    section: SectionKind::ChargeLoop,
                    template_round: 0,
                    once_policy: once_policy(mv, &ctx.policy_map),
                    preferred_policy: mv.derived_policy_key.filter(|_| is_pref),
                }
            };

            match mv.action {
                InstructionActionKind::Combo => {
                    if has_active_chain_cont && !mv.is_precise_followup {
                        continue;
                    }
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        Some(
                            MoveBlock::SkillCooldown {
                                remain_combat_ms, ..
                            }
                            | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                        ) if remain_combat_ms <= 3_500
                            && cur_st
                                .world
                                .active_prompt_for_slot(slot_idx as u8)
                                .is_some() =>
                        {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::MissingComboPrompt {
                            unlock_by_final_strikes,
                            ..
                        }) if unlock_by_final_strikes > 0
                            && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                        {
                            let fs = unlock_by_final_strikes.min(2);
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::AfterFinalStrike,
                                    fs,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::MissingComboPrompt { .. })
                            if cur_st.has_pending_active_cues()
                                && cur_st.world.combo_cd_remain_ms(slot_idx) <= 2_500 =>
                        {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        blk if controller_final_strike_unlocks_combo(cur_st, slot_idx, blk) => {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Combo,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        _ => {}
                    }
                }
                InstructionActionKind::Plunge | InstructionActionKind::Pickup => {
                    if mv.block.is_none() || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })) {
                        push_c(
                            mk_cstep(mv.action, CueConditionKind::OnReady, 0),
                            false,
                            cand_steps,
                        );
                    }
                }
                InstructionActionKind::UltimateP2 => {
                    let p2_expiring_soon = mv
                        .followup_window
                        .and_then(|(_, rem)| rem)
                        .is_some_and(|rem| rem <= 2_500);
                    if charging_primary
                        && slot_static.role == ResolvedRole::PureSupport
                        && !p2_expiring_soon
                    {
                        continue;
                    }
                    match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::OnReady,
                                    0,
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        Some(MoveBlock::NeedsFinalStrikes { remaining, .. })
                            if remaining <= 2 && slot_static.role != ResolvedRole::PureSupport =>
                        {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::UltimateP2,
                                    CueConditionKind::AfterFinalStrike,
                                    remaining.max(1),
                                ),
                                false,
                                cand_steps,
                            );
                        }
                        _ => {}
                    }
                }
                InstructionActionKind::Ultimate => {
                    if has_active_chain_cont {
                        continue;
                    }
                    let slot_req = current_open_interval_req_eff(cur_st, slot_idx);
                    let lock_free = cur_st.world.forced_controller_lock_remain_ms() == 0;
                    let is_takeover_primary = slot_static.role == ResolvedRole::PrimaryCore
                        && !mv.can_off_field
                        && lock_free
                        && ctx
                            .squad
                            .iter()
                            .filter(|s| s.role == ResolvedRole::PrimaryCore)
                            .count()
                            > 1;
                    let ally_casts = cur_st.world.active_slots()[slot_idx].stats.ult_casts;
                    let dual_lead_in_ok =
                        slot_dual_purpose_lead_in_ms(slot_static).is_some_and(|_| {
                            if ally_casts > 0 {
                                return false;
                            }
                            if primary_prog >= BURST_LEAD_IN_MIN_PRIMARY_PROGRESS {
                                return true;
                            }
                            // Early 1st Ult for a 2-Ult cycle requires remaining cycle >= ult_cd and recharge time
                            let ult_cd_ms = mv.starts_ult_cd_ms.unwrap_or(20_000);
                            let est_rem_ms = if now_cb > 0 && primary_prog > 0.12 {
                                ((now_cb as f64) * (1.0 - primary_prog) / primary_prog).round()
                                    as u64
                            } else {
                                0
                            };
                            est_rem_ms >= ult_cd_ms && est_rem_ms >= now_cb.saturating_mul(85) / 100
                        });
                    let ally_ready = charging_primary
                        && slot_static.role != ResolvedRole::PrimaryCore
                        && lock_free
                        && (slot_can_accelerate_mid_charge(slot_static) || dual_lead_in_ok);
                    if (ctx.scenario == ScenarioMode::Timed || is_takeover_primary || ally_ready)
                        && (mv.block.is_none()
                            || matches!(mv.block, Some(MoveBlock::ActorBusy { .. })))
                        && slot_req <= ctx.envelopes[slot_idx].max_eff + 1e-4
                    {
                        push_c(
                            mk_cstep(
                                InstructionActionKind::Ultimate,
                                CueConditionKind::OnReady,
                                0,
                            ),
                            false,
                            cand_steps,
                        );
                    }
                }
                InstructionActionKind::Battle => {
                    let ok_wait = match mv.block {
                        None | Some(MoveBlock::ActorBusy { .. }) => true,
                        Some(MoveBlock::InsufficientSp { required_milli }) => {
                            !ready_plunge_on_ctrl || required_milli - cur_st.world.sp_milli < 25_000
                        }
                        Some(
                            MoveBlock::SkillCooldown {
                                remain_combat_ms, ..
                            }
                            | MoveBlock::StanceSwitchCooldown { remain_combat_ms },
                        ) => cur_st.world.sp_milli < 150_000 || remain_combat_ms <= 4_000,
                        Some(MoveBlock::AlreadyInStance { .. }) => false,
                        _ => cur_st.has_pending_active_cues() && form_opt.is_some(),
                    };
                    if ok_wait {
                        push_c(
                            mk_cstep(InstructionActionKind::Battle, CueConditionKind::OnReady, 0),
                            is_zsp,
                            cand_steps,
                        );
                        let is_ctrl = cur_st.world.current_controller_slot() as usize == slot_idx;
                        if mv.sp_cost_milli > 0
                            && cur_st.world.sp_milli >= mv.sp_cost_milli
                            && ((is_ctrl && !mv.preserves_controller_chain && near_final_strike)
                                || cur_st.world.target.primary.inflict_stacks > 0)
                        {
                            push_c(
                                mk_cstep(
                                    InstructionActionKind::Battle,
                                    CueConditionKind::AfterFinalStrike,
                                    1,
                                ),
                                is_zsp,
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
                press_combat_ms: now_cb,
                section: SectionKind::ChargeLoop,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            },
            false,
        ));
    }

    // Let enhanced normal attacks trigger final strikes during a forced takeover
    // without requiring another skill press.
    let many_primaries = ctx
        .squad
        .iter()
        .filter(|s| s.role == ResolvedRole::PrimaryCore)
        .count()
        > 1;
    if cur_st.world.forced_controller_lock_remain_ms() > 0
        || (many_primaries && cur_st.world.target.primary.inflict_stacks > 0)
    {
        let ctrl_idx = cur_st.world.current_controller_slot();
        cand_steps.push((
            RawActionStep {
                slot_idx: ctrl_idx,
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(HoldKind::CustomDuration),
                hold_ms: Some(2_500),
                press_combat_ms: now_cb,
                section: SectionKind::ChargeLoop,
                template_round: 0,
                once_policy: None,
                preferred_policy: None,
            },
            false,
        ));
    }
}

fn expand_charge_layer<'a>(
    ctx: &BeamCtx<'a>,
    beam: &[ChargeBeamNode<'a>],
    time_cap_ms: u64,
    scratch: &mut ChargeScratch<'a>,
    burst_checkpoints: &mut FxHashMap<(u16, u16, bool), ChargeBeamNode<'a>>,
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

        maybe_record_checkpoint(ctx, cur_st, node, burst_checkpoints);
        maybe_record_timed_terminal(ctx, cur_st, node, time_cap_ms, timed_terminals);

        // Stop expanding charging further once everyone is already fully charged at 100% eff!
        if ctx.scenario == ScenarioMode::Sustained
            && (0..ctx.n_slots).all(|i| {
                (ctx.calib.slot_ult_value[i] <= 1.0
                    && ctx.squad[i].role == ResolvedRole::PureSupport)
                    || current_open_interval_req_eff(cur_st, i) <= 1.001
            })
        {
            continue;
        }

        collect_charge_candidates(ctx, cur_st, node, scratch);
        for (mut raw_step, is_zsp) in scratch.candidates.drain(..) {
            let child_st = copy_stepper(&mut scratch.child, cur_st);
            let prog_idx = node.steps.len();
            if !child_st.step_request(
                prog_idx,
                &raw_step.request(ctx.squad),
                &mut scratch.exec_scratch,
            ) || child_st.any_blocked
            {
                continue;
            }
            if raw_step.action == InstructionActionKind::Ultimate {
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
                && !charge_policies_allow(child_steps, &ctx.opening_priorities, ctx.scenario)
            {
                continue;
            }

            let (mut sc, pb, lc, sig, settled_links, settled_dmg) = evaluate_settled_charge_node(
                child_st,
                &mut scratch.preview,
                ctx.envelopes,
                &ctx.calib,
            );
            let link_pen = node.link_waste_penalty
                + step_wasted_link_penalty(
                    cur_st,
                    scratch.avail_link,
                    settled_links,
                    settled_dmg,
                    after_cb,
                    child_steps.last().unwrap(),
                    ctx.calib.ref_dps,
                );
            sc += preferred_steps_bonus(child_steps, ctx.calib.ref_dps) - link_pen;
            let existing = scratch.seen.get(&sig).copied();
            if existing.is_some_and(|idx| {
                sc.partial_cmp(&next_layer[idx].potential_score)
                    != Some(std::cmp::Ordering::Greater)
            }) {
                continue;
            }
            let (ps, cc) = squad_participation_counts(child_st);
            let mut next_zsp = node.last_zero_sp_ms;
            if is_zsp {
                next_zsp[child_steps.last().unwrap().slot_idx as usize] = after_cb;
            }

            let cnode = ChargeBeamNode {
                stepper: child_st.clone(),
                steps: child_steps.clone(),
                potential_score: sc,
                link_waste_penalty: link_pen,
                progress_bucket: pb,
                low_charge_viable: lc,
                participation_score: ps,
                combo_active_count: cc,
                last_zero_sp_ms: next_zsp,
            };

            if let Some(eidx) = existing {
                next_layer[eidx] = cnode;
            } else {
                scratch.seen.insert(sig, next_layer.len());
                next_layer.push(cnode);
            }
        }
    }

    next_layer
}

fn rank_and_select_checkpoints<'a>(
    ctx: &BeamCtx<'a>,
    burst_checkpoints: FxHashMap<(u16, u16, bool), ChargeBeamNode<'a>>,
) -> Vec<ChargeBeamNode<'a>> {
    // Rank all candidate charging checkpoints by TRUE full-cycle simulated DPS via `\pi_0` rollout
    // (~25 checkpoints * 40us = ~1.0ms total!), so 1-round partial bursts NEVER evict 3-round full-team sync bursts!
    let mut scratch = RolloutScratch::default();
    let mut ranked_cps: Vec<(f64, f64, u8, u8, ChargeBeamNode<'a>)> = burst_checkpoints
        .into_values()
        .map(|cp| {
            let mut fulfilled_cnt = 0u8;
            let mut burst_ready_cnt = 0u8;
            for (i, env) in ctx.envelopes.iter().enumerate().take(ctx.n_slots) {
                if current_open_interval_req_eff(&cp.stepper, i) <= env.max_eff + 1e-4 {
                    burst_ready_cnt += 1;
                    fulfilled_cnt += 1;
                } else if slot_charge_checkpoint_fulfilled(&cp.stepper, i, env.max_eff) {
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
                &[],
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

    // Select up to 5 diverse checkpoints: guarantee (1) best penalized low-charge full-squad
    // checkpoint, (2) best unpenalized raw full-squad checkpoint so fast high-charge synergy
    // rotations reach exact gear optimization in FastScreen, then remaining clean/overall winners,
    // plus guaranteed head-to-head coverage between mid-charge Ult (`early`) and saved-Ult paths.
    let mut selected_cps: Vec<ChargeBeamNode<'a>> = Vec::with_capacity(5);
    let push_cp_uniq = |cp: &ChargeBeamNode<'a>, out: &mut Vec<ChargeBeamNode<'a>>| -> bool {
        let dup = out.iter().any(|x| {
            x.steps.len() == cp.steps.len()
                && (x.stepper.world.clock.combat_ms as i64
                    - cp.stepper.world.clock.combat_ms as i64)
                    .abs()
                    < 600
                && (ctx.scenario != ScenarioMode::Sustained
                    || has_early_ally_ultimate(&x.stepper) == has_early_ally_ultimate(&cp.stepper))
        });
        if !dup {
            out.push(cp.clone());
            true
        } else {
            false
        }
    };
    let cp_is_clean = |cp: &ChargeBeamNode<'a>| {
        !cp.steps.iter().any(|s| {
            let zf = ctx.zsp_forms[s.slot_idx as usize];
            !zf.is_empty() && s.form_id == Some(zf)
        })
    };

    for (_, _, fulfilled_cnt, _, cp) in &ranked_cps {
        if *fulfilled_cnt as usize == ctx.n_slots
            && cp_is_clean(cp)
            && cp.low_charge_viable
            && selected_cps.is_empty()
        {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    for (_, _, fulfilled_cnt, _, cp) in &ranked_cps {
        if *fulfilled_cnt as usize == ctx.n_slots && cp_is_clean(cp) && selected_cps.len() < 2 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    for (_, _, fulfilled_cnt, _, cp) in &ranked_cps {
        if *fulfilled_cnt as usize == ctx.n_slots && selected_cps.len() < 2 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    let best_clean_full_raw = ranked_cps
        .iter()
        .filter(|(_, _, fulfilled_cnt, _, cp)| {
            *fulfilled_cnt as usize == ctx.n_slots && cp_is_clean(cp)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((_, best_overall_raw_obj, _, _, _)) = best_clean_full_raw
        && selected_cps.len() < 3
        && !selected_cps
            .iter()
            .any(|cp| cp.combo_active_count as usize == ctx.n_slots)
        && let Some((_, fc_raw_obj, _, _, best_full_combo_cp)) = ranked_cps
            .iter()
            .filter(|(_, _, fulfilled_cnt, _, cp)| {
                *fulfilled_cnt as usize == ctx.n_slots
                    && cp_is_clean(cp)
                    && cp.combo_active_count as usize == ctx.n_slots
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
        && *fc_raw_obj >= 0.85 * *best_overall_raw_obj
    {
        push_cp_uniq(best_full_combo_cp, &mut selected_cps);
    }
    for (_, _, _, _, cp) in &ranked_cps {
        if cp_is_clean(cp) && selected_cps.len() < 3 {
            push_cp_uniq(cp, &mut selected_cps);
        }
    }
    if let Some((_, _, _, _, best_raw_cp)) = best_clean_full_raw
        && selected_cps.len() < 4
    {
        push_cp_uniq(best_raw_cp, &mut selected_cps);
    }
    for (_, _, _, _, cp) in &ranked_cps {
        if selected_cps.len() >= 4 {
            break;
        }
        push_cp_uniq(cp, &mut selected_cps);
    }

    if let Some((_, _, _, _, cp)) = ranked_cps
        .iter()
        .find(|(_, _, fulfilled_cnt, _, cp)| {
            *fulfilled_cnt as usize == ctx.n_slots && has_early_ally_ultimate(&cp.stepper)
        })
        .or_else(|| {
            ranked_cps
                .iter()
                .find(|(_, _, _, _, cp)| has_early_ally_ultimate(&cp.stepper))
        })
    {
        push_cp_uniq(cp, &mut selected_cps);
    }
    if selected_cps
        .iter()
        .all(|cp| has_early_ally_ultimate(&cp.stepper))
        && let Some((_, _, _, _, cp)) = ranked_cps
            .iter()
            .find(|(_, _, fulfilled_cnt, _, cp)| {
                *fulfilled_cnt as usize == ctx.n_slots && !has_early_ally_ultimate(&cp.stepper)
            })
            .or_else(|| {
                ranked_cps
                    .iter()
                    .find(|(_, _, _, _, cp)| !has_early_ally_ultimate(&cp.stepper))
            })
    {
        push_cp_uniq(cp, &mut selected_cps);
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
        scenario: ctx.scenario,
        tier: ctx.tier,
        beam_width: burst_bw,
        max_burst_steps: 10,
        allowed_ult_mask: ctx.full_mask,
        allow_inflight_combo_ult: false,
        envelopes: ctx.envelopes,
        calib: &ctx.calib,
        policy_map: &ctx.policy_map,
    };
    let core_ctx = RolloutCtx {
        beam_width: 6,
        max_burst_steps: 9,
        allowed_ult_mask: ctx.core_mask,
        ..full_ctx
    };
    // Checkpoints are independent. Merge in beam order to preserve tie breaks.
    let mut jobs = Vec::new();
    for (i, cp) in selected_cps.iter().enumerate() {
        jobs.push((cp, &full_ctx));
        if ctx.core_mask != ctx.full_mask && i < 2 {
            jobs.push((cp, &core_ctx));
        }
    }
    let results = crate::par_map(&jobs, |&(cp, rollout)| {
        run_rollout_burst_beam(cp.stepper.clone(), cp.steps.clone(), rollout)
    });
    let mut all_completed = timed_terminals;
    let mut best_per_cp = Vec::with_capacity(selected_cps.len());
    for ((_, rollout), bursts) in jobs.into_iter().zip(results) {
        if rollout.allowed_ult_mask == ctx.full_mask
            && let Some(best) = bursts
                .iter()
                .max_by(|a, b| a.eval_score.total_cmp(&b.eval_score))
        {
            best_per_cp.push(best.clone());
        }
        all_completed.extend(bursts);
    }

    let mut frontier = prune_pareto_trajectories(all_completed, 12, &ctx.zsp_forms);
    for cp_best in best_per_cp {
        let dup = frontier.iter().any(|x| {
            x.steps.len() == cp_best.steps.len()
                && (x.eval_score - cp_best.eval_score).abs() < 1e-4
                && x.ult_cast_count == cp_best.ult_cast_count
        });
        if !dup {
            frontier.push(cp_best);
        }
    }
    finalize_synthesized_programs(ctx.squad, ctx.scenario, frontier, &ctx.zsp_forms)
}

pub(super) fn run_stratified_charge_beam<'a>(ctx: &BeamCtx<'a>) -> Vec<SynthesizedProgram> {
    let mut max_effs = [1.0; 4];
    for (i, slot_max) in max_effs.iter_mut().enumerate().take(ctx.n_slots) {
        *slot_max = ctx.envelopes[i].max_eff;
    }

    let mut root = SimStepper::new(
        ctx.squad,
        ctx.target,
        ctx.scenario,
        ctx.horizon_ms,
        ctx.ctrl_slot,
    );
    root.world.virtual_max_charge_eff = Some(max_effs);
    let (r_sc, r_pb, r_lc) = evaluate_charge_node(&root, ctx.envelopes, &ctx.calib);
    let (r_ps, r_cc) = squad_participation_counts(&root);

    let charge_beam_width: usize = match ctx.tier {
        TierKey::Easy => 10,
        TierKey::Standard => 12,
        TierKey::Limit => 14,
    };
    let max_charge_depth: usize = match ctx.tier {
        TierKey::Easy => 25,
        TierKey::Standard => 30,
        TierKey::Limit => 31,
    };

    let mut beam = vec![ChargeBeamNode {
        stepper: root,
        steps: Vec::new(),
        potential_score: r_sc,
        link_waste_penalty: 0.0,
        progress_bucket: r_pb,
        low_charge_viable: r_lc,
        participation_score: r_ps,
        combo_active_count: r_cc,
        last_zero_sp_ms: [0; 4],
    }];

    // Collect diverse Burst entry checkpoints stratified by (combat_time_band_4s, charge_tier)
    let mut burst_checkpoints: FxHashMap<(u16, u16, bool), ChargeBeamNode<'a>> =
        FxHashMap::default();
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
        // With low charge efficiency the first usable ultimate may arrive
        // after the normal squad search window. Use the longer solo window
        // until a primary can actually open a burst.
        let time_cap_ms =
            ctx.horizon_ms
                .unwrap_or(if ctx.n_slots <= 1 || burst_checkpoints.is_empty() {
                    115_000
                } else {
                    52_000
                });
        let next_layer = expand_charge_layer(
            ctx,
            &beam,
            time_cap_ms,
            &mut scratch,
            &mut burst_checkpoints,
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
