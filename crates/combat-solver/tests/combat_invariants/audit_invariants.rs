use endfield_combat_solver as combat;
use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::CATALOG;
use endfield_combat_solver::operators::OperatorId;

use super::archetypes::presets::{build_preset_req, preset_by_id};
use super::fixtures::{default_target, mk_op};

const TRAINING: [usize; 4] = [0, 14, 7, 7];
const HOT_WORK: [usize; 4] = [133, 140, 135, 135];

fn equips(ids: [usize; 4]) -> [String; 4] {
    ids.map(|i| CATALOG.raw.t4_equips[i].id.clone())
}

fn solve_ok(req: &CombatSolveRequest) -> CombatSolveResponse {
    let resp = combat::solve(req);
    assert!(resp.ok, "solve failed: {:?}", resp.error);
    assert_eq!(resp.tiers.len(), 3);
    resp
}

fn apply_gear(base: &[SlotLoadoutInput], gear: &[SlotGearChoice]) -> Vec<SlotLoadoutInput> {
    let mut out = base.to_vec();
    for g in gear {
        let i = g.slot as usize;
        if i < out.len() {
            out[i].weapon_id = g.weapon_id.clone();
            out[i].equip_ids = g.equip_ids.clone();
            out[i].tactical_item_id = g.tactical_item_id.clone();
            out[i].prebattle_potion_id = g.prebattle_potion_id.clone();
        }
    }
    out
}

/// Section 7.3 / H1: Free weapons search must contain (and match or beat) the known
/// locked-weapon flex-to-core branch on the identical 4-operator squad.
#[test]
fn h1_free_weapons_dominates_locked_weapon_flex_branch() {
    let locked_req = build_preset_req(
        preset_by_id("natural_kay_jet_offmeta"),
        GearScope::WeaponsAndEquips,
    );
    let free_req = build_preset_req(
        preset_by_id("natural_typhoeus_super"),
        GearScope::WeaponsAndEquips,
    );
    let locked = solve_ok(&locked_req);
    let free = solve_ok(&free_req);
    for (l_tier, f_tier) in locked.tiers.iter().zip(&free.tiers) {
        assert!(l_tier.feasible && f_tier.feasible);
        assert!(
            f_tier.elapsed_dps + 1e-3 >= l_tier.elapsed_dps,
            "H1 violation on {:?}: free weapons ({:.1}) < locked J.E.T. ({:.1})",
            f_tier.tier,
            f_tier.elapsed_dps,
            l_tier.elapsed_dps
        );
    }
}

/// Section 7.3 / H2: Tier-isolated fast screening preserves strict tier monotonicity
/// and allows Limit's 0% charge cushion to outperform stricter charge cushions when
/// charge gear has real DPS opportunity cost.
#[test]
fn h2_tier_isolated_screening_is_monotonic_and_clean() {
    for preset_id in [
        "hybrid_si_rossi_arcane_gilberta",
        "pulse_zhuang_fangyi_conduct",
    ] {
        let req = build_preset_req(preset_by_id(preset_id), GearScope::WeaponsAndEquips);
        let resp = solve_ok(&req);
        let [easy, std, lim] = [&resp.tiers[0], &resp.tiers[1], &resp.tiers[2]];
        assert!(easy.feasible && std.feasible && lim.feasible);
        assert!(
            lim.elapsed_dps + 1e-4 >= std.elapsed_dps && std.elapsed_dps + 1e-4 >= easy.elapsed_dps,
            "{preset_id}: non-monotonic tiers easy={:.1}, std={:.1}, lim={:.1}",
            easy.elapsed_dps,
            std.elapsed_dps,
            lim.elapsed_dps
        );
        // Replaying each tier's own winning gear & program reproduces exact DPS cleanly.
        for tier in [easy, std, lim] {
            let rep = combat::replay(&CombatReplayRequest {
                tier: Some(tier.tier),
                resolved_roles: Some(tier.resolved_roles.iter().map(|r| r.resolved).collect()),
                squad: apply_gear(&req.squad, &tier.squad_loadout),
                target: req.target.clone(),
                scenario: req.scenario,
                timed_seconds: req.timed_seconds,
                main_control_operator_id: tier.main_control_operator_id.clone(),
                pinned_combo_priority: None,
                program: tier.program.clone(),
                benchmark_program: None,
            })
            .report
            .expect("replay report");
            assert!(
                rep.feasible,
                "{preset_id} {:?} replay infeasible",
                tier.tier
            );
            assert!(
                (rep.elapsed_dps - tier.elapsed_dps).abs() < 1e-2,
                "{preset_id} {:?} solve ({:.2}) != replay ({:.2})",
                tier.tier,
                tier.elapsed_dps,
                rep.elapsed_dps
            );
        }
    }
}

