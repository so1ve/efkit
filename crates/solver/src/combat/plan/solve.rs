use std::cell::RefCell;
use std::sync::Arc;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use crate::combat::api::{
    AttrKey, AuditSeverity, ChargeStatusKind, CombatReplayV2Request, CombatReplayV2Response,
    CombatSolveV2Request, CombatSolveV2Response, CueConditionKind, DerivedPolicyMeta, GearScope,
    HoldKind, InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SlotLoadoutInput,
    SlotRoleReport, StanceId, TierKey, TierSolutionReport,
};
use crate::combat::build::domain::{
    SlotEquipUniverse, count_charge_pieces, enumerate_weapon_candidates, hill_climb_equips_exact,
    panel_satisfies_suit_lock,
};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels,
};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::scheduler::{SimStepper, SimulationResult, execute_program};
use crate::combat::engine::world::{
    PreCompiledSquadTemplate, SquadSlotStatic, WorldState, compile_squad_static,
};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::operators::MoveList;
use crate::combat::plan::beam_search::{
    SynthesizedProgram, polish_program_burst_on_squad, sanitize_candidate_via_dry_run,
    squad_has_zero_sp_cancel_toggle, synthesize_beam_programs,
};
use crate::combat::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, resolve_squad_roles,
    select_controller_candidates,
};
use crate::combat::plan::energy::compute_slot_charge_reports;
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::trace::build_tier_solution_report;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ProgSigKey {
    hyp_idx: u8,
    ctrl_slot: u8,
    cushion_milli: u16,
    sig: Vec<(
        u8,
        InstructionActionKind,
        Option<String>,
        CueConditionKind,
        u8,
        Option<HoldKind>,
    )>,
}

fn tier_charge_cushion(tier: TierKey) -> f64 {
    match tier {
        TierKey::Easy => 0.09,
        TierKey::Standard => 0.04,
        TierKey::Limit => 0.0,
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
    Option<HoldKind>,
)> {
    prog.iter()
        .map(|p| (p.slot, p.action, p.form_id.clone(), p.cue, p.cue_value, p.hold_kind))
        .collect()
}

fn slot_triggered_team_aura_suit(
    world: &WorldState,
    dense_slot: u8,
    suit_kind: SuitProcKind,
) -> bool {
    match suit_kind {
        SuitProcKind::Changxi => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == "suit_changxi_others_dmg"),
        SuitProcKind::Tuohuang => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == "suit_tuohuang_team_dmg"),
        SuitProcKind::Heal01 => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == "suit_heal01_dmg_red"),
        _ => false,
    }
}

fn slot_support_scaling_stat(s: &SquadSlotStatic) -> i32 {
    let r = &s.panel.report;
    let attrs = s.kit.build_profile().support_scaling_attrs;
    if attrs.is_empty() {
        return r.will_val.max(r.wisd_val);
    }
    let mut sum = 0i32;
    for &ak in attrs {
        sum += match ak {
            AttrKey::Str => r.str_val,
            AttrKey::Agi => r.agi_val,
            AttrKey::Wisd => r.wisd_val,
            AttrKey::Will => r.will_val,
        };
    }
    sum
}

/// Tiny (`< 0.05` DPS) tie-breaker applied ONLY so strictly zero-DPS-difference ties prefer
/// active non-duplicate team-aura 3pc sets, valid 3pc sets, and trimming unneeded charge pieces,
/// without EVER overriding any real `>= 0.1` DPS gain!
fn squad_micro_tie_bonus(
    catalog: &CombatCatalogIndex,
    sq: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
    sim: &SimulationResult,
) -> f64 {
    let mut bonus = 0.0_f64;
    for (d_idx, s) in sq.iter().enumerate() {
        let sk = s.panel.suit_passive.kind;
        let dup_aura = matches!(
            sk,
            SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
        ) && sq
            .iter()
            .enumerate()
            .any(|(od, os)| od != d_idx && os.panel.suit_passive.kind == sk);

        if !dup_aura && slot_triggered_team_aura_suit(&sim.world, d_idx as u8, sk) {
            bonus += 0.015;
        }
        let is_beginner = s.panel.report.active_suit_id.as_deref() == Some("suit_generaltype");
        if sk != SuitProcKind::None && !is_beginner && !dup_aura {
            bonus += 0.008;
        }
        let cp = inputs
            .get(s.slot as usize)
            .map(|inp| count_charge_pieces(catalog, &inp.equip_ids))
            .unwrap_or(0);
        bonus -= (cp as f64) * 0.003;
        if s.role == ResolvedRole::PureSupport {
            bonus += (slot_support_scaling_stat(s) as f64) * 1e-5;
        }
    }
    bonus
}

fn probe_program_with_virtual_charge(
    squad: &[SquadSlotStatic],
    target: &crate::combat::api::TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: &[ProgramInstruction],
    max_effs: [f64; 4],
) -> SimulationResult {
    let mut stepper = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        program.len(),
    );
    stepper.world.virtual_max_charge_eff = Some(max_effs);
    let mut empty_cues = Vec::new();
    let mut exec_mask = Vec::with_capacity(program.len());
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for (idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction(idx, inst, false, &mut empty_cues, &mut scratch);
        exec_mask.push(ok);
    }
    stepper.finish(empty_cues, exec_mask)
}

