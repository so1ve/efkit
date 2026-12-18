use rustc_hash::FxHashSet;

use super::planner::{TeamContract, detect_contract, plan_and_simulate_standard};
use super::sim::{FastSimState, SimSummary, StepCompact};
use super::{
    ACT_ATTACK_CHAIN, ACT_BATTLE_SKILL, ACT_COMBO_SKILL, ACT_FIELD_PICKUP, ACT_LIINO_TOGGLE,
    ACT_PLUNGING_ATTACK, ACT_STANCE_CANCEL, ACT_ULTIMATE_P2, ACT_ULTIMATE_SKILL, ACT_WAIT_SP,
    CombatSolveRequest, ELEM_CRYST, ELEM_FIRE, OP_CAMILLE, OP_DAPAN, OP_GILBERTA, OP_JSSPSI,
    OP_JUE, OP_LAEVAT, OP_LASTRITE, OP_LIINO, OP_MIFU, OP_MIMINO, OP_POGRANI, OP_ROSSI,
    OP_SWEETPIE, OP_TANGTANG, OP_WULFGARD, OP_YVONNE, OP_ZHUANG, PH_BURST, PH_CHARGE, PH_READY,
    PH_SETUP, PanelSpec, ROLE_BATTERY, ROLE_SUPPORT, SP_NATURAL_REGEN_PER_SEC, TAG_FIRE_INFLICT,
    TAG_NATURAL_INFLICT, TAG_PULSE_INFLICT, ULT_ALIGN_BURST, ULT_ASAP,
};

#[derive(Clone)]
struct BeamNode {
    rt: FastSimState,
    steps: Vec<StepCompact>,
    burst_armed: bool,
    primary_ult_fired: bool,
    cur_round: u8,
    steps_in_round: u8,
    optimistic_score: f64,
}

fn state_dedup_signature(node: &BeamNode, n: usize) -> u64 {
    let rt = &node.rt;
    let t_b = (rt.t * 2.0) as u64 & 0x1FF;
    let sp_b = (rt.sp / 15.0) as u64 & 0x1F;
    let inf_b = ((rt.inflict_elem as u64 & 0x7) << 3) | (rt.inflict_stacks as u64 & 0x7);
    let stk_b = ((rt.zhuang_swords as u64 & 0xF) << 8)
        | ((rt.laevat_molten as u64 & 0x7) << 5)
        | ((rt.tang_vortex as u64 & 0x3) << 3)
        | (rt.armor_break_stacks as u64 & 0x7);
    let mut ult_b = 0u64;
    for i in 0..n {
        let q = ((rt.ult_energy[i] / rt.ult_max[i].max(1.0)) * 7.0) as u64 & 0x7;
        ult_b |= q << (i * 3);
        if rt.ult_casts[i] > 0 {
            ult_b |= 1 << (12 + i);
        }
    }
    let flags = u64::from(node.burst_armed)
        | (u64::from(node.primary_ult_fired) << 1)
        | (u64::from(rt.jsspsi_ink_until > rt.t) << 2)
        | (u64::from(rt.lastrite_infusion_until > rt.t) << 3)
        | (u64::from(rt.tang_graphic_until > rt.t) << 4)
        | (u64::from(rt.jue_array_until > rt.t) << 5)
        | (u64::from(rt.yvonne_ult_until > rt.t) << 6)
        | (u64::from(rt.rossi_combo2_until > rt.t) << 7)
        | (u64::from(rt.minghe_enhanced_until > rt.t) << 8)
        | ((rt.mifu_stage as u64 & 0x3) << 9);

    t_b | (sp_b << 9) | (inf_b << 14) | (stk_b << 20) | (ult_b << 32) | (flags << 48)
}

