use rustc_hash::FxHashMap;

use crate::combat::api::{
    AttrKey, ChargeStatusKind, CombatReplayV2Request, CombatReplayV2Response,
    CombatSolveV2Request, CombatSolveV2Response, CueConditionKind, GearScope,
    InstructionActionKind, ProgramInstruction, ResolvedRole, ScenarioMode, SlotLoadoutInput,
    SlotRoleReport, StanceId, TierKey, TierSolutionReport,
};
use crate::combat::build::domain::{SlotGearCandidate, build_slot_gear_domain};
use crate::combat::build::panel::{collect_team_panel_auras, compute_squad_panels};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::scheduler::{SimulationResult, execute_program};
use crate::combat::engine::world::{
    PreCompiledSquadTemplate, SquadSlotStatic, WorldState, compile_squad_static,
};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    AllyWorldSummary, BuffKind, EffectEmitter, MoveList, StartView, StatusEffectKind, WorldEffect,
    WorldView,
};
use crate::combat::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, resolve_squad_roles,
    select_controller_candidates,
};
use crate::combat::plan::energy::compute_slot_charge_reports;
use crate::combat::plan::loop_synth::{
    generate_candidate_programs, sanitize_candidate_via_dry_run,
};
use crate::combat::report::audit::compare_manual_vs_benchmark;
use crate::combat::report::trace::build_tier_solution_report;

