use rustc_hash::FxHashMap;

use super::planner::plan_and_simulate_standard;
use super::sim::SimSummary;
use super::{
    CombatSolveRequest, OP_JUE, PanelSpec, ROLE_BATTERY, ROLE_MAIN_DPS, ROLE_SUB_DPS, ROLE_SUPPORT,
    SUIT_ATB01, SUIT_USP02,
};

fn score_squad_eval(req: &CombatSolveRequest, panels: &[PanelSpec; 4], sim: &SimSummary) -> f64 {
    let n = req.slots.len().min(4);
    let carry_ult_fired = sim.ult_casts[req.primary_carry_slot] > 0;
    let mut met_thresholds = 0usize;
    let mut shortfall_penalty = 0.0;
    let mut excess_charge_penalty = 0.0;
    let mut arts_utility_bonus = 0.0;
    let mut usp02_cnt = 0usize;
    let mut atb01_cnt = 0usize;

    for i in 0..n {
        let p = &panels[i];
        if p.suit_code == SUIT_USP02 {
            usp02_cnt += 1;
        } else if p.suit_code == SUIT_ATB01 {
            atb01_cnt += 1;
        }

        let base_earned = (sim.base_usp[i] * 100.0).round() / 100.0;
        let req_eff = if base_earned > 0.5 {
            (((sim.ult_max[i] / base_earned - 1e-9) * 1000.0).ceil() / 1000.0).max(1.0)
        } else {
            1.0
        };

        let innate_eff_floor = req.slots[i]
            .candidates
            .iter()
            .filter(|c| c.charge_piece_mask == 0)
            .map(|c| c.panel.ult_charge_eff)
            .fold(f64::INFINITY, f64::min);
        let eff_floor = if innate_eff_floor.is_finite() {
            innate_eff_floor
        } else {
            1.0
        };

        let u_casts = sim.ult_casts[i];
        if p.ult_charge_eff + 1e-6 >= req_eff && u_casts > 0 {
            met_thresholds += 1;
            let excess = (p.ult_charge_eff - req_eff.max(eff_floor)).max(0.0);
            excess_charge_penalty += excess * 65_000.0;
        } else {
            let gap = (req_eff - p.ult_charge_eff).max(0.0);
            let w = if i == req.primary_carry_slot {
                6e7
            } else {
                1.2e7
            };
            shortfall_penalty += gap * w + if u_casts == 0 { 5e6 } else { 0.0 };
        }

        arts_utility_bonus += p.arts_intensity * 10.0
            + p.panel_atk * 1.2
            + if req.slots[i].op_code == OP_JUE && p.stance_is_will {
                p.will.min(640.0) * 40.0
            } else {
                0.0
            };
    }

    let dup_aura = (usp02_cnt.saturating_sub(1) + atb01_cnt.saturating_sub(1)) as f64 * 220_000.0;

    let burst_dps_bonus = if sim.duration_seconds > 1.0 {
        (sim.burst_damage / sim.duration_seconds.max(10.0)) * 35.0
    } else {
        0.0
    };

    (if carry_ult_fired { 1e9 } else { 0.0 }) + (met_thresholds as f64) * 2.5e7 - shortfall_penalty
        + sim.dps * 280.0
        + burst_dps_bonus
        - excess_charge_penalty
        - dup_aura
        + arts_utility_bonus
}

