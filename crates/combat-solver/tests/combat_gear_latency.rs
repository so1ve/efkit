use std::sync::Mutex;
use std::time::Instant;

use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::CATALOG;

#[path = "combat_invariants/fixtures.rs"]
mod fixtures;

use fixtures::{default_target, mk_op};

// Each `combat::solve` already parallelizes across Rayon's global thread pool.
// Serialize latency-budgeted solves inside this dedicated test binary so
// `cargo test --workspace` measures uncontended solve latency rather than
// N-way Rayon oversubscription against unrelated invariant tests.
static LATENCY_GATE: Mutex<()> = Mutex::new(());

/// Exhaustively verifies 0 single-piece swap misses across ALL 200 T4 gold equips
/// matching Standard tier's 4.0% charge cushion.
fn count_single_piece_misses(
    label: &str,
    base_inputs: &[SlotLoadoutInput],
    tier: &TierSolutionReport,
    scenario: ScenarioMode,
    target: &TargetInput,
) -> usize {
    let cat = &*CATALOG;
    let mut misses = 0usize;
    let mut solved_sq = base_inputs.to_vec();
    for gc in &tier.squad_loadout {
        let sidx = gc.slot as usize;
        if sidx < solved_sq.len() {
            solved_sq[sidx].weapon_id = gc.weapon_id.clone();
            solved_sq[sidx].equip_ids = gc.equip_ids.clone();
        }
    }
    let main_op = tier.main_control_operator_id.clone();
    for slot_idx in 0..solved_sq.len() {
        for pos in 0..4 {
            if solved_sq[slot_idx].equip_locked[pos] {
                continue;
            }
            let part = if pos < 2 { pos } else { 2 };
            let orig_id = solved_sq[slot_idx].equip_ids[pos].clone();
            let mut best_gain = 0.0_f64;
            let mut best_cand = String::new();
            for &eq_idx in &cat.equips_by_part[part] {
                let cand_id = &cat.raw.t4_equips[eq_idx].id;
                if *cand_id == orig_id {
                    continue;
                }
                let mut trial_sq = solved_sq.clone();
                trial_sq[slot_idx].equip_ids[pos] = cand_id.clone();
                let rep = combat::replay(&CombatReplayRequest {
                    tier: None,
                    resolved_roles: None,
                    squad: trial_sq,
                    target: target.clone(),
                    scenario,
                    timed_seconds: 0.0,
                    main_control_operator_id: main_op.clone(),
                    pinned_combo_priority: None,
                    program: tier.program.clone(),
                    benchmark_program: None,
                });
                let meets_std_cushion = |r: &TierSolutionReport| -> bool {
                    r.charge_by_slot.iter().all(|c| {
                        let req = if c.required_eff > 1.0005 {
                            c.required_eff + 0.04
                        } else {
                            1.0
                        };
                        c.actual_eff + 1e-4 >= req
                    })
                };
                let metric = |rep: &TierSolutionReport| match scenario {
                    ScenarioMode::Sustained => rep.elapsed_dps,
                    ScenarioMode::Timed | ScenarioMode::HotBurst => rep.total_damage,
                };
                if let Some(r) = rep.report
                    && r.feasible
                    && meets_std_cushion(&r)
                    && metric(&r) > metric(tier) + 1.0
                {
                    let g = metric(&r) - metric(tier);
                    if g > best_gain {
                        best_gain = g;
                        best_cand = format!(
                            "{}({}) -> {}({}) (+{:.1}/s)",
                            cat.equip_by_id(&orig_id)
                                .map(|e| e.name.as_str())
                                .unwrap_or(&orig_id),
                            orig_id,
                            cat.raw.t4_equips[eq_idx].name,
                            cand_id,
                            g
                        );
                    }
                }
            }
            if best_gain > 1.0 {
                println!(
                    "  [1-PIECE MISS] {label} slot#{slot_idx} ({}) pos#{pos}: {best_cand}",
                    solved_sq[slot_idx].operator_id
                );
                misses += 1;
            }
        }
    }
    misses
}