const RELATIVE_TIE_BAND: f64 = 0.003; // < 0.3% relative team DPS tie-break band

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OptCacheKey {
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

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct QuickSimCacheKey {
    hyp_idx: u8,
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
}

fn tier_charge_cushion(tier: TierKey) -> f64 {
    match tier {
        TierKey::Easy => 0.06,
        TierKey::Standard => 0.015,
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

fn panel_support_scaling_stat(
    s: &SquadSlotStatic,
    panel: &crate::combat::build::panel::CompiledSlotPanel,
) -> i32 {
    let r = &panel.report;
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

fn slot_support_scaling_stat(s: &SquadSlotStatic) -> i32 {
    panel_support_scaling_stat(s, &s.panel)
}

fn slot_can_trigger_team_aura(
    s: &SquadSlotStatic,
    slot0_elem: crate::combat::api::Elem,
    sk: SuitProcKind,
) -> bool {
    if !matches!(
        sk,
        SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
    ) {
        return false;
    }
    let init_st = s.kit.initial_state(StartView {
        slot: s.slot,
        hot_start: true,
    });
    let view = WorldView {
        my_slot: s.slot,
        controller_slot: s.slot,
        slot0_elem,
        elapsed_ms: 1000,
        combat_ms: 1000,
        sp_milli: 300_000,
        my_energy_milli: s.panel.ult_cost_milli,
        my_ult_cost_milli: s.panel.ult_cost_milli,
        my_combo_cd_remain_ms: 0,
        my_ult_cd_remain_ms: 0,
        my_actor_busy_remain_ms: 0,
        runtime_wisd: s.panel.report.wisd_val,
        runtime_will: s.panel.report.will_val,
        runtime_crit_rate: s.panel.report.crit_rate,
        runtime_arts_intensity: s.panel.arts_intensity_f64,
        target_inflict_elem: Some(slot0_elem),
        target_inflict_stacks: 2,
        target_last_arts_elem: Some(slot0_elem),
        target_break_stacks: 2,
        target_staggered: false,
        target_burning: false,
        target_conduct_level: 0,
        target_frozen: false,
        target_corrupt: false,
        target_fracture: false,
        target_immobilized: false,
        target_slowed: false,
        target_has_phys_vuln: false,
        target_entities_mask: 0,
        active_fields_mask: 0,
        allies: [AllyWorldSummary::default(); 4],
        target_has_damage_pool_owned_by_me: false,
        target_damage_pool_remain_ms: 0,
        active_combo_prompt: None,
        _marker: std::marker::PhantomData,
    };
    let mut moves = MoveList {
        items: Vec::with_capacity(8),
    };
    s.kit.describe_moves(&init_st, view, &mut moves);
    let mut fx = Vec::new();
    for mv in &moves.items {
        let mut st = init_st.clone();
        for (_, cue) in mv.cues.iter() {
            let mut em = EffectEmitter::new(&mut fx);
            s.kit.resolve_cue(&mut st, cue, view, &mut em);
        }
    }
    match sk {
        SuitProcKind::Heal01 => fx
            .iter()
            .any(|e| matches!(e, WorldEffect::TriggerHealProc { .. })),
        SuitProcKind::Tuohuang => fx
            .iter()
            .any(|e| matches!(e, WorldEffect::RecoverSkillSp { .. })),
        SuitProcKind::Changxi => fx.iter().any(|e| match e {
            WorldEffect::ApplyBuff(req) => {
                matches!(req.kind, BuffKind::TeamAmp | BuffKind::EnemyVuln)
            }
            WorldEffect::ApplyStatusEffect { kind, .. } => {
                matches!(kind, StatusEffectKind::Shelter | StatusEffectKind::Weaken)
            }
            _ => false,
        }),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct SupportSemanticTieScore {
    active_team_aura_suit: u8,
    has_any_3pc_suit: u8,
    fewer_charge_pieces: i8,
    support_scaling_stat: i32,
}

fn compute_slot_tie_score(
    sq: &[SquadSlotStatic],
    sim: &SimulationResult,
    slot_idx: usize,
    charge_pieces: u8,
) -> SupportSemanticTieScore {
    let Some((d_idx, s)) = sq
        .iter()
        .enumerate()
        .find(|(_, s)| s.slot as usize == slot_idx)
    else {
        return SupportSemanticTieScore {
            active_team_aura_suit: 0,
            has_any_3pc_suit: 0,
            fewer_charge_pieces: -(charge_pieces as i8),
            support_scaling_stat: 0,
        };
    };
    let sk = s.panel.suit_passive.kind;
    let duplicate_nonstack_aura = matches!(
        sk,
        SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
    ) && sq
        .iter()
        .enumerate()
        .any(|(other_d, os)| other_d != d_idx && os.panel.suit_passive.kind == sk);
    let active_aura = if s.role == ResolvedRole::PureSupport
        && !duplicate_nonstack_aura
        && slot_triggered_team_aura_suit(&sim.world, d_idx as u8, sk)
    {
        1
    } else {
        0
    };
    // Do not reward a 0-combo Yinglong 3pc on PureSupport over a real support/stat set
    let dead_selfish_suit = s.role == ResolvedRole::PureSupport
        && sk == SuitProcKind::Yinglong
        && sim.world.slots[d_idx].stats.combo_casts == 0;
    let is_beginner_3pc =
        s.panel.report.active_suit_id.as_deref() == Some("suit_generaltype");
    let has_3pc = u8::from(
        sk != SuitProcKind::None
            && !is_beginner_3pc
            && !dead_selfish_suit
            && !duplicate_nonstack_aura,
    );
    let scaling = if s.role == ResolvedRole::PureSupport {
        slot_support_scaling_stat(s)
    } else {
        0
    };

    SupportSemanticTieScore {
        active_team_aura_suit: active_aura,
        has_any_3pc_suit: has_3pc,
        fewer_charge_pieces: -(charge_pieces as i8),
        support_scaling_stat: scaling,
    }
}

fn is_candidate_better(
    cand_uf: (bool, u8, u16),
    cand_dps: f64,
    cand_tie: SupportSemanticTieScore,
    cur_uf: (bool, u8, u16),
    cur_dps: f64,
    cur_tie: SupportSemanticTieScore,
) -> bool {
    if cand_uf != cur_uf {
        return cand_uf > cur_uf;
    }
    let hi = cand_dps.max(cur_dps).max(1.0);
    let rel_diff = (cand_dps - cur_dps).abs() / hi;
    if rel_diff > RELATIVE_TIE_BAND {
        return cand_dps > cur_dps;
    }
    // Within < 0.3% relative team DPS: prefer active team-aura suits, fewer excess charge pieces,
    // and support scaling stats (Will/Wisd) before breaking exact ties on raw DPS!
    if cand_tie != cur_tie {
        cand_tie > cur_tie
    } else {
        cand_dps > cur_dps + 0.1
    }
}

#[allow(clippy::too_many_arguments)]
fn optimize_gear_for_program(
    catalog: &CombatCatalogIndex,
    squad_template: &PreCompiledSquadTemplate,
    hyp: &TacticalHypothesis,
    domains: &[Vec<SlotGearCandidate>],
    target: &crate::combat::api::TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    controller_slot: u8,
    raw_program: &[ProgramInstruction],
    charge_cushion: f64,
    preserve_exact_program: bool,
    sims_counter: &mut u32,
) -> (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64) {
    let mut best_inputs = hyp.seed_inputs.clone();

    let inc_panels = compute_squad_panels(catalog, &best_inputs);
    let inc_squad = squad_template.instantiate_with_roles(&inc_panels, &hyp.roles);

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
        compute_slot_charge_reports(&inc_squad, &probe_sim.world, raw_program, scenario);

    let scheduled_ult_counts: [u8; 4] = std::array::from_fn(|d_idx| {
        let Some(s) = inc_squad.get(d_idx) else {
            return 0;
        };
        raw_program
            .iter()
            .filter(|inst| {
                inst.action == InstructionActionKind::Ultimate
                    && (inst.matches_operator(&s.operator_id, &s.operator_name)
                        || inst.slot == s.slot)
            })
            .count() as u8
    });

    let matches_hyp_stance = |slot_idx: usize, cand: &SlotGearCandidate| -> bool {
        let req_st = hyp.stances[slot_idx];
        req_st == StanceId::Default || cand.panel.report.stance_id == req_st
    };

    // Pre-seed EVERY slot with the highest-proxy stance-consistent candidate meeting `req_eff + cushion`
    let mut slot_min_req_eff = [1.0_f64; 4];
    let mut preseeded_aura_suits: Vec<SuitProcKind> = Vec::with_capacity(4);
    // Pre-seed PureSupport slots in reverse slot order (04 -> 01) so backline aura supports (`诀`, `梨诺`)
    // claim non-stacking `长息`/`拓荒` first while slot-01 damage-pool supports (`祀`) can claim offensive sets!
    let mut preseed_order: Vec<(usize, &SquadSlotStatic)> = inc_squad.iter().enumerate().collect();
    preseed_order.sort_by_key(|(_, s)| {
        let role_ord = match s.role {
            ResolvedRole::PureSupport => 0,
            ResolvedRole::SubCore => 1,
            ResolvedRole::PrimaryCore => 2,
        };
        let non_scaling = u8::from(s.kit.build_profile().support_scaling_attrs.is_empty());
        (role_ord, non_scaling, std::cmp::Reverse(s.slot))
    });
    for (dense_idx, s) in preseed_order {
        let slot_idx = s.slot as usize;
        let Some(dom) = domains.get(slot_idx) else {
            continue;
        };
        if dom.len() <= 1 {
            continue;
        }
        let raw_req_eff = probe_charge
            .get(dense_idx)
            .map(|cr| cr.required_eff)
            .unwrap_or(1.0);
        slot_min_req_eff[slot_idx] = raw_req_eff;
        let req_eff = if raw_req_eff > 1.0005 {
            raw_req_eff + charge_cushion
        } else {
            1.0
        };
        let want_jet = (hyp.require_jet_mask & (1u8 << slot_idx)) != 0;
        let (can_changxi, can_tuohuang, can_heal01) = if s.role == ResolvedRole::PureSupport {
            (
                slot_can_trigger_team_aura(s, squad_template.slot0_elem, SuitProcKind::Changxi),
                slot_can_trigger_team_aura(s, squad_template.slot0_elem, SuitProcKind::Tuohuang),
                slot_can_trigger_team_aura(s, squad_template.slot0_elem, SuitProcKind::Heal01),
            )
        } else {
            (false, false, false)
        };
        let suit_triggers_for_slot = |sk: SuitProcKind| -> bool {
            match sk {
                SuitProcKind::Changxi => can_changxi,
                SuitProcKind::Tuohuang => can_tuohuang,
                SuitProcKind::Heal01 => can_heal01,
                _ => false,
            }
        };
        let has_scaling_attr = !s.kit.build_profile().support_scaling_attrs.is_empty();
        let pick_preseed =
            |require_jet: bool, used_auras: &[SuitProcKind]| -> Option<&SlotGearCandidate> {
                dom.iter()
                    .filter(|c| {
                        matches_hyp_stance(slot_idx, c)
                            && c.panel.report.ult_charge_eff + 1e-4 >= req_eff
                            && (!require_jet || c.panel.weapon_passive.kind == WeaponProcKind::Jet)
                    })
                    .max_by(|a, b| {
                        let a_aura = s.role == ResolvedRole::PureSupport
                            && a.panel.suit_passive.is_damage_team_aura()
                            && suit_triggers_for_slot(a.panel.suit_passive.kind)
                            && !used_auras.contains(&a.panel.suit_passive.kind);
                        let b_aura = s.role == ResolvedRole::PureSupport
                            && b.panel.suit_passive.is_damage_team_aura()
                            && suit_triggers_for_slot(b.panel.suit_passive.kind)
                            && !used_auras.contains(&b.panel.suit_passive.kind);
                        let a_scale = if s.role == ResolvedRole::PureSupport && has_scaling_attr {
                            panel_support_scaling_stat(s, &a.panel)
                        } else {
                            0
                        };
                        let b_scale = if s.role == ResolvedRole::PureSupport && has_scaling_attr {
                            panel_support_scaling_stat(s, &b.panel)
                        } else {
                            0
                        };
                        a_aura
                            .cmp(&b_aura)
                            .then_with(|| a_scale.cmp(&b_scale))
                            .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                            .then_with(|| b.charge_pieces.cmp(&a.charge_pieces))
                    })
            };

        if let Some(best_c) = pick_preseed(want_jet, &preseeded_aura_suits)
            .or_else(|| pick_preseed(false, &preseeded_aura_suits))
        {
            if best_c.panel.suit_passive.is_team_aura()
                && suit_triggers_for_slot(best_c.panel.suit_passive.kind)
            {
                preseeded_aura_suits.push(best_c.panel.suit_passive.kind);
            }
            best_inputs[slot_idx] = best_c.loadout.clone();
        } else if let Some(max_chg) = dom
            .iter()
            .filter(|c| {
                matches_hyp_stance(slot_idx, c)
                    && (!want_jet || c.panel.weapon_passive.kind == WeaponProcKind::Jet)
            })
            .max_by(|a, b| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
                    .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
            })
        {
            if max_chg.panel.suit_passive.is_team_aura() {
                preseeded_aura_suits.push(max_chg.panel.suit_passive.kind);
            }
            best_inputs[slot_idx] = max_chg.loadout.clone();
        }
    }

    let eval_feasibility_tuple = |sq: &[SquadSlotStatic],
                                  prog: &[ProgramInstruction],
                                  sim: &SimulationResult|
     -> (bool, u8, u16) {
        let crs = compute_slot_charge_reports(sq, &sim.world, prog, scenario);
        let slot_meets_cushion = |d_idx: usize| -> bool {
            let Some(cr) = crs.get(d_idx) else {
                return true;
            };
            if cr.status == ChargeStatusKind::Deficit {
                return false;
            }
            if charge_cushion > 1e-4 && cr.required_eff > 1.0005 {
                return cr.actual_eff + 1e-4 >= cr.required_eff + charge_cushion;
            }
            true
        };
        let primary_ok = sq.iter().enumerate().all(|(idx, s)| {
            if s.role != ResolvedRole::PrimaryCore || scenario != ScenarioMode::Sustained {
                return true;
            }
            if preserve_exact_program && scheduled_ult_counts[idx] == 0 {
                return true;
            }
            let min_need = scheduled_ult_counts[idx].max(1) as u32;
            sim.world.slots[idx].stats.ult_casts >= min_need && slot_meets_cushion(idx)
        });
        let mut ults_met = 0u8;
        let mut all_scheduled_ok = primary_ok;
        for (d_idx, &need_u) in scheduled_ult_counts.iter().take(sq.len()).enumerate() {
            if need_u == 0 {
                continue;
            }
            let got_u = sim.world.slots[d_idx].stats.ult_casts;
            if got_u >= need_u as u32 && slot_meets_cushion(d_idx) {
                ults_met += need_u;
            } else {
                all_scheduled_ok = false;
                ults_met += (got_u as u8).min(need_u);
            }
        }
        let exec_steps = sim.executed_mask.iter().filter(|&&ok| ok).count() as u16;
        if preserve_exact_program {
            (all_scheduled_ok && !sim.any_blocked, ults_met, exec_steps)
        } else {
            (
                all_scheduled_ok && primary_ok,
                if primary_ok { ults_met } else { 0 },
                exec_steps,
            )
        }
    };

    let run_eval = |_inputs: &[SlotLoadoutInput],
                    panels: &[Option<crate::combat::build::panel::CompiledSlotPanel>],
                    sims: &mut u32|
     -> (Vec<ProgramInstruction>, SquadVecSim) {
        let sq = squad_template.instantiate_with_roles(panels, &hyp.roles);
        *sims += 1;
        if preserve_exact_program {
            let sim = execute_program(
                &sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                raw_program,
                false,
            );
            (raw_program.to_vec(), SquadVecSim { sq, sim })
        } else {
            let (clean_prog, sim) = sanitize_candidate_via_dry_run(
                &sq,
                target,
                scenario,
                horizon_ms,
                controller_slot,
                raw_program.to_vec(),
            );
            (clean_prog, SquadVecSim { sq, sim })
        }
    };

    struct SquadVecSim {
        sq: Vec<SquadSlotStatic>,
        sim: SimulationResult,
    }

    let mut cur_panels = compute_squad_panels(catalog, &best_inputs);
    let (mut best_prog, mut best_eval) = run_eval(&best_inputs, &cur_panels, sims_counter);
    let mut best_uf = eval_feasibility_tuple(&best_eval.sq, &best_prog, &best_eval.sim);
    let mut best_dps = best_eval.sim.world.total_damage
        / ((best_eval.sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);

    // Coordinate ascent across unlocked slots (backline PureSupport -> frontline PureSupport -> SubCore -> PrimaryCore)
    let mut slot_order: Vec<usize> = (0..best_inputs.len().min(4)).collect();
    slot_order.sort_by_key(|&idx| {
        let r = match hyp.roles[idx] {
            ResolvedRole::PureSupport => 0,
            ResolvedRole::SubCore => 1,
            ResolvedRole::PrimaryCore => 2,
        };
        (r, std::cmp::Reverse(idx))
    });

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
        let mut cur_tie =
            compute_slot_tie_score(&best_eval.sq, &best_eval.sim, slot_idx, cur_chg_pieces);

        let raw_min = slot_min_req_eff[slot_idx];
        let eff_floor = if raw_min < 5.0 {
            let target_min = if raw_min > 1.0005 {
                raw_min + charge_cushion
            } else {
                raw_min
            };
            (target_min - 0.06).max(0.99)
        } else {
            0.99
        };
        let stance_cands: Vec<&SlotGearCandidate> = dom
            .iter()
            .filter(|c| matches_hyp_stance(slot_idx, c))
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

        let slot_role = hyp.roles[slot_idx];
        let mut pruned_dom: Vec<&SlotGearCandidate> = Vec::with_capacity(11);
        let mut seen_suits: Vec<SuitProcKind> = Vec::with_capacity(10);

        if slot_role != ResolvedRole::PrimaryCore {
            for aura_sk in [
                SuitProcKind::Changxi,
                SuitProcKind::Tuohuang,
                SuitProcKind::Heal01,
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
        let regime_cap = 8usize;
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
        let mut seen_wpn_suits: Vec<(&str, SuitProcKind)> = pruned_dom
            .iter()
            .map(|c| (c.loadout.weapon_id.as_str(), c.panel.suit_passive.kind))
            .collect();
        for &c in &band_cands {
            if pruned_dom.len() >= regime_cap + 1 {
                break;
            }
            let wsk = (c.loadout.weapon_id.as_str(), c.panel.suit_passive.kind);
            if !seen_wpn_suits.contains(&wsk) {
                seen_wpn_suits.push(wsk);
                pruned_dom.push(c);
            }
        }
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

        let mut trial_inputs = best_inputs.clone();
        for cand in pruned_dom {
            if cand.loadout.weapon_id == best_inputs[slot_idx].weapon_id
                && cand.loadout.equip_ids == best_inputs[slot_idx].equip_ids
            {
                continue;
            }
            trial_inputs[slot_idx] = cand.loadout.clone();
            let prev_panel = cur_panels[slot_idx].replace(cand.panel.clone());
            let sq = squad_template.instantiate_with_roles(&cur_panels, &hyp.roles);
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

            if !preserve_exact_program && sim.any_blocked {
                let first_blocked_is_ult = best_prog
                    .iter()
                    .zip(sim.executed_mask.iter())
                    .find(|(_, ok)| !**ok)
                    .is_some_and(|(inst, _)| inst.action == InstructionActionKind::Ultimate);
                if best_uf.0 && first_blocked_is_ult {
                    cur_panels[slot_idx] = prev_panel;
                    continue;
                }
                *sims_counter += 1;
                let (c_prog, c_sim) = sanitize_candidate_via_dry_run(
                    &sq,
                    target,
                    scenario,
                    horizon_ms,
                    controller_slot,
                    raw_program.to_vec(),
                );
                let uf = eval_feasibility_tuple(&sq, &c_prog, &c_sim);
                let el_sec = (c_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                let dps = c_sim.world.total_damage / el_sec;
                let cand_tie = compute_slot_tie_score(&sq, &c_sim, slot_idx, cand.charge_pieces);
                if is_candidate_better(uf, dps, cand_tie, best_uf, best_dps, cur_tie) {
                    best_uf = uf;
                    best_dps = dps;
                    cur_chg_pieces = cand.charge_pieces;
                    cur_tie = cand_tie;
                    best_inputs[slot_idx] = cand.loadout.clone();
                    best_prog = c_prog;
                    best_eval = SquadVecSim { sq, sim: c_sim };
                } else {
                    cur_panels[slot_idx] = prev_panel;
                }
                continue;
            }

            if !preserve_exact_program && cands_unlock_more_ults(&best_prog, raw_program) {
                let prev_eff = prev_panel
                    .as_ref()
                    .map(|p| p.report.ult_charge_eff)
                    .unwrap_or(1.0);
                if cand.panel.report.ult_charge_eff > prev_eff + 1e-4 {
                    *sims_counter += 1;
                    let (c_prog, c_sim) = sanitize_candidate_via_dry_run(
                        &sq,
                        target,
                        scenario,
                        horizon_ms,
                        controller_slot,
                        raw_program.to_vec(),
                    );
                    let uf = eval_feasibility_tuple(&sq, &c_prog, &c_sim);
                    let el_sec = (c_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
                    let dps = c_sim.world.total_damage / el_sec;
                    let cand_tie =
                        compute_slot_tie_score(&sq, &c_sim, slot_idx, cand.charge_pieces);
                    if is_candidate_better(uf, dps, cand_tie, best_uf, best_dps, cur_tie) {
                        best_uf = uf;
                        best_dps = dps;
                        cur_chg_pieces = cand.charge_pieces;
                        cur_tie = cand_tie;
                        best_inputs[slot_idx] = cand.loadout.clone();
                        best_prog = c_prog;
                        best_eval = SquadVecSim { sq, sim: c_sim };
                        continue;
                    }
                }
            }

            let uf = eval_feasibility_tuple(&sq, &best_prog, &sim);
            let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
            let dps = sim.world.total_damage / el_sec;
            let cand_tie = compute_slot_tie_score(&sq, &sim, slot_idx, cand.charge_pieces);
            if is_candidate_better(uf, dps, cand_tie, best_uf, best_dps, cur_tie) {
                best_uf = uf;
                best_dps = dps;
                cur_chg_pieces = cand.charge_pieces;
                cur_tie = cand_tie;
                best_inputs[slot_idx] = cand.loadout.clone();
                best_eval = SquadVecSim { sq, sim };
            } else {
                cur_panels[slot_idx] = prev_panel;
            }
        }
        let _ = cur_chg_pieces;
    }

    // Post-ascent Charge-Trim & Semantic Support Aura Polish
    // Polish frontline slots before backline PureSupports (`0, 1, 2, 3`) for duplicate resolution,
    // EXCEPT let PureSupports without `support_scaling_attrs` yield duplicate auras to scaling PureSupports (`诀`)!
    let mut cur_charge =
        compute_slot_charge_reports(&best_eval.sq, &best_eval.sim.world, &best_prog, scenario);
    cur_charge.sort_by_key(|cr| {
        let has_scaling = best_eval
            .sq
            .iter()
            .find(|s| s.slot == cr.slot)
            .is_some_and(|s| !s.kit.build_profile().support_scaling_attrs.is_empty());
        (u8::from(has_scaling), cr.slot)
    });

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
        let mut cur_tie = compute_slot_tie_score(&best_eval.sq, &best_eval.sim, slot_idx, cur_cp);

        let cur_sk = cur_panels
            .get(slot_idx)
            .and_then(|p| p.as_ref())
            .map(|p| p.suit_passive.kind)
            .unwrap_or(SuitProcKind::None);
        let cur_is_dup_aura = matches!(
            cur_sk,
            SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
        ) && cur_panels
            .iter()
            .enumerate()
            .any(|(oi, op)| oi != slot_idx && op.as_ref().is_some_and(|p| p.suit_passive.kind == cur_sk));

        let mut polish_cands: Vec<&SlotGearCandidate> = dom
            .iter()
            .filter(|c| {
                matches_hyp_stance(slot_idx, c)
                    && c.panel.report.ult_charge_eff + 1e-4 >= target_eff
                    && (c.charge_pieces < cur_cp
                        || c.panel.report.ult_charge_eff + 0.015 < cr.actual_eff
                        || (cur_is_dup_aura && c.panel.suit_passive.kind != cur_sk)
                        || (hyp.roles[slot_idx] == ResolvedRole::PureSupport
                            && c.panel.suit_passive.is_team_aura()))
            })
            .collect();

        polish_cands.sort_by(|a, b| {
            let a_aura =
                hyp.roles[slot_idx] == ResolvedRole::PureSupport && a.panel.suit_passive.is_team_aura();
            let b_aura =
                hyp.roles[slot_idx] == ResolvedRole::PureSupport && b.panel.suit_passive.is_team_aura();
            b_aura
                .cmp(&a_aura)
                .then_with(|| a.charge_pieces.cmp(&b.charge_pieces))
                .then_with(|| b.damage_proxy.total_cmp(&a.damage_proxy))
        });

        let mut trial_inputs = best_inputs.clone();
        for cand in polish_cands.into_iter().take(5) {
            if cand.loadout.weapon_id == best_inputs[slot_idx].weapon_id
                && cand.loadout.equip_ids == best_inputs[slot_idx].equip_ids
            {
                continue;
            }
            trial_inputs[slot_idx] = cand.loadout.clone();
            let prev_panel = cur_panels[slot_idx].replace(cand.panel.clone());
            let sq = squad_template.instantiate_with_roles(&cur_panels, &hyp.roles);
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
            if !preserve_exact_program && sim.any_blocked {
                cur_panels[slot_idx] = prev_panel;
                continue;
            }
            let uf = eval_feasibility_tuple(&sq, &best_prog, &sim);
            let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
            let dps = sim.world.total_damage / el_sec;
            let cand_tie = compute_slot_tie_score(&sq, &sim, slot_idx, cand.charge_pieces);
            if is_candidate_better(uf, dps, cand_tie, best_uf, best_dps, cur_tie) {
                best_uf = uf;
                best_dps = dps;
                cur_tie = cand_tie;
                best_inputs[slot_idx] = cand.loadout.clone();
                best_eval = SquadVecSim { sq, sim };
            } else {
                cur_panels[slot_idx] = prev_panel;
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
    primary_slot: Option<u8>,
    report: &TierSolutionReport,
) -> f64 {
    let mut score = report.elapsed_dps;
    if scenario == ScenarioMode::Sustained
        && let Some(pslot) = primary_slot
        && report
            .by_operator
            .iter()
            .any(|o| o.slot == pslot && o.ult_casts == 0)
    {
        score *= 0.25;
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
        score *= 0.74_f64.powi(dropped_warns as i32);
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
                score *= 0.80;
            }
            score -= (report.button_press_count as f64) * 185.0;
        }
        TierKey::Standard => {
            let cushion = tier_charge_cushion(TierKey::Standard);
            for cr in &report.charge_by_slot {
                if cr.required_eff > 1.0005 && cr.actual_eff + 1e-4 < cr.required_eff + cushion {
                    score *= 0.97;
                }
            }
            score -= (report.button_press_count as f64) * 28.0;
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

    let base_panels = compute_squad_panels(catalog, &req.squad);
    let (_, base_role_reports, derived_policies) =
        resolve_squad_roles(catalog, &req.squad, &base_panels);
    let squad_template = PreCompiledSquadTemplate::build(catalog, &req.squad, &base_panels);
    let team_auras = collect_team_panel_auras(catalog, &req.squad);

    // Build canonical gear domains per slot (100% invariant to unlocked seed gear when RoleIntent::Auto!)
    let max_per_slot = match req.gear_scope {
        GearScope::LockedOnly => 1,
        GearScope::KeepWeapons => 32,
        GearScope::WeaponsAndEquips => 34,
    };
    let domains: Vec<Vec<SlotGearCandidate>> = req
        .squad
        .iter()
        .take(4)
        .enumerate()
        .map(|(slot_i, slot)| {
            if slot.is_empty_slot() {
                return Vec::new();
            }
            let domain_role = match slot.role_intent {
                crate::combat::api::RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
                crate::combat::api::RoleIntent::SubCore => ResolvedRole::SubCore,
                crate::combat::api::RoleIntent::PureSupport => ResolvedRole::PureSupport,
                crate::combat::api::RoleIntent::Auto => {
                    // Derive canonical default role class from operator metadata (never unlocked seed gear!)
                    if let Some(tmpl) = squad_template.slots[slot_i].as_ref() {
                        let my_elem = base_panels
                            .get(slot_i)
                            .and_then(|p| p.as_ref())
                            .map(|p| p.report.element)
                            .unwrap_or(crate::combat::api::Elem::Physical);
                        let any_support = tmpl.kits_by_stance.iter().any(|&(sid, ref k)| {
                            let (pw, pl) = match sid {
                                StanceId::WillDominant => (0, 1000),
                                _ => (1000, 0),
                            };
                            let tv = crate::combat::operators::TeamStaticView {
                                my_slot: slot_i as u8,
                                slot_count: active_count as u8,
                                my_elem,
                                slot0_elem: squad_template.slot0_elem,
                                weapon_kind: WeaponProcKind::None,
                                suit_kind: SuitProcKind::None,
                                wisd: pw,
                                will: pl,
                                potential: tmpl.potential,
                                elite: tmpl.elite,
                                _marker: std::marker::PhantomData,
                            };
                            k.default_role_class(tv)
                                == crate::combat::operators::DefaultRoleClass::PureSupport
                        });
                        let any_primary = tmpl.kits_by_stance.iter().any(|&(sid, ref k)| {
                            let (pw, pl) = match sid {
                                StanceId::WillDominant => (0, 1000),
                                _ => (1000, 0),
                            };
                            let tv = crate::combat::operators::TeamStaticView {
                                my_slot: slot_i as u8,
                                slot_count: active_count as u8,
                                my_elem,
                                slot0_elem: squad_template.slot0_elem,
                                weapon_kind: WeaponProcKind::None,
                                suit_kind: SuitProcKind::None,
                                wisd: pw,
                                will: pl,
                                potential: tmpl.potential,
                                elite: tmpl.elite,
                                _marker: std::marker::PhantomData,
                            };
                            k.default_role_class(tv)
                                == crate::combat::operators::DefaultRoleClass::PrimaryCore
                        });
                        if any_support && !any_primary {
                            ResolvedRole::PureSupport
                        } else if any_primary {
                            ResolvedRole::PrimaryCore
                        } else {
                            ResolvedRole::SubCore
                        }
                    } else {
                        ResolvedRole::SubCore
                    }
                }
            };
            build_slot_gear_domain(
                catalog,
                slot,
                domain_role,
                req.gear_scope,
                &team_auras,
                max_per_slot,
            )
        })
        .collect();

    let hypotheses =
        enumerate_tactical_hypotheses(&squad_template, &req.squad, req.gear_scope, &domains);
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
            let (opt_inputs, exact_prog, _) = optimize_gear_for_program(
                catalog,
                &squad_template,
                hyp,
                &domains,
                &req.target,
                req.scenario,
                horizon_ms,
                ctrl,
                pinned_prog,
                0.0,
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

    // Precompute per-hypothesis probe squads & controller candidates once across all 3 tiers
    struct PreparedHypothesis {
        seed_squad: Vec<SquadSlotStatic>,
        ctrl_candidates: Vec<u8>,
        max_domain_eff: Vec<f64>,
        hi_probe_sq: Vec<SquadSlotStatic>,
    }
    let prepared_hyps: Vec<PreparedHypothesis> = hypotheses
        .iter()
        .map(|hyp| {
            let seed_panels = compute_squad_panels(catalog, &hyp.seed_inputs);
            let seed_squad = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
            let ctrl_candidates =
                select_controller_candidates(&seed_squad, req.pinned_main_control.as_deref());
            let max_domain_eff: Vec<f64> = seed_squad
                .iter()
                .map(|s| {
                    let req_st = hyp.stances[s.slot as usize];
                    domains
                        .get(s.slot as usize)
                        .and_then(|d| {
                            d.iter()
                                .filter(|c| {
                                    req_st == StanceId::Default
                                        || c.panel.report.stance_id == req_st
                                })
                                .map(|c| c.panel.report.ult_charge_eff)
                                .max_by(|a, b| a.total_cmp(b))
                        })
                        .unwrap_or(s.panel.report.ult_charge_eff)
                })
                .collect();

            // Build single apples-to-apples high-charge stance-matched probe squad per hypothesis
            let mut hi_probe_panels = seed_panels;
            for s in &seed_squad {
                let sidx = s.slot as usize;
                let req_st = hyp.stances[sidx];
                let want_jet = (hyp.require_jet_mask & (1u8 << sidx)) != 0;
                if let Some(dom) = domains.get(sidx)
                    && let Some(hi_c) = dom
                        .iter()
                        .filter(|c| {
                            (req_st == StanceId::Default || c.panel.report.stance_id == req_st)
                                && (!want_jet || c.panel.weapon_passive.kind == WeaponProcKind::Jet)
                        })
                        .max_by(|a, b| {
                            a.panel
                                .report
                                .ult_charge_eff
                                .total_cmp(&b.panel.report.ult_charge_eff)
                                .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
                        })
                {
                    hi_probe_panels[sidx] = Some(hi_c.panel.clone());
                }
            }
            let hi_probe_sq =
                squad_template.instantiate_with_roles(&hi_probe_panels, &hyp.roles);
            PreparedHypothesis {
                seed_squad,
                ctrl_candidates,
                max_domain_eff,
                hi_probe_sq,
            }
        })
        .collect();

    // Solve all 3 parallel tiers: Easy (`省心循环`), Standard (`进阶标准`), Limit (`极限上限`)
    let mut opt_cache: FxHashMap<
        OptCacheKey,
        (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64),
    > = FxHashMap::default();
    let mut quick_sim_cache: FxHashMap<QuickSimCacheKey, QuickSimSummary> = FxHashMap::default();
    let mut adv_cand_cache: FxHashMap<
        (u8, u8),
        Vec<crate::combat::plan::loop_synth::SynthesizedProgram>,
    > = FxHashMap::default();
    let mut tiers_out = Vec::with_capacity(3);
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

        for (hyp_idx, hyp) in hypotheses.iter().enumerate() {
            let prep = &prepared_hyps[hyp_idx];

            for (ctrl_ord_idx, &ctrl_slot) in prep.ctrl_candidates.iter().enumerate() {
                let candidates = if tier == TierKey::Easy {
                    generate_candidate_programs(
                        &prep.seed_squad,
                        &prep.max_domain_eff,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        ctrl_slot,
                        tier,
                        &req.derived_policies,
                    )
                } else if let Some(cached) = adv_cand_cache.get(&(hyp_idx as u8, ctrl_slot)) {
                    cached.clone()
                } else {
                    let cands = generate_candidate_programs(
                        &prep.seed_squad,
                        &prep.max_domain_eff,
                        &req.target,
                        req.scenario,
                        horizon_ms,
                        ctrl_slot,
                        TierKey::Standard,
                        &req.derived_policies,
                    );
                    adv_cand_cache.insert((hyp_idx as u8, ctrl_slot), cands.clone());
                    cands
                };

                let mut quick_ranked: Vec<(bool, u8, bool, f64, Vec<ProgramInstruction>)> =
                    Vec::with_capacity(candidates.len());

                for cand in candidates {
                    let qkey = QuickSimCacheKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
                        sig: build_prog_sig(&cand.program),
                    };
                    let qsum = if let Some(&cached) = quick_sim_cache.get(&qkey) {
                        cached
                    } else {
                        sims_evaluated += 1;
                        let sim = execute_program(
                            &prep.hi_probe_sq,
                            &req.target,
                            req.scenario,
                            horizon_ms,
                            ctrl_slot,
                            &cand.program,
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
                        };
                        quick_sim_cache.insert(qkey, summary);
                        summary
                    };

                    let primary_ult_fired =
                        prep.seed_squad.iter().take(4).enumerate().all(|(idx, s)| {
                            s.role != ResolvedRole::PrimaryCore
                                || req.scenario != ScenarioMode::Sustained
                                || qsum.ult_casts[idx] > 0
                        });
                    let el_sec = (qsum.elapsed_ms.max(500) as f64) / 1000.0;
                    let quick_dps = qsum.total_damage / el_sec;
                    let rank_score = match tier {
                        TierKey::Easy => {
                            quick_dps * if cand.has_tail_variation { 0.80 } else { 1.0 }
                                - (qsum.button_press_count as f64) * 185.0
                        }
                        TierKey::Standard => quick_dps - (qsum.button_press_count as f64) * 28.0,
                        TierKey::Limit => quick_dps,
                    };
                    quick_ranked.push((
                        primary_ult_fired,
                        cand.charge_repeat_count,
                        cand.has_tail_variation,
                        rank_score,
                        cand.program,
                    ));
                }

                quick_ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.3.total_cmp(&a.3)));

                let top_cap = if ctrl_ord_idx == 0 {
                    if tier == TierKey::Easy {
                        3
                    } else if hyp_idx == 0 {
                        4
                    } else {
                        3
                    }
                } else if tier == TierKey::Easy {
                    1
                } else {
                    2
                };
                let mut seen_top: Vec<Vec<ProgramInstruction>> = Vec::with_capacity(top_cap);
                let mut seen_round_counts = [0u8; 16];

                // Pass 1: Ensure every distinct round count (`k = 1..4`) gets its top representative first
                // so short max-charge probe candidates never starve longer 100%-charge offensive-suit cycles!
                for (p_ok, k_rep, _, _, raw_prog) in &quick_ranked {
                    if seen_top.len() >= top_cap {
                        break;
                    }
                    let rk = (*k_rep as usize).min(15);
                    if *p_ok && seen_round_counts[rk] == 0 && !seen_top.contains(raw_prog) {
                        seen_round_counts[rk] = 1;
                        seen_top.push(raw_prog.clone());
                    }
                }
                for (_, _, _, _, raw_prog) in quick_ranked {
                    if seen_top.len() >= top_cap {
                        break;
                    }
                    if !seen_top.contains(&raw_prog) {
                        seen_top.push(raw_prog);
                    }
                }

                for raw_prog in seen_top {
                    let cache_key = OptCacheKey {
                        hyp_idx: hyp_idx as u8,
                        ctrl_slot,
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
                                hyp,
                                &domains,
                                &req.target,
                                req.scenario,
                                horizon_ms,
                                ctrl_slot,
                                &raw_prog,
                                cushion,
                                false,
                                &mut sims_evaluated,
                            );
                            opt_cache.insert(cache_key, res.clone());
                            res
                        };

                    let opt_panels = compute_squad_panels(catalog, &opt_inputs);
                    let opt_squad =
                        squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
                    let opt_role_reports = role_reports_for_squad(&opt_squad, &opt_inputs);
                    let primary_slot = opt_squad
                        .iter()
                        .find(|s| s.role == ResolvedRole::PrimaryCore)
                        .map(|s| s.slot);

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
                        true,
                    );
                    let obj = tier_objective_score(tier, req.scenario, primary_slot, &report);
                    if best_native
                        .as_ref()
                        .is_none_or(|(prev_sc, _, _, _, _, _)| obj > *prev_sc)
                    {
                        best_native =
                            Some((obj, report, hyp_idx, ctrl_slot, opt_inputs, clean_prog));
                    }
                }
            }
        }

        // Monotonic non-regression guard (`Limit.elapsed_dps >= Standard.elapsed_dps >= Easy.elapsed_dps`)
        let mut best_report = best_native;
        for (prev_hyp_idx, prev_ctrl, prev_inputs, prev_prog, prev_dps) in &carry_over_solutions {
            let needs_fallback = best_report.as_ref().is_none_or(|(_, rep, _, _, _, _)| {
                !rep.feasible || rep.elapsed_dps + 0.5 < *prev_dps
            });
            if !needs_fallback {
                continue;
            }
            let hyp = &hypotheses[*prev_hyp_idx];
            let opt_panels = compute_squad_panels(catalog, prev_inputs);
            let opt_squad = squad_template.instantiate_with_roles(&opt_panels, &hyp.roles);
            let opt_role_reports = role_reports_for_squad(&opt_squad, prev_inputs);
            let primary_slot = opt_squad
                .iter()
                .find(|s| s.role == ResolvedRole::PrimaryCore)
                .map(|s| s.slot);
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
                true,
            );
            let obj = tier_objective_score(tier, req.scenario, primary_slot, &report);
            if best_report.as_ref().is_none_or(|(_, cur_rep, _, _, _, _)| {
                (report.feasible && !cur_rep.feasible)
                    || (report.feasible == cur_rep.feasible
                        && report.elapsed_dps > cur_rep.elapsed_dps + 0.5)
            }) {
                best_report = Some((
                    obj,
                    report,
                    *prev_hyp_idx,
                    *prev_ctrl,
                    prev_inputs.clone(),
                    prev_prog.clone(),
                ));
            }
        }

        if let Some((_, mut winning, win_hyp_idx, win_ctrl, win_inputs, win_prog)) = best_report {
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