pub(super) fn solve_optimal_gear(req: &CombatSolveRequest) -> ([usize; 4], usize) {
    let n = req.slots.len().min(4);
    let mut slot_order = [0usize, 1, 2, 3];
    slot_order.sort_by_key(|&i| {
        if i >= n {
            99
        } else if i == req.primary_carry_slot {
            0
        } else {
            match req.slots[i].role {
                ROLE_SUB_DPS => 1,
                ROLE_BATTERY => 2,
                _ => 3,
            }
        }
    });

    let mut memo: FxHashMap<[u16; 4], f64> = FxHashMap::default();
    let mut sims_evaluated = 0usize;

    let mut eval_indices = |idxs: &[usize; 4]| -> f64 {
        let key = [
            idxs[0] as u16,
            idxs[1] as u16,
            idxs[2] as u16,
            idxs[3] as u16,
        ];
        if let Some(&sc) = memo.get(&key) {
            return sc;
        }
        let panels = [
            req.slots[0].candidates[idxs[0]].panel,
            req.slots[1.min(n - 1)].candidates[idxs[1]].panel,
            req.slots[2.min(n - 1)].candidates[idxs[2]].panel,
            req.slots[3.min(n - 1)].candidates[idxs[3]].panel,
        ];
        let sim = plan_and_simulate_standard(req, &panels, false, false);
        sims_evaluated += 1;
        let sc = score_squad_eval(req, &panels, &sim);
        memo.insert(key, sc);

        sc
    };

    // 4 Seeds: Support-Headroom, Zero-Charge Offense, Current/Recommended, and Carry Fast-Cycle Charge
    let mut seed_a = [0usize; 4];
    let mut seed_b = [0usize; 4];
    let mut seed_c = [0usize; 4];
    let mut seed_d = [0usize; 4];
    for i in 0..n {
        let len = req.slots[i].candidates.len();
        seed_c[i] = req.slots[i].current_cand_idx.min(len - 1);
        seed_a[i] = if i == req.primary_carry_slot {
            seed_c[i]
        } else {
            len - 1
        };
        let keep_chg = req.slots[i].role == ROLE_BATTERY
            || (req.slots[i].op_code == OP_JUE && req.slots[i].role == ROLE_SUPPORT);
        seed_b[i] = if keep_chg {
            ((len as f64 * 0.7) as usize).min(len - 1)
        } else {
            0
        };
        // Mid-charge seed explores 1-piece / 2-piece charge compression (fewer charge rounds -> higher DPS)
        seed_d[i] = ((len as f64 * 0.55) as usize).min(len - 1);
    }

    let mut best_global_idxs = seed_c;
    let mut best_global_score = f64::NEG_INFINITY;

    for seed in [seed_a, seed_b, seed_c, seed_d] {
        let mut cur = seed;
        let mut cur_sc = eval_indices(&cur);

        for _pass in 0..2 {
            let mut changed = false;
            for &s_idx in &slot_order {
                if s_idx >= n {
                    continue;
                }
                let c_len = req.slots[s_idx].candidates.len();
                if c_len <= 1 {
                    continue;
                }
                let mut best_c = cur[s_idx];
                let mut best_obj = f64::NEG_INFINITY;
                for c_idx in 0..c_len {
                    let mut trial = cur;
                    trial[s_idx] = c_idx;
                    let obj = eval_indices(&trial);
                    if obj > best_obj {
                        best_obj = obj;
                        best_c = c_idx;
                    }
                }
                if best_c != cur[s_idx] {
                    changed = true;
                    cur[s_idx] = best_c;
                }
                cur_sc = best_obj;
            }
            if !changed {
                break;
            }
        }

        // Joint 2-operator aura/offense pair-swap refinement
        if n >= 3 {
            for i in 0..n {
                for j in (i + 1)..n {
                    if req.slots[i].role == ROLE_MAIN_DPS && req.slots[j].role == ROLE_MAIN_DPS {
                        continue;
                    }
                    let ci_len = req.slots[i].candidates.len();
                    let cj_len = req.slots[j].candidates.len();
                    let step_i = (ci_len / 6).max(1);
                    let step_j = (cj_len / 6).max(1);
                    for ci in (0..ci_len).step_by(step_i) {
                        for cj in (0..cj_len).step_by(step_j) {
                            let mut trial = cur;
                            trial[i] = ci;
                            trial[j] = cj;
                            let obj = eval_indices(&trial);
                            if obj > cur_sc {
                                cur_sc = obj;
                                cur = trial;
                            }
                        }
                    }
                }
            }
        }

        if cur_sc > best_global_score {
            best_global_score = cur_sc;
            best_global_idxs = cur;
        }
    }

    (best_global_idxs, sims_evaluated)
}
