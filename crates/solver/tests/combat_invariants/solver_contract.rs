use super::{default_target, mk_op};
use InstructionActionKind::{Battle, Hold, Ultimate};
use endfield_solver::combat::{self, api::*, catalog::CATALOG};

const TRAINING: [usize; 4] = [0, 14, 7, 7];
const HOT_WORK: [usize; 4] = [133, 140, 135, 135];
const LONG_BREATH: [usize; 4] = [183, 196, 189, 130];
const GILDED_BLESSING: &str = "wpn_lance_0015";
const JET: &str = "wpn_lance_0011";

fn equips(ids: [usize; 4]) -> [String; 4] {
    ids.map(|i| CATALOG.raw.t4_equips[i].id.clone())
}

fn request(ops: &[&str], gear: [usize; 4]) -> CombatSolveRequest {
    let squad = ops
        .iter()
        .map(|slug| {
            let mut slot = mk_op(slug, RoleIntent::Auto);
            slot.weapon_id
                .clone_from(&CATALOG.resolve_operator(slug).unwrap().default_weapon_id);
            slot.weapon_ranks = [9; 3];
            slot.equip_ids = equips(gear);
            slot.equip_locked = [true; 4];
            slot
        })
        .collect();
    CombatSolveRequest {
        squad,
        target: TargetInput {
            poise: 200.0,
            ..default_target()
        },
        scenario: ScenarioMode::Sustained,
        timed_seconds: 15.0,
        gear_scope: GearScope::LockedOnly,
        pinned_main_control: None,
        pinned_program: None,
        derived_policies: Vec::new(),
    }
}

fn step(slot: u8, action: InstructionActionKind) -> ProgramInstruction {
    ProgramInstruction {
        slot,
        action,
        operator_id: String::new(),
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::ChargeLoop,
        loop_round: 0,
    }
}

fn solve(req: &CombatSolveRequest) -> CombatSolveResponse {
    let res = combat::solve(req);
    assert!(res.ok && res.search_complete, "{:?}", res.error);
    assert!(res.sims_evaluated > 0);
    assert_eq!(res.tiers.len(), 3);
    res
}

fn pinned(req: &CombatSolveRequest) -> TierSolutionReport {
    let report = solve(req).pinned_solution.unwrap();
    assert_eq!(&report.program, req.pinned_program.as_ref().unwrap());
    report
}

fn replay(
    req: &CombatSolveRequest,
    controller: &str,
    program: &[ProgramInstruction],
) -> TierSolutionReport {
    combat::replay(&CombatReplayRequest {
        squad: req.squad.clone(),
        target: req.target.clone(),
        scenario: req.scenario,
        timed_seconds: req.timed_seconds,
        main_control_operator_id: controller.to_owned(),
        program: program.to_vec(),
        benchmark_program: None,
    })
    .report
    .unwrap()
}

#[test]
fn locked_wisdom_and_dedicated_core_keep_auto_and_manual_programs() {
    let mut req = request(&["si", "last_rite", "tangtang", "arcane"], TRAINING);
    req.squad[3].equip_ids = equips(HOT_WORK);
    req.scenario = ScenarioMode::HotBurst;
    req.pinned_program = Some(vec![step(0, Battle)]);
    let result = solve(&req);
    assert_eq!(
        result.pinned_solution.unwrap().program,
        req.pinned_program.unwrap()
    );
    for t in result.tiers {
        assert!(t.feasible && !t.program.is_empty() && t.total_damage > 0.0);
        assert_eq!(t.panels[3].stance_id, StanceId::WisdDominant);
        let pair = [t.resolved_roles[1].resolved, t.resolved_roles[3].resolved];
        assert!(pair.contains(&ResolvedRole::PrimaryCore) && pair.contains(&ResolvedRole::SubCore));
    }
}

#[test]
fn unreachable_support_stance_returns_error_but_preserves_manual_replay() {
    let mut req = request(&["arcane"], HOT_WORK);
    req.squad[0].role_intent = RoleIntent::PureSupport;
    req.scenario = ScenarioMode::HotBurst;
    req.pinned_program = Some(vec![step(0, Battle)]);
    let res = combat::solve(&req);
    assert!(!res.ok && !res.search_complete && res.tiers.is_empty());
    assert_eq!(res.error.unwrap().code, CombatErrorCode::NoFeasibleSolution);
    let manual = res.pinned_solution.unwrap();
    assert_eq!(&manual.program, req.pinned_program.as_ref().unwrap());
    assert!(manual.total_damage > 0.0);
    req.pinned_program = None;
    let res = combat::solve(&req);
    assert!(!res.ok && !res.search_complete && res.tiers.is_empty());
}