fn assert_archetype_gear_optimality_and_monotonicity(
    label: &str,
    names: [&str; 4],
    scenario: ScenarioMode,
    min_expected_dps: f64,
) -> TierSolutionReport {
    let _guard = LATENCY_GATE.lock().unwrap_or_else(|e| e.into_inner());
    let target = default_target();
    let sq = vec![
        mk_op(names[0], RoleIntent::Auto),
        mk_op(names[1], RoleIntent::Auto),
        mk_op(names[2], RoleIntent::Auto),
        mk_op(names[3], RoleIntent::Auto),
    ];

    let tk = Instant::now();
    let rk = combat::solve(&CombatSolveRequest {
        squad: sq.clone(),
        target: target.clone(),
        scenario,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    let ms_k = tk.elapsed().as_secs_f64() * 1000.0;

    let tw = Instant::now();
    let rw = combat::solve(&CombatSolveRequest {
        squad: sq.clone(),
        target: target.clone(),
        scenario,
        timed_seconds: 0.0,
        gear_scope: GearScope::WeaponsAndEquips,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    let ms_w = tw.elapsed().as_secs_f64() * 1000.0;

    assert!(rk.ok && rw.ok);
    let k_std = rk.tiers[1].clone();

    let misses = count_single_piece_misses(label, &sq, &k_std, scenario, &target);
    assert_eq!(
        misses, 0,
        "{label} had {misses} single-piece swap misses against all T4 equips!"
    );
    let metric = |rep: &TierSolutionReport| match scenario {
        ScenarioMode::Sustained => rep.elapsed_dps,
        ScenarioMode::Timed | ScenarioMode::HotBurst => rep.total_damage,
    };
    for (keep, open) in rk.tiers.iter().zip(&rw.tiers) {
        assert!(
            open.feasible && metric(open) >= metric(keep),
            "{label} {:?} WeaponsAndEquips ({:.0}) regressed below KeepWeapons ({:.0})",
            keep.tier,
            metric(open),
            metric(keep)
        );
    }
    assert!(
        metric(&k_std) >= min_expected_dps,
        "{label} primary metric {:.0} below expected floor {:.0}",
        metric(&k_std),
        min_expected_dps
    );
    assert!(
        ms_k < 10_000.0 && ms_w < 10_000.0,
        "{label} exceeded 10s latency budget: keep={ms_k:.0}ms wpn={ms_w:.0}ms"
    );
    k_std
}

#[test]
fn test_pinned_si_locked_arcane_zero_one_piece_misses() {
    let _guard = LATENCY_GATE.lock().unwrap_or_else(|e| e.into_inner());
    let target = default_target();
    let squad = vec![
        mk_op("si", RoleIntent::Auto),
        mk_op("tangtang", RoleIntent::Auto),
        mk_op("arcane", RoleIntent::PrimaryCore),
        mk_op("liino", RoleIntent::Auto),
    ];
    let t0 = Instant::now();
    let res = combat::solve(&CombatSolveRequest {
        squad: squad.clone(),
        target: target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("si".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(res.ok && ms < 10_000.0, "solve took {ms:.1}ms");
    let std_tier = &res.tiers[1];
    let misses = count_single_piece_misses(
        "祀汤诀梨(锁诀)",
        &squad,
        std_tier,
        ScenarioMode::Sustained,
        &target,
    );
    assert_eq!(
        misses, 0,
        "Pinned Si + locked PrimaryCore Arcane must have 0 single-piece misses!"
    );
}

#[test]
fn test_pinned_si_auto_roles_tangtang_wears_bonecrusher_suit() {
    let _guard = LATENCY_GATE.lock().unwrap_or_else(|e| e.into_inner());
    let target = default_target();
    let squad = vec![
        mk_op("si", RoleIntent::Auto),
        mk_op("tangtang", RoleIntent::Auto),
        mk_op("arcane", RoleIntent::Auto),
        mk_op("liino", RoleIntent::Auto),
    ];
    let t0 = Instant::now();
    let res = combat::solve(&CombatSolveRequest {
        squad,
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: Some("si".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        derived_policies: Vec::new(),
        auto_consumables: false,
        pinned_program: None,
    });
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(res.ok && ms < 10_000.0, "auto solve took {ms:.1}ms");
    let std = &res.tiers[1];
    assert!(std.feasible, "Standard tier infeasible: {:?}", std.issues);
    let tangtang_suit = std.panels[1].active_suit_id.as_deref();
    assert!(
        tangtang_suit.is_some() && tangtang_suit != Some("suit_generaltype"),
        "汤汤 in 祀汤诀梨 must wear a real 3pc suit rather than scatter/starter, got {tangtang_suit:?}"
    );
    assert!(
        std.elapsed_dps >= 80_000.0,
        "汤汤 in 祀汤诀梨 should outperform legacy suit_attri01 baseline (78.9k), got {:.1}",
        std.elapsed_dps
    );
}

#[test]
fn test_natural_typhoeus_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "提刻诀梨",
        ["typhoeus", "kay", "arcane", "liino"],
        ScenarioMode::Sustained,
        80_000.0,
    );
}

#[test]
fn test_cryo_yvonne_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "伊祀汤诀",
        ["yvonne", "si", "tangtang", "arcane"],
        ScenarioMode::Sustained,
        40_000.0,
    );
}

#[test]
fn test_heat_laevatain_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "卡祀莱诀",
        ["camille", "si", "laevatain", "arcane"],
        ScenarioMode::Sustained,
        65_000.0,
    );
}

#[test]
fn test_cryo_si_last_rite_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "祀别汤诀",
        ["si", "last_rite", "tangtang", "arcane"],
        ScenarioMode::Sustained,
        80_000.0,
    );
}

#[test]
fn test_pulse_argent_flow_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "明诀洁梨",
        ["argent_flow", "arcane", "gilberta", "liino"],
        ScenarioMode::Sustained,
        55_000.0,
    );
}

#[test]
fn test_hybrid_si_rossi_gear_optimality_and_weapon_monotonicity() {
    assert_archetype_gear_optimality_and_monotonicity(
        "洛祀诀洁",
        ["rossi", "si", "arcane", "gilberta"],
        ScenarioMode::Sustained,
        55_000.0,
    );
}

#[test]
fn test_phys_mifu_hotburst_gear_optimality_and_enhanced_weave() {
    let std_tier = assert_archetype_gear_optimality_and_monotonicity(
        "明陈弭骏(热)",
        ["argent_flow", "chen_qianyu", "mifu", "pogranichnik"],
        ScenarioMode::HotBurst,
        2_000_000.0,
    );
    assert!(
        std_tier
            .cues
            .iter()
            .any(|c| c.form_id == "mifu_s2" || c.form_id == "mifu_s3"),
        "弭弗 HotBurst must automatically weave post-Ult 追形/开天!"
    );
}