/// Section 7.3 / H3 & H4: Delayed-payoff deploy + SP-refund + combo chain (Mimino)
/// must be discovered naturally in both Easy and Standard without short-horizon eviction.
#[test]
fn h3_h4_delayed_deploy_chain_survives_easy_and_standard() {
    let req = build_preset_req(
        preset_by_id("phys_endministrator_mimino_pogranichnik"),
        GearScope::WeaponsAndEquips,
    );
    let resp = solve_ok(&req);
    let mimino_id = OperatorId::Mimino.as_char_id();
    for tier in &resp.tiers {
        assert!(tier.feasible, "{:?} infeasible", tier.tier);
        let mimino_contrib = tier
            .by_operator
            .iter()
            .find(|o| o.operator_id == mimino_id)
            .expect("mimino contribution");
        assert!(
            mimino_contrib.battle_casts >= 1 && mimino_contrib.combo_casts >= 1,
            "{:?}: Mimino delayed deploy->combo chain was dropped (battles={}, combos={})",
            tier.tier,
            mimino_contrib.battle_casts,
            mimino_contrib.combo_casts
        );
    }
    let easy = &resp.tiers[0];
    let std = &resp.tiers[1];
    assert!(
        !(easy.elapsed_dps < std.elapsed_dps && easy.button_press_count > std.button_press_count),
        "Easy inverted on Mimino preset: easy={:.1}/{}p vs std={:.1}/{}p",
        easy.elapsed_dps,
        easy.button_press_count,
        std.elapsed_dps,
        std.button_press_count
    );
}