fn yvonne_burst() -> CombatSolveRequest {
    let mut req = request(&["yvonne"], TRAINING);
    req.gear_scope = GearScope::WeaponsAndEquips;
    req.scenario = ScenarioMode::HotBurst;
    req.pinned_program = Some(vec![step(0, Ultimate), step(0, Battle)]);
    req
}

#[test]
fn locked_training_pieces_allow_the_same_weapon_upgrade_as_explicit_suit() {
    let mut req = yvonne_burst();
    let implicit = pinned(&req);
    req.squad[0].locked_suit_id = Some("suit_generaltype".into());
    let explicit = pinned(&req);
    assert_eq!(implicit.squad_loadout[0].equip_ids, equips(TRAINING));
    assert_eq!(implicit.squad_loadout[0].weapon_id, "wpn_pistol_0011");
    assert_eq!(implicit.total_damage, explicit.total_damage);
}

#[test]
fn exact_program_rejects_higher_dps_with_blocked_ultimate() {
    let mut req = request(&["avywenna"], HOT_WORK);
    req.squad[0].role_intent = RoleIntent::PrimaryCore;
    req.squad[0].weapon_id = GILDED_BLESSING.into();
    let mut program = vec![step(0, Battle); 12];
    program.push(step(0, Ultimate));
    req.pinned_program = Some(program);
    assert!(pinned(&req).feasible);
    req.gear_scope = GearScope::WeaponsAndEquips;
    let best = pinned(&req);
    assert!(best.feasible && best.cues.iter().all(|c| c.blocked_reason.is_none()));
    assert_eq!(best.charge_by_slot[0].ult_casts, 1);
    assert!(best.charge_by_slot[0].actual_eff >= best.charge_by_slot[0].required_eff);
}

#[test]
fn sparse_slots_preserve_charge_search_and_controller() {
    let mut req = request(&["akekuri", "last_rite"], HOT_WORK);
    req.squad[0].role_intent = RoleIntent::PureSupport;
    req.squad[1].role_intent = RoleIntent::PrimaryCore;
    req.pinned_main_control = Some("last_rite".into());
    let dense = solve(&req);
    let mut empty = req.squad[0].clone();
    empty.operator_id.clear();
    req.squad.insert(1, empty);
    for (a, b) in dense.tiers.iter().zip(solve(&req).tiers) {
        assert_eq!(b.main_control_slot, 2);
        assert_eq!(a.elapsed_dps, b.elapsed_dps);
        assert_eq!(
            a.charge_by_slot[1].required_eff,
            b.charge_by_slot[1].required_eff
        );
        let mut program = a.program.clone();
        for inst in &mut program {
            if inst.slot == 1 {
                inst.slot = 2;
            }
        }
        assert_eq!(program, b.program);
    }
}

#[test]
fn joint_weapon_search_matches_reoptimizing_the_winning_weapon() {
    let mut req = yvonne_burst();
    req.squad[0].equip_locked = [false; 4];
    let joint = pinned(&req);
    assert_ne!(joint.squad_loadout[0].weapon_id, req.squad[0].weapon_id);
    req.squad[0]
        .weapon_id
        .clone_from(&joint.squad_loadout[0].weapon_id);
    req.gear_scope = GearScope::KeepWeapons;
    let fixed = pinned(&req);
    assert!(joint.feasible && joint.total_damage + 1e-4 >= fixed.total_damage);
    // Artzy Tyrannical and M.I. Security preserve fractional crit weights.
    assert!(joint.total_damage >= 96_404.0, "{}", joint.total_damage);
}

#[test]
fn controller_search_finds_feasible_gilberta_loop() {
    let req = request(&["laevatain", "wulfgard", "gilberta", "akekuri"], HOT_WORK);
    for tier in solve(&req).tiers {
        assert!(tier.feasible && tier.program.len() > 1);
    }
}

