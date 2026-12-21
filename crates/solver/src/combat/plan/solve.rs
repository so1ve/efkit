use rustc_hash::FxHashMap;

use crate::combat::api::{
    AttrKey, AuditSeverity, ChargeStatusKind, CombatReplayV2Request, CombatReplayV2Response,
    CombatSolveV2Request, CombatSolveV2Response, CueConditionKind, GearScope,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SlotLoadoutInput,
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
    )>,
}

fn tier_charge_cushion(tier: TierKey) -> f64 {
    match tier {
        TierKey::Easy => 0.04,
        TierKey::Standard => 0.005,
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
)> {
    prog.iter()
        .map(|p| (p.slot, p.action, p.form_id.clone(), p.cue, p.cue_value))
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
) -> (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64) {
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
        return (best_inputs, prog, dps);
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
            let mut win_eqs: Option<([String; 4], SimulationResult, CompiledSlotPanel)> = None;

            for eqs in cand_tuples {
                if eqs == orig_eqs {
                    continue;
                }
                best_inputs[slot_idx].equip_ids = eqs.clone();
                let Some(slot_panel) =
                    compute_single_slot_panel(catalog, &best_inputs[slot_idx], &fixed_auras_ascent)
                else {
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
                }
            }

            if let Some((w_eq, w_sim, w_panel)) = win_eqs {
                best_inputs[slot_idx].equip_ids = w_eq;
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
        let _ = sched_ults;
        let dps = clean_s.world.total_damage
            / ((clean_s.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
        return (best_inputs, active_prog, dps);
    }
    sched_ults = scheduled_ults_for(&fin_sq, &active_prog);
    let _ = sched_ults;
    let fin_dps =
        fin_sim.world.total_damage / ((fin_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);

    (best_inputs, active_prog, fin_dps)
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
        score *= (1.0 - (shortfall / 2500.0).min(0.20)).max(0.80);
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
                    score *= 0.90;
                }
            }
            if report.has_tail_variation {
                score *= 0.84;
            }
            if scenario == ScenarioMode::Sustained && report.charge_repeat_count < 2 {
                score *= 0.82;
            }
            score -= (report.button_press_count as f64) * 140.0;
        }
        TierKey::Standard => {
            let cushion = tier_charge_cushion(TierKey::Standard);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.98;
                }
            }
            score -= (report.button_press_count as f64) * 18.0;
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
    let mut sims_evaluated = 0u32;

    // Pinned manual program optimization (`按此手排轴配装`): NEVER sanitizes or deletes user steps!
    let pinned_solution = if let Some(ref pinned_prog) = req.pinned_program {
        let mut best_pinned: Option<(bool, f64, TierSolutionReport)> = None;
        for hyp in &hypotheses {
            let seed_panels = compute_squad_panels(catalog, &hyp.seed_inputs);
            let seed_sq = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
            let ctrl = select_controller_candidates(&seed_sq, req.pinned_main_control.as_deref())
                .first()
                .copied()
                .unwrap_or(0);
            let (opt_inputs, exact_prog, _) = optimize_loadout_for_program(
                catalog,
                &squad_template,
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
                &mut sims_evaluated,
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
            let key = (rep.feasible, rep.elapsed_dps);
            if best_pinned
                .as_ref()
                .is_none_or(|(bf, bd, _)| (key.0 && !*bf) || (key.0 == *bf && key.1 > *bd))
            {
                best_pinned = Some((key.0, key.1, rep));
            }
        }
        best_pinned.map(|(_, _, r)| r)
    } else {
        None
    };

    struct PreparedHypothesis {
        seed_squad: Vec<SquadSlotStatic>,
        ctrl_candidates: Vec<u8>,
        has_zsp_cancel: bool,
    }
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

    let mut beam_cand_cache: FxHashMap<(u8, u8, u8), Vec<SynthesizedProgram>> =
        FxHashMap::default();
    let mut fast_screen_cache: FxHashMap<
        ProgSigKey,
        (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64),
    > = FxHashMap::default();
    let mut deep_opt_cache: FxHashMap<
        ProgSigKey,
        (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64),
    > = FxHashMap::default();

    let mut tiers_out = Vec::with_capacity(3);
    let mut std_winner_pair: Option<(usize, u8)> = None;
    let mut carry_over_solutions: Vec<(
        usize,
        u8,
        Vec<SlotLoadoutInput>,
        Vec<ProgramInstruction>,
        f64,
    )> = Vec::new();

    for tier in [TierKey::Easy, TierKey::Standard, TierKey::Limit] {
        let cushion = tier_charge_cushion(tier);
        let cushion_milli = (cushion * 1000.0).round() as u16;
        let mut best_native: Option<(
            f64,
            TierSolutionReport,
            usize,
            u8,
            Vec<SlotLoadoutInput>,
            Vec<ProgramInstruction>,
        )> = None;

        // Phase 1 & Phase 2A: Collect and screen all Pareto candidates across `(hyp, ctrl)`
        let mut global_screened: Vec<(
            f64,
            usize,
            u8,
            Vec<SlotLoadoutInput>,
            Vec<ProgramInstruction>,
        )> = Vec::new();

        for (hyp_idx, hyp) in hypotheses.iter().enumerate() {
            let prep = &prepared_hyps[hyp_idx];

            for &ctrl_slot in &prep.ctrl_candidates {
                let is_easy = tier == TierKey::Easy;
                let synth_tier = if is_easy {
                    TierKey::Easy
                } else if !prep.has_zsp_cancel {
                    TierKey::Limit
                } else if tier == TierKey::Standard {
                    TierKey::Standard
                } else if std_winner_pair.is_none_or(|w| w == (hyp_idx, ctrl_slot)) {
                    TierKey::Limit
                } else {
                    TierKey::Standard
                };
                let bkey = (hyp_idx as u8, ctrl_slot, synth_tier as u8);
                let mut candidates = if let Some(cached) = beam_cand_cache.get(&bkey) {
                    cached.clone()
                } else {
                    let cands = synthesize_beam_programs(
                        &prep.seed_squad,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        ctrl_slot,
                        synth_tier,
                        &hyp.envelopes,
                        &req.derived_policies,
                    );
                    beam_cand_cache.insert(bkey, cands.clone());
                    cands
                };
                if tier == TierKey::Limit
                    && prep.has_zsp_cancel
                    && synth_tier == TierKey::Limit
                    && let Some(std_cands) =
                        beam_cand_cache.get(&(hyp_idx as u8, ctrl_slot, TierKey::Standard as u8))
                {
                    candidates.extend(std_cands.iter().cloned());
                }
                if tier == TierKey::Limit
                    && req.scenario == ScenarioMode::Sustained
                    && let Some(easy_cands) =
                        beam_cand_cache.get(&(hyp_idx as u8, ctrl_slot, TierKey::Easy as u8))
                {
                    candidates.extend(easy_cands.iter().cloned());
                }

                for cand in candidates {
                    // For Standard tier, filter out high-ergonomics 0-SP stance cancel toggles
                    // unless the user explicitly requested them via derived policy!
                    if tier == TierKey::Standard
                        && cand.has_zero_sp_cancel
                        && !cand.has_preferred_policy
                    {
                        continue;
                    }

                    let cand_sig = build_prog_sig(&cand.program);
                    let skey = ProgSigKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        cushion_milli,
                        sig: cand_sig.clone(),
                    };
                    let reusable_zero_chg = if cushion_milli == 0 {
                        let std_key = ProgSigKey {
                            hyp_idx: hyp_idx as u8,
                            ctrl_slot,
                            cushion_milli: 5,
                            sig: cand_sig,
                        };
                        fast_screen_cache.get(&std_key).and_then(|res| {
                            let zero_unlocked_chg = res
                                .0
                                .iter()
                                .zip(hyp.universes.iter())
                                .all(|(inp, uopt)| {
                                    uopt.as_ref().is_none_or(|u| u.is_fully_locked)
                                        || count_charge_pieces(catalog, &inp.equip_ids) == 0
                                });
                            zero_unlocked_chg.then(|| res.clone())
                        })
                    } else {
                        None
                    };
                    let (ad_inputs, ad_prog, ad_dps) =
                        if let Some(cached) = fast_screen_cache.get(&skey) {
                            cached.clone()
                        } else if let Some(reused) = reusable_zero_chg {
                            fast_screen_cache.insert(skey, reused.clone());
                            reused
                        } else {
                            let res = optimize_loadout_for_program(
                                catalog,
                                &squad_template,
                                hyp,
                                req.gear_scope,
                                &req.target,
                                req.scenario,
                                horizon_ms,
                                ctrl_slot,
                                &cand.program,
                                cushion,
                                false,
                                false,
                                &mut sims_evaluated,
                            );
                            fast_screen_cache.insert(skey, res.clone());
                            res
                        };

                    let user_has_prefer = req
                        .derived_policies
                        .iter()
                        .any(|dp| dp.mode == crate::combat::api::DerivedMovePolicyMode::Prefer);
                    let pref_rank_boost = if user_has_prefer && cand.has_preferred_policy {
                        ad_dps * 0.12
                    } else {
                        0.0
                    };

                    let rank_val = match tier {
                        TierKey::Easy => {
                            (ad_dps + pref_rank_boost)
                                * if cand.has_tail_variation { 0.85 } else { 1.0 }
                                - (ad_prog.len() as f64) * 120.0
                        }
                        TierKey::Standard => {
                            let explicit_sub_ults: f64 = req
                                .squad
                                .iter()
                                .enumerate()
                                .take(4)
                                .filter(|(_, inp)| inp.role_intent == crate::combat::api::RoleIntent::SubCore)
                                .map(|(si, _)| {
                                    let has_u = ad_prog.iter().any(|p| {
                                        p.slot as usize == si
                                            && p.action == InstructionActionKind::Ultimate
                                    });
                                    if has_u { ad_dps * 0.14 } else { 0.0 }
                                })
                                .sum();
                            ad_dps + pref_rank_boost + explicit_sub_ults - (ad_prog.len() as f64) * 15.0
                        }
                        TierKey::Limit => ad_dps + pref_rank_boost,
                    };
                    global_screened.push((rank_val, hyp_idx, ctrl_slot, ad_inputs, ad_prog));
                }
            }
        }

        global_screened.sort_by(|a, b| b.0.total_cmp(&a.0));

        // Phase 2B & Phase 3: Deep multi-suit ascent + Exact 1-piece & off-piece-shift
        //                     hill climbing + Joint Burst Re-Polish on Top Finalists!
        let top_screen_val = global_screened.first().map(|x| x.0).unwrap_or(0.0);
        let mut seen_fin_keys = Vec::with_capacity(4);
        for (scr_val, hyp_idx, ctrl_slot, _, cand_prog) in global_screened {
            if seen_fin_keys.len() >= 4 {
                break;
            }
            // Keep scanning up to 4 finalists if our best finalist so far still emitted an audit warning
            let best_is_clean = best_native.as_ref().is_some_and(|(_, rep, _, _, _, _)| {
                rep.feasible
                    && !rep
                        .issues
                        .iter()
                        .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error))
            });
            let fin_cap = if tier == TierKey::Easy { 1 } else { 2 };
            if seen_fin_keys.len() >= fin_cap && best_is_clean {
                break;
            }
            if !seen_fin_keys.is_empty() && best_is_clean && scr_val < top_screen_val * 0.96 {
                break;
            }
            let hyp = &hypotheses[hyp_idx];
            let sig = build_prog_sig(&cand_prog);
            let dkey = ProgSigKey {
                hyp_idx: hyp_idx as u8,
                ctrl_slot,
                cushion_milli,
                sig,
            };
            if seen_fin_keys.contains(&dkey) {
                continue;
            }
            seen_fin_keys.push(dkey.clone());

            let base_eq_scope = if req.gear_scope == GearScope::LockedOnly {
                GearScope::LockedOnly
            } else {
                GearScope::KeepWeapons
            };
            let (mut opt_inputs, mut clean_prog, _) =
                if let Some(cached) = deep_opt_cache.get(&dkey) {
                    cached.clone()
                } else {
                    let res = optimize_loadout_for_program(
                        catalog,
                        &squad_template,
                        hyp,
                        base_eq_scope,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        ctrl_slot,
                        &cand_prog,
                        cushion,
                        false,
                        true,
                        &mut sims_evaluated,
                    );
                    deep_opt_cache.insert(dkey, res.clone());
                    res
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
                true,
            );
            let mut obj = tier_objective_score(tier, req.scenario, primary_slot, &report);

            // Phase 3: Re-run Burst Rollout Beam on the converged optimal gear panels
            // (re-adapting equipment on `warm_hyp` seeded with `opt_inputs` so already-optimized weapons are kept!)
            if let Some(polished_prog) = polish_program_burst_on_squad(
                &opt_squad,
                &req.target,
                req.scenario,
                horizon_ms,
                ctrl_slot,
                tier,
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
                let (pol_inputs, pol_clean, _) = optimize_loadout_for_program(
                    catalog,
                    &squad_template,
                    &warm_hyp,
                    pol_scope,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    ctrl_slot,
                    &polished_prog,
                    cushion,
                    false,
                    true,
                    &mut sims_evaluated,
                );
                let pol_panels = compute_squad_panels(catalog, &pol_inputs);
                let pol_squad = squad_template.instantiate_with_roles(&pol_panels, &hyp.roles);
                let pol_roles = role_reports_for_squad(&pol_squad, &pol_inputs);
                let pol_rep = build_tier_solution_report(
                    catalog,
                    tier,
                    &pol_squad,
                    &req.squad,
                    &pol_inputs,
                    &pol_roles,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    ctrl_slot,
                    pol_clean.clone(),
                    false,
                    true,
                );
                let pol_obj = tier_objective_score(tier, req.scenario, primary_slot, &pol_rep);
                if pol_rep.feasible && pol_obj > obj + 1e-3 {
                    opt_inputs = pol_inputs;
                    clean_prog = pol_clean;
                    report = pol_rep;
                    obj = pol_obj;
                }
            }

            if best_native
                .as_ref()
                .is_none_or(|(prev_sc, _, _, _, _, _)| obj > *prev_sc)
            {
                best_native = Some((obj, report, hyp_idx, ctrl_slot, opt_inputs, clean_prog));
            }
        }

        // Phase 4: Monotonic Weapon + Joint Equip Upgrade (`WeaponsAndEquips`)
        //          Starts strictly from the converged `KeepWeapons` winner `best_native` and only
        //          accepts an upgrade that monotonically preserves or improves clean DPS & objective!
        if req.gear_scope == GearScope::WeaponsAndEquips
            && let Some((
                ref mut keep_obj,
                ref mut keep_rep,
                hyp_idx,
                ctrl_slot,
                ref mut keep_inputs,
                ref mut keep_prog,
            )) = best_native
        {
            let hyp = &hypotheses[hyp_idx];
            let mut warm_hyp = hyp.clone();
            warm_hyp.seed_inputs.clone_from(keep_inputs);
            let (wpn_inputs, wpn_prog, _) = optimize_loadout_for_program(
                catalog,
                &squad_template,
                &warm_hyp,
                GearScope::WeaponsAndEquips,
                &req.target,
                req.scenario,
                horizon_ms,
                ctrl_slot,
                keep_prog,
                cushion,
                false,
                true,
                &mut sims_evaluated,
            );
            let any_wpn_diff = wpn_inputs
                .iter()
                .zip(keep_inputs.iter())
                .any(|(a, b)| a.weapon_id != b.weapon_id || a.equip_ids != b.equip_ids);
            if any_wpn_diff {
                let wpn_panels = compute_squad_panels(catalog, &wpn_inputs);
                let wpn_squad = squad_template.instantiate_with_roles(&wpn_panels, &hyp.roles);
                let primary_slot = wpn_squad
                    .iter()
                    .find(|s| s.role == ResolvedRole::PrimaryCore)
                    .map(|s| s.slot);
                let wpn_roles = role_reports_for_squad(&wpn_squad, &wpn_inputs);
                let wpn_rep = build_tier_solution_report(
                    catalog,
                    tier,
                    &wpn_squad,
                    &req.squad,
                    &wpn_inputs,
                    &wpn_roles,
                    &req.target,
                    req.scenario,
                    horizon_ms,
                    ctrl_slot,
                    wpn_prog.clone(),
                    false,
                    true,
                );
                let wpn_obj = tier_objective_score(tier, req.scenario, primary_slot, &wpn_rep);
                let keep_clean = keep_rep.feasible
                    && !keep_rep
                        .issues
                        .iter()
                        .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error));
                let wpn_clean = wpn_rep.feasible
                    && !wpn_rep
                        .issues
                        .iter()
                        .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error));
                if wpn_rep.feasible
                    && (wpn_clean || !keep_clean)
                    && wpn_rep.elapsed_dps + 1e-4 >= keep_rep.elapsed_dps
                    && wpn_obj + 1e-3 >= *keep_obj
                {
                    *keep_obj = wpn_obj;
                    *keep_rep = wpn_rep;
                    *keep_inputs = wpn_inputs;
                    *keep_prog = wpn_prog;
                }
            }
        }

        // Strict tier monotonicity guard (`Limit >= Standard >= Easy` on raw elapsed DPS)
        let mut best_report = best_native;
        for (prev_hyp_idx, prev_ctrl, prev_inputs, prev_prog, prev_dps) in &carry_over_solutions {
            let needs_fallback = best_report.as_ref().is_none_or(|(_, rep, _, _, _, _)| {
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
            // Re-optimize gear under the CURRENT tier's looser cushion (`0.04 -> 0.005 -> 0.0`)
            // so carried-over rotations shed unneeded charge pieces and maintain 1-piece optimality!
            let (reopt_inputs, reopt_prog, _) = optimize_loadout_for_program(
                catalog,
                &squad_template,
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
                &mut sims_evaluated,
            );
            let eval_cand = |inps: Vec<SlotLoadoutInput>, prg: Vec<ProgramInstruction>| {
                let opt_panels = compute_squad_panels(catalog, &inps);
                let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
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
                let obj = tier_objective_score(tier, req.scenario, primary_slot, &rep);
                let clean = rep.feasible
                    && !rep
                        .issues
                        .iter()
                        .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error));
                (obj, clean, rep, inps, prg)
            };

            let cand_reopt = eval_cand(reopt_inputs, reopt_prog);
            let (obj, cand_clean, report, chosen_inps, chosen_prg) =
                if cand_reopt.1 && cand_reopt.2.elapsed_dps + 0.5 >= *prev_dps {
                    cand_reopt
                } else {
                    let cand_exact = eval_cand(prev_inputs.clone(), prev_prog.clone());
                    if cand_exact.1 && (!cand_reopt.1 || cand_exact.2.elapsed_dps > cand_reopt.2.elapsed_dps) {
                        cand_exact
                    } else {
                        cand_reopt
                    }
                };

            if best_report.as_ref().is_none_or(|(_, cur_rep, _, _, _, _)| {
                let cur_clean = cur_rep.feasible
                    && !cur_rep
                        .issues
                        .iter()
                        .any(|i| matches!(i.severity, AuditSeverity::Warn | AuditSeverity::Error));
                (cand_clean && !cur_clean)
                    || (cand_clean == cur_clean
                        && ((report.feasible && !cur_rep.feasible)
                            || (report.feasible == cur_rep.feasible
                                && report.elapsed_dps > cur_rep.elapsed_dps + 0.5)))
            }) {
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

        if let Some((_, mut winning, win_hyp_idx, win_ctrl, win_inputs, win_prog)) = best_report {
            if tier == TierKey::Standard {
                std_winner_pair = Some((win_hyp_idx, win_ctrl));
            }
            carry_over_solutions.push((
                win_hyp_idx,
                win_ctrl,
                win_inputs,
                win_prog,
                winning.elapsed_dps,
            ));
            let hyp = &hypotheses[win_hyp_idx];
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
            let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
            let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);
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
                true,
            ));
        }
    }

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
