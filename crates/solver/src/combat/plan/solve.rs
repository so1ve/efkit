use rustc_hash::FxHashMap;

use crate::combat::api::{
    ChargeStatusKind, CombatReplayV2Request, CombatReplayV2Response, CombatSolveV2Request,
    CombatSolveV2Response, CueConditionKind, GearScope, InstructionActionKind, ProgramInstruction,
    ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput, TierKey, TierSolutionReport,
};
use crate::combat::build::domain::{SlotGearCandidate, build_slot_gear_domain};
use crate::combat::build::panel::{collect_team_panel_auras, compute_squad_panels};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::scheduler::execute_program;
use crate::combat::engine::world::{PreCompiledSquadTemplate, compile_squad_static};
use crate::combat::plan::contract::{
    SquadContractGraph, resolve_squad_roles, select_controller_candidates,
};
use crate::combat::plan::energy::compute_slot_charge_reports;
use crate::combat::plan::loop_synth::{
    generate_candidate_programs, sanitize_candidate_via_dry_run,
};
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::trace::build_tier_solution_report;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OptCacheKey {
    ctrl_slot: u8,
    stance_mask: u8,
    cushion_milli: u16,
    sig: Vec<(
        u8,
        InstructionActionKind,
        Option<String>,
        CueConditionKind,
        u8,
    )>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct QuickSimCacheKey {
    seed_idx: u8,
    ctrl_slot: u8,
    sig: Vec<(
        u8,
        InstructionActionKind,
        Option<String>,
        CueConditionKind,
        u8,
    )>,
}

#[derive(Clone, Copy, Debug)]
struct QuickSimSummary {
    total_damage: f64,
    elapsed_ms: u64,
    button_press_count: u32,
    ult_casts: [u32; 4],
    start_plus_flat: [i64; 4],
    total_base: [i64; 4],
    ult_cost: [i64; 4],
}

fn tier_charge_cushion(tier: TierKey) -> f64 {
    match tier {
        TierKey::Easy => 0.06,
        TierKey::Standard | TierKey::Limit => 0.0,
    }
}

fn build_prog_sig(
    prog: &[ProgramInstruction],
) -> Vec<(
    u8,
    InstructionActionKind,
    Option<String>,
    CueConditionKind,
    u8,
)> {
    prog.iter()
        .map(|p| (p.slot, p.action, p.form_id.clone(), p.cue, p.cue_value))
        .collect()
}

/// Coordinate-ascent joint loadout optimizer for a given `(program, controller_slot)`:
/// 1. Uses precompiled `PreCompiledSquadTemplate` so gear evaluations never re-compile operator kits.
/// 2. Preserves each slot's stance (`阵诀 意` vs `阵诀 智`) matching the seed that synthesized `raw_program`.
/// 3. Pre-seeds exact `SpendInterval` charge thresholds + tier cushion, runs coordinate ascent,
///    and trims wasted excess charge once all scheduled Ultimates fire cleanly.
#[allow(clippy::too_many_arguments)]
fn optimize_gear_for_program(
    catalog: &CombatCatalogIndex,
    squad_template: &PreCompiledSquadTemplate,
    incumbent_inputs: &[SlotLoadoutInput],
    domains: &[Vec<SlotGearCandidate>],
    target: &crate::combat::api::TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    controller_slot: u8,
    raw_program: &[ProgramInstruction],
    charge_cushion: f64,
    sims_counter: &mut u32,
) -> (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64) {
    let mut best_inputs = incumbent_inputs.to_vec();

    // Step 1: Dry-run on incumbent inputs to inspect SpendInterval base energy & charge requirements
    let inc_panels = compute_squad_panels(catalog, &best_inputs);
    let seed_stances: [Option<String>; 4] = std::array::from_fn(|idx| {
        inc_panels
            .get(idx)
            .and_then(|p| p.as_ref())
            .and_then(|p| p.report.active_stance.clone())
    });
    let inc_squad = squad_template.instantiate(&best_inputs, &inc_panels);
    let inc_graph = SquadContractGraph::build(&inc_squad, &best_inputs);

    *sims_counter += 1;
    let probe_sim = execute_program(
        &inc_squad,
        target,
        scenario,
        horizon_ms,
        controller_slot,
        raw_program,
        false,
    );
    let probe_charge =
        compute_slot_charge_reports(&inc_squad, &probe_sim.world, &inc_graph, scenario);

    let scheduled_ult_dense: Vec<usize> = inc_squad
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            raw_program.iter().any(|inst| {
                inst.action == InstructionActionKind::Ultimate
                    && (inst.matches_operator(&s.operator_id, &s.operator_name)
                        || inst.slot == s.slot)
            })
        })
        .map(|(d_idx, _)| d_idx)
        .collect();

    let matches_seed_stance = |slot_idx: usize, cand: &SlotGearCandidate| -> bool {
        match seed_stances.get(slot_idx).and_then(|s| s.as_deref()) {
            Some(req_st) => cand.panel.report.active_stance.as_deref() == Some(req_st),
            None => true,
        }
    };

    // Pre-seed EVERY slot with the highest-damage-proxy stance-consistent candidate meeting `req_eff + cushion`
    let mut slot_min_req_eff = [1.0_f64; 4];
    for (dense_idx, s) in inc_squad.iter().enumerate() {
        let slot_idx = s.slot as usize;
        let Some(dom) = domains.get(slot_idx) else {
            continue;
        };
        if dom.len() <= 1 {
            continue;
        }
        let sw = &probe_sim.world.slots[dense_idx];
        let raw_req_eff = if let Some(cr) = probe_charge.get(dense_idx)
            && !sw.completed_intervals.is_empty()
        {
            cr.required_eff
        } else if scheduled_ult_dense.contains(&dense_idx) && scenario == ScenarioMode::Sustained {
            let needed_milli =
                (sw.ult_cost_milli - sw.spend_acc.start_milli - sw.spend_acc.flat_milli).max(0);
            let base_milli = sw.spend_acc.total_base_milli();
            if needed_milli == 0 {
                1.0
            } else if base_milli > 0 {
                ((needed_milli as f64) / (base_milli as f64)).max(1.0)
            } else {
                9.99
            }
        } else {
            1.0
        };
        slot_min_req_eff[slot_idx] = raw_req_eff;
        let req_eff = if raw_req_eff > 1.0005 {
            raw_req_eff + charge_cushion
        } else {
            1.0
        };
        let seed_wpn_id = incumbent_inputs[slot_idx].weapon_id.as_str();
        let seed_is_jet = inc_panels
            .get(slot_idx)
            .and_then(|p| p.as_ref())
            .is_some_and(|p| {
                p.weapon_passive.kind == crate::combat::equipment::weapons::WeaponProcKind::Jet
            });
        let pick_preseed = |require_same_wpn: bool| -> Option<&SlotGearCandidate> {
            dom.iter()
                .filter(|c| {
                    matches_seed_stance(slot_idx, c)
                        && c.panel.report.ult_charge_eff + 1e-4 >= req_eff
                        && (!require_same_wpn || c.loadout.weapon_id == seed_wpn_id)
                })
                .max_by(|a, b| {
                    a.damage_proxy
                        .total_cmp(&b.damage_proxy)
                        .then_with(|| b.charge_pieces.cmp(&a.charge_pieces))
                })
        };
        if seed_is_jet {
            if let Some(best_jet) = pick_preseed(true).or_else(|| {
                dom.iter()
                    .filter(|c| {
                        matches_seed_stance(slot_idx, c)
                            && c.panel.weapon_passive.kind
                                == crate::combat::equipment::weapons::WeaponProcKind::Jet
                    })
                    .max_by(|a, b| {
                        a.panel
                            .report
                            .ult_charge_eff
                            .total_cmp(&b.panel.report.ult_charge_eff)
                            .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                    })
            }) {
                best_inputs[slot_idx] = best_jet.loadout.clone();
            }
        } else if let Some(best_c) = pick_preseed(false) {
            best_inputs[slot_idx] = best_c.loadout.clone();
        } else if let Some(max_chg) = dom
            .iter()
            .filter(|c| matches_seed_stance(slot_idx, c))
            .max_by(|a, b| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
                    .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
            })
        {
            best_inputs[slot_idx] = max_chg.loadout.clone();
        }
    }

    let count_ults_fired = |sq: &[crate::combat::engine::world::SquadSlotStatic],
                            inputs_ref: &[SlotLoadoutInput],
                            sim: &crate::combat::engine::scheduler::SimulationResult|
     -> (bool, u8) {
        if scenario != ScenarioMode::Sustained {
            return (true, scheduled_ult_dense.len() as u8);
        }
        let g = SquadContractGraph::build(sq, inputs_ref);
        let crs = if charge_cushion > 1e-4 {
            Some(compute_slot_charge_reports(sq, &sim.world, &g, scenario))
        } else {
            None
        };
        let slot_meets_cushion = |d_idx: usize| -> bool {
            let Some(ref reports) = crs else {
                return true;
            };
            let Some(cr) = reports.get(d_idx) else {
                return true;
            };
            if cr.required_eff <= 1.0005 {
                return true;
            }
            cr.actual_eff + 1e-4 >= cr.required_eff + charge_cushion
        };
        let primary_ok = sq.iter().enumerate().all(|(idx, s)| {
            s.role != ResolvedRole::PrimaryCore
                || !g.has_ult_role(idx as u8)
                || (sim.world.slots[idx].stats.ult_casts > 0 && slot_meets_cushion(idx))
        });
        let fired_cnt = scheduled_ult_dense
            .iter()
            .filter(|&&d_idx| {
                sim.world
                    .slots
                    .get(d_idx)
                    .is_some_and(|w| w.stats.ult_casts > 0)
                    && slot_meets_cushion(d_idx)
            })
            .count() as u8;
        let all_scheduled_ok = primary_ok && (fired_cnt as usize == scheduled_ult_dense.len());
        (all_scheduled_ok, if primary_ok { fired_cnt } else { 0 })
    };

    let eval_clean = |inputs: &[SlotLoadoutInput],
                      sims: &mut u32|
     -> (Vec<ProgramInstruction>, (bool, u8), f64) {
        let panels = compute_squad_panels(catalog, inputs);
        let sq = squad_template.instantiate(inputs, &panels);
        *sims += 1;
        let (clean_prog, sim) = sanitize_candidate_via_dry_run(
            &sq,
            target,
            scenario,
            horizon_ms,
            controller_slot,
            raw_program.to_vec(),
        );
        let uf = count_ults_fired(&sq, inputs, &sim);
        let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        let dps = sim.world.total_damage / el_sec;
        (clean_prog, uf, dps)
    };

    let (mut best_prog, mut best_uf, mut best_dps) = eval_clean(&best_inputs, sims_counter);

    // Coordinate ascent across unlocked slots (PureSupport / SubCore slots first so team auras settle before PrimaryCore!)
    let mut slot_order: Vec<usize> = (0..best_inputs.len().min(4)).collect();
    slot_order.sort_by_key(|&idx| {
        match inc_squad
            .iter()
            .find(|s| s.slot as usize == idx)
            .map(|s| s.role)
        {
            Some(ResolvedRole::PureSupport) => 0,
            Some(ResolvedRole::SubCore) => 1,
            _ => 2,
        }
    });

    let is_better = |uf: (bool, u8),
                     dps: f64,
                     cand_chg: u8,
                     cur_uf: (bool, u8),
                     cur_dps: f64,
                     cur_chg: u8|
     -> bool {
        if uf != cur_uf {
            uf > cur_uf
        } else if (dps - cur_dps).abs() <= 1.0 {
            cand_chg < cur_chg && dps + 0.2 >= cur_dps
        } else {
            dps > cur_dps + 1.0
        }
    };

    for &slot_idx in &slot_order {
        let dom = &domains[slot_idx];
        if dom.len() <= 1 {
            continue;
        }
        let mut cur_chg_pieces = dom
            .iter()
            .find(|c| {
                c.loadout.weapon_id == best_inputs[slot_idx].weapon_id
                    && c.loadout.equip_ids == best_inputs[slot_idx].equip_ids
            })
            .map(|c| c.charge_pieces)
            .unwrap_or(4);
        let mut trial_inputs = best_inputs.clone();
        let mut base_panels_cur = compute_squad_panels(catalog, &best_inputs);

        // Focus coordinate ascent on stance-matched candidates meeting `[min_req - 5%]`
        // (top representatives per `(weapon, suit)` regime + top high-charge safety options, <= 9 per slot).
        let raw_min = slot_min_req_eff[slot_idx];
        let eff_floor = if raw_min < 5.0 {
            let target_min = if raw_min > 1.0005 {
                raw_min + charge_cushion
            } else {
                raw_min
            };
            (target_min - 0.05).max(0.99)
        } else {
            0.99
        };
        let stance_cands: Vec<&SlotGearCandidate> = dom
            .iter()
            .filter(|c| matches_seed_stance(slot_idx, c))
            .collect();
        let mut band_cands: Vec<&SlotGearCandidate> = stance_cands
            .iter()
            .copied()
            .filter(|c| c.panel.report.ult_charge_eff + 1e-4 >= eff_floor)
            .collect();
        if band_cands.is_empty() {
            band_cands.clone_from(&stance_cands);
        }
        band_cands.sort_by(|a, b| b.damage_proxy.total_cmp(&a.damage_proxy));

        let mut pruned_dom: Vec<&SlotGearCandidate> = Vec::with_capacity(10);
        let mut seen_suits: Vec<crate::combat::equipment::suits::SuitProcKind> =
            Vec::with_capacity(9);
        // Guarantee team-aura suits (`长息`, `拓荒`) are always tested on non-primary slots!
        let slot_role = inc_squad
            .iter()
            .find(|s| s.slot as usize == slot_idx)
            .map(|s| s.role)
            .unwrap_or(ResolvedRole::SubCore);
        if slot_role != ResolvedRole::PrimaryCore {
            for aura_sk in [
                crate::combat::equipment::suits::SuitProcKind::Changxi,
                crate::combat::equipment::suits::SuitProcKind::Tuohuang,
            ] {
                if let Some(&c) = band_cands
                    .iter()
                    .find(|c| c.panel.suit_passive.kind == aura_sk)
                {
                    seen_suits.push(aura_sk);
                    pruned_dom.push(c);
                }
            }
        }
        let regime_cap = if slot_role == ResolvedRole::PrimaryCore {
            7
        } else {
            6
        };
        for &c in &band_cands {
            if pruned_dom.len() >= regime_cap {
                break;
            }
            let sk = c.panel.suit_passive.kind;
            if !seen_suits.contains(&sk) {
                seen_suits.push(sk);
                pruned_dom.push(c);
            }
        }
        let mut seen_wpn_suits: Vec<(&str, crate::combat::equipment::suits::SuitProcKind)> =
            pruned_dom
                .iter()
                .map(|c| (c.loadout.weapon_id.as_str(), c.panel.suit_passive.kind))
                .collect();
        for &c in &band_cands {
            if pruned_dom.len() >= regime_cap {
                break;
            }
            let wsk = (c.loadout.weapon_id.as_str(), c.panel.suit_passive.kind);
            if !seen_wpn_suits.contains(&wsk) {
                seen_wpn_suits.push(wsk);
                pruned_dom.push(c);
            }
        }
        // When any scheduled Ultimate has not yet fired cleanly (`!best_uf.0`), include up to 2 highest-charge
        // stance-matched candidates so high-cost Ultimates are never starved.
        if !best_uf.0 {
            let mut high_chg = stance_cands;
            high_chg.sort_by(|a, b| {
                b.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&a.panel.report.ult_charge_eff)
                    .then_with(|| b.damage_proxy.total_cmp(&a.damage_proxy))
            });
            for &c in high_chg.iter().take(2) {
                if !pruned_dom.iter().any(|x| {
                    x.loadout.weapon_id == c.loadout.weapon_id
                        && x.loadout.equip_ids == c.loadout.equip_ids
                }) {
                    pruned_dom.push(c);
                }
            }
        }

        for cand in pruned_dom {
            if cand.loadout.weapon_id == best_inputs[slot_idx].weapon_id
                && cand.loadout.equip_ids == best_inputs[slot_idx].equip_ids
            {
                continue;
            }
            trial_inputs[slot_idx] = cand.loadout.clone();
            let prev_panel = base_panels_cur[slot_idx].replace(cand.panel.clone());
            let sq = squad_template.instantiate(&trial_inputs, &base_panels_cur);
            *sims_counter += 1;
            let sim = execute_program(
                &sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                &best_prog,
                false,
            );
            if sim.any_blocked {
                let first_blocked_is_ult = best_prog
                    .iter()
                    .zip(sim.executed_mask.iter())
                    .find(|(_, ok)| !**ok)
                    .is_some_and(|(inst, _)| inst.action == InstructionActionKind::Ultimate);
                if best_uf.0 && first_blocked_is_ult {
                    base_panels_cur[slot_idx] = prev_panel;
                    continue;
                }
                let (c_prog, c_sim) = sanitize_candidate_via_dry_run(
                    &sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    raw_program.to_vec(),
                );
                let uf = count_ults_fired(&sq, &trial_inputs, &c_sim);
                let el_sec = (c_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                let dps = c_sim.world.total_damage / el_sec;
                if is_better(
                    uf,
                    dps,
                    cand.charge_pieces,
                    best_uf,
                    best_dps,
                    cur_chg_pieces,
                ) {
                    best_uf = uf;
                    best_dps = dps;
                    cur_chg_pieces = cand.charge_pieces;
                    best_inputs[slot_idx] = cand.loadout.clone();
                    best_prog = c_prog;
                } else {
                    base_panels_cur[slot_idx] = prev_panel;
                }
            } else {
                let prev_eff = prev_panel
                    .as_ref()
                    .map(|p| p.report.ult_charge_eff)
                    .unwrap_or(1.0);
                let prev_wpn_kind = prev_panel
                    .as_ref()
                    .map(|p| p.weapon_passive.kind)
                    .unwrap_or(crate::combat::equipment::weapons::WeaponProcKind::None);
                let may_unlock_stripped = (cands_unlock_more_ults(&best_prog, raw_program)
                    && cand.panel.report.ult_charge_eff > prev_eff + 1e-4)
                    || (raw_program.len() > best_prog.len()
                        && cand.panel.weapon_passive.kind
                            == crate::combat::equipment::weapons::WeaponProcKind::Jet
                        && prev_wpn_kind != crate::combat::equipment::weapons::WeaponProcKind::Jet);
                if may_unlock_stripped {
                    let (c_prog, c_sim) = sanitize_candidate_via_dry_run(
                        &sq,
                        target,
                        scenario,
                        horizon_ms,
                        controller_slot,
                        raw_program.to_vec(),
                    );
                    let uf = count_ults_fired(&sq, &trial_inputs, &c_sim);
                    let el_sec = (c_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                    let dps = c_sim.world.total_damage / el_sec;
                    if is_better(
                        uf,
                        dps,
                        cand.charge_pieces,
                        best_uf,
                        best_dps,
                        cur_chg_pieces,
                    ) {
                        best_uf = uf;
                        best_dps = dps;
                        cur_chg_pieces = cand.charge_pieces;
                        best_inputs[slot_idx] = cand.loadout.clone();
                        best_prog = c_prog;
                        continue;
                    }
                }
                let uf = count_ults_fired(&sq, &trial_inputs, &sim);
                let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                let dps = sim.world.total_damage / el_sec;
                if is_better(
                    uf,
                    dps,
                    cand.charge_pieces,
                    best_uf,
                    best_dps,
                    cur_chg_pieces,
                ) {
                    best_uf = uf;
                    best_dps = dps;
                    cur_chg_pieces = cand.charge_pieces;
                    best_inputs[slot_idx] = cand.loadout.clone();
                } else {
                    base_panels_cur[slot_idx] = prev_panel;
                }
            }
        }
    }

    // Step 3: Post-ascent Charge-Trim Polish — eliminate over-stacked charge pieces (e.g. +63% excess charge)
    // once exact rotation & teammate SP batteries have settled!
    if scenario == ScenarioMode::Sustained {
        let mut cur_panels = compute_squad_panels(catalog, &best_inputs);
        let cur_sq = squad_template.instantiate(&best_inputs, &cur_panels);
        let cur_graph = SquadContractGraph::build(&cur_sq, &best_inputs);
        *sims_counter += 1;
        let cur_sim = execute_program(
            &cur_sq,
            target,
            scenario,
            horizon_ms,
            controller_slot,
            &best_prog,
            false,
        );
        let cur_charge = compute_slot_charge_reports(&cur_sq, &cur_sim.world, &cur_graph, scenario);

        for cr in &cur_charge {
            let slot_idx = cr.slot as usize;
            let Some(dom) = domains.get(slot_idx) else {
                continue;
            };
            if dom.len() <= 1 {
                continue;
            }
            let target_eff = if cr.required_eff > 1.0005 {
                cr.required_eff + charge_cushion
            } else {
                1.0
            };
            let cur_cp = dom
                .iter()
                .find(|c| {
                    c.loadout.weapon_id == best_inputs[slot_idx].weapon_id
                        && c.loadout.equip_ids == best_inputs[slot_idx].equip_ids
                })
                .map(|c| c.charge_pieces)
                .unwrap_or(0);
            if cr.actual_eff <= target_eff + 0.03 && cur_cp == 0 {
                continue;
            }
            let cur_suit_kind = cur_panels
                .get(slot_idx)
                .and_then(|p| p.as_ref())
                .map(|p| p.suit_passive.kind);
            let cur_is_team_aura = matches!(
                cur_suit_kind,
                Some(
                    crate::combat::equipment::suits::SuitProcKind::Changxi
                        | crate::combat::equipment::suits::SuitProcKind::Tuohuang
                )
            );

            let mut trim_cands: Vec<&SlotGearCandidate> = dom
                .iter()
                .filter(|c| {
                    matches_seed_stance(slot_idx, c)
                        && c.panel.report.ult_charge_eff + 1e-4 >= target_eff
                        && (c.panel.report.ult_charge_eff + 0.015 < cr.actual_eff
                            || c.charge_pieces < cur_cp)
                })
                .collect();
            // Prefer keeping active team-aura suits (`长息` / `拓荒`) or upgrading 256% scatter (`None`) into a 3pc T4 suit
            // while minimizing excess wasted charge (`actual_eff - target_eff`)!
            trim_cands.sort_by(|a, b| {
                let a_keep_aura =
                    cur_is_team_aura && Some(a.panel.suit_passive.kind) == cur_suit_kind;
                let b_keep_aura =
                    cur_is_team_aura && Some(b.panel.suit_passive.kind) == cur_suit_kind;
                let a_has_3pc = a.panel.suit_passive.kind
                    != crate::combat::equipment::suits::SuitProcKind::None;
                let b_has_3pc = b.panel.suit_passive.kind
                    != crate::combat::equipment::suits::SuitProcKind::None;
                let a_excess_band =
                    ((a.panel.report.ult_charge_eff - target_eff).max(0.0) * 12.0).floor() as i32;
                let b_excess_band =
                    ((b.panel.report.ult_charge_eff - target_eff).max(0.0) * 12.0).floor() as i32;
                b_keep_aura
                    .cmp(&a_keep_aura)
                    .then_with(|| b_has_3pc.cmp(&a_has_3pc))
                    .then_with(|| a_excess_band.cmp(&b_excess_band))
                    .then_with(|| a.charge_pieces.cmp(&b.charge_pieces))
                    .then_with(|| b.damage_proxy.total_cmp(&a.damage_proxy))
                    .then_with(|| {
                        a.panel
                            .report
                            .ult_charge_eff
                            .total_cmp(&b.panel.report.ult_charge_eff)
                    })
            });

            let mut trial_inputs = best_inputs.clone();
            let mut trial_panels = cur_panels.clone();
            for cand in trim_cands.into_iter().take(6) {
                trial_inputs[slot_idx] = cand.loadout.clone();
                trial_panels[slot_idx] = Some(cand.panel.clone());
                let sq = squad_template.instantiate(&trial_inputs, &trial_panels);
                *sims_counter += 1;
                let sim = execute_program(
                    &sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    &best_prog,
                    false,
                );
                if sim.any_blocked {
                    continue;
                }
                let uf = count_ults_fired(&sq, &trial_inputs, &sim);
                let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                let dps = sim.world.total_damage / el_sec;
                let same_aura = Some(cand.panel.suit_passive.kind) == cur_suit_kind;
                let upgrades_scatter = cur_suit_kind
                    == Some(crate::combat::equipment::suits::SuitProcKind::None)
                    && cand.panel.suit_passive.kind
                        != crate::combat::equipment::suits::SuitProcKind::None;
                let tol = if (cur_is_team_aura && same_aura) || upgrades_scatter {
                    4.0
                } else if same_aura && cand.charge_pieces < cur_cp {
                    1.5
                } else {
                    0.5
                };
                if uf >= best_uf && dps + tol >= best_dps {
                    best_uf = uf;
                    if dps > best_dps {
                        best_dps = dps;
                    }
                    best_inputs[slot_idx] = cand.loadout.clone();
                    cur_panels[slot_idx] = Some(cand.panel.clone());
                    break;
                }
            }
        }
    }

    (best_inputs, best_prog, best_dps)
}