#[test]
fn controller_search_competes_with_antal() {
    let mut req = request(&["avywenna", "arclight", "perlica", "antal"], TRAINING);
    let auto = solve(&req);
    req.pinned_main_control = Some("antal".into());
    let fixed = solve(&req);
    assert!(fixed.tiers[2].feasible);
    assert_eq!(fixed.tiers[2].main_control_slot, 3);
    assert!(
        auto.tiers[2].feasible && auto.tiers[2].elapsed_dps + 1e-4 >= fixed.tiers[2].elapsed_dps
    );
    // No free lance on an empty recall or unconditional resistance shred.
    assert!(
        auto.tiers[2].elapsed_dps >= 12_644.0,
        "{}",
        auto.tiers[2].elapsed_dps
    );
}

#[test]
fn unpinned_manual_program_competes_with_all_four_replays() {
    let mut req = request(&["antal", "perlica", "arclight", "avywenna"], TRAINING);
    req.scenario = ScenarioMode::Timed;
    req.pinned_program = Some(vec![ProgramInstruction {
        hold_kind: Some(HoldKind::CustomDuration),
        hold_ms: Some(12_000),
        ..step(0, Hold)
    }]);
    let manual = pinned(&req);
    assert!(manual.feasible);
    let mut best = 0.0_f64;
    for s in &req.squad {
        let other = replay(&req, &s.operator_id, &manual.program);
        assert!(other.feasible);
        best = best.max(other.total_damage);
    }
    assert_eq!(manual.total_damage, best);
}

#[test]
fn third_auto_primary_can_close_a_sustained_loop_with_a_cryo_source() {
    let mut req = request(&["laevatain", "mifu", "yvonne", "xaihi"], HOT_WORK);
    req.pinned_main_control = Some("yvonne".into());
    for t in solve(&req).tiers {
        assert!(t.feasible && t.program.len() > 1);
        assert_eq!(t.resolved_roles[2].resolved, ResolvedRole::PrimaryCore);
        assert!(t.charge_by_slot[2].ult_casts > 0);
    }
}

#[test]
fn explicit_subcore_is_never_promoted_in_solve_or_replay() {
    let mut req = request(&["perlica"], TRAINING);
    req.squad[0].role_intent = RoleIntent::SubCore;
    for t in solve(&req).tiers {
        assert_eq!(t.resolved_roles[0].resolved, ResolvedRole::SubCore);
        assert_eq!(
            replay(&req, "perlica", &t.program).resolved_roles[0].resolved,
            ResolvedRole::SubCore
        );
    }
}

fn support_stance_request() -> CombatSolveRequest {
    let mut req = request(&["perlica", "arcane"], TRAINING);
    req.squad[0].role_intent = RoleIntent::PrimaryCore;
    req.squad[0].weapon_locked = true;
    req.squad[1].role_intent = RoleIntent::PureSupport;
    req.squad[1].equip_ids = equips(LONG_BREATH);
    req.squad[1].locked_suit_id = Some(CATALOG.raw.t4_equips[196].suit_id.clone());
    req.scenario = ScenarioMode::HotBurst;
    req
}

#[test]
fn pareto_keeps_will_dominant_gloves_under_three_piece_lock() {
    let mut req = support_stance_request();
    req.gear_scope = GearScope::KeepWeapons;
    req.squad[1].equip_locked[1] = false;
    for t in solve(&req).tiers {
        assert_eq!(t.resolved_roles[1].resolved, ResolvedRole::PureSupport);
        assert_eq!(t.panels[1].stance_id, StanceId::WillDominant);
        assert!(
            [197, 199]
                .iter()
                .any(|&i| t.squad_loadout[1].equip_ids[1] == CATALOG.raw.t4_equips[i].id)
        );
    }
}

#[test]
fn mixed_damage_scatter_matches_all_79_accessories() {
    let mut req = request(&["akekuri"], [133, 60, 189, 96]);
    req.squad[0].weapon_id = "wpn_sword_0012".into();
    req.squad[0].locked_suit_id = Some("scatter".into());
    req.squad[0].equip_locked[3] = false;
    req.gear_scope = GearScope::KeepWeapons;
    req.scenario = ScenarioMode::Timed;
    req.pinned_program = Some(vec![ProgramInstruction {
        hold_kind: Some(HoldKind::CustomDuration),
        hold_ms: Some(12_000),
        ..step(0, Hold)
    }]);
    let best = pinned(&req);
    assert_eq!(CATALOG.equips_by_part[2].len(), 79);
    let mut maximum = 0.0_f64;
    for &idx in &CATALOG.equips_by_part[2] {
        req.squad[0].equip_ids[3].clone_from(&CATALOG.raw.t4_equips[idx].id);
        let report = replay(&req, "akekuri", &best.program);
        assert!(report.panels[0].active_suit_id.is_none());
        maximum = maximum.max(report.total_damage);
    }
    assert!(
        (best.total_damage - maximum).abs() < 1e-6,
        "{} vs {maximum}",
        best.total_damage
    );
}