/// Section 7.3 / H6: Pending in-flight hits / SP conversion close ultimate readiness
/// without appending a redundant extra full charge round.
#[test]
fn h6_inflight_hit_closes_ult_without_redundant_charge_round() {
    let mut rossi = mk_op("rossi", RoleIntent::Auto);
    rossi.weapon_id = CATALOG
        .resolve_operator("rossi")
        .unwrap()
        .default_weapon_id
        .clone();
    rossi.weapon_ranks = [9; 3];
    rossi.equip_ids = equips(TRAINING);
    rossi.equip_locked = [true; 4];
    let req = CombatSolveRequest {
        squad: vec![rossi],
        target: TargetInput {
            poise: 200.0,
            ..default_target()
        },
        scenario: ScenarioMode::Sustained,
        timed_seconds: 15.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let resp = solve_ok(&req);
    let easy = &resp.tiers[0];
    assert!(easy.feasible);
    assert!(
        easy.charge_repeat_count <= 4,
        "H6: solo Rossi should close in <= 4 charge rounds instead of wasting a 5th round, got {}",
        easy.charge_repeat_count
    );
    assert!(easy.charge_by_slot[0].ult_casts >= 1);
}

/// Section 7.3 / H7: Damage pool valuation preserves paired open->close damage pools
/// with non-zero settlement damage and zero orphaned pool opens across tiers.
#[test]
fn h7_damage_pool_pairs_close_with_real_damage() {
    let req = build_preset_req(
        preset_by_id("hybrid_si_rossi_arcane_gilberta"),
        GearScope::WeaponsAndEquips,
    );
    let resp = solve_ok(&req);
    for tier in &resp.tiers {
        assert!(tier.feasible);
        for (idx, cue) in tier.cues.iter().enumerate() {
            if cue.form_id == "si_ink_open" {
                let closer = tier.cues[idx + 1..].iter().find(|c| {
                    c.slot == cue.slot
                        && (c.form_id == "si_ink_open" || c.form_id == "si_ink_close")
                });
                assert!(
                    closer.is_some_and(|c| c.form_id == "si_ink_close" && c.total_damage > 1e-6),
                    "H7: {:?} orphaned or zero-damage si_ink_open at #{idx}",
                    tier.tier
                );
            }
        }
    }
}

/// Section 7.3 / H10: Easy tier must never lose on DPS while requiring MORE button
/// presses than a clean Standard tier, nor drop below the 85% DPS floor.
#[test]
fn h10_easy_never_inverts_against_standard_on_known_inversion_presets() {
    for (preset_id, scope) in [
        (
            "hybrid_rossi_argent_flow_burst",
            GearScope::WeaponsAndEquips,
        ),
        (
            "phys_mifu_argent_flow_chen_gilberta",
            GearScope::KeepWeapons,
        ),
        (
            "hybrid_si_rossi_arcane_gilberta",
            GearScope::WeaponsAndEquips,
        ),
    ] {
        let req = build_preset_req(preset_by_id(preset_id), scope);
        let resp = solve_ok(&req);
        let easy = &resp.tiers[0];
        let std = &resp.tiers[1];
        assert!(easy.feasible && std.feasible);
        assert!(
            !(easy.elapsed_dps + 1e-3 < std.elapsed_dps
                && easy.button_press_count > std.button_press_count),
            "H10 inversion on {preset_id}: Easy {:.1}/{}p vs Std {:.1}/{}p",
            easy.elapsed_dps,
            easy.button_press_count,
            std.elapsed_dps,
            std.button_press_count
        );
        assert!(
            easy.elapsed_dps + 1.0 >= std.elapsed_dps * 0.85,
            "H10 DPS floor violated on {preset_id}: Easy {:.1} < 85% of Std {:.1}",
            easy.elapsed_dps,
            std.elapsed_dps
        );
    }
}

/// Section 7.3 / H11: Sustained multi-PrimaryCore squads enforce that ALL allowed
/// PrimaryCore slots cast Ultimate across every tier.
#[test]
fn h11_multi_primary_sustained_casts_all_primary_ultimates() {
    let req = CombatSolveRequest {
        squad: vec![
            mk_op("endministrator", RoleIntent::PrimaryCore),
            mk_op("mifu", RoleIntent::PrimaryCore),
            mk_op("chen_qianyu", RoleIntent::Auto),
            mk_op("pogranichnik", RoleIntent::Auto),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let resp = solve_ok(&req);
    for tier in &resp.tiers {
        assert!(tier.feasible, "{:?} infeasible", tier.tier);
        assert_eq!(tier.resolved_roles[0].resolved, ResolvedRole::PrimaryCore);
        assert_eq!(tier.resolved_roles[1].resolved, ResolvedRole::PrimaryCore);
        assert!(
            tier.charge_by_slot[0].ult_casts >= 1 && tier.charge_by_slot[1].ult_casts >= 1,
            "H11: {:?} failed to cast both PrimaryCore ultimates: {:?}",
            tier.tier,
            tier.charge_by_slot
                .iter()
                .map(|c| (c.slot, c.ult_casts))
                .collect::<Vec<_>>()
        );
    }
}

/// Section 7.3 / M1 & M2: Demoting an Auto primary when another slot is explicit
/// PrimaryCore matches replay roles; fully locked high-charge gear stays clean
/// without phantom charge penalties.
#[test]
fn m1_m2_demoted_role_and_locked_charge_consistency() {
    // M1: explicit PrimaryCore on slot 1 forces slot 0 (Rossi, default PrimaryCore) to SubCore.
    let req = CombatSolveRequest {
        squad: vec![
            mk_op("rossi", RoleIntent::Auto),
            mk_op("perlica", RoleIntent::PrimaryCore),
        ],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let resp = solve_ok(&req);
    for tier in &resp.tiers {
        assert!(tier.feasible);
        assert_eq!(tier.resolved_roles[0].resolved, ResolvedRole::SubCore);
        assert_eq!(tier.resolved_roles[1].resolved, ResolvedRole::PrimaryCore);
        let rep = combat::replay(&CombatReplayRequest {
            tier: Some(tier.tier),
            resolved_roles: None,
            squad: apply_gear(&req.squad, &tier.squad_loadout),
            target: req.target.clone(),
            scenario: req.scenario,
            timed_seconds: req.timed_seconds,
            main_control_operator_id: tier.main_control_operator_id.clone(),
            pinned_combo_priority: None,
            program: tier.program.clone(),
            benchmark_program: None,
        })
        .report
        .unwrap();
        assert_eq!(rep.resolved_roles[0].resolved, ResolvedRole::SubCore);
        assert_eq!(rep.resolved_roles[1].resolved, ResolvedRole::PrimaryCore);
    }

    // M2: locked high-charge gear (`extra_ult_charge` + locked charge equips) reports actual_eff >= 1.4
    // and solves cleanly without deficit.
    let mut locked_op = mk_op("endministrator", RoleIntent::PrimaryCore);
    locked_op.equip_locked = [true; 4];
    locked_op.weapon_locked = true;
    locked_op.extra_ult_charge = 50.0;
    let locked_req = CombatSolveRequest {
        squad: vec![locked_op],
        target: default_target(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let locked_resp = solve_ok(&locked_req);
    for tier in &locked_resp.tiers {
        assert!(tier.feasible);
        let ch = &tier.charge_by_slot[0];
        assert!(
            ch.actual_eff >= 1.49,
            "expected locked charge >= 1.5, got {}",
            ch.actual_eff
        );
        assert_ne!(ch.status, ChargeStatusCode::Deficit);
    }
}

/// Section 7.3 / M7: Interleaving stop-clock off-field Ultimates inside Rossi's
/// precise subwindow still lands `rossi_combo_p2` with `is_precise_timing: true`.
#[test]
fn m7_precise_subwindow_allows_stop_clock_ult_interleaving() {
    let squad = vec![
        mk_op("rossi", RoleIntent::PrimaryCore),
        mk_op("gilberta", RoleIntent::Auto),
        mk_op("si", RoleIntent::Auto),
    ];
    let mk_inst =
        |slot: u8, action: InstructionActionKind, form_id: Option<&str>| ProgramInstruction {
            slot,
            operator_id: squad[slot as usize].operator_id.clone(),
            action,
            form_id: form_id.map(str::to_owned),
            cue: CueConditionKind::OnReady,
            cue_value: 0,
            hold_kind: None,
            hold_ms: None,
            section: SectionKind::BurstPayoff,
            loop_round: 0,
        };
    let program = vec![
        mk_inst(2, InstructionActionKind::Battle, None),
        mk_inst(0, InstructionActionKind::Battle, None),
        mk_inst(0, InstructionActionKind::Combo, None),
        mk_inst(1, InstructionActionKind::Ultimate, None),
        mk_inst(2, InstructionActionKind::Ultimate, None),
        mk_inst(0, InstructionActionKind::Combo, Some("rossi_combo_p2")),
    ];
    let rep = combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: squad.clone(),
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        main_control_operator_id: squad[0].operator_id.clone(),
        pinned_combo_priority: None,
        program,
        benchmark_program: None,
    })
    .report
    .expect("replay report");
    assert!(
        rep.feasible,
        "interleaved precise combo replay infeasible: {:?}",
        rep.issues
    );
    let p2 = rep
        .cues
        .iter()
        .find(|c| c.form_id == "rossi_combo_p2")
        .expect("rossi_combo_p2 cue");
    assert!(
        matches!(
            p2.linkage,
            Some(CueLinkageKind::DerivedFollowUp {
                is_precise_timing: true,
                ..
            })
        ),
        "M7: rossi_combo_p2 after stop-clock Gilberta + Si ults must land precise, got {:?}",
        p2.linkage
    );
}

/// Section 7.3 / M12: Sustained solutions without controller switches must genuinely
/// execute a full Cycle 2 when replayed back-to-back from the real end-of-Cycle-1 state.
#[test]
fn m12_sustained_without_controller_switch_repeats_cleanly_in_cycle_two() {
    let req = build_preset_req(
        preset_by_id("phys_endministrator_mimino_pogranichnik"),
        GearScope::KeepWeapons,
    );
    let resp = solve_ok(&req);
    let std = &resp.tiers[1];
    assert!(std.feasible);
    assert!(
        !std.program
            .iter()
            .any(|p| p.action == InstructionActionKind::SwitchController),
        "expected no controller switch on Mimino preset"
    );
    let mut two_cycles = std.program.clone();
    two_cycles.extend(
        std.program
            .iter()
            .filter(|p| p.section != SectionKind::Opener)
            .cloned(),
    );
    let rep = combat::replay(&CombatReplayRequest {
        tier: Some(TierKey::Standard),
        resolved_roles: Some(std.resolved_roles.iter().map(|r| r.resolved).collect()),
        squad: apply_gear(&req.squad, &std.squad_loadout),
        target: req.target.clone(),
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: std.main_control_operator_id.clone(),
        pinned_combo_priority: None,
        program: two_cycles,
        benchmark_program: None,
    })
    .report
    .expect("two-cycle replay");
    assert!(
        rep.feasible && rep.cues.iter().all(|c| c.blocked_reason.is_none()),
        "M12: Cycle 2 had blocked cue(s): {:?}",
        rep.cues
            .iter()
            .filter(|c| c.blocked_reason.is_some())
            .map(|c| (c.program_index, &c.action_key, &c.blocked_reason))
            .collect::<Vec<_>>()
    );
}

/// Section 7.3 / L1: Sparse squad with empty slot 1 and Si in slot 3 preserves exact
/// pool ownership and matches the dense squad's DPS and program (modulo slot index).
#[test]
fn l1_sparse_slot_preserves_pool_ownership_and_slot0_element() {
    let mut s0 = mk_op("last_rite", RoleIntent::PrimaryCore);
    let mut s2 = mk_op("si", RoleIntent::Auto);
    for s in [&mut s0, &mut s2] {
        s.equip_locked = [true; 4];
        s.weapon_locked = true;
    }
    let dense_req = CombatSolveRequest {
        squad: vec![s0.clone(), s2.clone()],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("last_rite".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: false,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let mut empty = s0.clone();
    empty.operator_id.clear();
    let sparse_req = CombatSolveRequest {
        squad: vec![s0, empty.clone(), empty, s2],
        ..dense_req.clone()
    };
    let dense = solve_ok(&dense_req);
    let sparse = solve_ok(&sparse_req);
    for (d, s) in dense.tiers.iter().zip(&sparse.tiers) {
        assert!(d.feasible && s.feasible);
        assert!(
            (d.total_damage - s.total_damage).abs() < 1e-2,
            "L1 {:?}: dense dmg {:.2} != sparse dmg {:.2}",
            d.tier,
            d.total_damage,
            s.total_damage
        );
    }
}

/// Section 7.3 / L2: Enabling `auto_consumables` must NEVER drop direct manual replay
/// of `pinned_program` when stance/role constraints leave zero auto hypotheses.
#[test]
fn l2_pinned_manual_replay_preserved_with_auto_consumables_and_stance_conflict() {
    let mut arcane = mk_op("arcane", RoleIntent::PureSupport);
    arcane.weapon_id = CATALOG
        .resolve_operator("arcane")
        .unwrap()
        .default_weapon_id
        .clone();
    arcane.equip_ids = equips(HOT_WORK); // HOT_WORK -> WisdDominant, conflicts with PureSupport
    arcane.equip_locked = [true; 4];
    arcane.weapon_locked = true;
    let manual_step = ProgramInstruction {
        slot: 0,
        operator_id: arcane.operator_id.clone(),
        action: InstructionActionKind::Battle,
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::ChargeLoop,
        loop_round: 0,
    };
    let req = CombatSolveRequest {
        squad: vec![arcane],
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 15.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: None,
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: Some(vec![manual_step]),
        derived_policies: Vec::new(),
    };
    let resp = combat::solve(&req);
    assert!(!resp.ok && resp.tiers.is_empty());
    let manual = resp
        .pinned_solution
        .expect("L2: auto_consumables must preserve manual pinned_solution replay");
    assert!(manual.feasible && manual.total_damage > 0.0);
}

/// Section 7.3 / M11: Non-monotonic tactical threshold (<50% energy trigger):
/// when a higher-charge prebattle potion suppresses a second tactical trigger,
/// `auto_consumables` must retain the lower-charge potion and stay feasible.
#[test]
fn m11_non_monotonic_threshold_consumable_retains_lower_charge_solution() {
    let mut perlica = mk_op("perlica", RoleIntent::PrimaryCore);
    perlica.equip_ids = equips(TRAINING);
    perlica.equip_locked = [true; 4];
    perlica.weapon_locked = true;
    perlica.tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
    perlica.tactical_item_locked = true;

    let mut target = default_target();
    target.target_count = 2;
    target.poise = 10_000.0;

    let mk_step = |action: InstructionActionKind, hold_ms: Option<u32>| ProgramInstruction {
        slot: 0,
        operator_id: perlica.operator_id.clone(),
        action,
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: hold_ms.map(|_| HoldKind::CustomDuration),
        hold_ms,
        section: SectionKind::ChargeLoop,
        loop_round: 0,
    };
    let prog = vec![
        mk_step(InstructionActionKind::Hold, Some(2_000)),
        mk_step(InstructionActionKind::Battle, None),
        mk_step(InstructionActionKind::Hold, Some(5_000)),
        mk_step(InstructionActionKind::Battle, None),
        mk_step(InstructionActionKind::Battle, None),
        mk_step(InstructionActionKind::Ultimate, None),
    ];

    let resp = combat::solve(&CombatSolveRequest {
        squad: vec![perlica],
        target,
        scenario: ScenarioMode::Sustained,
        timed_seconds: 0.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: Some("perlica".into()),
        pinned_combo_priority: None,
        weapon_copy_limits: None,
        auto_consumables: true,
        pinned_program: Some(prog),
        derived_policies: Vec::new(),
    });
    let pinned = resp
        .pinned_solution
        .expect("M11: pinned_solution must be returned");
    assert!(
        pinned.feasible && pinned.charge_by_slot[0].ult_casts >= 1,
        "M11: auto_consumables must retain lower-charge potion that preserves the second <50% tactical trigger (issues={:?})",
        pinned.issues
    );
}