/// Optimizes equipment (and weapons when `gear_scope == WeaponsAndEquips`, with strict monotonic
/// `KeepWeapons` lower bound!) for a candidate `raw_program`.
/// When `deep_polish == true`, runs multi-pass coordinate ascent + exact 1-piece & off-piece-shift
/// hill climbing to convergence.
#[allow(clippy::too_many_arguments)]
fn optimize_loadout_for_program(
    catalog: &CombatCatalogIndex,
    squad_template: &PreCompiledSquadTemplate,
    hyp: &TacticalHypothesis,
    gear_scope: GearScope,
    target: &crate::combat::api::TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    controller_slot: u8,
    raw_program: &[ProgramInstruction],
    charge_cushion: f64,
    preserve_exact_program: bool,
    deep_polish: bool,
    sims_counter: &mut u32,
) -> (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool) {
    let mut best_inputs = hyp.seed_inputs.clone();
    let n_slots = best_inputs.len().min(4);

    if gear_scope == GearScope::LockedOnly {
        let panels = compute_squad_panels(catalog, &best_inputs);
        let sq = squad_template.instantiate_with_roles(&panels, &hyp.roles);
        *sims_counter += 1;
        let (prog, sim) = if preserve_exact_program {
            (
                raw_program.to_vec(),
                execute_program(
                    &sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    raw_program,
                    false,
                ),
            )
        } else {
            sanitize_candidate_via_dry_run(
                &sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                raw_program.to_vec(),
            )
        };
        let dps =
            sim.world.total_damage / ((sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
        return (best_inputs, prog, dps, !sim.any_blocked);
    }

    // 1. Virtual-charge probe on realistic 0-charge 3pc baseline to extract exact per-slot
    //    `required_eff` and full-trajectory hit sensitivity Jacobian (`SlotDamageSensitivity`)!
    let base_panels = compute_squad_panels(catalog, &best_inputs);
    let base_sq = squad_template.instantiate_with_roles(&base_panels, &hyp.roles);
    *sims_counter += 1;
    let probe_sim = probe_program_with_virtual_charge(
        &base_sq,
        target,
        scenario,
        horizon_ms,
        controller_slot,
        raw_program,
        [3.0; 4],
    );
    let probe_charge =
        compute_slot_charge_reports(&base_sq, &probe_sim.world, raw_program, scenario);

    let mut req_charge_effs = [1.0_f64; 4];
    let mut slot_sens = [crate::combat::engine::world::SlotDamageSensitivity::default(); 4];
    let mut slot_anom = [0u32; 4];
    for (d_idx, s) in base_sq.iter().enumerate() {
        let sidx = s.slot as usize;
        if sidx < 4 {
            let raw_req = probe_charge
                .get(d_idx)
                .map(|c| c.required_eff)
                .unwrap_or(1.0);
            req_charge_effs[sidx] = if raw_req > 1.0005 {
                raw_req + charge_cushion
            } else {
                1.0
            };
            slot_sens[sidx] = probe_sim.world.slots[d_idx].stats.sensitivity;
            slot_anom[sidx] = probe_sim.world.slots[d_idx].stats.anomaly_procs;
        }
    }
    let mut probe_team_dmg = probe_sim.world.total_damage.max(1.0);

    let force_stances: [Option<StanceId>; 4] = std::array::from_fn(|i| {
        if hyp.stances[i] == StanceId::Default {
            None
        } else {
            Some(hyp.stances[i])
        }
    });

    let warm_wpn_only =
        gear_scope == GearScope::WeaponsAndEquips && deep_polish && !preserve_exact_program;

    // Pre-seed each unlocked slot with its top sensitivity-ranked charge-feasible 3+1 tuple
    // (skipped when `warm_wpn_only`, where `hyp.seed_inputs` is already the converged `KeepWeapons` winner!)
    if !warm_wpn_only {
        let team_auras = collect_team_panel_auras(catalog, &best_inputs);
        for slot_idx in 0..n_slots {
            let Some(univ) = hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            let shortlist = univ.shortlist_feasible_tuples_by_sensitivity(
                catalog,
                &best_inputs[slot_idx],
                &best_inputs[slot_idx].weapon_id,
                req_charge_effs[slot_idx],
                hyp.roles[slot_idx],
                &slot_sens[slot_idx],
                slot_anom[slot_idx],
                probe_team_dmg,
                &team_auras,
                force_stances[slot_idx],
                1,
            );
            if let Some(first_eq) = shortlist.first() {
                best_inputs[slot_idx].equip_ids.clone_from(first_eq);
            }
        }
    }

    // Establish sanitized active program on the charge-adapted squad
    let init_panels = compute_squad_panels(catalog, &best_inputs);
    let init_sq = squad_template.instantiate_with_roles(&init_panels, &hyp.roles);
    *sims_counter += 1;
    let (mut active_prog, init_sim) = if preserve_exact_program {
        (
            raw_program.to_vec(),
            execute_program(
                &init_sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                raw_program,
                false,
            ),
        )
    } else {
        sanitize_candidate_via_dry_run(
            &init_sq,
            target,
            scenario,
            horizon_ms,
            controller_slot,
            raw_program.to_vec(),
        )
    };

    // Refresh exact charge requirements & sensitivities on `active_prog`
    let refresh_from_sim = |sq: &[SquadSlotStatic],
                            prog: &[ProgramInstruction],
                            sim: &SimulationResult,
                            reqs: &mut [f64; 4],
                            sens: &mut [crate::combat::engine::world::SlotDamageSensitivity; 4],
                            anom: &mut [u32; 4],
                            tdmg: &mut f64| {
        let crs = compute_slot_charge_reports(sq, &sim.world, prog, scenario);
        *tdmg = sim.world.total_damage.max(1.0);
        for (d_idx, s) in sq.iter().enumerate() {
            let sidx = s.slot as usize;
            if sidx < 4 {
                let r = crs.get(d_idx).map(|c| c.required_eff).unwrap_or(1.0);
                reqs[sidx] = if r > 1.0005 { r + charge_cushion } else { 1.0 };
                sens[sidx] = sim.world.slots[d_idx].stats.sensitivity;
                anom[sidx] = sim.world.slots[d_idx].stats.anomaly_procs;
            }
        }
    };
    refresh_from_sim(
        &init_sq,
        &active_prog,
        &init_sim,
        &mut req_charge_effs,
        &mut slot_sens,
        &mut slot_anom,
        &mut probe_team_dmg,
    );

    let scheduled_ults_for = |sq: &[SquadSlotStatic], prog: &[ProgramInstruction]| -> [u32; 4] {
        std::array::from_fn(|d_idx| {
            let Some(s) = sq.get(d_idx) else {
                return 0;
            };
            prog.iter()
                .filter(|inst| {
                    inst.action == InstructionActionKind::Ultimate
                        && (inst.matches_operator(&s.operator_id, &s.operator_name)
                            || inst.slot == s.slot)
                })
                .count() as u32
        })
    };

    let score_real_sim = |inputs: &[SlotLoadoutInput],
                          sq: &[SquadSlotStatic],
                          prog: &[ProgramInstruction],
                          sim: &SimulationResult,
                          sched_ults: &[u32; 4]|
     -> Option<f64> {
        if sim.any_blocked && !preserve_exact_program {
            return None;
        }
        let crs = compute_slot_charge_reports(sq, &sim.world, prog, scenario);
        let has_any_primary = sq.iter().any(|s| s.role == ResolvedRole::PrimaryCore);
        let any_primary_cast_ult = sq
            .iter()
            .enumerate()
            .any(|(i, s)| s.role == ResolvedRole::PrimaryCore && sim.world.slots[i].stats.ult_casts > 0);
        for (d_idx, _s) in sq.iter().enumerate() {
            let need_u = sched_ults[d_idx];
            if need_u > 0 && sim.world.slots[d_idx].stats.ult_casts < need_u && !preserve_exact_program
            {
                return None;
            }
            if scenario == ScenarioMode::Sustained
                && has_any_primary
                && !any_primary_cast_ult
                && !preserve_exact_program
            {
                return None;
            }
            if let Some(cr) = crs.get(d_idx)
                && !preserve_exact_program
            {
                if cr.status == ChargeStatusKind::Deficit {
                    return None;
                }
                if charge_cushion > 1e-4
                    && cr.required_eff > 1.0005
                    && cr.actual_eff + 1e-4 < cr.required_eff + charge_cushion
                {
                    return None;
                }
            }
        }
        let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        let base_metric = if scenario == ScenarioMode::Timed {
            sim.world.total_damage / (horizon_ms.unwrap_or(15_000).max(1000) as f64 / 1000.0)
        } else {
            sim.world.total_damage / el_sec
        };
        let blocked_pen = if preserve_exact_program && sim.any_blocked {
            let ok_cnt = sim.executed_mask.iter().filter(|&&b| b).count() as f64;
            let tot_cnt = prog.len().max(1) as f64;
            0.25 + 0.55 * (ok_cnt / tot_cnt)
        } else {
            1.0
        };
        Some(base_metric * blocked_pen + squad_micro_tie_bonus(catalog, sq, inputs, sim))
    };

    let mut sched_ults = scheduled_ults_for(&init_sq, &active_prog);
    let mut best_score = score_real_sim(
        &best_inputs,
        &init_sq,
        &active_prog,
        &init_sim,
        &sched_ults,
    )
    .unwrap_or_else(|| {
        let el_sec = (init_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        (init_sim.world.total_damage / el_sec) * 0.20
    });

    // Order slots: PureSupport (back -> front) -> SubCore -> PrimaryCore
    let mut slot_order: Vec<usize> = (0..n_slots).collect();
    slot_order.sort_by_key(|&idx| {
        let r = match hyp.roles[idx] {
            ResolvedRole::PureSupport => 0,
            ResolvedRole::SubCore => 1,
            ResolvedRole::PrimaryCore => 2,
        };
        (r, std::cmp::Reverse(idx))
    });

    // 2. Multi-Suit Coordinate Ascent (`KeepWeapons` baseline first!)
    let ascent_passes = if warm_wpn_only {
        0
    } else if deep_polish {
        2
    } else {
        1
    };
    let per_suit_cap = if deep_polish { 2 } else { 1 };
    let fixed_auras_ascent = collect_team_panel_auras(catalog, &best_inputs);
    let init_ascent_panels = compute_squad_panels(catalog, &best_inputs);
    let mut ascent_sq = squad_template.instantiate_with_roles(&init_ascent_panels, &hyp.roles);

    let mut ascent_rejected: [rustc_hash::FxHashSet<[String; 4]>; 4] =
        std::array::from_fn(|_| rustc_hash::FxHashSet::default());

    for _pass in 0..ascent_passes {
        let mut pass_improved = false;
        for &slot_idx in &slot_order {
            let Some(univ) = hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            let cand_tuples = univ.shortlist_feasible_tuples_by_sensitivity(
                catalog,
                &best_inputs[slot_idx],
                &best_inputs[slot_idx].weapon_id,
                req_charge_effs[slot_idx],
                hyp.roles[slot_idx],
                &slot_sens[slot_idx],
                slot_anom[slot_idx],
                probe_team_dmg,
                &fixed_auras_ascent,
                force_stances[slot_idx],
                per_suit_cap,
            );

            let orig_eqs = best_inputs[slot_idx].equip_ids.clone();
            ascent_rejected[slot_idx].insert(orig_eqs.clone());
            let mut win_eqs: Option<([String; 4], SimulationResult, CompiledSlotPanel)> = None;

            for eqs in cand_tuples {
                if eqs == orig_eqs || ascent_rejected[slot_idx].contains(&eqs) {
                    continue;
                }
                best_inputs[slot_idx].equip_ids = eqs.clone();
                let Some(slot_panel) =
                    compute_single_slot_panel(catalog, &best_inputs[slot_idx], &fixed_auras_ascent)
                else {
                    ascent_rejected[slot_idx].insert(eqs);
                    continue;
                };
                if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx) {
                    squad_template.update_slot_entry_panel(entry, slot_idx, slot_panel.clone());
                }
                *sims_counter += 1;
                let sim = execute_program(
                    &ascent_sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    &active_prog,
                    false,
                );
                if let Some(sc) =
                    score_real_sim(&best_inputs, &ascent_sq, &active_prog, &sim, &sched_ults)
                    && sc > best_score + 1e-5
                {
                    best_score = sc;
                    win_eqs = Some((eqs, sim, slot_panel));
                } else {
                    ascent_rejected[slot_idx].insert(eqs);
                }
            }

            if let Some((w_eq, w_sim, w_panel)) = win_eqs {
                best_inputs[slot_idx].equip_ids = w_eq;
                for (i, rej) in ascent_rejected.iter_mut().enumerate() {
                    if i != slot_idx {
                        rej.clear();
                    }
                }
                if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx) {
                    squad_template.update_slot_entry_panel(entry, slot_idx, w_panel);
                }
                refresh_from_sim(
                    &ascent_sq,
                    &active_prog,
                    &w_sim,
                    &mut req_charge_effs,
                    &mut slot_sens,
                    &mut slot_anom,
                    &mut probe_team_dmg,
                );
                pass_improved = true;
            } else {
                best_inputs[slot_idx].equip_ids = orig_eqs;
                if let Some(orig_p) =
                    compute_single_slot_panel(catalog, &best_inputs[slot_idx], &fixed_auras_ascent)
                    && let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                {
                    squad_template.update_slot_entry_panel(entry, slot_idx, orig_p);
                }
            }
        }
        if !pass_improved {
            break;
        }
    }

    // 3. Exact 1-Piece Swap & Suit-Preserving Off-Piece-Shift Hill Climbing (`KeepWeapons` baseline)
    if deep_polish && !warm_wpn_only {
        let fixed_hc_auras = collect_team_panel_auras(catalog, &best_inputs);
        let hc_panels = compute_squad_panels(catalog, &best_inputs);
        let mut working_sq = squad_template.instantiate_with_roles(&hc_panels, &hyp.roles);
        {
            *sims_counter += 1;
            let sim = execute_program(
                &working_sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                &active_prog,
                false,
            );
            refresh_from_sim(
                &working_sq,
                &active_prog,
                &sim,
                &mut req_charge_effs,
                &mut slot_sens,
                &mut slot_anom,
                &mut probe_team_dmg,
            );
        }
        let mut cached_eqs: [[String; 4]; 4] = std::array::from_fn(|i| {
            best_inputs
                .get(i)
                .map(|s| s.equip_ids.clone())
                .unwrap_or_default()
        });
        let univ_refs: [Option<&SlotEquipUniverse>; 4] =
            std::array::from_fn(|i| hyp.universes[i].as_deref());
        hill_climb_equips_exact(
            catalog,
            &univ_refs,
            &hyp.roles,
            &slot_sens,
            &slot_anom,
            probe_team_dmg,
            &force_stances,
            &req_charge_effs,
            0x0F,
            &mut best_inputs,
            &mut best_score,
            |edited_slot, trial_inputs, trial_panel| {
                let mut panel_opt = Some(trial_panel);
                for entry in &mut working_sq {
                    let si = entry.slot as usize;
                    if cached_eqs[si] != trial_inputs[si].equip_ids {
                        if si == edited_slot {
                            if let Some(p) = panel_opt.take() {
                                squad_template.update_slot_entry_panel(entry, si, p);
                                cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                            }
                        } else if let Some(p) =
                            compute_single_slot_panel(catalog, &trial_inputs[si], &fixed_hc_auras)
                        {
                            squad_template.update_slot_entry_panel(entry, si, p);
                            cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                        }
                    }
                }
                *sims_counter += 1;
                let sim = execute_program(
                    &working_sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    &active_prog,
                    false,
                );
                score_real_sim(trial_inputs, &working_sq, &active_prog, &sim, &sched_ults)
            },
        );
    }

    // 4. Monotonic Weapon + Joint Equip Re-Adaptation Search (`WeaponsAndEquips`)
    //    Starts directly from the exact 1-piece-optimal `KeepWeapons` baseline `(best_inputs, best_score)`
    //    so `WeaponsAndEquips >= KeepWeapons` is strictly guaranteed, then re-climbs ONLY slots whose weapon changed!
    if gear_scope == GearScope::WeaponsAndEquips && deep_polish {
        let w_passes = 1;
        let mut changed_wpn_mask = 0u8;

        // Refresh sensitivities before weapon search
        {
            let panels = compute_squad_panels(catalog, &best_inputs);
            let sq = squad_template.instantiate_with_roles(&panels, &hyp.roles);
            *sims_counter += 1;
            let sim = execute_program(
                &sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                &active_prog,
                false,
            );
            refresh_from_sim(
                &sq,
                &active_prog,
                &sim,
                &mut req_charge_effs,
                &mut slot_sens,
                &mut slot_anom,
                &mut probe_team_dmg,
            );
        }

        for _wp in 0..w_passes {
            let mut pass_w_improved = false;
            for &slot_idx in &slot_order {
                if best_inputs[slot_idx].weapon_locked {
                    continue;
                }
                let Some(univ) = hyp.universes[slot_idx].as_deref() else {
                    continue;
                };
                let Some(cat_op) = catalog.resolve_operator(best_inputs[slot_idx].operator_key())
                else {
                    continue;
                };
                let w_cands = enumerate_weapon_candidates(
                    catalog,
                    cat_op,
                    &best_inputs[slot_idx],
                    gear_scope,
                    hyp.roles[slot_idx] == ResolvedRole::PureSupport,
                );
                if w_cands.len() <= 1 {
                    continue;
                }

                let auras = collect_team_panel_auras(catalog, &best_inputs);
                let orig_wid = best_inputs[slot_idx].weapon_id.clone();
                let orig_eqs = best_inputs[slot_idx].equip_ids.clone();
                let mut best_wpn_choice: Option<(String, [String; 4])> = None;

                for wid in w_cands {
                    if wid == orig_wid {
                        continue;
                    }
                    let mut adapted_eqs = univ.shortlist_feasible_tuples_by_sensitivity(
                        catalog,
                        &best_inputs[slot_idx],
                        &wid,
                        req_charge_effs[slot_idx],
                        hyp.roles[slot_idx],
                        &slot_sens[slot_idx],
                        slot_anom[slot_idx],
                        probe_team_dmg,
                        &auras,
                        force_stances[slot_idx],
                        1,
                    );
                    adapted_eqs.truncate(1);
                    if adapted_eqs.is_empty() {
                        adapted_eqs.push(orig_eqs.clone());
                    }

                    best_inputs[slot_idx].weapon_id.clone_from(&wid);
                    for eqs in adapted_eqs {
                        best_inputs[slot_idx].equip_ids = eqs.clone();
                        if let Some(p) =
                            compute_single_slot_panel(catalog, &best_inputs[slot_idx], &auras)
                        {
                            if !panel_satisfies_suit_lock(&best_inputs[slot_idx], &p) {
                                continue;
                            }
                            if p.report.ult_charge_eff + 1e-4 < req_charge_effs[slot_idx]
                                && !preserve_exact_program
                            {
                                continue;
                            }
                        }
                        let panels = compute_squad_panels(catalog, &best_inputs);
                        let sq = squad_template.instantiate_with_roles(&panels, &hyp.roles);
                        *sims_counter += 1;
                        let sim = execute_program(
                            &sq,
                            target,
                            scenario,
                            horizon_ms,
                            controller_slot,
                            &active_prog,
                            false,
                        );
                        if let Some(sc) =
                            score_real_sim(&best_inputs, &sq, &active_prog, &sim, &sched_ults)
                            && sc > best_score + 1e-5
                        {
                            best_score = sc;
                            best_wpn_choice = Some((wid.clone(), eqs));
                        }
                    }
                }

                if let Some((w_id, w_eq)) = best_wpn_choice {
                    best_inputs[slot_idx].weapon_id = w_id;
                    best_inputs[slot_idx].equip_ids = w_eq;
                    changed_wpn_mask |= 1u8 << slot_idx;
                    pass_w_improved = true;
                } else {
                    best_inputs[slot_idx].weapon_id = orig_wid;
                    best_inputs[slot_idx].equip_ids = orig_eqs;
                }
            }
            if !pass_w_improved {
                break;
            }
        }

        if changed_wpn_mask != 0 {
            let fixed_wpn_auras = collect_team_panel_auras(catalog, &best_inputs);
            let w_panels = compute_squad_panels(catalog, &best_inputs);
            let mut working_sq = squad_template.instantiate_with_roles(&w_panels, &hyp.roles);
            {
                *sims_counter += 1;
                let sim = execute_program(
                    &working_sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    &active_prog,
                    false,
                );
                refresh_from_sim(
                    &working_sq,
                    &active_prog,
                    &sim,
                    &mut req_charge_effs,
                    &mut slot_sens,
                    &mut slot_anom,
                    &mut probe_team_dmg,
                );
            }
            let mut cached_eqs: [[String; 4]; 4] = std::array::from_fn(|i| {
                best_inputs
                    .get(i)
                    .map(|s| s.equip_ids.clone())
                    .unwrap_or_default()
            });
            let univ_refs: [Option<&SlotEquipUniverse>; 4] =
                std::array::from_fn(|i| hyp.universes[i].as_deref());
            hill_climb_equips_exact(
                catalog,
                &univ_refs,
                &hyp.roles,
                &slot_sens,
                &slot_anom,
                probe_team_dmg,
                &force_stances,
                &req_charge_effs,
                changed_wpn_mask,
                &mut best_inputs,
                &mut best_score,
                |edited_slot, trial_inputs, trial_panel| {
                    let mut panel_opt = Some(trial_panel);
                    for entry in &mut working_sq {
                        let si = entry.slot as usize;
                        if cached_eqs[si] != trial_inputs[si].equip_ids {
                            if si == edited_slot {
                                if let Some(p) = panel_opt.take() {
                                    squad_template.update_slot_entry_panel(entry, si, p);
                                    cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                                }
                            } else if let Some(p) = compute_single_slot_panel(
                                catalog,
                                &trial_inputs[si],
                                &fixed_wpn_auras,
                            ) {
                                squad_template.update_slot_entry_panel(entry, si, p);
                                cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                            }
                        }
                    }
                    *sims_counter += 1;
                    let sim = execute_program(
                        &working_sq,
                        target,
                        scenario,
                        horizon_ms,
                        controller_slot,
                        &active_prog,
                        false,
                    );
                    score_real_sim(trial_inputs, &working_sq, &active_prog, &sim, &sched_ults)
                },
            );
        }
    }

    // Final exact DPS check
    let fin_panels = compute_squad_panels(catalog, &best_inputs);
    let fin_sq = squad_template.instantiate_with_roles(&fin_panels, &hyp.roles);
    *sims_counter += 1;
    let fin_sim = execute_program(
        &fin_sq,
        target,
        scenario,
        horizon_ms,
        controller_slot,
        &active_prog,
        false,
    );
    if !preserve_exact_program && fin_sim.any_blocked {
        let (clean_p, clean_s) = sanitize_candidate_via_dry_run(
            &fin_sq,
            target,
            scenario,
            horizon_ms,
            controller_slot,
            active_prog,
        );
        active_prog = clean_p;
        let dps = clean_s.world.total_damage
            / ((clean_s.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
        return (best_inputs, active_prog, dps * 0.25, false);
    }
    sched_ults = scheduled_ults_for(&fin_sq, &active_prog);
    let fin_valid =
        score_real_sim(&best_inputs, &fin_sq, &active_prog, &fin_sim, &sched_ults).is_some();
    let raw_dps =
        fin_sim.world.total_damage / ((fin_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
    let fin_dps = if fin_valid || preserve_exact_program {
        raw_dps
    } else {
        raw_dps * 0.25
    };
    let prog_unmodified = active_prog.len() == raw_program.len();

    (best_inputs, active_prog, fin_dps, fin_valid && prog_unmodified)
}

fn tier_objective_score(
    tier: TierKey,
    scenario: ScenarioMode,
    primary_slot: Option<u8>,
    report: &TierSolutionReport,
) -> f64 {
    let mut score = if scenario == ScenarioMode::Timed {
        report.total_damage
    } else {
        report.elapsed_dps
    };
    if scenario == ScenarioMode::Sustained
        && report
            .resolved_roles
            .iter()
            .any(|r| r.resolved == ResolvedRole::PrimaryCore)
        && !report.resolved_roles.iter().any(|r| {
            r.resolved == ResolvedRole::PrimaryCore
                && report
                    .by_operator
                    .iter()
                    .any(|o| o.slot == r.slot && o.ult_casts > 0)
        })
    {
        let _ = primary_slot;
        score *= 0.25;
    }
    let req_margin = tier.safety_margin_ms() as u32;
    if report.tightest_slack_ms < req_margin {
        let shortfall = (req_margin - report.tightest_slack_ms) as f64;
        score *= (1.0 - (shortfall / 3500.0).min(0.12)).max(0.88);
    }
    let dropped_warns = report
        .cues
        .iter()
        .filter(|c| c.coverage_warning.is_some())
        .count();
    if dropped_warns > 0 {
        score *= 0.80_f64.powi(dropped_warns as i32);
    }
    let audit_warns = report
        .issues
        .iter()
        .filter(|iss| matches!(iss.severity, AuditSeverity::Warn | AuditSeverity::Error))
        .count();
    if audit_warns > 0 {
        score *= 0.45_f64.powi(audit_warns as i32);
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
            if report.has_tail_variation {
                score *= 0.975;
            }
            score -= (report.button_press_count as f64) * 35.0;
        }
        TierKey::Standard => {
            let cushion = tier_charge_cushion(TierKey::Standard);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.94;
                }
            }
            score -= (report.button_press_count as f64) * 12.0;
        }
        TierKey::Limit => {}
    }
    score
}

fn role_reports_for_squad(
    squad: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
) -> Vec<SlotRoleReport> {
    squad
        .iter()
        .map(|s| SlotRoleReport {
            slot: s.slot,
            operator_id: s.operator_id.clone(),
            operator_name: s.operator_name.clone(),
            intent: inputs[s.slot as usize].role_intent,
            resolved: s.role,
            badge: s.role_badge.clone(),
        })
        .collect()
}

type ProgSigTuple = (
    u8,
    InstructionActionKind,
    Option<String>,
    CueConditionKind,
    u8,
    Option<HoldKind>,
);

pub struct PreparedHypothesis {
    pub seed_squad: Vec<SquadSlotStatic>,
    pub ctrl_candidates: Vec<u8>,
    pub has_zsp_cancel: bool,
}

pub struct SharedSolveEnv {
    pub req: CombatSolveV2Request,
    pub horizon_ms: Option<u64>,
    pub canon_squad: Vec<SlotLoadoutInput>,
    pub base_panels: Vec<Option<CompiledSlotPanel>>,
    pub base_role_reports: Vec<SlotRoleReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub squad_template: PreCompiledSquadTemplate,
    pub hypotheses: Vec<TacticalHypothesis>,
    pub prepared_hyps: Vec<PreparedHypothesis>,
}

impl SharedSolveEnv {
    pub fn build(
        catalog: &CombatCatalogIndex,
        req: &CombatSolveV2Request,
    ) -> Result<Self, String> {
        let active_count = req
            .squad
            .iter()
            .take(4)
            .filter(|s| !s.is_empty_slot())
            .count();
        if active_count == 0 {
            return Err("请至少编入 1 名干员".to_string());
        }

        let horizon_ms = if req.scenario == ScenarioMode::Timed {
            Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
        } else {
            None
        };

        let canon_squad: Vec<SlotLoadoutInput> = req
            .squad
            .iter()
            .map(|s| {
                let mut c = s.clone();
                if req.gear_scope != GearScope::LockedOnly
                    && !c.is_empty_slot()
                    && !c.equip_locked.iter().any(|&b| b)
                    && c.locked_suit_id.is_none()
                {
                    c.equip_ids = [
                        catalog.raw.t4_equips[catalog.equips_by_part[0][0]].id.clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[1][0]].id.clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]].id.clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]].id.clone(),
                    ];
                }
                c
            })
            .collect();
        let base_panels = compute_squad_panels(catalog, &canon_squad);
        let (_, base_role_reports, derived_policies) =
            resolve_squad_roles(catalog, &canon_squad, &base_panels);
        let squad_template = PreCompiledSquadTemplate::build(catalog, &canon_squad, &base_panels);

        let hypotheses =
            enumerate_tactical_hypotheses(catalog, &squad_template, &canon_squad, req.gear_scope);
        let prepared_hyps: Vec<PreparedHypothesis> = hypotheses
            .iter()
            .map(|hyp| {
                let seed_panels = compute_squad_panels(catalog, &hyp.seed_inputs);
                let seed_squad = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
                let ctrl_candidates =
                    select_controller_candidates(&seed_squad, req.pinned_main_control.as_deref());
                let has_zsp_cancel = squad_has_zero_sp_cancel_toggle(&seed_squad);
                PreparedHypothesis {
                    seed_squad,
                    ctrl_candidates,
                    has_zsp_cancel,
                }
            })
            .collect();

        Ok(Self {
            req: req.clone(),
            horizon_ms,
            canon_squad,
            base_panels,
            base_role_reports,
            derived_policies,
            squad_template,
            hypotheses,
            prepared_hyps,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SolveShardTask {
    Pinned {
        hyp_idx: usize,
    },
    Beam {
        hyp_idx: usize,
        ctrl_slot: u8,
        synth_tier: TierKey,
    },
    FastScreen {
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        raw_program: Vec<ProgramInstruction>,
    },
    DeepFinalist {
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        cand_prog: Vec<ProgramInstruction>,
        precomputed_base: Option<(Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)>,
    },
    WeaponUpgrade {
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        keep_inputs: Vec<SlotLoadoutInput>,
        keep_prog: Vec<ProgramInstruction>,
    },
    FinalReport {
        tier_idx: usize,
        tier: TierKey,
        win_opt: Option<(usize, u8, Vec<SlotLoadoutInput>, Vec<ProgramInstruction>)>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SolveShardResult {
    Pinned {
        hyp_idx: usize,
        feasible: bool,
        dps: f64,
        report: Box<TierSolutionReport>,
        sims: u32,
    },
    Beam {
        hyp_idx: usize,
        ctrl_slot: u8,
        synth_tier: TierKey,
        programs: Vec<SynthesizedProgram>,
    },
    FastScreen {
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        sig: Vec<ProgSigTuple>,
        opt_inputs: Vec<SlotLoadoutInput>,
        clean_prog: Vec<ProgramInstruction>,
        dps: f64,
        cushion_ok: bool,
        sims: u32,
    },
    DeepFinalist {
        tier: TierKey,
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        sig: Vec<ProgSigTuple>,
        base_opt: Option<(Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)>,
        obj: f64,
        report: Box<TierSolutionReport>,
        final_inputs: Vec<SlotLoadoutInput>,
        final_prog: Vec<ProgramInstruction>,
        sims: u32,
    },
    WeaponUpgrade {
        tier: TierKey,
        upgraded: Option<(
            f64,
            Box<TierSolutionReport>,
            Vec<SlotLoadoutInput>,
            Vec<ProgramInstruction>,
        )>,
        sims: u32,
    },
    FinalReport {
        tier_idx: usize,
        report: Box<TierSolutionReport>,
    },
}

pub fn execute_solve_shard(
    catalog: &CombatCatalogIndex,
    env: &SharedSolveEnv,
    task: &SolveShardTask,
) -> SolveShardResult {
    let req = &env.req;
    let horizon_ms = env.horizon_ms;
    let squad_template = &env.squad_template;

    match task {
        SolveShardTask::Pinned { hyp_idx } => {
            let hyp = &env.hypotheses[*hyp_idx];
            let prep = &env.prepared_hyps[*hyp_idx];
            let ctrl = prep.ctrl_candidates.first().copied().unwrap_or(0);
            let pinned_prog = req.pinned_program.as_deref().unwrap_or(&[]);
            let mut sims = 0u32;
            let (opt_inputs, exact_prog, _, _) = optimize_loadout_for_program(
                catalog,
                squad_template,
                hyp,
                req.gear_scope,
                &req.target,
                req.scenario,
                horizon_ms,
                ctrl,
                pinned_prog,
                0.0,
                true,
                true,
                &mut sims,
            );
            let opt_panels = compute_squad_panels(catalog, &opt_inputs);
            let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
            let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);
            let rep = build_tier_solution_report(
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
                exact_prog,
                true,
                false,
            );
            SolveShardResult::Pinned {
                hyp_idx: *hyp_idx,
                feasible: rep.feasible,
                dps: rep.elapsed_dps,
                report: Box::new(rep),
                sims,
            }
        }
        SolveShardTask::Beam {
            hyp_idx,
            ctrl_slot,
            synth_tier,
        } => {
            let hyp = &env.hypotheses[*hyp_idx];
            let prep = &env.prepared_hyps[*hyp_idx];
            let programs = synthesize_beam_programs(
                &prep.seed_squad,
                &req.target,
                req.scenario,
                horizon_ms,
                *ctrl_slot,
                *synth_tier,
                &hyp.envelopes,
                &req.derived_policies,
            );
            SolveShardResult::Beam {
                hyp_idx: *hyp_idx,
                ctrl_slot: *ctrl_slot,
                synth_tier: *synth_tier,
                programs,
            }
        }
        SolveShardTask::FastScreen {
            hyp_idx,
            ctrl_slot,
            cushion_milli,
            raw_program,
        } => {
            let hyp = &env.hypotheses[*hyp_idx];
            let cushion = (*cushion_milli as f64) / 1000.0;
            let mut sims = 0u32;
            let (opt_inputs, clean_prog, dps, cushion_ok) = optimize_loadout_for_program(
                catalog,
                squad_template,
                hyp,
                req.gear_scope,
                &req.target,
                req.scenario,
                horizon_ms,
                *ctrl_slot,
                raw_program,
                cushion,
                false,
                false,
                &mut sims,
            );
            SolveShardResult::FastScreen {
                hyp_idx: *hyp_idx,
                ctrl_slot: *ctrl_slot,
                cushion_milli: *cushion_milli,
                sig: build_prog_sig(raw_program),
                opt_inputs,
                clean_prog,
                dps,
                cushion_ok,
                sims,
            }
        }
        SolveShardTask::DeepFinalist {
            tier,
            hyp_idx,
            ctrl_slot,
            cushion_milli,
            cand_prog,
            precomputed_base,
        } => {
            let hyp = &env.hypotheses[*hyp_idx];
            let cushion = (*cushion_milli as f64) / 1000.0;
            let mut sims = 0u32;
            let base_eq_scope = if req.gear_scope == GearScope::LockedOnly {
                GearScope::LockedOnly
            } else {
                GearScope::KeepWeapons
            };
            let (base_opt, mut opt_inputs, mut clean_prog) = match precomputed_base {
                Some((inps, prg, _, _)) => (None, inps.clone(), prg.clone()),
                None => {
                    let res = optimize_loadout_for_program(
                        catalog,
                        squad_template,
                        hyp,
                        base_eq_scope,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        *ctrl_slot,
                        cand_prog,
                        cushion,
                        false,
                        true,
                        &mut sims,
                    );
                    let inps = res.0.clone();
                    let prg = res.1.clone();
                    (Some(res), inps, prg)
                }
            };

            let opt_panels = compute_squad_panels(catalog, &opt_inputs);
            let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
            let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);
            let primary_slot = opt_squad
                .iter()
                .find(|s| s.role == ResolvedRole::PrimaryCore)
                .map(|s| s.slot);

            let mut report = build_tier_solution_report(
                catalog,
                *tier,
                &opt_squad,
                &req.squad,
                &opt_inputs,
                &opt_role_reports,
                &req.target,
                req.scenario,
                horizon_ms,
                *ctrl_slot,
                clean_prog.clone(),
                false,
                true,
            );
            let mut obj = tier_objective_score(*tier, req.scenario, primary_slot, &report);

            if let Some(polished_prog) = polish_program_burst_on_squad(
                &opt_squad,
                &req.target,
                req.scenario,
                horizon_ms,
                *ctrl_slot,
                *tier,
                &req.derived_policies,
                &clean_prog,
            ) && build_prog_sig(&polished_prog) != build_prog_sig(&clean_prog)
            {
                let mut warm_hyp = hyp.clone();
                warm_hyp.seed_inputs.clone_from(&opt_inputs);
                let pol_scope = if req.gear_scope == GearScope::LockedOnly {
                    GearScope::LockedOnly
                } else {
                    GearScope::KeepWeapons
                };
                let (pol_inputs, pol_clean, _, _) = optimize_loadout_for_program(
                    catalog,
                    squad_template,
                    &warm_hyp,
                    pol_scope,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    *ctrl_slot,
                    &polished_prog,
                    cushion,
                    false,
                    true,
                    &mut sims,
                );
                let pol_panels = compute_squad_panels(catalog, &pol_inputs);
                let pol_squad = squad_template.instantiate_with_roles(&pol_panels, &hyp.roles);
                let pol_roles = role_reports_for_squad(&pol_squad, &pol_inputs);
                let pol_rep = build_tier_solution_report(
                    catalog,
                    *tier,
                    &pol_squad,
                    &req.squad,
                    &pol_inputs,
                    &pol_roles,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    *ctrl_slot,
                    pol_clean.clone(),
                    false,
                    true,
                );
                let pol_obj = tier_objective_score(*tier, req.scenario, primary_slot, &pol_rep);
                if pol_rep.feasible && pol_obj > obj + 1e-3 {
                    opt_inputs = pol_inputs;
                    clean_prog = pol_clean;
                    report = pol_rep;
                    obj = pol_obj;
                }
            }

            SolveShardResult::DeepFinalist {
                tier: *tier,
                hyp_idx: *hyp_idx,
                ctrl_slot: *ctrl_slot,
                cushion_milli: *cushion_milli,
                sig: build_prog_sig(cand_prog),
                base_opt,
                obj,
                report: Box::new(report),
                final_inputs: opt_inputs,
                final_prog: clean_prog,
                sims,
            }
        }
        SolveShardTask::WeaponUpgrade {
            tier,
            hyp_idx,
            ctrl_slot,
            cushion_milli,
            keep_inputs,
            keep_prog,
        } => {
            let hyp = &env.hypotheses[*hyp_idx];
            let cushion = (*cushion_milli as f64) / 1000.0;
            let mut sims = 0u32;
            let mut warm_hyp = hyp.clone();
            warm_hyp.seed_inputs.clone_from(keep_inputs);
            let (wpn_inputs, wpn_prog, _, _) = optimize_loadout_for_program(
                catalog,
                squad_template,
                &warm_hyp,
                GearScope::WeaponsAndEquips,
                &req.target,
                req.scenario,
                horizon_ms,
                *ctrl_slot,
                keep_prog,
                cushion,
                false,
                true,
                &mut sims,
            );
            let any_wpn_diff = wpn_inputs
                .iter()
                .zip(keep_inputs.iter())
                .any(|(a, b)| a.weapon_id != b.weapon_id || a.equip_ids != b.equip_ids);
            let upgraded = if any_wpn_diff {
                let wpn_panels = compute_squad_panels(catalog, &wpn_inputs);
                let wpn_squad = squad_template.instantiate_with_roles(&wpn_panels, &hyp.roles);
                let primary_slot = wpn_squad
                    .iter()
                    .find(|s| s.role == ResolvedRole::PrimaryCore)
                    .map(|s| s.slot);
                let wpn_roles = role_reports_for_squad(&wpn_squad, &wpn_inputs);
                let wpn_rep = build_tier_solution_report(
                    catalog,
                    *tier,
                    &wpn_squad,
                    &req.squad,
                    &wpn_inputs,
                    &wpn_roles,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    *ctrl_slot,
                    wpn_prog.clone(),
                    false,
                    true,
                );
                let wpn_obj = tier_objective_score(*tier, req.scenario, primary_slot, &wpn_rep);
                Some((wpn_obj, Box::new(wpn_rep), wpn_inputs, wpn_prog))
            } else {
                None
            };
            SolveShardResult::WeaponUpgrade {
                tier: *tier,
                upgraded,
                sims,
            }
        }
        SolveShardTask::FinalReport {
            tier_idx,
            tier,
            win_opt,
        } => {
            let report = if let Some((win_hyp_idx, win_ctrl, opt_inputs, win_prog)) = win_opt {
                let hyp = &env.hypotheses[*win_hyp_idx];
                let opt_panels = compute_squad_panels(catalog, opt_inputs);
                let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
                let opt_role_reports = role_reports_for_squad(&opt_squad, opt_inputs);
                build_tier_solution_report(
                    catalog,
                    *tier,
                    &opt_squad,
                    &req.squad,
                    opt_inputs,
                    &opt_role_reports,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    *win_ctrl,
                    win_prog.clone(),
                    true,
                    true,
                )
            } else {
                let sq = squad_template.instantiate(&req.squad, &env.base_panels);
                build_tier_solution_report(
                    catalog,
                    *tier,
                    &sq,
                    &req.squad,
                    &req.squad,
                    &env.base_role_reports,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    0,
                    Vec::new(),
                    true,
                    true,
                )
            };
            SolveShardResult::FinalReport {
                tier_idx: *tier_idx,
                report: Box::new(report),
            }
        }
    }
}

pub enum SolveSessionStep {
    Pending(Vec<SolveShardTask>),
    Done(CombatSolveV2Response),
}

enum TierStage {
    EnsureBeams,
    EnsureFastScreen,
    RankAndStartFinalists,
    ContinueFinalists,
    WeaponUpgrade,
    CarryOverAndRecord,
}

type WinningNativeTuple = (
    f64,
    TierSolutionReport,
    usize,
    u8,
    Vec<SlotLoadoutInput>,
    Vec<ProgramInstruction>,
);

type CachedFinalistOutcome = (
    f64,
    TierSolutionReport,
    usize,
    u8,
    Vec<SlotLoadoutInput>,
    Vec<ProgramInstruction>,
    u32,
);

pub struct ParallelSolveSession {
    env: Arc<SharedSolveEnv>,
    sims_evaluated: u32,
    pinned_results: Vec<(usize, bool, f64, TierSolutionReport)>,
    pinned_solution: Option<TierSolutionReport>,
    beam_cand_cache: FxHashMap<(u8, u8, u8), Vec<SynthesizedProgram>>,
    fast_screen_cache: FxHashMap<ProgSigKey, (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)>,
    deep_opt_cache: FxHashMap<ProgSigKey, (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)>,
    deep_fin_cache: FxHashMap<(u8, ProgSigKey), CachedFinalistOutcome>,
    in_initial_preload: bool,
    preload_fast_screen_done: bool,
    cur_tier_idx: usize,
    tier_stage: TierStage,
    cur_screened: Vec<(f64, usize, u8, Vec<SlotLoadoutInput>, Vec<ProgramInstruction>)>,
    cur_screen_cursor: usize,
    cur_seen_fin_keys: Vec<ProgSigKey>,
    cur_best_native: Option<WinningNativeTuple>,
    std_winner_pair: Option<(usize, u8)>,
    carry_over_solutions: Vec<(usize, u8, Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64)>,
    tier_final_specs: Vec<(TierKey, Option<(usize, u8, Vec<SlotLoadoutInput>, Vec<ProgramInstruction>)>)>,
    awaiting_final_reports: bool,
    final_reports_buf: [Option<TierSolutionReport>; 3],
}

const ALL_TIERS: [TierKey; 3] = [TierKey::Easy, TierKey::Standard, TierKey::Limit];

impl ParallelSolveSession {
    pub fn new(env: Arc<SharedSolveEnv>) -> Self {
        Self {
            env,
            sims_evaluated: 0,
            pinned_results: Vec::new(),
            pinned_solution: None,
            beam_cand_cache: FxHashMap::default(),
            fast_screen_cache: FxHashMap::default(),
            deep_opt_cache: FxHashMap::default(),
            deep_fin_cache: FxHashMap::default(),
            in_initial_preload: true,
            preload_fast_screen_done: false,
            cur_tier_idx: 0,
            tier_stage: TierStage::EnsureBeams,
            cur_screened: Vec::new(),
            cur_screen_cursor: 0,
            cur_seen_fin_keys: Vec::with_capacity(4),
            cur_best_native: None,
            std_winner_pair: None,
            carry_over_solutions: Vec::new(),
            tier_final_specs: Vec::with_capacity(3),
            awaiting_final_reports: false,
            final_reports_buf: [None, None, None],
        }
    }

    fn synth_tier_for(&self, tier: TierKey, hyp_idx: usize, ctrl_slot: u8) -> TierKey {
        let prep = &self.env.prepared_hyps[hyp_idx];
        if tier == TierKey::Easy {
            TierKey::Easy
        } else if !prep.has_zsp_cancel {
            TierKey::Limit
        } else if tier == TierKey::Standard {
            TierKey::Standard
        } else if self.std_winner_pair.is_none_or(|w| w == (hyp_idx, ctrl_slot)) {
            TierKey::Limit
        } else {
            TierKey::Standard
        }
    }

    fn candidates_for(&self, tier: TierKey, hyp_idx: usize, ctrl_slot: u8) -> Vec<SynthesizedProgram> {
        let prep = &self.env.prepared_hyps[hyp_idx];
        let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
        let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
        let mut candidates = self.beam_cand_cache.get(&bkey).cloned().unwrap_or_default();
        if tier == TierKey::Easy {
            // Also include clean non-cancel candidates from Standard's beam so Easy preserves >= 90-95%
            // real DPS under its +9% charge cushion and >= 1.0s slack margin whenever pure 1-round
            // templates are suboptimal for a squad.
            let std_st = self.synth_tier_for(TierKey::Standard, hyp_idx, ctrl_slot);
            if let Some(std_cands) =
                self.beam_cand_cache.get(&(hyp_idx as u8, ctrl_slot, std_st as u8))
            {
                for c in std_cands {
                    if !c.has_zero_sp_cancel || c.has_preferred_policy {
                        candidates.push(c.clone());
                    }
                }
            }
        }
        if tier == TierKey::Limit
            && prep.has_zsp_cancel
            && synth_tier == TierKey::Limit
            && let Some(std_cands) =
                self.beam_cand_cache.get(&(hyp_idx as u8, ctrl_slot, TierKey::Standard as u8))
        {
            candidates.extend(std_cands.iter().cloned());
        }
        if matches!(tier, TierKey::Standard | TierKey::Limit)
            && self.env.req.scenario == ScenarioMode::Sustained
            && let Some(easy_cands) =
                self.beam_cand_cache.get(&(hyp_idx as u8, ctrl_slot, TierKey::Easy as u8))
        {
            candidates.extend(easy_cands.iter().cloned());
        }
        candidates
    }

    fn find_reusable_zero_chg(
        cache: &FxHashMap<ProgSigKey, (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)>,
        catalog: &CombatCatalogIndex,
        hyp: &TacticalHypothesis,
        hyp_idx: usize,
        ctrl_slot: u8,
        cushion_milli: u16,
        sig: &[ProgSigTuple],
    ) -> Option<(Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool)> {
        ALL_TIERS
            .into_iter()
            .map(|t| (tier_charge_cushion(t) * 1000.0).round() as u16)
            .filter(|&prev_cm| prev_cm > cushion_milli)
            .find_map(|prev_cm| {
                let prev_key = ProgSigKey {
                    hyp_idx: hyp_idx as u8,
                    ctrl_slot,
                    cushion_milli: prev_cm,
                    sig: sig.to_vec(),
                };
                cache.get(&prev_key).and_then(|res| {
                    // NEVER reuse a higher-cushion cache entry if it failed cushion feasibility
                    // or dropped steps during dry-run sanitization!
                    if !res.3 {
                        return None;
                    }
                    let unconstrained_zero_chg = res
                        .0
                        .iter()
                        .zip(hyp.universes.iter())
                        .all(|(inp, uopt)| {
                            uopt.as_ref().is_none_or(|u| u.is_fully_locked)
                                || (count_charge_pieces(catalog, &inp.equip_ids) == 0
                                    && inp
                                        .equip_ids
                                        .iter()
                                        .filter(|id| id.contains("suit_usp02"))
                                        .count()
                                        < 3)
                        });
                    unconstrained_zero_chg.then(|| res.clone())
                })
            })
    }

    pub fn start(&mut self, catalog: &CombatCatalogIndex) -> SolveSessionStep {
        let mut tasks = Vec::new();
        if self.env.req.pinned_program.is_some() {
            for hyp_idx in 0..self.env.hypotheses.len() {
                tasks.push(SolveShardTask::Pinned { hyp_idx });
            }
        }
        let mut seen_beams: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
        for tier in [TierKey::Easy, TierKey::Standard, TierKey::Limit] {
            for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
                    let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                    if seen_beams.insert(bkey) {
                        tasks.push(SolveShardTask::Beam {
                            hyp_idx,
                            ctrl_slot,
                            synth_tier,
                        });
                    }
                }
            }
        }
        if !tasks.is_empty() {
            return SolveSessionStep::Pending(tasks);
        }
        self.in_initial_preload = false;
        self.advance(catalog)
    }

    pub fn resume(
        &mut self,
        catalog: &CombatCatalogIndex,
        results: Vec<SolveShardResult>,
    ) -> SolveSessionStep {
        for res in results {
            match res {
                SolveShardResult::Pinned {
                    hyp_idx,
                    feasible,
                    dps,
                    report,
                    sims,
                } => {
                    self.sims_evaluated += sims;
                    self.pinned_results.push((hyp_idx, feasible, dps, *report));
                }
                SolveShardResult::Beam {
                    hyp_idx,
                    ctrl_slot,
                    synth_tier,
                    programs,
                } => {
                    self.beam_cand_cache
                        .insert((hyp_idx as u8, ctrl_slot, synth_tier as u8), programs);
                }
                SolveShardResult::FastScreen {
                    hyp_idx,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                    opt_inputs,
                    clean_prog,
                    dps,
                    cushion_ok,
                    sims,
                } => {
                    self.sims_evaluated += sims;
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig,
                    };
                    self.fast_screen_cache
                        .entry(skey)
                        .or_insert((opt_inputs, clean_prog, dps, cushion_ok));
                }
                SolveShardResult::DeepFinalist {
                    tier,
                    hyp_idx,
                    ctrl_slot,
                    cushion_milli,
                    sig,
                    base_opt,
                    obj,
                    report,
                    final_inputs,
                    final_prog,
                    sims,
                } => {
                    let dkey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig,
                    };
                    if let Some(bopt) = base_opt {
                        self.deep_opt_cache.entry(dkey.clone()).or_insert(bopt);
                    }
                    if self.cur_tier_idx < ALL_TIERS.len()
                        && tier == ALL_TIERS[self.cur_tier_idx]
                    {
                        self.sims_evaluated += sims;
                        if self
                            .cur_best_native
                            .as_ref()
                            .is_none_or(|(prev_sc, _, _, _, _, _)| obj > *prev_sc)
                        {
                            self.cur_best_native = Some((
                                obj,
                                *report,
                                hyp_idx,
                                ctrl_slot,
                                final_inputs,
                                final_prog,
                            ));
                        }
                    } else {
                        self.deep_fin_cache.insert(
                            (tier as u8, dkey),
                            (
                                obj,
                                *report,
                                hyp_idx,
                                ctrl_slot,
                                final_inputs,
                                final_prog,
                                sims,
                            ),
                        );
                    }
                }
                SolveShardResult::WeaponUpgrade {
                    tier: _,
                    upgraded,
                    sims,
                } => {
                    self.sims_evaluated += sims;
                    if let (
                        Some((wpn_obj, wpn_rep, wpn_inputs, wpn_prog)),
                        Some((keep_obj, keep_rep, _, _, keep_inputs, keep_prog)),
                    ) = (upgraded, self.cur_best_native.as_mut())
                    {
                        let keep_clean = keep_rep.feasible
                            && !keep_rep.issues.iter().any(|i| {
                                matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error)
                            });
                        let wpn_clean = wpn_rep.feasible
                            && !wpn_rep.issues.iter().any(|i| {
                                matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error)
                            });
                        if wpn_rep.feasible
                            && (wpn_clean || !keep_clean)
                            && wpn_rep.elapsed_dps + 1e-4 >= keep_rep.elapsed_dps
                            && wpn_obj + 1e-3 >= *keep_obj
                        {
                            *keep_obj = wpn_obj;
                            *keep_rep = *wpn_rep;
                            *keep_inputs = wpn_inputs;
                            *keep_prog = wpn_prog;
                        }
                    }
                }
                SolveShardResult::FinalReport { tier_idx, report } => {
                    if tier_idx < 3 {
                        self.final_reports_buf[tier_idx] = Some(*report);
                    }
                }
            }
        }
        self.advance(catalog)
    }

    fn advance(&mut self, catalog: &CombatCatalogIndex) -> SolveSessionStep {
        if self.in_initial_preload {
            self.in_initial_preload = false;
            if !self.pinned_results.is_empty() {
                self.pinned_results.sort_by_key(|x| x.0);
                let mut best_pinned: Option<(bool, f64, TierSolutionReport)> = None;
                for (_, feas, dps, rep) in self.pinned_results.drain(..) {
                    if best_pinned
                        .as_ref()
                        .is_none_or(|(bf, bd, _)| (feas && !*bf) || (feas == *bf && dps > *bd))
                    {
                        best_pinned = Some((feas, dps, rep));
                    }
                }
                self.pinned_solution = best_pinned.map(|(_, _, r)| r);
            }

            // Preload parallel FastScreen batch across Easy (40), non-overlapping Standard (5),
            // and (when no hypothesis uses zero-SP cancel) non-overlapping Limit (0)!
            if !self.preload_fast_screen_done {
                self.preload_fast_screen_done = true;
                let mut tasks = Vec::new();
                let mut seen_sigs: FxHashSet<(u8, u8, Vec<ProgSigTuple>)> = FxHashSet::default();
                let mut queued_keys: FxHashSet<ProgSigKey> = FxHashSet::default();
                let any_zsp_cancel = self.env.prepared_hyps.iter().any(|p| p.has_zsp_cancel);
                let preload_tiers: &[TierKey] = if any_zsp_cancel {
                    &[TierKey::Easy, TierKey::Standard]
                } else {
                    &[TierKey::Easy, TierKey::Standard, TierKey::Limit]
                };

                for &tier in preload_tiers {
                    let cushion_milli = (tier_charge_cushion(tier) * 1000.0).round() as u16;
                    for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
                        for &ctrl_slot in &prep.ctrl_candidates {
                            let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                            for cand in cands {
                                if tier != TierKey::Limit
                                    && cand.has_zero_sp_cancel
                                    && !cand.has_preferred_policy
                                {
                                    continue;
                                }
                                let sig = build_prog_sig(&cand.program);
                                if !seen_sigs.insert((hyp_idx as u8, ctrl_slot, sig.clone())) {
                                    continue;
                                }
                                let skey = ProgSigKey {
                                    hyp_idx: hyp_idx as u8,
                                    ctrl_slot,
                                    cushion_milli,
                                    sig,
                                };
                                if queued_keys.insert(skey) {
                                    tasks.push(SolveShardTask::FastScreen {
                                        hyp_idx,
                                        ctrl_slot,
                                        cushion_milli,
                                        raw_program: cand.program,
                                    });
                                }
                            }
                        }
                    }
                }
                if !tasks.is_empty() {
                    return SolveSessionStep::Pending(tasks);
                }
            }
        }

        if self.awaiting_final_reports {
            let tiers_out: Vec<TierSolutionReport> = self
                .final_reports_buf
                .iter_mut()
                .filter_map(Option::take)
                .collect();
            return SolveSessionStep::Done(CombatSolveV2Response {
                ok: true,
                error: None,
                tiers: tiers_out,
                pinned_solution: self.pinned_solution.take(),
                derived_policies: self.env.derived_policies.clone(),
                sims_evaluated: self.sims_evaluated,
                search_complete: true,
            });
        }

        loop {
            if self.cur_tier_idx >= ALL_TIERS.len() {
                self.awaiting_final_reports = true;
                let tasks: Vec<SolveShardTask> = self
                    .tier_final_specs
                    .iter()
                    .enumerate()
                    .map(|(tier_idx, (tier, win_opt))| SolveShardTask::FinalReport {
                        tier_idx,
                        tier: *tier,
                        win_opt: win_opt.clone(),
                    })
                    .collect();
                return SolveSessionStep::Pending(tasks);
            }

            let tier = ALL_TIERS[self.cur_tier_idx];
            let cushion = tier_charge_cushion(tier);
            let cushion_milli = (cushion * 1000.0).round() as u16;

            match self.tier_stage {
                TierStage::EnsureBeams => {
                    let mut beam_tasks = Vec::new();
                    let mut seen_b: FxHashSet<(u8, u8, u8)> = FxHashSet::default();
                    for (hyp_idx, prep) in self.env.prepared_hyps.iter().enumerate() {
                        for &ctrl_slot in &prep.ctrl_candidates {
                            let synth_tier = self.synth_tier_for(tier, hyp_idx, ctrl_slot);
                            let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                            if !self.beam_cand_cache.contains_key(&bkey) && seen_b.insert(bkey) {
                                beam_tasks.push(SolveShardTask::Beam {
                                    hyp_idx,
                                    ctrl_slot,
                                    synth_tier,
                                });
                            }
                        }
                    }
                    self.tier_stage = TierStage::EnsureFastScreen;
                    if !beam_tasks.is_empty() {
                        return SolveSessionStep::Pending(beam_tasks);
                    }
                }
                TierStage::EnsureFastScreen => {
                    let mut fs_tasks = Vec::new();
                    let mut queued: FxHashSet<ProgSigKey> = FxHashSet::default();
                    for (hyp_idx, hyp) in self.env.hypotheses.iter().enumerate() {
                        let prep = &self.env.prepared_hyps[hyp_idx];
                        for &ctrl_slot in &prep.ctrl_candidates {
                            let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                            for cand in cands {
                                if tier != TierKey::Limit
                                    && cand.has_zero_sp_cancel
                                    && !cand.has_preferred_policy
                                {
                                    continue;
                                }
                                let sig = build_prog_sig(&cand.program);
                                let skey = ProgSigKey {
                                    hyp_idx: hyp_idx as u8,
                                    ctrl_slot,
                                    cushion_milli,
                                    sig: sig.clone(),
                                };
                                if self.fast_screen_cache.contains_key(&skey) {
                                    continue;
                                }
                                if let Some(reused) = Self::find_reusable_zero_chg(
                                    &self.fast_screen_cache,
                                    catalog,
                                    hyp,
                                    hyp_idx,
                                    ctrl_slot,
                                    cushion_milli,
                                    &sig,
                                ) {
                                    self.fast_screen_cache.insert(skey, reused);
                                    continue;
                                }
                                if queued.insert(skey) {
                                    fs_tasks.push(SolveShardTask::FastScreen {
                                        hyp_idx,
                                        ctrl_slot,
                                        cushion_milli,
                                        raw_program: cand.program,
                                    });
                                }
                            }
                        }
                    }
                    self.tier_stage = TierStage::RankAndStartFinalists;
                    if !fs_tasks.is_empty() {
                        return SolveSessionStep::Pending(fs_tasks);
                    }
                }
                TierStage::RankAndStartFinalists => {
                    self.cur_screened = self.rank_screened_for_tier(tier);
                    self.cur_screen_cursor = 0;
                    self.cur_seen_fin_keys.clear();
                    self.cur_best_native = None;
                    self.tier_stage = TierStage::ContinueFinalists;
                }
                TierStage::ContinueFinalists => {
                    let top_screen_val = self.cur_screened.first().map(|x| x.0).unwrap_or(0.0);
                    let fin_cap = 2;

                    let mut fin_tasks = Vec::new();
                    while self.cur_screen_cursor < self.cur_screened.len() {
                        let best_is_clean =
                            self.cur_best_native
                                .as_ref()
                                .is_some_and(|(_, rep, _, _, _, _)| {
                                    rep.feasible
                                        && !rep.issues.iter().any(|i| {
                                            matches!(
                                                i.severity,
                                                AuditSeverity::Warn | AuditSeverity::Error
                                            )
                                        })
                                });
                        if self.cur_seen_fin_keys.len() >= 4 {
                            break;
                        }
                        if self.cur_seen_fin_keys.len() >= fin_cap && best_is_clean {
                            break;
                        }
                        let (scr_val, hyp_idx, ctrl_slot, _, ref cand_prog) =
                            self.cur_screened[self.cur_screen_cursor];
                        if !self.cur_seen_fin_keys.is_empty()
                            && best_is_clean
                            && scr_val < top_screen_val * 0.96
                        {
                            break;
                        }
                        if !fin_tasks.is_empty()
                            && (self.cur_seen_fin_keys.len() >= fin_cap
                                || scr_val < top_screen_val * 0.96)
                        {
                            break;
                        }

                        self.cur_screen_cursor += 1;
                        let sig = build_prog_sig(cand_prog);
                        let dkey = ProgSigKey {
                            hyp_idx: hyp_idx as u8,
                            ctrl_slot,
                            cushion_milli,
                            sig: sig.clone(),
                        };
                        if self.cur_seen_fin_keys.contains(&dkey) {
                            continue;
                        }
                        self.cur_seen_fin_keys.push(dkey.clone());

                        if let Some((obj, rep, h_idx, c_slot, f_inps, f_prg, sims)) =
                            self.deep_fin_cache.remove(&(tier as u8, dkey.clone()))
                        {
                            self.sims_evaluated += sims;
                            if self
                                .cur_best_native
                                .as_ref()
                                .is_none_or(|(prev_sc, _, _, _, _, _)| obj > *prev_sc)
                            {
                                self.cur_best_native =
                                    Some((obj, rep, h_idx, c_slot, f_inps, f_prg));
                            }
                            continue;
                        }

                        let cand_prog = cand_prog.clone();
                        let hyp = &self.env.hypotheses[hyp_idx];
                        let precomputed_base = if let Some(cached) = self.deep_opt_cache.get(&dkey)
                        {
                            Some(cached.clone())
                        } else if let Some(reused) = Self::find_reusable_zero_chg(
                            &self.deep_opt_cache,
                            catalog,
                            hyp,
                            hyp_idx,
                            ctrl_slot,
                            cushion_milli,
                            &sig,
                        ) {
                            self.deep_opt_cache.insert(dkey, reused.clone());
                            Some(reused)
                        } else {
                            None
                        };

                        fin_tasks.push(SolveShardTask::DeepFinalist {
                            tier,
                            hyp_idx,
                            ctrl_slot,
                            cushion_milli,
                            cand_prog,
                            precomputed_base,
                        });

                        if self.cur_seen_fin_keys.len() >= fin_cap {
                            break;
                        }
                    }

                    if !fin_tasks.is_empty() {
                        self.append_lookahead_parallel_tasks(catalog, &mut fin_tasks);
                        return SolveSessionStep::Pending(fin_tasks);
                    }
                    self.tier_stage = TierStage::WeaponUpgrade;
                }
                TierStage::WeaponUpgrade => {
                    self.tier_stage = TierStage::CarryOverAndRecord;
                    if self.env.req.gear_scope == GearScope::WeaponsAndEquips
                        && let Some((_, _, hyp_idx, ctrl_slot, ref keep_inputs, ref keep_prog)) =
                            self.cur_best_native
                    {
                        return SolveSessionStep::Pending(vec![SolveShardTask::WeaponUpgrade {
                            tier,
                            hyp_idx,
                            ctrl_slot,
                            cushion_milli,
                            keep_inputs: keep_inputs.clone(),
                            keep_prog: keep_prog.clone(),
                        }]);
                    }
                }
                TierStage::CarryOverAndRecord => {
                    let req = &self.env.req;
                    let horizon_ms = self.env.horizon_ms;
                    let squad_template = &self.env.squad_template;
                    let hypotheses = &self.env.hypotheses;

                    let mut best_report = self.cur_best_native.take();
                    for (prev_hyp_idx, prev_ctrl, prev_inputs, prev_prog, prev_dps) in
                        &self.carry_over_solutions
                    {
                        let needs_fallback =
                            best_report.as_ref().is_none_or(|(_, rep, _, _, _, _)| {
                                !rep.feasible || rep.elapsed_dps + 0.5 < *prev_dps
                            });
                        if !needs_fallback {
                            continue;
                        }
                        let hyp = &hypotheses[*prev_hyp_idx];
                        let mut warm_prev = hyp.clone();
                        warm_prev.seed_inputs.clone_from(prev_inputs);
                        let carry_scope = if req.gear_scope == GearScope::LockedOnly {
                            GearScope::LockedOnly
                        } else {
                            GearScope::KeepWeapons
                        };
                        let (reopt_inputs, reopt_prog, _, _) = optimize_loadout_for_program(
                            catalog,
                            squad_template,
                            &warm_prev,
                            carry_scope,
                            &req.target,
                            req.scenario,
                            horizon_ms,
                            *prev_ctrl,
                            prev_prog,
                            cushion,
                            true,
                            true,
                            &mut self.sims_evaluated,
                        );
                        let eval_cand =
                            |inps: Vec<SlotLoadoutInput>, prg: Vec<ProgramInstruction>| {
                                let opt_panels = compute_squad_panels(catalog, &inps);
                                let opt_squad =
                                    squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
                                let opt_role_reports = role_reports_for_squad(&opt_squad, &inps);
                                let primary_slot = opt_squad
                                    .iter()
                                    .find(|s| s.role == ResolvedRole::PrimaryCore)
                                    .map(|s| s.slot);
                                let rep = build_tier_solution_report(
                                    catalog,
                                    tier,
                                    &opt_squad,
                                    &req.squad,
                                    &inps,
                                    &opt_role_reports,
                                    &req.target,
                                    req.scenario,
                                    horizon_ms,
                                    *prev_ctrl,
                                    prg.clone(),
                                    false,
                                    true,
                                );
                                let obj =
                                    tier_objective_score(tier, req.scenario, primary_slot, &rep);
                                let clean = rep.feasible
                                    && !rep.issues.iter().any(|i| {
                                        matches!(
                                            i.severity,
                                            AuditSeverity::Warn | AuditSeverity::Error
                                        )
                                    });
                                (obj, clean, rep, inps, prg)
                            };

                        let cand_reopt = eval_cand(reopt_inputs, reopt_prog);
                        let (obj, cand_clean, report, chosen_inps, chosen_prg) =
                            if cand_reopt.1 && cand_reopt.2.elapsed_dps + 0.5 >= *prev_dps {
                                cand_reopt
                            } else {
                                let cand_exact = eval_cand(prev_inputs.clone(), prev_prog.clone());
                                if cand_exact.1
                                    && (!cand_reopt.1
                                        || cand_exact.2.elapsed_dps > cand_reopt.2.elapsed_dps)
                                {
                                    cand_exact
                                } else {
                                    cand_reopt
                                }
                            };

                        if best_report
                            .as_ref()
                            .is_none_or(|(_, cur_rep, _, _, _, _)| {
                                let cur_clean = cur_rep.feasible
                                    && !cur_rep.issues.iter().any(|i| {
                                        matches!(
                                            i.severity,
                                            AuditSeverity::Warn | AuditSeverity::Error
                                        )
                                    });
                                (cand_clean && !cur_clean)
                                    || (cand_clean == cur_clean
                                        && ((report.feasible && !cur_rep.feasible)
                                            || (report.feasible == cur_rep.feasible
                                                && report.elapsed_dps
                                                    > cur_rep.elapsed_dps + 0.5)))
                            })
                        {
                            best_report = Some((
                                obj,
                                report,
                                *prev_hyp_idx,
                                *prev_ctrl,
                                chosen_inps,
                                chosen_prg,
                            ));
                        }
                    }

                    if let Some((_, winning, win_hyp_idx, win_ctrl, win_inputs, win_prog)) =
                        best_report
                    {
                        if tier == TierKey::Standard {
                            self.std_winner_pair = Some((win_hyp_idx, win_ctrl));
                        }
                        self.carry_over_solutions.push((
                            win_hyp_idx,
                            win_ctrl,
                            win_inputs,
                            win_prog,
                            winning.elapsed_dps,
                        ));
                        let opt_inputs: Vec<SlotLoadoutInput> = req
                            .squad
                            .iter()
                            .enumerate()
                            .map(|(i, base)| {
                                let mut m = base.clone();
                                if let Some(ch) =
                                    winning.squad_loadout.iter().find(|g| g.slot as usize == i)
                                {
                                    m.weapon_id = ch.weapon_id.clone();
                                    m.equip_ids = ch.equip_ids.clone();
                                }
                                m
                            })
                            .collect();
                        self.tier_final_specs.push((
                            tier,
                            Some((win_hyp_idx, win_ctrl, opt_inputs, winning.program)),
                        ));
                    } else {
                        self.tier_final_specs.push((tier, None));
                    }

                    self.cur_tier_idx += 1;
                    self.tier_stage = TierStage::EnsureBeams;
                }
            }
        }
    }

    fn rank_screened_for_tier(
        &self,
        tier: TierKey,
    ) -> Vec<(
        f64,
        usize,
        u8,
        Vec<SlotLoadoutInput>,
        Vec<ProgramInstruction>,
    )> {
        let req = &self.env.req;
        let cushion_milli = (tier_charge_cushion(tier) * 1000.0).round() as u16;
        let mut global_screened = Vec::new();
        let user_has_prefer = req
            .derived_policies
            .iter()
            .any(|dp| dp.mode == crate::combat::api::DerivedMovePolicyMode::Prefer);

        for (hyp_idx, _hyp) in self.env.hypotheses.iter().enumerate() {
            let prep = &self.env.prepared_hyps[hyp_idx];
            for &ctrl_slot in &prep.ctrl_candidates {
                let cands = self.candidates_for(tier, hyp_idx, ctrl_slot);
                for cand in cands {
                    if tier != TierKey::Limit
                        && cand.has_zero_sp_cancel
                        && !cand.has_preferred_policy
                    {
                        continue;
                    }
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig: build_prog_sig(&cand.program),
                    };
                    let Some((ad_inputs, ad_prog, ad_dps, _)) =
                        self.fast_screen_cache.get(&skey).cloned()
                    else {
                        continue;
                    };
                    let pref_rank_boost = if user_has_prefer && cand.has_preferred_policy {
                        ad_dps * 0.12
                    } else {
                        0.0
                    };
                    let rank_val = match tier {
                        TierKey::Easy => {
                            (ad_dps + pref_rank_boost)
                                * if cand.has_tail_variation { 0.975 } else { 1.0 }
                                - (ad_prog.len() as f64) * 35.0
                        }
                        TierKey::Standard => {
                            let explicit_sub_ults: f64 = req
                                .squad
                                .iter()
                                .enumerate()
                                .take(4)
                                .filter(|(_, inp)| {
                                    inp.role_intent == crate::combat::api::RoleIntent::SubCore
                                })
                                .map(|(si, _)| {
                                    let has_u = ad_prog.iter().any(|p| {
                                        p.slot as usize == si
                                            && p.action == InstructionActionKind::Ultimate
                                    });
                                    if has_u { ad_dps * 0.14 } else { 0.0 }
                                })
                                .sum();
                            ad_dps + pref_rank_boost + explicit_sub_ults
                                - (ad_prog.len() as f64) * 12.0
                        }
                        TierKey::Limit => ad_dps + pref_rank_boost,
                    };
                    global_screened.push((rank_val, hyp_idx, ctrl_slot, ad_inputs, ad_prog));
                }
            }
        }
        global_screened.sort_by(|a, b| b.0.total_cmp(&a.0));
        global_screened
    }

    /// Fills idle worker slots during a small `DeepFinalist` wave with guaranteed, zero-waste
    /// non-overlapping `FastScreen` and top-`fin_cap` `DeepFinalist` shards from subsequent tiers,
    /// strictly preserving cross-tier 0-charge cache reuse (`sims_evaluated` and outputs 100% unchanged).
    fn append_lookahead_parallel_tasks(
        &mut self,
        catalog: &CombatCatalogIndex,
        tasks: &mut Vec<SolveShardTask>,
    ) {
        let mut in_flight_base_sigs: FxHashSet<(u8, u8, Vec<ProgSigTuple>)> = FxHashSet::default();
        for t in tasks.iter() {
            if let SolveShardTask::DeepFinalist {
                hyp_idx,
                ctrl_slot,
                cand_prog,
                precomputed_base,
                ..
            } = t
                && precomputed_base.is_none()
            {
                in_flight_base_sigs.insert((*hyp_idx as u8, *ctrl_slot, build_prog_sig(cand_prog)));
            }
        }

        let any_zsp_cancel = self.env.prepared_hyps.iter().any(|p| p.has_zsp_cancel);
        let mut in_flight_fs_sigs: FxHashSet<(u8, u8, Vec<ProgSigTuple>)> = FxHashSet::default();

        for fut_idx in (self.cur_tier_idx + 1)..ALL_TIERS.len() {
            let fut_tier = ALL_TIERS[fut_idx];
            if fut_tier == TierKey::Limit && any_zsp_cancel && self.std_winner_pair.is_none() {
                continue;
            }
            let fut_cm = (tier_charge_cushion(fut_tier) * 1000.0).round() as u16;

            // 1. Check/populate `fast_screen_cache` for `fut_tier`, queuing any non-overlapping misses
            let mut all_fs_ready = true;
            let mut queued_fs: FxHashSet<ProgSigKey> = FxHashSet::default();
            for (hyp_idx, hyp) in self.env.hypotheses.iter().enumerate() {
                let prep = &self.env.prepared_hyps[hyp_idx];
                for &ctrl_slot in &prep.ctrl_candidates {
                    let synth_tier = self.synth_tier_for(fut_tier, hyp_idx, ctrl_slot);
                    if !self
                        .beam_cand_cache
                        .contains_key(&(hyp_idx as u8, ctrl_slot, synth_tier as u8))
                    {
                        all_fs_ready = false;
                        continue;
                    }
                    let cands = self.candidates_for(fut_tier, hyp_idx, ctrl_slot);
                    for cand in cands {
                        if fut_tier != TierKey::Limit
                            && cand.has_zero_sp_cancel
                            && !cand.has_preferred_policy
                        {
                            continue;
                        }
                        let sig = build_prog_sig(&cand.program);
                        let skey = ProgSigKey {
                            hyp_idx: hyp_idx as u8,
                            ctrl_slot,
                            cushion_milli: fut_cm,
                            sig: sig.clone(),
                        };
                        if self.fast_screen_cache.contains_key(&skey) {
                            continue;
                        }
                        if let Some(reused) = Self::find_reusable_zero_chg(
                            &self.fast_screen_cache,
                            catalog,
                            hyp,
                            hyp_idx,
                            ctrl_slot,
                            fut_cm,
                            &sig,
                        ) {
                            self.fast_screen_cache.insert(skey, reused);
                            continue;
                        }
                        all_fs_ready = false;
                        if in_flight_fs_sigs.contains(&(hyp_idx as u8, ctrl_slot, sig.clone())) {
                            continue;
                        }
                        if queued_fs.insert(skey) {
                            in_flight_fs_sigs.insert((hyp_idx as u8, ctrl_slot, sig));
                            tasks.push(SolveShardTask::FastScreen {
                                hyp_idx,
                                ctrl_slot,
                                cushion_milli: fut_cm,
                                raw_program: cand.program,
                            });
                        }
                    }
                }
            }

            if !all_fs_ready {
                continue;
            }

            // 2. All FastScreens for `fut_tier` are ready: speculate guaranteed initial finalists (`0..fin_cap` within 96% of top)!
            let screened = self.rank_screened_for_tier(fut_tier);
            let top_val = screened.first().map(|x| x.0).unwrap_or(0.0);
            let fut_cap = 2;
            let mut seen_fut_keys: Vec<ProgSigKey> = Vec::with_capacity(fut_cap);

            for (scr_val, hyp_idx, ctrl_slot, _, cand_prog) in screened {
                if !seen_fut_keys.is_empty() && scr_val < top_val * 0.96 {
                    break;
                }
                let sig = build_prog_sig(&cand_prog);
                let dkey = ProgSigKey {
                    hyp_idx: hyp_idx as u8,
                    ctrl_slot,
                    cushion_milli: fut_cm,
                    sig: sig.clone(),
                };
                if seen_fut_keys.contains(&dkey) {
                    continue;
                }
                seen_fut_keys.push(dkey.clone());

                if !self.deep_fin_cache.contains_key(&(fut_tier as u8, dkey.clone()))
                    && !in_flight_base_sigs.contains(&(hyp_idx as u8, ctrl_slot, sig.clone()))
                {
                    let hyp = &self.env.hypotheses[hyp_idx];
                    let precomputed_base = if let Some(cached) = self.deep_opt_cache.get(&dkey) {
                        Some(cached.clone())
                    } else if let Some(reused) = Self::find_reusable_zero_chg(
                        &self.deep_opt_cache,
                        catalog,
                        hyp,
                        hyp_idx,
                        ctrl_slot,
                        fut_cm,
                        &sig,
                    ) {
                        self.deep_opt_cache.insert(dkey, reused.clone());
                        Some(reused)
                    } else {
                        in_flight_base_sigs.insert((hyp_idx as u8, ctrl_slot, sig));
                        None
                    };

                    tasks.push(SolveShardTask::DeepFinalist {
                        tier: fut_tier,
                        hyp_idx,
                        ctrl_slot,
                        cushion_milli: fut_cm,
                        cand_prog,
                        precomputed_base,
                    });
                }

                if seen_fut_keys.len() >= fut_cap {
                    break;
                }
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn execute_shards_native_parallel(
    catalog: &CombatCatalogIndex,
    env: &SharedSolveEnv,
    tasks: &[SolveShardTask],
) -> Vec<SolveShardResult> {
    let n_tasks = tasks.len();
    if n_tasks <= 1 {
        return tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, env, t))
            .collect();
    }
    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4)
        .min(n_tasks);
    if max_threads <= 1 {
        return tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, env, t))
            .collect();
    }
    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<SolveShardResult>>> =
        (0..n_tasks).map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..max_threads {
            s.spawn(|| {
                loop {
                    let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n_tasks {
                        break;
                    }
                    let out = execute_solve_shard(catalog, env, &tasks[i]);
                    *results[i].lock().unwrap() = Some(out);
                }
            });
        }
    });
    results
        .into_iter()
        .map(|m| m.into_inner().unwrap().expect("shard result missing"))
        .collect()
}