#[test]
fn weapon_charge_is_available_before_sustained_program_synthesis() {
    let mut req = request(&["avywenna"], HOT_WORK);
    req.squad[0].role_intent = RoleIntent::PrimaryCore;
    req.gear_scope = GearScope::WeaponsAndEquips;
    assert_eq!(req.squad[0].weapon_id, "wpn_lance_0009");
    for t in solve(&req).tiers {
        assert!(t.feasible && t.program.len() > 1);
        assert_eq!(t.squad_loadout[0].weapon_id, GILDED_BLESSING);
        assert!(t.charge_by_slot[0].ult_casts > 0);
    }
}

#[test]
fn unlocked_weapon_can_reach_support_stance_with_locked_equips() {
    let mut req = support_stance_request();
    req.gear_scope = GearScope::WeaponsAndEquips;
    for t in solve(&req).tiers {
        assert_eq!(t.panels[1].stance_id, StanceId::WillDominant);
        assert_eq!(t.resolved_roles[1].resolved, ResolvedRole::PureSupport);
        assert_eq!(t.squad_loadout[1].equip_ids, equips(LONG_BREATH));
    }
}

#[test]
fn weapon_dependent_auto_role_matches_replay() {
    let mut req = request(&["endministrator", "kay"], HOT_WORK);
    req.squad[0].role_intent = RoleIntent::PrimaryCore;
    req.squad[0].weapon_locked = true;
    req.scenario = ScenarioMode::HotBurst;
    req.gear_scope = GearScope::WeaponsAndEquips;
    req.pinned_program = Some(vec![step(1, Battle), step(1, Ultimate)]);
    let mut result = solve(&req);
    let manual = result.pinned_solution.unwrap();
    assert_eq!(manual.squad_loadout[1].weapon_id, JET);
    result.tiers.push(manual);
    for t in result.tiers {
        req.squad[1]
            .weapon_id
            .clone_from(&t.squad_loadout[1].weapon_id);
        let direct = replay(&req, &t.main_control_operator_id, &t.program);
        assert_eq!(
            t.resolved_roles[1].resolved,
            direct.resolved_roles[1].resolved
        );
        assert_eq!(t.resolved_roles[1].badge, direct.resolved_roles[1].badge);
    }
}

#[test]
fn support_ultimate_can_amplify_the_charge_loop() {
    for (team, support, require_before_full) in [
        (["last_rite", "tangtang", "xaihi", "gilberta"], 2, false),
        (["laevatain", "wulfgard", "ardelia", "ember"], 2, true),
    ] {
        let mut req = request(&team, TRAINING);
        for slot in &mut req.squad {
            slot.locked_suit_id = Some("suit_generaltype".into());
        }
        req.pinned_main_control = Some(team[0].into());
        let result = solve(&req);
        let limit = &result.tiers[2];
        assert!(limit.feasible);
        let early = limit
            .cues
            .iter()
            .position(|c| {
                c.slot == support
                    && c.action == Ultimate
                    && c.loop_round > 0
                    && (!require_before_full || c.ult_pct_after[0] < 100.0)
            })
            .unwrap();
        let mut delayed = limit.program.clone();
        let mut ult = delayed.remove(early);
        ult.section = SectionKind::BurstPayoff;
        ult.loop_round = 0;
        let burst = delayed
            .iter()
            .position(|s| s.section == SectionKind::BurstPayoff)
            .unwrap();
        delayed.insert(burst, ult);
        let late = replay(&req, team[0], &delayed);
        assert!(late.feasible && limit.elapsed_dps > late.elapsed_dps * 1.01);
    }
}

