use rustc_hash::FxHashSet;

use crate::combat::api::{ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::collect_team_panel_auras;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::damage::SlotDamageSensitivity;
use crate::combat::operators::query_operator_stances;

use super::candidates::{
    SlotEquipUniverse, active_suit_of_indices, add_vecs4, satisfies_suit_lock,
};
use super::sensitivity::{FastEvalCtx, FastNoEquipBase, eval_fast_tuple_sum};

#[inline]
fn canonical_equip_key(idx: [u16; 4], equip_locked: [bool; 4]) -> [u16; 4] {
    if !equip_locked[2] && !equip_locked[3] && idx[2] > idx[3] {
        [idx[0], idx[1], idx[3], idx[2]]
    } else {
        idx
    }
}

pub struct HillClimbCtx<'a> {
    pub universes: &'a [Option<&'a SlotEquipUniverse>; 4],
    pub roles: &'a [ResolvedRole; 4],
    pub slot_sens: &'a [SlotDamageSensitivity; 4],
    pub slot_anom: &'a [u32; 4],
    pub team_total_damage: f64,
    pub force_stances: &'a [Option<StanceId>; 4],
    pub req_charge_effs: &'a [f64; 4],
    pub allow_below_req_eff: bool,
}

/// Score each neighborhood on the same squad, then apply its best swap
/// before generating the next position's candidates.
pub fn hill_climb_equips_exact<S: Copy + PartialOrd, F>(
    ctx: &HillClimbCtx<'_>,
    cur_inputs: &mut [SlotLoadoutInput],
    best_score: &mut S,
    mut evaluate: F,
) where
    F: FnMut(usize, &[SlotLoadoutInput], &[[String; 4]]) -> Vec<Option<S>>,
{
    let catalog = &*CATALOG;
    let n_slots = cur_inputs.len().min(4);
    // Scores only increase. Already tested tuples cannot win until another
    // slot changes, so we only need to remember which tuples we tried.
    let mut tested: [FxHashSet<[u16; 4]>; 4] = std::array::from_fn(|_| FxHashSet::default());
    let mut try_swaps =
        |slot: usize, inputs: &mut [SlotLoadoutInput], current: [u16; 4], swaps: Vec<[u16; 4]>| {
            let locked = inputs[slot].equip_locked;
            tested[slot].insert(canonical_equip_key(current, locked));
            let trials: Vec<_> = swaps
                .into_iter()
                .filter(|&idx| tested[slot].insert(canonical_equip_key(idx, locked)))
                .map(|idx| idx.map(|i| catalog.raw.t4_equips[i as usize].id.clone()))
                .collect();
            if trials.is_empty() {
                return false;
            }
            let scores = evaluate(slot, inputs, &trials);
            let mut winner = None;
            for (eqs, score) in trials.into_iter().zip(scores) {
                if let Some(sc) = score
                    && sc > *best_score
                {
                    *best_score = sc;
                    winner = Some(eqs);
                }
            }
            let Some(eqs) = winner else {
                return false;
            };
            inputs[slot].equip_ids = eqs;
            for (i, seen) in tested.iter_mut().enumerate() {
                if i != slot {
                    seen.clear();
                }
            }
            true
        };

    // A teammate's stats can change the value of a piece even when their
    // active suit stays the same. Revisit slots invalidated by try_swaps.
    for _pass in 0..2 {
        let mut improved_in_pass = false;

        for slot_idx in 0..n_slots {
            let Some(univ) = ctx.universes[slot_idx] else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            let req_eff = ctx.req_charge_effs[slot_idx];
            let force_st = ctx.force_stances[slot_idx];
            let team_auras = collect_team_panel_auras(cur_inputs);
            let Some(op) = catalog.raw.operators.get(univ.op_id) else {
                continue;
            };
            let Some(fast_base) = FastNoEquipBase::from_slot(
                op,
                &cur_inputs[slot_idx],
                &cur_inputs[slot_idx].weapon_id,
                &team_auras,
            ) else {
                continue;
            };
            let has_multi_stance = query_operator_stances(univ.op_idx).len() > 1;
            let resolve_cur_idx = |eq_ids: &[String; 4]| -> Option<[u16; 4]> {
                Some([
                    *catalog.equip_idx_by_id.get(&eq_ids[0])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[1])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[2])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[3])? as u16,
                ])
            };

            // 1. Suit-Preserving Off-Piece Position Shift (`2-Piece Neighborhood`, 15ns fast index pre-screen!)
            if let Some(orig_idx) = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids)
                && let Some(active_sid) = active_suit_of_indices(orig_idx)
                && let Some(in_suit_parts_idx) = univ.in_suit_pareto_idx_by_part.get(active_sid)
                && let Some(suit_adj) = univ.suit_adj_by_id.get(active_sid)
            {
                let cur_off_pos = (0..4)
                    .find(|&p| catalog.raw.t4_equips[orig_idx[p] as usize].suit_id != active_sid);

                let mut shift_shortlist: Vec<[u16; 4]> = Vec::with_capacity(9);
                for new_off_pos in 0..4 {
                    if cur_inputs[slot_idx].equip_locked[new_off_pos]
                        || Some(new_off_pos) == cur_off_pos
                    {
                        continue;
                    }
                    if let Some(old_off) = cur_off_pos
                        && cur_inputs[slot_idx].equip_locked[old_off]
                    {
                        continue;
                    }
                    let patch_pos = cur_off_pos.unwrap_or(new_off_pos);
                    let in_suit_choices: &[u16] = if cur_off_pos.is_some() {
                        &in_suit_parts_idx[patch_pos]
                    } else {
                        std::slice::from_ref(&orig_idx[patch_pos])
                    };

                    let mut pos_cands: Vec<(f64, [u16; 4])> = Vec::new();
                    for &fill_idx in in_suit_choices {
                        for &off_idx in &univ.pareto_idx_by_part[new_off_pos] {
                            let mut trial_idx = orig_idx;
                            if cur_off_pos.is_some() {
                                trial_idx[patch_pos] = fill_idx;
                            }
                            trial_idx[new_off_pos] = off_idx;
                            if trial_idx == orig_idx {
                                continue;
                            }
                            let t_suit = active_suit_of_indices(trial_idx);
                            if t_suit != Some(active_sid)
                                || !satisfies_suit_lock(&cur_inputs[slot_idx], t_suit)
                            {
                                continue;
                            }
                            let sum_v = add_vecs4(
                                &univ.all_piece_vecs[trial_idx[0] as usize],
                                &univ.all_piece_vecs[trial_idx[1] as usize],
                                &univ.all_piece_vecs[trial_idx[2] as usize],
                                &univ.all_piece_vecs[trial_idx[3] as usize],
                            );
                            let ev = eval_fast_tuple_sum(
                                &FastEvalCtx {
                                    op,
                                    has_multi_stance,
                                    base: &fast_base,
                                    sens: &ctx.slot_sens[slot_idx],
                                    anomaly_procs: ctx.slot_anom[slot_idx],
                                    role: ctx.roles[slot_idx],
                                    team_total_damage: ctx.team_total_damage,
                                },
                                suit_adj,
                                &sum_v,
                            );
                            if !ctx.allow_below_req_eff && ev.ult_charge_eff + 1e-4 < req_eff {
                                continue;
                            }
                            if let Some(rst) = force_st
                                && rst != StanceId::Default
                                && ev.stance_id != rst
                            {
                                continue;
                            }
                            pos_cands.push((ev.sens_score, trial_idx));
                        }
                    }
                    pos_cands.sort_by(|a, b| b.0.total_cmp(&a.0));
                    shift_shortlist.extend(pos_cands.into_iter().take(3).map(|(_, idx)| idx));
                }

                if try_swaps(slot_idx, cur_inputs, orig_idx, shift_shortlist) {
                    improved_in_pass = true;
                }
            }

            // 2. Exhaustive Exact 1-Piece Neighborhood across all 4 positions (15ns fast index pre-screen!)
            let mut acc1_changed = false;
            for pos in 0..4 {
                if cur_inputs[slot_idx].equip_locked[pos] {
                    continue;
                }
                if pos == 3
                    && !cur_inputs[slot_idx].equip_locked[2]
                    && !acc1_changed
                    && cur_inputs[slot_idx].equip_ids[2] == cur_inputs[slot_idx].equip_ids[3]
                {
                    continue;
                }
                let Some(cur_idx) = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids) else {
                    continue;
                };
                let orig_pos_idx = cur_idx[pos];

                let cur_active_suit = active_suit_of_indices(cur_idx);
                let mut cand_pool: Vec<u16> = univ.pareto_idx_by_part[pos].clone();
                if let Some(sid) = cur_active_suit
                    && let Some(sp) = univ.in_suit_pareto_idx_by_part.get(sid)
                {
                    for &in_idx in &sp[pos] {
                        if !cand_pool.contains(&in_idx) {
                            cand_pool.push(in_idx);
                        }
                    }
                }
                for other_pos in 0..4 {
                    if other_pos == pos {
                        continue;
                    }
                    let other_sid = catalog.raw.t4_equips[cur_idx[other_pos] as usize]
                        .suit_id
                        .as_str();
                    if !other_sid.is_empty()
                        && let Some(sp) = univ.in_suit_pareto_idx_by_part.get(other_sid)
                    {
                        for &in_idx in &sp[pos] {
                            if !cand_pool.contains(&in_idx) {
                                cand_pool.push(in_idx);
                            }
                        }
                    }
                }

                let mut suit_change_trials: Vec<u16> = Vec::new();
                let mut same_suit_trials: Vec<(f64, u16)> = Vec::new();
                for cand_idx in cand_pool {
                    if cand_idx == orig_pos_idx {
                        continue;
                    }
                    let mut trial_idx = cur_idx;
                    trial_idx[pos] = cand_idx;
                    let t_suit = active_suit_of_indices(trial_idx);
                    if !satisfies_suit_lock(&cur_inputs[slot_idx], t_suit) {
                        continue;
                    }
                    let suit_adj = match t_suit {
                        Some(sid) => univ.suit_adj_by_id.get(sid).unwrap_or(&univ.no_suit_adj),
                        None => &univ.no_suit_adj,
                    };
                    let sum_v = add_vecs4(
                        &univ.all_piece_vecs[trial_idx[0] as usize],
                        &univ.all_piece_vecs[trial_idx[1] as usize],
                        &univ.all_piece_vecs[trial_idx[2] as usize],
                        &univ.all_piece_vecs[trial_idx[3] as usize],
                    );
                    let ev = eval_fast_tuple_sum(
                        &FastEvalCtx {
                            op,
                            has_multi_stance,
                            base: &fast_base,
                            sens: &ctx.slot_sens[slot_idx],
                            anomaly_procs: ctx.slot_anom[slot_idx],
                            role: ctx.roles[slot_idx],
                            team_total_damage: ctx.team_total_damage,
                        },
                        suit_adj,
                        &sum_v,
                    );
                    // Allow a bounded below-`req_eff` window (-25% charge eff) because slightly lower charge
                    // can let an `OnReady` Ultimate wait ~0.1-0.3s to catch an in-flight energy cue and drop
                    // true `required_eff`; `eval_fn` (`score_real_sim`) still enforces exact post-sim feasibility
                    // and tier charge cushion.
                    let min_trial_eff = if ctx.allow_below_req_eff {
                        1.0
                    } else if req_eff > 1.0005 {
                        (req_eff - 0.25).max(1.0)
                    } else {
                        1.0
                    };
                    if ev.ult_charge_eff + 1e-3 < min_trial_eff {
                        continue;
                    }
                    if let Some(rst) = force_st
                        && rst != StanceId::Default
                        && ev.stance_id != rst
                    {
                        continue;
                    }
                    if t_suit != cur_active_suit {
                        suit_change_trials.push(cand_idx);
                    } else {
                        same_suit_trials.push((ev.sens_score, cand_idx));
                    }
                }
                same_suit_trials.sort_by(|a, b| b.0.total_cmp(&a.0));

                let swaps = suit_change_trials
                    .into_iter()
                    .chain(same_suit_trials.into_iter().map(|(_, ci)| ci))
                    .map(|cand_idx| {
                        let mut trial = cur_idx;
                        trial[pos] = cand_idx;
                        trial
                    })
                    .collect();
                if try_swaps(slot_idx, cur_inputs, cur_idx, swaps) {
                    if pos == 2 {
                        acc1_changed = true;
                    }
                    improved_in_pass = true;
                }
            }
        }

        if !improved_in_pass {
            break;
        }
    }
}