fn cands_unlock_more_ults(clean: &[ProgramInstruction], raw: &[ProgramInstruction]) -> bool {
    let clean_ults = clean
        .iter()
        .filter(|x| x.action == InstructionActionKind::Ultimate)
        .count();
    let raw_ults = raw
        .iter()
        .filter(|x| x.action == InstructionActionKind::Ultimate)
        .count();
    raw_ults > clean_ults
}

fn tier_objective_score(
    tier: TierKey,
    scenario: ScenarioMode,
    expected_ults: usize,
    primary_ult_slot: Option<u8>,
    report: &TierSolutionReport,
) -> f64 {
    let mut score = report.elapsed_dps;
    if scenario == ScenarioMode::Sustained && expected_ults > 0 {
        if let Some(pslot) = primary_ult_slot
            && report
                .by_operator
                .iter()
                .any(|o| o.slot == pslot && o.ult_casts == 0)
        {
            score *= 0.28;
        }
        let distinct_ults = report
            .by_operator
            .iter()
            .filter(|o| o.ult_casts > 0)
            .count();
        if distinct_ults < expected_ults {
            score *= 0.65_f64.powi((expected_ults - distinct_ults) as i32);
        }
    }
    let req_margin = tier.safety_margin_ms() as u32;
    if report.tightest_slack_ms < req_margin {
        let shortfall = (req_margin - report.tightest_slack_ms) as f64;
        score *= (1.0 - (shortfall / 2000.0).min(0.25)).max(0.75);
    }
    let dropped_warns = report
        .cues
        .iter()
        .filter(|c| c.coverage_warning.is_some())
        .count();
    if dropped_warns > 0 {
        score *= 0.72_f64.powi(dropped_warns as i32);
    }
    if !report.feasible {
        score *= 0.12;
    }
    match tier {
        TierKey::Easy => {
            let cushion = tier_charge_cushion(TierKey::Easy);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.88;
                }
            }
            score -= (report.button_press_count as f64) * 55.0;
        }
        TierKey::Standard => {
            score -= (report.button_press_count as f64) * 2.0;
        }
        TierKey::Limit => {}
    }
    score
}