#[test]
fn short_timed_window_can_skip_opening_setup() {
    let mut req = request(&["yvonne", "liino"], TRAINING);
    req.scenario = ScenarioMode::Timed;
    req.timed_seconds = 3.0;
    req.pinned_main_control = Some("yvonne".into());
    let with_song = replay(&req, "yvonne", &[step(1, Battle), step(0, Battle)]);
    for t in solve(&req).tiers {
        assert!(t.feasible && t.total_damage >= with_song.total_damage);
    }
    // Without an aura Yvonne cannot freeze with the second bomb. On a
    // pulse-resistant target two bombs still beat the opening song.
    req.target.res.pulse = 90.0;
    let forced = replay(&req, "yvonne", &[step(1, Battle), step(0, Battle)]);
    let direct = replay(&req, "yvonne", &[step(0, Battle), step(0, Battle)]);
    assert!(forced.feasible && direct.feasible);
    for t in solve(&req).tiers {
        assert!(
            t.feasible
                && t.total_damage >= direct.total_damage
                && t.total_damage > forced.total_damage * 1.1
        );
    }
}

#[test]
fn paid_chain_starts_once_per_round_including_burst() {
    let mut req = request(
        &["mifu", "argent_flow", "chen_qianyu", "pogranichnik"],
        TRAINING,
    );
    req.derived_policies.push(DerivedPolicyEntry {
        key: "mifu_battle_chain".into(),
        mode: DerivedMovePolicyMode::OncePerRound,
    });
    for t in solve(&req).tiers {
        let played = replay(&req, &t.main_control_operator_id, &t.program);
        assert!(t.feasible && played.feasible);
        assert_eq!(t.total_damage, played.total_damage);
        let mut rounds = std::collections::HashSet::new();
        for c in played.cues.iter().filter(|c| c.form_id == "mifu_s2") {
            assert!(
                rounds.insert(c.loop_round),
                "{:?} round {}",
                t.tier,
                c.loop_round
            );
        }
        assert!(rounds.len() >= 2 && rounds.contains(&0));
        assert!(t.cues.iter().any(|c| c.form_id == "mifu_s3"));
    }
}

#[test]
fn charge_reserve_is_a_tier_target_for_locked_and_optimized_gear() {
    let mut req = request(&["mifu"], TRAINING);
    for scope in [GearScope::LockedOnly, GearScope::KeepWeapons] {
        req.gear_scope = scope;
        let result = solve(&req);
        for (tier, expected) in result.tiers.iter().zip([
            ChargeStatusCode::Tight,
            ChargeStatusCode::Surplus,
            ChargeStatusCode::Surplus,
        ]) {
            let charge = &tier.charge_by_slot[0];
            assert!(tier.feasible && charge.ult_casts > 0);
            assert!((4.0..9.0).contains(&charge.margin_pct_points));
            assert_eq!(charge.status, expected, "{scope:?} {:?}", tier.tier);
        }
    }
}

#[test]
fn long_solo_templates_keep_exact_rounds_on_replay() {
    for (op, count) in [("rossi", 5), ("mifu", 12)] {
        let req = request(&[op], TRAINING);
        let t = &solve(&req).tiers[0];
        assert!(t.feasible);
        for report in [t, &replay(&req, op, &t.program)] {
            assert_eq!(report.charge_repeat_count, count);
            assert!(!report.has_tail_variation);
            let rounds = &report.sections[0].round_program_indices;
            assert_eq!(rounds.len(), count as usize);
            for (i, round) in rounds.iter().enumerate() {
                assert!(
                    round
                        .iter()
                        .all(|&idx| report.cues[idx].loop_round as usize == i + 1)
                );
            }
        }
    }
}

#[test]
fn limit_compares_independent_controllers_with_cancel_available() {
    let team = ["tangtang", "si", "liino", "arcane"];
    let mut req = request(&team, TRAINING);
    let auto = solve(&req);
    for op in team {
        req.pinned_main_control = Some(op.into());
        let fixed = solve(&req);
        assert!(fixed.tiers[2].feasible);
        assert!(
            auto.tiers[2].elapsed_dps >= fixed.tiers[2].elapsed_dps,
            "{op}: auto {}, pinned {}",
            auto.tiers[2].elapsed_dps,
            fixed.tiers[2].elapsed_dps
        );
    }
    assert_ne!(
        auto.tiers[1].main_control_slot,
        auto.tiers[2].main_control_slot
    );
}