pub(super) fn action_kind_str(k: u8) -> &'static str {
    match k {
        ACT_ATTACK_CHAIN => "attack_chain",
        ACT_PLUNGING_ATTACK => "plunging_attack",
        ACT_BATTLE_SKILL => "battle_skill",
        ACT_LIINO_TOGGLE => "liino_toggle",
        ACT_STANCE_CANCEL => "stance_cancel",
        ACT_COMBO_SKILL => "combo_skill",
        ACT_ULTIMATE_SKILL => "ultimate_skill",
        ACT_ULTIMATE_P2 => "ultimate_p2",
        ACT_FIELD_PICKUP => "field_pickup",
        _ => "wait_sp",
    }
}

pub(super) fn phase_str(p: u8) -> &'static str {
    match p {
        PH_READY => "ready",
        PH_SETUP => "setup",
        PH_BURST => "burst",
        _ => "charge",
    }
}

pub(super) fn beam_search_optimal_rotation(
    req: &CombatSolveRequest,
    panels: &[PanelSpec; 4],
    hot: bool,
) -> (SimSummary, usize) {
    let baseline = plan_and_simulate_standard(req, panels, hot, true);
    let n = req.slots.len().min(4);
    let beam_width = if req.beam_width > 0 {
        req.beam_width.clamp(16, 128)
    } else {
        64
    };
    let contract = detect_contract(req, panels);

    let find_slot = |code: u8| req.slots.iter().position(|s| s.op_code == code);
    let lastrite_slot = find_slot(OP_LASTRITE);
    let tang_slot = find_slot(OP_TANGTANG);
    let jue_slot = find_slot(OP_JUE);
    let zhuang_slot = find_slot(OP_ZHUANG);
    let laevat_slot = find_slot(OP_LAEVAT);
    let yvonne_slot = find_slot(OP_YVONNE);
    let sweetpie_slot = find_slot(OP_SWEETPIE);
    let camille_slot = find_slot(OP_CAMILLE);
    let liino_slot = find_slot(OP_LIINO);
    let is_jue_will = jue_slot.map(|j| panels[j].stance_is_will).unwrap_or(false);
    let jsspsi_battle_elem = if req.slots[0].element == ELEM_FIRE {
        ELEM_FIRE
    } else {
        ELEM_CRYST
    };

    let single_cycle = req.horizon_seconds <= 0.0;
    let max_t = if single_cycle {
        (baseline.duration_seconds + 6.0).min(78.0)
    } else {
        req.horizon_seconds
    };

    let eval_terminal_obj = |dps: f64, _total_dmg: f64, burst_dmg: f64, heavies: u8| -> f64 {
        dps * 280.0 + burst_dmg * 0.12 - (heavies as f64) * 15_000.0
    };

    let baseline_heavies = baseline
        .steps
        .iter()
        .filter(|s| s.kind == ACT_ATTACK_CHAIN)
        .count() as u8;
    let mut best_terminal_obj = eval_terminal_obj(
        baseline.dps,
        baseline.total_damage,
        baseline.burst_damage,
        baseline_heavies,
    );
    let mut best_summary: Option<SimSummary> = None;
    let mut nodes_visited = 0usize;

    let init_rt = FastSimState::new(req, panels, hot);
    let mut beam = vec![BeamNode {
        rt: init_rt,
        steps: Vec::with_capacity(44),
        burst_armed: hot,
        primary_ult_fired: false,
        cur_round: 1,
        steps_in_round: 0,
        optimistic_score: 0.0,
    }];

    for _depth in 0..46 {
        if beam.is_empty() {
            break;
        }
        let mut next_candidates: Vec<BeamNode> = Vec::with_capacity(beam.len() * 4);

        for node in &beam {
            let rt = &node.rt;
            if rt.t >= max_t {
                continue;
            }
            let driver = if let Some(ls) = laevat_slot.filter(|_| rt.laevat_ult_until > rt.t) {
                ls
            } else if let Some(zs) = zhuang_slot.filter(|_| rt.zhuang_ult_until > rt.t) {
                zs
            } else if let Some(ys) =
                yvonne_slot.filter(|_| rt.yvonne_ult_until > rt.t || rt.yvonne_instant_heavy)
            {
                ys
            } else {
                req.main_control_slot.min(n - 1)
            };

            let mut branch_actions: Vec<(usize, u8, u8, Option<f64>)> = Vec::with_capacity(8);

            if let Some(js) = jue_slot {
                if req.micro.jue_prison_pull_and_detonate && rt.jue_p2_ready {
                    branch_actions.push((js, ACT_ULTIMATE_P2, PH_BURST, None));
                }
            }
            if branch_actions.is_empty() {
                if let Some(cs) = camille_slot {
                    if req.micro.early_bomb_and_derived_tech && rt.camille_hunt_until > rt.t {
                        branch_actions.push((
                            cs,
                            ACT_BATTLE_SKILL,
                            if node.burst_armed {
                                PH_BURST
                            } else {
                                PH_CHARGE
                            },
                            None,
                        ));
                    }
                }
            }

            if branch_actions.is_empty() {
                if req.micro.tang_plunge_detonate && rt.tang_graphic_until > rt.t {
                    branch_actions.push((
                        driver,
                        ACT_PLUNGING_ATTACK,
                        if node.burst_armed {
                            PH_BURST
                        } else {
                            PH_CHARGE
                        },
                        None,
                    ));
                }

                let mut any_non_hold_combo = false;
                for i in 0..n {
                    if rt.check_combo_ready(i, req, panels) {
                        let ph = if node.burst_armed {
                            PH_SETUP
                        } else {
                            PH_CHARGE
                        };
                        branch_actions.push((i, ACT_COMBO_SKILL, ph, None));
                        let opc = req.slots[i].op_code;
                        let can_hold_for_more_stacks = (opc == OP_LASTRITE
                            && rt.inflict_stacks < 4)
                            || (opc == OP_JSSPSI && rt.inflict_stacks > 0 && rt.inflict_stacks < 4)
                            || (opc == OP_YVONNE
                                && rt.inflict_stacks < 4
                                && rt.frozen_until <= rt.t)
                            || (opc == OP_ROSSI
                                && rt.rossi_combo2_until > rt.t
                                && rt.inflict_stacks > 0
                                && rt.inflict_stacks < 4)
                            || ((opc == OP_POGRANI || opc == OP_DAPAN)
                                && rt.armor_break_stacks < 4);
                        if !can_hold_for_more_stacks {
                            any_non_hold_combo = true;
                        }
                    }
                }

                if !any_non_hold_combo {
                    let carry_ult_ready = rt.ult_energy[req.primary_carry_slot]
                        >= rt.ult_max[req.primary_carry_slot] - 1e-6
                        && rt.ult_cd_ready_at[req.primary_carry_slot] <= rt.t;
                    let align_allies_ready = (0..n).all(|i| {
                        if i == req.primary_carry_slot || req.slots[i].ult_rule != ULT_ALIGN_BURST {
                            return true;
                        }
                        let frac = rt.ult_energy[i] / rt.ult_max[i].max(1.0);
                        rt.ult_casts[i] > 0 || frac >= 1.0 - 1e-6 || frac < 0.72
                    });
                    let open_burst_window = node.burst_armed
                        || (carry_ult_ready && (align_allies_ready || rt.t >= 44.0));
                    let any_ready_support_ult = (0..n).any(|i| {
                        i != req.primary_carry_slot
                            && (req.slots[i].role == ROLE_SUPPORT
                                || req.slots[i].role == ROLE_BATTERY)
                            && !(contract == TeamContract::JueWisdCorrupt
                                && !node.primary_ult_fired
                                && req.slots[i].op_code == OP_GILBERTA)
                            && req.slots[i].ult_rule == ULT_ALIGN_BURST
                            && rt.ult_energy[i] >= rt.ult_max[i] - 1e-6
                            && rt.ult_cd_ready_at[i] <= rt.t
                    });

                    for i in 0..n {
                        let u_ready = rt.ult_energy[i] >= rt.ult_max[i] - 1e-6
                            && rt.ult_cd_ready_at[i] <= rt.t;
                        if !u_ready {
                            continue;
                        }
                        if i == req.primary_carry_slot && any_ready_support_ult {
                            continue;
                        }
                        if open_burst_window || req.slots[i].ult_rule == ULT_ASAP {
                            let ph = if i == req.primary_carry_slot {
                                PH_BURST
                            } else if open_burst_window {
                                PH_SETUP
                            } else {
                                PH_CHARGE
                            };
                            branch_actions.push((i, ACT_ULTIMATE_SKILL, ph, None));
                        }
                    }

                    for i in 0..n {
                        let op = &req.slots[i];
                        let opc = op.op_code;
                        let needed = if opc == OP_LIINO {
                            25.0
                        } else if opc == OP_MIFU && rt.mifu_stage > 1 && rt.mifu_stage_until > rt.t
                        {
                            50.0
                        } else if opc == OP_ZHUANG
                            && rt.zhuang_ult_until > rt.t
                            && rt.zhuang_free_battle_ready
                        {
                            0.0
                        } else {
                            100.0
                        };
                        if rt.sp < needed {
                            continue;
                        }
                        if opc == OP_MIMINO && rt.mimino_unit_until > rt.t {
                            continue;
                        }
                        if opc == OP_LIINO
                            && (rt.liino_singing_until > rt.t || rt.liino_high_song_until > rt.t)
                        {
                            continue;
                        }
                        if opc == OP_JSSPSI && rt.jsspsi_ink_until > rt.t {
                            continue;
                        }
                        if opc == OP_LASTRITE && rt.lastrite_infusion_until > rt.t {
                            continue;
                        }
                        if opc == OP_WULFGARD
                            && (contract == TeamContract::FireMolten
                                || op.role == ROLE_SUPPORT
                                || op.role == ROLE_BATTERY)
                            && (rt.burning_until > rt.t || rt.conduct_until > rt.t)
                        {
                            continue;
                        }
                        if opc == OP_JUE
                            && is_jue_will
                            && contract != TeamContract::NaturalBurst
                            && contract != TeamContract::General
                        {
                            continue;
                        }
                        if contract == TeamContract::CrystStack && rt.inflict_elem == ELEM_CRYST {
                            let non_cryst = if opc == OP_JSSPSI {
                                jsspsi_battle_elem != ELEM_CRYST
                            } else {
                                (op.battle_tags_mask
                                    & (TAG_FIRE_INFLICT | TAG_PULSE_INFLICT | TAG_NATURAL_INFLICT))
                                    != 0
                                    || opc == OP_JUE
                            };
                            if non_cryst {
                                continue;
                            }
                        }
                        let ph = if open_burst_window {
                            if node.primary_ult_fired {
                                PH_BURST
                            } else {
                                PH_SETUP
                            }
                        } else {
                            PH_CHARGE
                        };
                        branch_actions.push((i, ACT_BATTLE_SKILL, ph, None));
                    }

                    let tactical_heavy = rt.lastrite_infusion_until > rt.t
                        || rt.yvonne_ult_until > rt.t
                        || rt.yvonne_instant_heavy
                        || rt.xaihi_crystal_charges > 0
                        || (rt.jue_array_until > rt.t && rt.jue_cluster_hits < 2)
                        || rt.laevat_ult_until > rt.t
                        || (contract == TeamContract::FireMolten
                            && rt.inflict_elem == ELEM_FIRE
                            && rt.inflict_stacks >= 1)
                        || (contract == TeamContract::PulseConduct && rt.conduct_until <= rt.t)
                        || (contract == TeamContract::CrystFreeze && rt.frozen_until > rt.t)
                        || (contract == TeamContract::PhysicalBreak
                            && (rt.fracture_until > rt.t || rt.has_phys_vuln()));
                    let last_was_heavy = node
                        .steps
                        .last()
                        .map(|s| s.kind == ACT_ATTACK_CHAIN)
                        .unwrap_or(false);
                    if tactical_heavy
                        || (!last_was_heavy && rt.sp < 85.0 && contract != TeamContract::CrystStack)
                    {
                        let ph = if node.burst_armed {
                            if node.primary_ult_fired {
                                PH_BURST
                            } else {
                                PH_SETUP
                            }
                        } else {
                            PH_CHARGE
                        };
                        branch_actions.push((driver, ACT_ATTACK_CHAIN, ph, None));
                    }

                    let last_was_wait = node
                        .steps
                        .last()
                        .map(|s| s.kind == ACT_WAIT_SP)
                        .unwrap_or(false);
                    if !last_was_wait {
                        if rt.sp < 100.0 {
                            let w_sp = ((100.0 - rt.sp) / SP_NATURAL_REGEN_PER_SEC + 0.08).max(0.5);
                            let ph = if node.burst_armed {
                                PH_SETUP
                            } else {
                                PH_CHARGE
                            };
                            branch_actions.push((driver, ACT_WAIT_SP, ph, Some(w_sp)));
                        }
                        if contract == TeamContract::CrystStack
                            && !node.burst_armed
                            && rt.sp >= 100.0
                            && rt.jsspsi_ink_until > rt.t
                        {
                            let ink_rem = rt.jsspsi_ink_until - rt.t;
                            if (0.5..=6.5).contains(&ink_rem) && rt.t + ink_rem < max_t - 4.0 {
                                branch_actions.push((
                                    driver,
                                    ACT_WAIT_SP,
                                    PH_CHARGE,
                                    Some(ink_rem + 0.1),
                                ));
                            }
                        }
                    }

                    if let Some(lns) = liino_slot {
                        if req.micro.liino_toggle_charge
                            && rt.sp >= 25.0
                            && rt.liino_toggle_cd_until <= rt.t
                        {
                            branch_actions.push((lns, ACT_LIINO_TOGGLE, PH_CHARGE, None));
                        }
                    }
                }
            }

            for (slot, kind, phase, wait_opt) in branch_actions {
                nodes_visited += 1;
                let mut next_rt = *rt;
                let next_burst_armed = node.burst_armed
                    || phase == PH_SETUP
                    || phase == PH_BURST
                    || (kind == ACT_ULTIMATE_SKILL && req.slots[slot].ult_rule != ULT_ASAP);
                let next_primary_fired = node.primary_ult_fired
                    || (kind == ACT_ULTIMATE_SKILL && slot == req.primary_carry_slot);
                let prev_molten = next_rt.laevat_molten;
                let sc = StepCompact {
                    slot: slot as u8,
                    kind,
                    phase,
                    round_idx: if next_burst_armed { 0 } else { node.cur_round },
                    wait_tenths: wait_opt
                        .map(|w| (w * 10.0).round().max(4.0) as u16)
                        .unwrap_or(0),
                };
                next_rt.exec_step(
                    sc,
                    req,
                    panels,
                    zhuang_slot,
                    tang_slot,
                    lastrite_slot,
                    sweetpie_slot.is_some(),
                );
                let mut next_cur_round = node.cur_round;
                let mut next_steps_in_round = node.steps_in_round.saturating_add(1);
                if !next_burst_armed {
                    let opc = req.slots[slot].op_code;
                    let hit_milestone = match contract {
                        TeamContract::CrystStack => opc == OP_LASTRITE && kind == ACT_COMBO_SKILL,
                        TeamContract::FireMolten => {
                            opc == OP_LAEVAT
                                && kind == ACT_BATTLE_SKILL
                                && prev_molten >= 4
                                && next_rt.laevat_molten == 0
                        }
                        TeamContract::PulseConduct => {
                            opc == OP_ZHUANG
                                && kind == ACT_BATTLE_SKILL
                                && (next_rt.zhuang_swords == 4 || next_rt.zhuang_swords >= 9)
                        }
                        TeamContract::CrystFreeze => opc == OP_YVONNE && kind == ACT_COMBO_SKILL,
                        _ => next_steps_in_round >= 8,
                    };
                    if hit_milestone && next_cur_round < 6 {
                        next_cur_round += 1;
                        next_steps_in_round = 0;
                    }
                }
                let mut next_steps = node.steps.clone();
                next_steps.push(sc);

                let all_align_ults_done = next_primary_fired
                    && (0..n).all(|i| {
                        req.slots[i].ult_rule != ULT_ALIGN_BURST || next_rt.ult_casts[i] > 0
                    })
                    && (next_rt.jue_array_until <= next_rt.t
                        || !req.micro.jue_prison_pull_and_detonate)
                    && next_rt.tang_graphic_until <= next_rt.t
                    && next_rt.laevat_ult_until <= next_rt.t + 0.5
                    && next_rt.yvonne_ult_until <= next_rt.t + 0.2
                    && next_rt.zhuang_ult_until <= next_rt.t + 17.0;

                if (single_cycle && all_align_ults_done)
                    || (!single_cycle && next_rt.t >= max_t - 0.5)
                {
                    let mut fin_rt = next_rt;
                    let rem_ink = fin_rt.settle_expired_ink(true) + fin_rt.jsspsi_settled_true_dmg;
                    fin_rt.total_damage += rem_ink;
                    if next_burst_armed {
                        fin_rt.burst_damage += rem_ink;
                    }
                    let dur = fin_rt.t.max(1.0);
                    let dps = fin_rt.total_damage / dur;
                    let term_obj = eval_terminal_obj(
                        dps,
                        fin_rt.total_damage,
                        fin_rt.burst_damage,
                        fin_rt.heavy_count,
                    );
                    if term_obj > best_terminal_obj * 1.002 {
                        best_terminal_obj = term_obj;
                        best_summary = Some(SimSummary {
                            total_damage: fin_rt.total_damage,
                            burst_damage: fin_rt.burst_damage,
                            dps,
                            duration_seconds: dur,
                            base_usp: fin_rt.base_usp_in_charge,
                            ult_max: fin_rt.ult_max,
                            ult_casts: fin_rt.ult_casts,
                            steps: next_steps,
                        });
                    }
                    continue;
                }

                let mut energy_prog = 0.0;
                for i in 0..n {
                    let frac = (next_rt.ult_energy[i] / next_rt.ult_max[i].max(1.0)).min(1.0);
                    let w = if i == req.primary_carry_slot {
                        340_000.0
                    } else {
                        110_000.0
                    };
                    energy_prog += if next_rt.ult_casts[i] > 0 {
                        w
                    } else {
                        frac * w
                    };
                }
                let stack_prog = (next_rt.zhuang_swords as f64) * 28_000.0
                    + (next_rt.laevat_molten as f64) * 32_000.0
                    + (next_rt.yvonne_ult_stacks as f64) * 18_000.0
                    + (next_rt.minghe_yinlei_stacks as f64) * 22_000.0
                    + (next_rt.inflict_stacks as f64) * 16_000.0;
                let time_cost = next_rt.t * 24_000.0 + (next_rt.heavy_count as f64) * 14_000.0;
                let opt_sc = next_rt.total_damage + energy_prog + stack_prog - time_cost;

                next_candidates.push(BeamNode {
                    rt: next_rt,
                    steps: next_steps,
                    burst_armed: next_burst_armed,
                    primary_ult_fired: next_primary_fired,
                    cur_round: next_cur_round,
                    steps_in_round: next_steps_in_round,
                    optimistic_score: opt_sc,
                });
            }
        }

        next_candidates.sort_by(|a, b| {
            b.optimistic_score
                .partial_cmp(&a.optimistic_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        beam.clear();
        let mut seen_sigs = FxHashSet::default();
        for cand in next_candidates {
            let sig = state_dedup_signature(&cand, n);
            if seen_sigs.insert(sig) {
                beam.push(cand);
                if beam.len() >= beam_width {
                    break;
                }
            }
        }
    }

    (best_summary.unwrap_or(baseline), nodes_visited)
}