pub fn solve_combat_v2(
    catalog: &CombatCatalogIndex,
    req: &CombatSolveV2Request,
) -> CombatSolveV2Response {
    let active_count = req
        .squad
        .iter()
        .take(4)
        .filter(|s| !s.is_empty_slot())
        .count();
    if active_count == 0 {
        return CombatSolveV2Response::err("请至少编入 1 名干员");
    }

    let horizon_ms = if req.scenario == ScenarioMode::Timed {
        Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
    } else {
        None
    };

    let base_panels = compute_squad_panels(catalog, &req.squad);
    let (base_roles, base_role_reports, derived_policies) =
        resolve_squad_roles(catalog, &req.squad, &base_panels);
    let squad_template = PreCompiledSquadTemplate::build(catalog, &req.squad, &base_panels);
    let team_auras = collect_team_panel_auras(catalog, &req.squad);

    // Build stratified behavioral gear domain per slot
    let max_per_slot = match req.gear_scope {
        GearScope::LockedOnly => 1,
        GearScope::KeepWeapons => 26,
        GearScope::WeaponsAndEquips => 30,
    };
    let domains: Vec<Vec<SlotGearCandidate>> = req
        .squad
        .iter()
        .take(4)
        .enumerate()
        .map(|(idx, slot)| {
            if slot.is_empty_slot() {
                return Vec::new();
            }
            let role = base_roles
                .get(idx)
                .map(|r| r.0)
                .unwrap_or(ResolvedRole::SubCore);
            build_slot_gear_domain(
                catalog,
                slot,
                role,
                req.gear_scope,
                &team_auras,
                max_per_slot,
            )
        })
        .collect();

    let ctrl_candidates = select_controller_candidates(
        catalog,
        &req.squad,
        &base_panels,
        &base_roles,
        req.pinned_main_control.as_deref(),
    );

    let mut sims_evaluated = 0u32;

    // Normalize base seed stance:
    // - Dual-stance operators in a support slot (`sidx > 0`) under `Auto`/`PureSupport` when another slot is `PrimaryCore`
    //   default to support stance (`阵诀 意`, `will > wisd`) instead of accidental un-geared `阵诀 智`!
    // - Dual-stance operators in `sidx == 0` or explicit `PrimaryCore`/`SubCore` default to offensive stance (`阵诀 智`, `wisd >= will`)!
    let mut normalized_seed = req.squad.clone();
    for (sidx, dom) in domains.iter().enumerate() {
        if dom.len() <= 1 {
            continue;
        }
        let has_dual_stance = base_panels
            .get(sidx)
            .and_then(|p| p.as_ref())
            .and_then(|p| p.report.active_stance.as_ref())
            .is_some();
        if !has_dual_stance {
            continue;
        }
        let intent = req.squad[sidx].role_intent;
        let has_other_primary = base_roles
            .iter()
            .enumerate()
            .any(|(oidx, (r, _))| oidx != sidx && *r == ResolvedRole::PrimaryCore);
        let want_support_will = matches!(intent, RoleIntent::PureSupport)
            || (intent == RoleIntent::Auto && sidx > 0 && has_other_primary);
        if want_support_will {
            if let Some(will_c) = dom
                .iter()
                .filter(|c| c.panel.report.will_val > c.panel.report.wisd_val)
                .max_by(|a, b| {
                    let a_low_chg = a.charge_pieces <= 1;
                    let b_low_chg = b.charge_pieces <= 1;
                    a_low_chg
                        .cmp(&b_low_chg)
                        .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                })
            {
                normalized_seed[sidx] = will_c.loadout.clone();
            }
        } else if let Some(wisd_c) = dom
            .iter()
            .filter(|c| c.panel.report.wisd_val >= c.panel.report.will_val)
            .max_by(|a, b| a.damage_proxy.total_cmp(&b.damage_proxy))
        {
            normalized_seed[sidx] = wisd_c.loadout.clone();
        }
    }

    // Build shared seed loadouts across tiers (normalized stance + optional J.E.T. off-meta SubCore seed on Fire/Natural teams)
    let norm_panels = compute_squad_panels(catalog, &normalized_seed);
    let any_already_jet = norm_panels.iter().any(|p| {
        p.as_ref().is_some_and(|pan| {
            pan.weapon_passive.kind == crate::combat::equipment::weapons::WeaponProcKind::Jet
        })
    });
    let primary_elem = base_roles
        .iter()
        .enumerate()
        .find_map(|(idx, (r, _))| {
            (*r == ResolvedRole::PrimaryCore)
                .then(|| norm_panels.get(idx).and_then(|p| p.as_ref()))
                .flatten()
                .map(|p| p.report.element)
        })
        .unwrap_or(crate::combat::api::Elem::Physical);
    let mut seed_loadouts: Vec<Vec<SlotLoadoutInput>> = vec![normalized_seed.clone()];
    if !any_already_jet
        && matches!(
            primary_elem,
            crate::combat::api::Elem::Fire | crate::combat::api::Elem::Natural
        )
    {
        for (sidx, dom) in domains.iter().enumerate() {
            let role = base_roles
                .get(sidx)
                .map(|r| r.0)
                .unwrap_or(ResolvedRole::PureSupport);
            if role != ResolvedRole::SubCore {
                continue;
            }
            if let Some(jet_c) = dom.iter().find(|c| {
                c.panel.weapon_passive.kind
                    == crate::combat::equipment::weapons::WeaponProcKind::Jet
            }) {
                let mut jet_squad = normalized_seed.clone();
                jet_squad[sidx] = jet_c.loadout.clone();
                seed_loadouts.push(jet_squad);
                break;
            }
        }
    }

    // If user requested gear optimization for a pinned manual program (`按此手排轴配装`):
    let pinned_solution = if let Some(ref pinned_prog) = req.pinned_program {
        let ctrl = ctrl_candidates.first().copied().unwrap_or(0);
        let (opt_inputs, _, _) = optimize_gear_for_program(
            catalog,
            &squad_template,
            &normalized_seed,
            &domains,
            &req.target,
            req.scenario,
            horizon_ms,
            ctrl,
            pinned_prog,
            0.0,
            &mut sims_evaluated,
        );
        let opt_panels = compute_squad_panels(catalog, &opt_inputs);
        let (opt_roles, opt_role_reports, _) =
            resolve_squad_roles(catalog, &opt_inputs, &opt_panels);
        let opt_squad = compile_squad_static(catalog, &opt_inputs, &opt_panels, &opt_roles);
        Some(build_tier_solution_report(
            catalog,
            TierKey::Standard,
            &opt_squad,
            &req.squad,
            &opt_inputs,
            &opt_role_reports,
            &req.target,
            req.scenario,
            horizon_ms,
            ctrl,
            pinned_prog.clone(),
            true,
        ))
    } else {
        None
    };

    // Solve all 3 parallel tiers: Easy (`省心循环`), Standard (`进阶标准`), Limit (`极限上限`)
    let mut opt_cache: FxHashMap<
        OptCacheKey,
        (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64),
    > = FxHashMap::default();
    let mut quick_sim_cache: FxHashMap<QuickSimCacheKey, QuickSimSummary> = FxHashMap::default();
    let mut probe_sim_cache: FxHashMap<(QuickSimCacheKey, u16), QuickSimSummary> =
        FxHashMap::default();
    let mut tiers_out = Vec::with_capacity(3);
    let mut carry_over_solutions: Vec<(u8, Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64)> =
        Vec::new();

    for tier in [TierKey::Easy, TierKey::Standard, TierKey::Limit] {
        let cushion = tier_charge_cushion(tier);
        let cushion_milli = (cushion * 1000.0).round() as u16;
        let mut best_native: Option<(
            f64,
            TierSolutionReport,
            u8,
            Vec<SlotLoadoutInput>,
            Vec<ProgramInstruction>,
        )> = None;

        for (ctrl_ord_idx, &ctrl_slot) in ctrl_candidates.iter().enumerate() {
            for (seed_idx, seed_in) in seed_loadouts.iter().enumerate() {
                let seed_panels = compute_squad_panels(catalog, seed_in);
                let seed_squad = squad_template.instantiate(seed_in, &seed_panels);
                let stance_mask: u8 = seed_panels.iter().enumerate().fold(0u8, |acc, (idx, p)| {
                    let is_wisd = p
                        .as_ref()
                        .is_some_and(|pan| pan.report.wisd_val >= pan.report.will_val);
                    acc | (u8::from(is_wisd) << idx)
                });

                let candidates = generate_candidate_programs(
                    &seed_squad,
                    seed_in,
                    req.scenario,
                    horizon_ms,
                    ctrl_slot,
                    tier,
                    &req.derived_policies,
                );

                let max_domain_eff: Vec<f64> = seed_squad
                    .iter()
                    .map(|s| {
                        let req_st = s.panel.report.active_stance.as_deref();
                        domains
                            .get(s.slot as usize)
                            .and_then(|d| {
                                d.iter()
                                    .filter(|c| {
                                        req_st.is_none_or(|st| {
                                            c.panel.report.active_stance.as_deref() == Some(st)
                                        })
                                    })
                                    .map(|c| c.panel.report.ult_charge_eff)
                                    .max_by(|a, b| a.total_cmp(b))
                            })
                            .unwrap_or(s.panel.report.ult_charge_eff)
                    })
                    .collect();

                struct PreRankedCand {
                    qkey: QuickSimCacheKey,
                    qsum: QuickSimSummary,
                    wants_ult: [bool; 4],
                    all_ults_reachable: bool,
                    any_ult_missed: bool,
                    max_req_eff: f64,
                    charge_repeat_count: u8,
                    has_tail_variation: bool,
                    program: Vec<ProgramInstruction>,
                }

                let mut pre_cands: Vec<PreRankedCand> = Vec::with_capacity(candidates.len());

                for cand in candidates {
                    let qkey = QuickSimCacheKey {
                        seed_idx: seed_idx as u8,
                        ctrl_slot,
                        sig: build_prog_sig(&cand.program),
                    };
                    let qsum = if let Some(&cached) = quick_sim_cache.get(&qkey) {
                        cached
                    } else {
                        sims_evaluated += 1;
                        let sim = execute_program(
                            &seed_squad,
                            &req.target,
                            req.scenario,
                            horizon_ms,
                            ctrl_slot,
                            &cand.program,
                            false,
                        );
                        let mut ult_casts = [0u32; 4];
                        let mut start_plus_flat = [0i64; 4];
                        let mut total_base = [0i64; 4];
                        let mut ult_cost = [0i64; 4];
                        for (idx, sw) in sim.world.slots.iter().take(4).enumerate() {
                            ult_casts[idx] = sw.stats.ult_casts;
                            start_plus_flat[idx] =
                                sw.spend_acc.start_milli + sw.spend_acc.flat_milli;
                            total_base[idx] = sw.spend_acc.total_base_milli();
                            ult_cost[idx] = sw.ult_cost_milli;
                        }
                        let summary = QuickSimSummary {
                            total_damage: sim.world.total_damage,
                            elapsed_ms: sim.world.clock.elapsed_ms,
                            button_press_count: sim.button_press_count,
                            ult_casts,
                            start_plus_flat,
                            total_base,
                            ult_cost,
                        };
                        quick_sim_cache.insert(qkey.clone(), summary);
                        summary
                    };

                    let mut wants_ult = [false; 4];
                    let mut all_ults_reachable = true;
                    let mut any_ult_missed = false;
                    let mut max_req_eff = 1.0_f64;
                    for (idx, s) in seed_squad.iter().take(4).enumerate() {
                        let wu = cand.program.iter().any(|inst| {
                            inst.action == InstructionActionKind::Ultimate
                                && (inst.matches_operator(&s.operator_id, &s.operator_name)
                                    || inst.slot == s.slot)
                        });
                        wants_ult[idx] = wu;
                        if wu && req.scenario == ScenarioMode::Sustained && qsum.ult_casts[idx] == 0
                        {
                            any_ult_missed = true;
                            let needed = (qsum.ult_cost[idx] - qsum.start_plus_flat[idx]).max(0);
                            if needed > 0 {
                                let req_e = if qsum.total_base[idx] > 0 {
                                    ((needed as f64) / (qsum.total_base[idx] as f64)).max(1.0)
                                        + cushion
                                } else {
                                    9.99
                                };
                                max_req_eff = max_req_eff.max(req_e);
                            }
                            let max_eff = max_domain_eff.get(idx).copied().unwrap_or(1.0);
                            let max_energy = (qsum.start_plus_flat[idx] as f64)
                                + (qsum.total_base[idx] as f64) * (max_eff - cushion).max(1.0);
                            if max_energy + 50.0 < qsum.ult_cost[idx] as f64 {
                                all_ults_reachable = false;
                            }
                        }
                    }

                    pre_cands.push(PreRankedCand {
                        qkey,
                        qsum,
                        wants_ult,
                        all_ults_reachable,
                        any_ult_missed,
                        max_req_eff,
                        charge_repeat_count: cand.charge_repeat_count,
                        has_tail_variation: cand.has_tail_variation,
                        program: cand.program,
                    });
                }

                // Stratify charge-feasible probes across `k_rounds` (1, 2, 3, 4), prioritizing moderate charge
                // thresholds (`max_req_eff <= 1.55` that keep 3-piece DPS/aura suits intact!) so 1-round extreme-charge
                // candidates never starve 2-round / 2.5-round low-charge-deficit schedules!
                let mut selected_probes: Vec<usize> = Vec::with_capacity(9);
                if ctrl_ord_idx == 0 {
                    for &(target_k, quota) in &[(1u8, 1usize), (2, 3), (3, 3), (4, 1)] {
                        let mut bucket: Vec<usize> = pre_cands
                            .iter()
                            .enumerate()
                            .filter(|(_, pc)| {
                                pc.all_ults_reachable
                                    && pc.any_ult_missed
                                    && pc.charge_repeat_count == target_k
                            })
                            .map(|(i, _)| i)
                            .collect();
                        bucket.sort_by(|&ia, &ib| {
                            let a = &pre_cands[ia];
                            let b = &pre_cands[ib];
                            let a_mod = a.max_req_eff <= 1.56;
                            let b_mod = b.max_req_eff <= 1.56;
                            let da = a.qsum.total_damage
                                / ((a.qsum.elapsed_ms.max(500) as f64) / 1000.0);
                            let db = b.qsum.total_damage
                                / ((b.qsum.elapsed_ms.max(500) as f64) / 1000.0);
                            b_mod.cmp(&a_mod).then_with(|| db.total_cmp(&da))
                        });
                        selected_probes.extend(bucket.into_iter().take(quota));
                    }
                } else {
                    let mut bucket: Vec<usize> = pre_cands
                        .iter()
                        .enumerate()
                        .filter(|(_, pc)| pc.all_ults_reachable && pc.any_ult_missed)
                        .map(|(i, _)| i)
                        .collect();
                    bucket.sort_by(|&ia, &ib| {
                        let a = &pre_cands[ia];
                        let b = &pre_cands[ib];
                        a.max_req_eff.total_cmp(&b.max_req_eff)
                    });
                    selected_probes.extend(bucket.into_iter().take(2));
                }

                for idx_pc in selected_probes {
                    let pc = &mut pre_cands[idx_pc];
                    let pkey = (pc.qkey.clone(), cushion_milli);
                    let probed = if let Some(&cached) = probe_sim_cache.get(&pkey) {
                        cached
                    } else {
                        let mut probe_in = seed_in.clone();
                        let mut probe_panels = seed_panels.clone();
                        for (idx, s) in seed_squad.iter().take(4).enumerate() {
                            if !pc.wants_ult[idx] || pc.qsum.ult_casts[idx] > 0 {
                                continue;
                            }
                            let needed =
                                (pc.qsum.ult_cost[idx] - pc.qsum.start_plus_flat[idx]).max(0);
                            let base_e = pc.qsum.total_base[idx];
                            if needed == 0 || base_e <= 0 {
                                continue;
                            }
                            let req_eff =
                                ((needed as f64) / (base_e as f64)).max(1.0) + cushion;
                            let sidx = s.slot as usize;
                            let req_st = s.panel.report.active_stance.as_deref();
                            if let Some(dom) = domains.get(sidx) {
                                let chosen = dom
                                    .iter()
                                    .filter(|c| {
                                        req_st.is_none_or(|st| {
                                            c.panel.report.active_stance.as_deref() == Some(st)
                                        }) && c.panel.report.ult_charge_eff + 1e-4 >= req_eff
                                    })
                                    .max_by(|a, b| a.damage_proxy.total_cmp(&b.damage_proxy))
                                    .or_else(|| {
                                        dom.iter()
                                            .filter(|c| {
                                                req_st.is_none_or(|st| {
                                                    c.panel.report.active_stance.as_deref()
                                                        == Some(st)
                                                })
                                            })
                                            .max_by(|a, b| {
                                                a.panel
                                                    .report
                                                    .ult_charge_eff
                                                    .total_cmp(&b.panel.report.ult_charge_eff)
                                            })
                                    });
                                if let Some(c) = chosen {
                                    probe_in[sidx] = c.loadout.clone();
                                    probe_panels[sidx] = Some(c.panel.clone());
                                }
                            }
                        }
                        let probe_sq = squad_template.instantiate(&probe_in, &probe_panels);
                        sims_evaluated += 1;
                        let sim = execute_program(
                            &probe_sq,
                            &req.target,
                            req.scenario,
                            horizon_ms,
                            ctrl_slot,
                            &pc.program,
                            false,
                        );
                        let mut ult_casts = [0u32; 4];
                        for (idx, sw) in sim.world.slots.iter().take(4).enumerate() {
                            ult_casts[idx] = sw.stats.ult_casts;
                        }
                        let summary = QuickSimSummary {
                            total_damage: sim.world.total_damage,
                            elapsed_ms: sim.world.clock.elapsed_ms,
                            button_press_count: sim.button_press_count,
                            ult_casts,
                            start_plus_flat: pc.qsum.start_plus_flat,
                            total_base: pc.qsum.total_base,
                            ult_cost: pc.qsum.ult_cost,
                        };
                        probe_sim_cache.insert(pkey, summary);
                        summary
                    };
                    pc.qsum = probed;
                }

                let mut quick_ranked: Vec<(bool, bool, bool, u8, bool, f64, Vec<ProgramInstruction>)> =
                    Vec::with_capacity(pre_cands.len());
                for pc in pre_cands {
                    let primary_ult_fired = seed_squad.iter().take(4).enumerate().all(|(idx, s)| {
                        s.role != ResolvedRole::PrimaryCore
                            || req.scenario != ScenarioMode::Sustained
                            || !pc.wants_ult[idx]
                            || pc.qsum.ult_casts[idx] > 0
                    });
                    let all_ults_fired = seed_squad.iter().take(4).enumerate().all(|(idx, _)| {
                        req.scenario != ScenarioMode::Sustained
                            || !pc.wants_ult[idx]
                            || pc.qsum.ult_casts[idx] > 0
                    });
                    let el_sec = (pc.qsum.elapsed_ms.max(500) as f64) / 1000.0;
                    let quick_dps = pc.qsum.total_damage / el_sec;
                    let rank_score = if tier == TierKey::Easy {
                        quick_dps
                            - (pc.qsum.button_press_count as f64) * 45.0
                            - if pc.has_tail_variation { 260.0 } else { 0.0 }
                    } else {
                        quick_dps
                    };
                    quick_ranked.push((
                        pc.all_ults_reachable,
                        primary_ult_fired,
                        all_ults_fired,
                        pc.charge_repeat_count,
                        pc.has_tail_variation,
                        rank_score,
                        pc.program,
                    ));
                }
                quick_ranked.sort_by(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| b.2.cmp(&a.2))
                        .then_with(|| b.5.total_cmp(&a.5))
                });

                let ctrl_is_primary = seed_squad
                    .get(ctrl_slot as usize)
                    .is_some_and(|s| s.role == ResolvedRole::PrimaryCore);
                let base_top_cap = if ctrl_ord_idx == 0 {
                    4
                } else if tier == TierKey::Easy || !ctrl_is_primary {
                    1
                } else {
                    2
                };
                let primary_slot_opt = seed_squad
                    .iter()
                    .find(|s| s.role == ResolvedRole::PrimaryCore)
                    .map(|s| s.slot);
                let prog_has_primary_charge_battle = |prog: &[ProgramInstruction]| -> bool {
                    primary_slot_opt.is_some_and(|ps| {
                        prog.iter().any(|inst| {
                            inst.slot == ps
                                && inst.action == InstructionActionKind::Battle
                                && inst.form_id.as_deref().unwrap_or("battle") == "battle"
                                && matches!(
                                    inst.section,
                                    crate::combat::api::SectionKind::ChargeLoop
                                        | crate::combat::api::SectionKind::ChargeTail
                                )
                        })
                    })
                };
                let mut seen_top: Vec<Vec<ProgramInstruction>> =
                    Vec::with_capacity(base_top_cap + 1);
                let mut seen_rounds: Vec<(u8, bool, bool)> =
                    Vec::with_capacity(base_top_cap + 1);
                for (reachable, _, _, k_rep, tail_var, _, raw_prog) in &quick_ranked {
                    if seen_top.len() >= base_top_cap {
                        break;
                    }
                    let p_battle = prog_has_primary_charge_battle(raw_prog);
                    let r_key = (*k_rep, *tail_var, p_battle);
                    if *reachable && !seen_rounds.contains(&r_key) {
                        seen_rounds.push(r_key);
                        seen_top.push(raw_prog.clone());
                    }
                }
                for (_, _, _, _, _, _, raw_prog) in quick_ranked {
                    if seen_top.len() >= base_top_cap {
                        break;
                    }
                    if seen_top.iter().any(|p| {
                        p.len() == raw_prog.len()
                            && p.iter().zip(raw_prog.iter()).all(|(a, b)| {
                                a.slot == b.slot && a.action == b.action && a.form_id == b.form_id
                            })
                    }) {
                        continue;
                    }
                    seen_top.push(raw_prog);
                }

                for raw_prog in seen_top {
                    let cache_key = OptCacheKey {
                        ctrl_slot,
                        stance_mask,
                        cushion_milli,
                        sig: build_prog_sig(&raw_prog),
                    };
                    let (opt_inputs, clean_prog, _) =
                        if let Some(cached) = opt_cache.get(&cache_key) {
                            cached.clone()
                        } else {
                            let res = optimize_gear_for_program(
                                catalog,
                                &squad_template,
                                seed_in,
                                &domains,
                                &req.target,
                                req.scenario,
                                horizon_ms,
                                ctrl_slot,
                                &raw_prog,
                                cushion,
                                &mut sims_evaluated,
                            );
                            opt_cache.insert(cache_key, res.clone());
                            res
                        };

                    let opt_panels = compute_squad_panels(catalog, &opt_inputs);
                    let opt_squad = squad_template.instantiate(&opt_inputs, &opt_panels);
                    let opt_role_reports: Vec<crate::combat::api::SlotRoleReport> = opt_squad
                        .iter()
                        .map(|s| crate::combat::api::SlotRoleReport {
                            slot: s.slot,
                            operator_id: s.operator_id.clone(),
                            operator_name: s.operator_name.clone(),
                            intent: opt_inputs[s.slot as usize].role_intent,
                            resolved: s.role,
                            badge: s.role_badge.clone(),
                        })
                        .collect();
                    let opt_graph = SquadContractGraph::build(&opt_squad, &opt_inputs);
                    let expected_ults = (0..opt_squad.len())
                        .filter(|&i| opt_graph.has_ult_role(i as u8))
                        .count();
                    let primary_ult_slot = opt_squad.iter().enumerate().find_map(|(i, s)| {
                        (s.role == ResolvedRole::PrimaryCore && opt_graph.has_ult_role(i as u8))
                            .then_some(s.slot)
                    });

                    let report = build_tier_solution_report(
                        catalog,
                        tier,
                        &opt_squad,
                        &req.squad,
                        &opt_inputs,
                        &opt_role_reports,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        ctrl_slot,
                        clean_prog.clone(),
                        false,
                    );
                    let obj = tier_objective_score(
                        tier,
                        req.scenario,
                        expected_ults,
                        primary_ult_slot,
                        &report,
                    );
                    if best_native
                        .as_ref()
                        .is_none_or(|(prev_sc, _, _, _, _)| obj > *prev_sc)
                    {
                        best_native = Some((obj, report, ctrl_slot, opt_inputs, clean_prog));
                    }
                }
            }
        }

        // Monotonic non-regression guard (`Limit.elapsed_dps >= Standard.elapsed_dps >= Easy.elapsed_dps`):
        // ONLY fall back to a lower tier's solution if `best_native` is infeasible or strictly lower in raw `elapsed_dps`!
        let mut best_report = best_native;
        for (prev_ctrl, prev_inputs, prev_prog, prev_dps) in &carry_over_solutions {
            let needs_fallback = best_report
                .as_ref()
                .is_none_or(|(_, rep, _, _, _)| !rep.feasible || rep.elapsed_dps + 0.5 < *prev_dps);
            if !needs_fallback {
                continue;
            }
            let opt_panels = compute_squad_panels(catalog, prev_inputs);
            let opt_squad = squad_template.instantiate(prev_inputs, &opt_panels);
            let opt_role_reports: Vec<crate::combat::api::SlotRoleReport> = opt_squad
                .iter()
                .map(|s| crate::combat::api::SlotRoleReport {
                    slot: s.slot,
                    operator_id: s.operator_id.clone(),
                    operator_name: s.operator_name.clone(),
                    intent: prev_inputs[s.slot as usize].role_intent,
                    resolved: s.role,
                    badge: s.role_badge.clone(),
                })
                .collect();
            let opt_graph = SquadContractGraph::build(&opt_squad, prev_inputs);
            let expected_ults = (0..opt_squad.len())
                .filter(|&i| opt_graph.has_ult_role(i as u8))
                .count();
            let primary_ult_slot = opt_squad.iter().enumerate().find_map(|(i, s)| {
                (s.role == ResolvedRole::PrimaryCore && opt_graph.has_ult_role(i as u8))
                    .then_some(s.slot)
            });
            let report = build_tier_solution_report(
                catalog,
                tier,
                &opt_squad,
                &req.squad,
                prev_inputs,
                &opt_role_reports,
                &req.target,
                req.scenario,
                horizon_ms,
                *prev_ctrl,
                prev_prog.clone(),
                false,
            );
            let obj =
                tier_objective_score(tier, req.scenario, expected_ults, primary_ult_slot, &report);
            if best_report.as_ref().is_none_or(|(_, cur_rep, _, _, _)| {
                (report.feasible && !cur_rep.feasible)
                    || (report.feasible == cur_rep.feasible
                        && report.elapsed_dps > cur_rep.elapsed_dps + 0.5)
            }) {
                best_report = Some((
                    obj,
                    report,
                    *prev_ctrl,
                    prev_inputs.clone(),
                    prev_prog.clone(),
                ));
            }
        }

        if let Some((_, mut winning, win_ctrl, win_inputs, win_prog)) = best_report {
            carry_over_solutions.push((win_ctrl, win_inputs, win_prog, winning.elapsed_dps));
            let opt_inputs: Vec<SlotLoadoutInput> = req
                .squad
                .iter()
                .enumerate()
                .map(|(i, base)| {
                    let mut m = base.clone();
                    if let Some(ch) = winning.squad_loadout.iter().find(|g| g.slot as usize == i) {
                        m.weapon_id = ch.weapon_id.clone();
                        m.equip_ids = ch.equip_ids.clone();
                    }
                    m
                })
                .collect();
            let opt_panels = compute_squad_panels(catalog, &opt_inputs);
            let opt_squad = squad_template.instantiate(&opt_inputs, &opt_panels);
            let opt_role_reports: Vec<crate::combat::api::SlotRoleReport> = opt_squad
                .iter()
                .map(|s| crate::combat::api::SlotRoleReport {
                    slot: s.slot,
                    operator_id: s.operator_id.clone(),
                    operator_name: s.operator_name.clone(),
                    intent: opt_inputs[s.slot as usize].role_intent,
                    resolved: s.role,
                    badge: s.role_badge.clone(),
                })
                .collect();
            winning = build_tier_solution_report(
                catalog,
                tier,
                &opt_squad,
                &req.squad,
                &opt_inputs,
                &opt_role_reports,
                &req.target,
                req.scenario,
                horizon_ms,
                win_ctrl,
                winning.program,
                true,
            );
            tiers_out.push(winning);
        } else {
            let sq = squad_template.instantiate(&req.squad, &base_panels);
            tiers_out.push(build_tier_solution_report(
                catalog,
                tier,
                &sq,
                &req.squad,
                &req.squad,
                &base_role_reports,
                &req.target,
                req.scenario,
                horizon_ms,
                0,
                Vec::new(),
                true,
            ));
        }
    }

    let _ = ChargeStatusKind::Surplus;

    CombatSolveV2Response {
        ok: true,
        error: None,
        tiers: tiers_out,
        pinned_solution,
        derived_policies,
        sims_evaluated,
        search_complete: true,
    }
}