#[test]
fn hot_burst_casts_core_ultimates_instead_of_truncating() {
    let squad = ["laevatain", "rossi", "wulfgard", "gilberta"]
        .into_iter()
        .map(|slug| mk_op(slug, RoleIntent::Auto))
        .collect();
    let req = CombatSolveRequest {
        squad,
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let result = solve(&req);
    for t in &result.tiers {
        assert!(t.feasible, "tier {:?} must be feasible", t.tier);
        assert!(
            t.combat_ms <= 20_050,
            "tier {:?} exceeded 20s HotBurst horizon: {}ms",
            t.tier,
            t.combat_ms
        );
        assert!(
            t.charge_by_slot[0].ult_casts > 0
                && t.charge_by_slot[1].ult_casts > 0
                && t.charge_by_slot[3].ult_casts > 0,
            "tier {:?} skipped core/buff Ultimates in HotBurst: {:?}",
            t.tier,
            t.charge_by_slot
                .iter()
                .map(|c| (&c.operator_id, c.ult_casts))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn hot_burst_short_window_vuln_covers_payoff_ultimates() {
    let squad = ["tangtang", "perlica", "gilberta", "rossi"]
        .into_iter()
        .map(|slug| mk_op(slug, RoleIntent::Auto))
        .collect();
    let req = CombatSolveRequest {
        squad,
        target: default_target(),
        scenario: ScenarioMode::HotBurst,
        timed_seconds: 20.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let result = solve(&req);
    for t in &result.tiers {
        assert!(t.feasible, "tier {:?} must be feasible", t.tier);
        assert!(
            t.combat_ms <= 20_050,
            "tier {:?} exceeded 20s HotBurst horizon: {}ms",
            t.tier,
            t.combat_ms
        );
        for slot in 0..4 {
            assert!(
                t.charge_by_slot[slot].ult_casts > 0,
                "tier {:?} slot {slot} skipped Ultimate in HotBurst",
                t.tier
            );
        }
        let gilb_span = t
            .multi_lane
            .buff_spans
            .iter()
            .find(|b| b.key.starts_with("gilberta_gravity_vuln"))
            .expect("gilberta_gravity_vuln span must exist");
        assert!(
            gilb_span.value > 0.30,
            "tier {:?} Gilberta spell vuln span should reflect recalculated Break scaling, got {}",
            t.tier,
            gilb_span.value
        );
        let rossi_ult = t
            .cues
            .iter()
            .find(|c| c.slot == 3 && c.action == Ultimate)
            .unwrap();
        let perlica_ult = t
            .cues
            .iter()
            .find(|c| c.slot == 1 && c.action == Ultimate)
            .unwrap();
        assert!(
            rossi_ult.press_combat_ms >= gilb_span.start_combat_ms.saturating_sub(300)
                && rossi_ult.press_combat_ms <= gilb_span.end_combat_ms,
            "tier {:?} Rossi Ult ({}ms) fell outside Gilberta vuln window ({}..{}ms)",
            t.tier,
            rossi_ult.press_combat_ms,
            gilb_span.start_combat_ms,
            gilb_span.end_combat_ms
        );
        assert!(
            perlica_ult.press_combat_ms >= gilb_span.start_combat_ms.saturating_sub(300)
                && perlica_ult.press_combat_ms <= gilb_span.end_combat_ms,
            "tier {:?} Perlica Ult ({}ms) fell outside Gilberta vuln window ({}..{}ms)",
            t.tier,
            perlica_ult.press_combat_ms,
            gilb_span.start_combat_ms,
            gilb_span.end_combat_ms
        );
        let gilb_ult_idx = t
            .cues
            .iter()
            .position(|c| c.slot == 2 && c.action == Ultimate)
            .unwrap();
        let rossi_ult_idx = t
            .cues
            .iter()
            .position(|c| c.slot == 3 && c.action == Ultimate)
            .unwrap();
        let wasted_p2_between = t.cues[gilb_ult_idx..rossi_ult_idx]
            .iter()
            .any(|c| c.form_id == "rossi_combo_p2");
        assert!(
            !wasted_p2_between,
            "tier {:?} wasted Gilberta vuln window on rossi_combo_p2 before Rossi Ult",
            t.tier
        );
    }
}

#[test]
fn mid_cast_pool_expiry_on_burst_anchor_emits_coverage_drop_warning() {
    let mut req = request(&["si", "last_rite"], TRAINING);
    req.scenario = ScenarioMode::HotBurst;
    req.timed_seconds = 30.0;
    let program = vec![
        ProgramInstruction {
            section: SectionKind::ChargeLoop,
            loop_round: 1,
            ..step(0, Battle)
        },
        ProgramInstruction {
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(10_000),
            section: SectionKind::ChargeLoop,
            loop_round: 1,
            ..step(1, Hold)
        },
        ProgramInstruction {
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(9_200),
            section: SectionKind::ChargeLoop,
            loop_round: 1,
            ..step(1, Hold)
        },
        ProgramInstruction {
            section: SectionKind::BurstPayoff,
            loop_round: 0,
            ..step(1, Ultimate)
        },
    ];
    let rep = replay(&req, "last_rite", &program);
    let ult_cue = rep
        .cues
        .iter()
        .find(|c| c.slot == 1 && c.action == Ultimate)
        .expect("last_rite ultimate cue must exist");
    assert!(
        ult_cue.blocked_reason.is_none(),
        "last_rite ultimate should not be blocked: {:?}",
        ult_cue.blocked_reason
    );
    let has_pool_drop = rep.issues.iter().any(|iss| {
        iss.code == AuditIssueCode::BuffCoverageDropped
            && iss.slot == Some(1)
            && matches!(
                &iss.coverage_warning,
                Some(CoverageWarning::DroppedBuffs { entries })
                    if entries.iter().any(|e| e.buff_key == "si_ink_pool" && !e.expired_before_press)
            )
    });
    assert!(
        has_pool_drop,
        "expected mid-cast si_ink_pool drop warning on Last Rite Ultimate, got issues={:?}",
        rep.issues
    );
}

#[test]
fn cryst_si_last_rite_keeps_burst_ultimates_out_of_charge_loop_and_prunes_dead_ink_open() {
    let squad = ["si", "last_rite", "tangtang", "arcane"]
        .into_iter()
        .map(|slug| mk_op(slug, RoleIntent::Auto))
        .collect();
    let req = CombatSolveRequest {
        squad,
        target: {
            let enemy = &CATALOG.raw.enemies[0];
            TargetInput {
                enemy_id: enemy.id.clone(),
                level: 90,
                def: enemy.def,
                poise: enemy.poise,
                res: enemy.res.clone(),
                target_count: 1,
                conditions: Default::default(),
            }
        },
        scenario: ScenarioMode::Sustained,
        timed_seconds: 45.0,
        gear_scope: GearScope::KeepWeapons,
        pinned_main_control: None,
        pinned_program: None,
        derived_policies: Vec::new(),
    };
    let result = solve(&req);
    for t in &result.tiers {
        assert!(t.feasible, "tier {:?} must be feasible", t.tier);
        assert!(
            !t.issues
                .iter()
                .any(|i| i.code == AuditIssueCode::BuffCoverageDropped),
            "tier {:?} should have no BuffCoverageDropped warnings: {:?}",
            t.tier,
            t.issues
        );
        assert!(
            !t.cues
                .iter()
                .any(|c| c.section == SectionKind::ChargeLoop && c.action == Ultimate),
            "tier {:?} mislabeled burst-opening Ultimate into ChargeLoop: {:?}",
            t.tier,
            t.cues
                .iter()
                .map(|c| format!(
                    "#{}[{:?}{}] {}:{}",
                    c.press_number.unwrap_or(0),
                    c.section,
                    c.loop_round,
                    c.operator_id,
                    c.action_key
                ))
                .collect::<Vec<_>>()
        );
        let burst_opens = t
            .cues
            .iter()
            .filter(|c| c.section == SectionKind::BurstPayoff && c.form_id == "si_ink_open")
            .count();
        let burst_closes = t
            .cues
            .iter()
            .filter(|c| c.section == SectionKind::BurstPayoff && c.form_id == "si_ink_close")
            .count();
        assert!(
            burst_opens == 0 || burst_closes > 0,
            "tier {:?} left unclosed si_ink_open in BurstPayoff",
            t.tier
        );
        for pair in t.sections.windows(2) {
            assert!(
                pair[0].end_elapsed_ms <= pair[1].start_elapsed_ms,
                "tier {:?} sections overlap: {}..{} vs {}..{}",
                t.tier,
                pair[0].start_elapsed_ms,
                pair[0].end_elapsed_ms,
                pair[1].start_elapsed_ms,
                pair[1].end_elapsed_ms
            );
        }
    }
}