pub fn solve_combat_v2_serial(
    catalog: &CombatCatalogIndex,
    req: &CombatSolveV2Request,
) -> CombatSolveV2Response {
    let env = match SharedSolveEnv::build(catalog, req) {
        Ok(e) => Arc::new(e),
        Err(msg) => return CombatSolveV2Response::err(msg),
    };
    let mut session = ParallelSolveSession::new(Arc::clone(&env));
    let mut step = session.start(catalog);
    while let SolveSessionStep::Pending(tasks) = step {
        let results: Vec<SolveShardResult> = tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, &env, t))
            .collect();
        step = session.resume(catalog, results);
    }
    match step {
        SolveSessionStep::Done(resp) => resp,
        SolveSessionStep::Pending(_) => unreachable!(),
    }
}

pub fn solve_combat_v2(
    catalog: &CombatCatalogIndex,
    req: &CombatSolveV2Request,
) -> CombatSolveV2Response {
    #[cfg(target_arch = "wasm32")]
    {
        solve_combat_v2_serial(catalog, req)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let env = match SharedSolveEnv::build(catalog, req) {
            Ok(e) => Arc::new(e),
            Err(msg) => return CombatSolveV2Response::err(msg),
        };
        let mut session = ParallelSolveSession::new(Arc::clone(&env));
        let mut step = session.start(catalog);
        while let SolveSessionStep::Pending(tasks) = step {
            let results = execute_shards_native_parallel(catalog, &env, &tasks);
            step = session.resume(catalog, results);
        }
        match step {
            SolveSessionStep::Done(resp) => resp,
            SolveSessionStep::Pending(_) => unreachable!(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatorStepWire {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub done: bool,
    #[serde(default)]
    pub tasks: Vec<SolveShardTask>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<CombatSolveV2Response>,
}

impl CoordinatorStepWire {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            done: true,
            tasks: Vec::new(),
            response: None,
        }
    }

    fn from_step(step: SolveSessionStep) -> Self {
        match step {
            SolveSessionStep::Pending(tasks) => Self {
                ok: true,
                error: None,
                done: false,
                tasks,
                response: None,
            },
            SolveSessionStep::Done(resp) => Self {
                ok: resp.ok,
                error: resp.error.clone(),
                done: true,
                tasks: Vec::new(),
                response: Some(resp),
            },
        }
    }
}

thread_local! {
    static WORKER_SOLVE_ENV: RefCell<Option<(u32, Arc<SharedSolveEnv>)>> = const { RefCell::new(None) };
    static COORDINATOR_SESSION: RefCell<Option<(u32, ParallelSolveSession)>> = const { RefCell::new(None) };
}

pub fn session_start_v2(
    catalog: &CombatCatalogIndex,
    session_id: u32,
    req: &CombatSolveV2Request,
) -> CoordinatorStepWire {
    let env = match SharedSolveEnv::build(catalog, req) {
        Ok(e) => Arc::new(e),
        Err(msg) => return CoordinatorStepWire::err(msg),
    };
    WORKER_SOLVE_ENV.with(|cell| {
        *cell.borrow_mut() = Some((session_id, Arc::clone(&env)));
    });
    let mut session = ParallelSolveSession::new(env);
    let step = session.start(catalog);
    let wire = CoordinatorStepWire::from_step(step);
    COORDINATOR_SESSION.with(|cell| {
        *cell.borrow_mut() = if wire.done {
            None
        } else {
            Some((session_id, session))
        };
    });
    wire
}

pub fn session_resume_v2(
    catalog: &CombatCatalogIndex,
    session_id: u32,
    results: Vec<SolveShardResult>,
) -> CoordinatorStepWire {
    COORDINATOR_SESSION.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some((active_id, ref mut session)) = *borrow else {
            return CoordinatorStepWire::err("活跃求解会话不存在或已结束");
        };
        if active_id != session_id {
            return CoordinatorStepWire::err("求解会话 ID 已过期");
        }
        let step = session.resume(catalog, results);
        let wire = CoordinatorStepWire::from_step(step);
        if wire.done {
            *borrow = None;
        }
        wire
    })
}

pub fn seed_worker_env_v2(
    catalog: &CombatCatalogIndex,
    session_id: u32,
    req: &CombatSolveV2Request,
) -> Result<(), String> {
    let already_seeded = WORKER_SOLVE_ENV.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|(sid, _)| *sid == session_id)
    });
    if already_seeded {
        return Ok(());
    }
    let env = Arc::new(SharedSolveEnv::build(catalog, req)?);
    WORKER_SOLVE_ENV.with(|cell| {
        *cell.borrow_mut() = Some((session_id, env));
    });
    Ok(())
}

pub fn exec_worker_shard_v2(
    catalog: &CombatCatalogIndex,
    session_id: u32,
    task: &SolveShardTask,
) -> Result<SolveShardResult, String> {
    let env = WORKER_SOLVE_ENV.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|(sid, env)| (*sid == session_id).then(|| Arc::clone(env)))
    });
    let Some(env) = env else {
        return Err(format!("Worker 未缓存会话 {session_id} 的求解上下文"));
    };
    Ok(execute_solve_shard(catalog, &env, task))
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
        false,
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