pub fn replay_combat_v2(
    catalog: &CombatCatalogIndex,
    req: &CombatReplayV2Request,
) -> CombatReplayV2Response {
    let panels = compute_squad_panels(catalog, &req.squad);
    let (roles, role_reports, _) = resolve_squad_roles(catalog, &req.squad, &panels);
    let squad = compile_squad_static(catalog, &req.squad, &panels, &roles);
    if squad.is_empty() {
        return CombatReplayV2Response::err("请至少编入 1 名干员");
    }

    let horizon_ms = if req.scenario == ScenarioMode::Timed {
        Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
    } else {
        None
    };

    let ctrl_slot = squad
        .iter()
        .position(|s| {
            let key = if !req.main_control_operator_id.trim().is_empty() {
                req.main_control_operator_id.trim()
            } else {
                req.main_control_operator.trim()
            };
            s.operator_id == key
                || s.operator_name == key
                || crate::combat::operators::OperatorId::from_id_or_alias(key)
                    .is_some_and(|op| op.as_char_id() == s.operator_id)
        })
        .unwrap_or(0) as u8;

    let report = build_tier_solution_report(
        catalog,
        TierKey::Standard,
        &squad,
        &req.squad,
        &req.squad,
        &role_reports,
        &req.target,
        req.scenario,
        horizon_ms,
        ctrl_slot,
        req.program.clone(),
        true,
    );

    let comparison = req.benchmark_program.as_ref().map(|bench_prog| {
        let bench_report = build_tier_solution_report(
            catalog,
            TierKey::Standard,
            &squad,
            &req.squad,
            &req.squad,
            &role_reports,
            &req.target,
            req.scenario,
            horizon_ms,
            ctrl_slot,
            bench_prog.clone(),
            false,
        );
        compare_manual_vs_benchmark(&report, &bench_report)
    });

    CombatReplayV2Response {
        ok: true,
        error: None,
        report: Some(report),
        comparison,
    }
}
