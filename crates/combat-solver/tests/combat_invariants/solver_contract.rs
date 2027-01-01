use super::{default_target, fixed_query, mk_op, pinned_of, tiers_of};
use InstructionActionKind::{Battle, Hold, Ultimate};
use endfield_combat_solver::{self as combat, api::*, catalog::CATALOG};

const TRAINING: [usize; 4] = [0, 14, 7, 7];
const HOT_WORK: [usize; 4] = [133, 140, 135, 135];
const GILDED_BLESSING: &str = "wpn_lance_0015";
const JET: &str = "wpn_lance_0011";

fn q_slots(q: &SolveQuery) -> &[SlotLoadoutInput] {
    match &q.teams[0].members {
        MemberDomain::Fixed { slots } => slots,
        MemberDomain::Complete { .. } => &[],
    }
}

fn q_slots_mut(q: &mut SolveQuery) -> &mut Vec<SlotLoadoutInput> {
    match &mut q.teams[0].members {
        MemberDomain::Fixed { slots } => slots,
        MemberDomain::Complete { .. } => panic!("expected fixed squad"),
    }
}

fn preset_request(ops: [&str; 4], scenario: ScenarioMode) -> SolveQuery {
    let enemy = &CATALOG.raw.enemies[0];
    fixed_query(
        ops.into_iter().map(mk_op).collect(),
        TargetInput {
            def: enemy.def,
            poise: enemy.poise,
            res: enemy.res.clone(),
            ..default_target()
        },
        scenario,
        if scenario == ScenarioMode::HotBurst {
            20.0
        } else {
            45.0
        },
        GearScope::KeepWeapons,
    )
}

fn replay_without(q: &SolveQuery, report: &TierSolutionReport, index: usize) -> TierSolutionReport {
    let team = &q.teams[0];
    let mut squad = q_slots(q).to_vec();
    for choice in &report.squad_loadout {
        let slot = &mut squad[choice.slot as usize];
        slot.weapon_id.clone_from(&choice.weapon_id);
        slot.equip_ids.clone_from(&choice.equip_ids);
    }
    let mut program = report.program.clone();
    program.remove(index);
    combat::replay(&CombatReplayRequest {
        tier: Some(report.tier),
        squad,
        target: team.target.clone(),
        scenario: team.scenario,
        timed_seconds: team.timed_seconds,
        main_control_operator_id: report.main_control_operator_id.clone(),
        pinned_combo_priority: None,
        program,
        benchmark_program: None,
    })
    .report
    .unwrap()
}

#[test]
fn hot_burst_weaves_off_field_ultimates_during_takeover() {
    let req = preset_request(
        ["zhuang_fangyi", "perlica", "arclight", "gilberta"],
        ScenarioMode::HotBurst,
    );
    let result = solve(&req);
    let standard = &tiers_of(&result)[1];
    assert!(
        standard.feasible && standard.total_damage >= 2_490_000.0,
        "{}",
        standard.total_damage
    );
    assert!(standard.charge_by_slot.iter().all(|c| c.ult_casts >= 1));
    assert!(
        standard.program.iter().all(|p| p.action != Hold
            && (p.cue != CueConditionKind::AfterFinalStrike || p.is_derived_ult()))
    );
    assert!(
        !standard
            .issues
            .iter()
            .any(|i| i.code == AuditIssueCode::BuffCoverageDropped)
    );
    let takeover = standard
        .program
        .iter()
        .position(|p| p.slot == 0 && p.is_base_ult())
        .unwrap();
    assert!(
        standard.program[takeover + 1..]
            .iter()
            .any(|p| p.slot != 0 && p.is_base_ult())
    );
}

#[test]
fn timed_advances_ally_ultimate_before_final_battle() {
    let result = solve(&preset_request(
        ["endministrator", "chen_qianyu", "mimino", "purrchena"],
        ScenarioMode::Timed,
    ));
    let standard = &tiers_of(&result)[1];
    assert!(
        standard.feasible && standard.total_damage >= 1_545_000.0,
        "{}",
        standard.total_damage
    );
    let ult = standard
        .program
        .iter()
        .rposition(|p| p.slot == 2 && p.is_base_ult())
        .unwrap();
    let battle = standard
        .program
        .iter()
        .rposition(|p| p.slot == 0 && p.action == Battle)
        .unwrap();
    assert!(ult < battle);
}

#[test]
fn timed_inserts_ready_support_ultimate_and_reports_payoff() {
    let mut req = preset_request(
        ["estella", "akekuri", "antal", "fluorite"],
        ScenarioMode::Timed,
    );
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    let result = solve(&req);
    let standard = &tiers_of(&result)[1];
    assert!(standard.feasible && standard.burst_damage > 0.0);
    let support = &standard.charge_by_slot[2];
    assert_eq!(support.ult_casts, 1);
    assert_eq!(support.status, ChargeStatusCode::Surplus);
    let first_burst = standard
        .program
        .partition_point(|p| p.section == SectionKind::ChargeLoop);
    let burst = &standard.program[first_burst..];
    let support_ult_idx = standard
        .program
        .iter()
        .rposition(|p| p.slot == 2 && p.is_base_ult())
        .expect("expected ready support Ultimate in endgame BurstPayoff");
    assert!(support_ult_idx >= first_burst);
    assert!(standard.cues[support_ult_idx].press_combat_ms >= 38_000);
    let last_battle = standard
        .program
        .iter()
        .rposition(|p| p.action == Battle)
        .unwrap();
    let tail = &standard.program[last_battle + 1..];
    assert!(tail.iter().any(|p| p.is_base_ult()));
    for ult in burst.iter().filter(|p| p.is_base_ult()) {
        assert_eq!((ult.section, ult.loop_round), (SectionKind::BurstPayoff, 0));
    }
}

const FIRE_TEAM: [&str; 4] = ["laevatain", "si", "liino", "arcane"];

#[test]
fn timed_charge_loop_has_no_dead_ink_opener() {
    let req = preset_request(FIRE_TEAM, ScenarioMode::Timed);
    let result = solve(&req);
    let easy = &tiers_of(&result)[0];
    assert!(easy.feasible);
    for cue in &easy.cues {
        if cue.section == SectionKind::ChargeLoop
            && cue.form_id == "si_ink_open"
            && !easy.cues[cue.program_index + 1..]
                .iter()
                .any(|c| c.form_id == "si_ink_close")
        {
            let removed = replay_without(&req, easy, cue.program_index);
            assert!(!removed.feasible || removed.total_damage < easy.total_damage - 1e-6);
        }
    }
}

#[test]
fn sustained_prunes_negative_value_charge_combo() {
    let result = solve(&preset_request(
        ["avywenna", "arclight", "perlica", "antal"],
        ScenarioMode::Sustained,
    ));
    let standard = &tiers_of(&result)[1];
    assert!(
        standard.feasible && standard.elapsed_dps >= 32_000.0,
        "{}",
        standard.elapsed_dps
    );
}

#[test]
fn hot_burst_limit_keeps_only_damaging_pickups() {
    let req = preset_request(
        ["typhoeus", "kay", "gilberta", "ardelia"],
        ScenarioMode::HotBurst,
    );
    let result = solve(&req);
    let limit = &tiers_of(&result)[2];
    assert!(limit.feasible);
    for (i, step) in limit.program.iter().enumerate() {
        if step.action == InstructionActionKind::Pickup {
            assert!(replay_without(&req, limit, i).total_damage < limit.total_damage - 1e-6);
        }
    }
}

#[test]
fn sustained_rechecks_weapons_on_the_final_winner() {
    let mut req = preset_request(
        ["da_pan", "chen_qianyu", "mimino", "pogranichnik"],
        ScenarioMode::Sustained,
    );
    let keep = solve(&req);
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    let open = solve(&req);
    let keep_tiers = tiers_of(&keep);
    let open_tiers = tiers_of(&open);
    let standard = &open_tiers[1];
    assert!(
        standard.elapsed_dps >= 53_900.0 && standard.elapsed_dps > keep_tiers[1].elapsed_dps,
        "{}",
        standard.elapsed_dps
    );
    assert!(standard.squad_loadout.iter().any(|s| s.changed_weapon));
    for (wider, fixed) in open_tiers.iter().zip(keep_tiers) {
        assert!(wider.feasible && wider.elapsed_dps >= fixed.elapsed_dps);
    }
    assert!(
        open_tiers
            .windows(2)
            .all(|p| p[1].elapsed_dps >= p[0].elapsed_dps)
    );
}

fn equips(ids: [usize; 4]) -> [String; 4] {
    ids.map(|i| CATALOG.raw.t4_equips[i].id.clone())
}

fn request(ops: &[&str], gear: [usize; 4]) -> SolveQuery {
    let squad = ops
        .iter()
        .map(|slug| {
            let mut slot = mk_op(slug);
            slot.weapon_id
                .clone_from(&CATALOG.resolve_operator(slug).unwrap().default_weapon_id);
            slot.weapon_ranks = [9; 3];
            slot.equip_ids = equips(gear);
            slot.equip_locked = [true; 4];
            slot
        })
        .collect();
    fixed_query(
        squad,
        TargetInput {
            poise: 200.0,
            ..default_target()
        },
        ScenarioMode::Sustained,
        15.0,
        GearScope::LockedOnly,
    )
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

fn solve(q: &SolveQuery) -> SolveResponse {
    let res = combat::solve_query(q);
    assert!(res.ok && res.search_complete, "{:?}", res.error);
    assert!(res.sims_evaluated > 0);
    if matches!(q.teams[0].program, ProgramDomainInput::Search) {
        assert_eq!(tiers_of(&res).len(), 3);
    }
    res
}

fn pinned(q: &SolveQuery) -> TierSolutionReport {
    let res = solve(q);
    let report = pinned_of(&res).unwrap().clone();
    let ProgramDomainInput::Fixed { ref program } = q.teams[0].program else {
        panic!("expected fixed program");
    };
    assert_eq!(&report.program, program);
    report
}

fn replay(q: &SolveQuery, controller: &str, program: &[ProgramInstruction]) -> TierSolutionReport {
    let team = &q.teams[0];
    combat::replay(&CombatReplayRequest {
        tier: None,
        squad: q_slots(q).to_vec(),
        target: team.target.clone(),
        scenario: team.scenario,
        timed_seconds: team.timed_seconds,
        main_control_operator_id: controller.to_owned(),
        pinned_combo_priority: None,
        program: program.to_vec(),
        benchmark_program: None,
    })
    .report
    .unwrap()
}

#[test]
fn locked_wisdom_keeps_auto_and_manual_programs_with_wisd_stance() {
    let mut req = request(&["si", "last_rite", "tangtang", "arcane"], TRAINING);
    q_slots_mut(&mut req)[3].equip_ids = equips(HOT_WORK);
    req.teams[0].scenario = ScenarioMode::HotBurst;
    let auto = solve(&req);
    for t in tiers_of(&auto) {
        assert!(t.feasible && !t.program.is_empty() && t.total_damage > 0.0);
        assert_eq!(t.panels[3].stance_id, StanceId::WisdDominant);
    }
    req.teams[0].program = ProgramDomainInput::Fixed {
        program: vec![step(0, Battle)],
    };
    let manual = pinned(&req);
    assert!(manual.feasible && manual.total_damage > 0.0);
}

fn yvonne_burst() -> SolveQuery {
    let mut req = request(&["yvonne"], TRAINING);
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    req.teams[0].scenario = ScenarioMode::HotBurst;
    req.teams[0].program = ProgramDomainInput::Fixed {
        program: vec![step(0, Ultimate), step(0, Battle)],
    };
    req
}

#[test]
fn locked_training_pieces_allow_the_same_weapon_upgrade_as_explicit_suit() {
    let mut req = yvonne_burst();
    let implicit = pinned(&req);
    q_slots_mut(&mut req)[0].locked_suit_id = Some("suit_generaltype".into());
    let explicit = pinned(&req);
    assert_eq!(implicit.squad_loadout[0].equip_ids, equips(TRAINING));
    assert_eq!(implicit.squad_loadout[0].weapon_id, "wpn_pistol_0011");
    assert_eq!(implicit.total_damage, explicit.total_damage);
}

#[test]
fn exact_program_rejects_higher_dps_with_blocked_ultimate() {
    let mut req = request(&["avywenna"], HOT_WORK);
    q_slots_mut(&mut req)[0].weapon_id = GILDED_BLESSING.into();
    let mut program = vec![step(0, Battle); 12];
    program.push(step(0, Ultimate));
    req.teams[0].program = ProgramDomainInput::Fixed { program };
    assert!(pinned(&req).feasible);
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    let best = pinned(&req);
    assert!(best.feasible && best.cues.iter().all(|c| c.blocked_reason.is_none()));
    assert_eq!(best.charge_by_slot[0].ult_casts, 1);
    assert!(best.charge_by_slot[0].actual_eff >= best.charge_by_slot[0].required_eff);
}

#[test]
fn sparse_slots_preserve_charge_search_and_controller() {
    let mut req = request(&["akekuri", "last_rite"], HOT_WORK);
    req.teams[0].controller = ControllerDomain::Pinned {
        operator_id: "last_rite".into(),
    };
    let dense = solve(&req);
    let mut empty = q_slots(&req)[0].clone();
    empty.operator_id.clear();
    q_slots_mut(&mut req).insert(1, empty);
    let sparse = solve(&req);
    for (a, b) in tiers_of(&dense).iter().zip(tiers_of(&sparse)) {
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
    q_slots_mut(&mut req)[0].equip_locked = [false; 4];
    let joint = pinned(&req);
    assert_ne!(joint.squad_loadout[0].weapon_id, q_slots(&req)[0].weapon_id);
    q_slots_mut(&mut req)[0]
        .weapon_id
        .clone_from(&joint.squad_loadout[0].weapon_id);
    req.teams[0].gear_scope = GearScope::KeepWeapons;
    let fixed = pinned(&req);
    assert!(joint.feasible && joint.total_damage + 1e-4 >= fixed.total_damage);
    assert!(joint.total_damage >= 96_404.0, "{}", joint.total_damage);
}

#[test]
fn controller_search_finds_feasible_gilberta_loop() {
    let req = request(&["laevatain", "wulfgard", "gilberta", "akekuri"], HOT_WORK);
    for tier in tiers_of(&solve(&req)) {
        assert!(tier.feasible && tier.program.len() > 1);
    }
}

#[test]
fn controller_search_competes_with_antal() {
    let mut req = request(&["avywenna", "arclight", "perlica", "antal"], TRAINING);
    let auto = solve(&req);
    req.teams[0].controller = ControllerDomain::Pinned {
        operator_id: "antal".into(),
    };
    let fixed = solve(&req);
    let auto_lim = &tiers_of(&auto)[2];
    let fixed_lim = &tiers_of(&fixed)[2];
    assert!(fixed_lim.feasible);
    assert_eq!(fixed_lim.main_control_slot, 3);
    assert!(auto_lim.feasible && auto_lim.elapsed_dps + 1e-4 >= fixed_lim.elapsed_dps);
    assert!(auto_lim.elapsed_dps >= 12_644.0, "{}", auto_lim.elapsed_dps);
}

#[test]
fn unpinned_manual_program_competes_with_all_four_replays() {
    let mut req = request(&["antal", "perlica", "arclight", "avywenna"], TRAINING);
    req.teams[0].scenario = ScenarioMode::Timed;
    req.teams[0].program = ProgramDomainInput::Fixed {
        program: vec![ProgramInstruction {
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(12_000),
            ..step(0, Hold)
        }],
    };
    let manual = pinned(&req);
    assert!(manual.feasible);
    let mut best = 0.0_f64;
    for s in q_slots(&req) {
        let other = replay(&req, &s.operator_id, &manual.program);
        assert!(other.feasible);
        best = best.max(other.total_damage);
    }
    assert_eq!(manual.total_damage, best);
}

#[test]
fn yvonne_with_cryo_source_closes_sustained_loop() {
    let mut req = request(&["laevatain", "mifu", "yvonne", "xaihi"], HOT_WORK);
    req.teams[0].controller = ControllerDomain::Pinned {
        operator_id: "yvonne".into(),
    };
    for t in tiers_of(&solve(&req)) {
        assert!(t.feasible && t.program.len() > 1);
        assert!(t.charge_by_slot[2].ult_casts > 0);
    }
}

#[test]
fn mixed_damage_scatter_matches_all_accessories() {
    let mut req = request(&["akekuri"], [133, 60, 189, 96]);
    {
        let s0 = &mut q_slots_mut(&mut req)[0];
        s0.weapon_id = "wpn_sword_0012".into();
        s0.locked_suit_id = Some("scatter".into());
        s0.equip_locked[3] = false;
    }
    req.teams[0].gear_scope = GearScope::KeepWeapons;
    req.teams[0].scenario = ScenarioMode::Timed;
    req.teams[0].program = ProgramDomainInput::Fixed {
        program: vec![ProgramInstruction {
            hold_kind: Some(HoldKind::CustomDuration),
            hold_ms: Some(12_000),
            ..step(0, Hold)
        }],
    };
    let best = pinned(&req);
    assert!(!CATALOG.equips_by_part[2].is_empty());
    let mut maximum = 0.0_f64;
    for &idx in &CATALOG.equips_by_part[2] {
        q_slots_mut(&mut req)[0].equip_ids[3].clone_from(&CATALOG.raw.t4_equips[idx].id);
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
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    assert_eq!(q_slots(&req)[0].weapon_id, "wpn_lance_0009");
    let mut gilded_req = req.clone();
    q_slots_mut(&mut gilded_req)[0].weapon_id = GILDED_BLESSING.into();
    q_slots_mut(&mut gilded_req)[0].weapon_locked = true;
    let open = solve(&req);
    let gilded = solve(&gilded_req);
    for (t, gt) in tiers_of(&open).iter().zip(tiers_of(&gilded)) {
        assert!(t.feasible && t.program.len() > 1);
        assert_ne!(t.squad_loadout[0].weapon_id, "wpn_lance_0009");
        assert!(t.charge_by_slot[0].ult_casts > 0);
        assert!(
            t.elapsed_dps + 1e-4 >= gt.elapsed_dps,
            "{:?}: open {} ({:.1}) regressed below locked {} ({:.1})",
            t.tier,
            t.squad_loadout[0].weapon_id,
            t.elapsed_dps,
            GILDED_BLESSING,
            gt.elapsed_dps
        );
    }
}

#[test]
fn weapon_dependent_stance_and_capabilities_match_replay() {
    let mut req = request(&["endministrator", "kay"], HOT_WORK);
    q_slots_mut(&mut req)[0].weapon_locked = true;
    req.teams[0].scenario = ScenarioMode::HotBurst;
    req.teams[0].gear_scope = GearScope::WeaponsAndEquips;
    req.teams[0].program = ProgramDomainInput::Fixed {
        program: vec![step(1, Battle), step(1, Ultimate)],
    };
    let manual = pinned(&req);
    assert_eq!(manual.squad_loadout[1].weapon_id, JET);
    q_slots_mut(&mut req)[1]
        .weapon_id
        .clone_from(&manual.squad_loadout[1].weapon_id);
    let direct = replay(&req, &manual.main_control_operator_id, &manual.program);
    assert_eq!(
        manual.slot_capabilities[1].build_region_badge,
        direct.slot_capabilities[1].build_region_badge
    );
    assert_eq!(manual.panels[1].stance_badge, direct.panels[1].stance_badge);
}

#[test]
fn sustained_burst_ultimates_stay_out_of_charge_loop() {
    for (preset, team, auto_consumables) in [
        (
            "cryst_yvonne_freeze",
            ["yvonne", "tangtang", "xaihi", "arcane"],
            false,
        ),
        (
            "cryst_yvonne_freeze",
            ["yvonne", "tangtang", "xaihi", "arcane"],
            true,
        ),
        (
            "pulse_zhuang_fangyi_conduct",
            ["zhuang_fangyi", "perlica", "arcane", "liino"],
            true,
        ),
    ] {
        let mut req = preset_request(team, ScenarioMode::Sustained);
        req.teams[0].auto_consumables = auto_consumables;
        for tier in tiers_of(&solve(&req)) {
            assert!(tier.feasible, "{preset} {:?}: {:?}", tier.tier, tier.issues);
            assert!(
                tier.program
                    .iter()
                    .any(|p| p.section == SectionKind::BurstPayoff && p.is_base_ult()),
                "{preset} {:?} has no payoff Ultimate",
                tier.tier
            );
            assert!(
                tier.program
                    .iter()
                    .all(|p| p.section != SectionKind::ChargeLoop || !p.is_base_ult()),
                "{preset} {:?} with auto_consumables={auto_consumables}: {:?}",
                tier.tier,
                tier.program
            );
        }
    }
}

#[test]
fn short_timed_window_can_skip_opening_setup() {
    let mut req = request(&["yvonne", "liino"], TRAINING);
    req.teams[0].scenario = ScenarioMode::Timed;
    req.teams[0].timed_seconds = 3.0;
    req.teams[0].controller = ControllerDomain::Pinned {
        operator_id: "yvonne".into(),
    };
    let with_song = replay(&req, "yvonne", &[step(1, Battle), step(0, Battle)]);
    for t in tiers_of(&solve(&req)) {
        assert!(t.feasible && t.total_damage >= with_song.total_damage);
    }
    req.teams[0].target.res.pulse = 90.0;
    let forced = replay(&req, "yvonne", &[step(1, Battle), step(0, Battle)]);
    let direct = replay(&req, "yvonne", &[step(0, Battle), step(0, Battle)]);
    assert!(forced.feasible && direct.feasible);
    for t in tiers_of(&solve(&req)) {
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
    for key in ["mifu_battle_chain", "mifu_combo_chain", "mifu_ult_chain"] {
        req.teams[0].derived_policies.push(DerivedPolicyEntry {
            key: key.into(),
            mode: DerivedMovePolicyMode::OncePerRound,
        });
    }
    for t in tiers_of(&solve(&req)) {
        let played = replay(&req, &t.main_control_operator_id, &t.program);
        assert!(t.feasible && played.feasible);
        assert_eq!(t.total_damage, played.total_damage);
        let mut policy_rounds = std::collections::HashSet::new();
        let mut rounds = std::collections::HashSet::new();
        let mut chain_source = InstructionActionKind::Battle;
        for c in &played.cues {
            if c.slot != 0 {
                continue;
            }
            if c.form_id == "mifu_s2" {
                assert!(
                    policy_rounds.insert((chain_source, c.loop_round)),
                    "{:?} {:?} round {}",
                    t.tier,
                    chain_source,
                    c.loop_round
                );
                rounds.insert(c.loop_round);
            } else if matches!(
                c.action,
                InstructionActionKind::Battle
                    | InstructionActionKind::Combo
                    | InstructionActionKind::Ultimate
            ) && c.form_id != "mifu_s3"
            {
                chain_source = c.action;
            }
        }
        assert!(rounds.len() >= 2, "{:?} rounds={rounds:?}", t.tier);
    }
}

#[test]
fn charge_reserve_is_a_tier_target_for_locked_and_optimized_gear() {
    let mut req = request(&["mifu"], TRAINING);
    for scope in [GearScope::LockedOnly, GearScope::KeepWeapons] {
        req.teams[0].gear_scope = scope;
        let result = solve(&req);
        let easy = &tiers_of(&result)[0];
        let mut base_squad = q_slots(&req).to_vec();
        base_squad[0]
            .weapon_id
            .clone_from(&easy.squad_loadout[0].weapon_id);
        let base_margin = easy.charge_by_slot[0].margin_pct_points;
        assert!(easy.feasible && easy.charge_by_slot[0].ult_casts > 0);
        let band_cases = [
            (
                (2.0 - base_margin).max(0.0),
                0.0..4.0,
                [
                    (TierKey::Easy, ChargeStatusCode::Tight),
                    (TierKey::Standard, ChargeStatusCode::Tight),
                    (TierKey::Limit, ChargeStatusCode::Surplus),
                ],
            ),
            (
                (6.5 - base_margin).max(0.0),
                4.0..9.0,
                [
                    (TierKey::Easy, ChargeStatusCode::Tight),
                    (TierKey::Standard, ChargeStatusCode::Surplus),
                    (TierKey::Limit, ChargeStatusCode::Surplus),
                ],
            ),
            (
                (11.0 - base_margin).max(0.0),
                9.0..40.0,
                [
                    (TierKey::Easy, ChargeStatusCode::Surplus),
                    (TierKey::Standard, ChargeStatusCode::Surplus),
                    (TierKey::Limit, ChargeStatusCode::Surplus),
                ],
            ),
        ];
        let team = &req.teams[0];
        for (delta_pp, range, expectations) in band_cases {
            let mut squad = base_squad.clone();
            squad[0].extra_ult_charge += delta_pp;
            for (tier, expected) in expectations {
                let report = combat::replay(&CombatReplayRequest {
                    tier: Some(tier),
                    squad: squad.clone(),
                    target: team.target.clone(),
                    scenario: team.scenario,
                    timed_seconds: team.timed_seconds,
                    main_control_operator_id: easy.main_control_operator_id.clone(),
                    pinned_combo_priority: None,
                    program: easy.program.clone(),
                    benchmark_program: None,
                })
                .report
                .unwrap();
                let charge = &report.charge_by_slot[0];
                assert!(report.feasible && charge.ult_casts > 0);
                assert!(
                    range.contains(&charge.margin_pct_points),
                    "{scope:?} {tier:?} margin={:.2} not in {range:?}",
                    charge.margin_pct_points
                );
                assert_eq!(charge.status, expected, "{scope:?} {tier:?}");
            }
        }
    }
}

fn hold(ms: u32) -> ProgramInstruction {
    ProgramInstruction {
        hold_kind: Some(HoldKind::CustomDuration),
        hold_ms: Some(ms),
        ..step(0, Hold)
    }
}

fn hot(ops: &[&str]) -> SolveQuery {
    let mut req = request(ops, HOT_WORK);
    req.teams[0].scenario = ScenarioMode::HotBurst;
    req.teams[0].timed_seconds = 30.0;
    req
}

fn hit<'a>(report: &'a TierSolutionReport, key: &str) -> &'a HitTickReport {
    report
        .multi_lane
        .hits
        .iter()
        .find(|h| h.hit_key == key)
        .unwrap_or_else(|| panic!("missing {key}: {:?}", report.issues))
}

fn span<'a>(report: &'a TierSolutionReport, key: &str) -> &'a BuffCoverageSpan {
    report
        .multi_lane
        .buff_spans
        .iter()
        .find(|s| s.buff_key == key)
        .unwrap_or_else(|| panic!("missing {key}: {:?}", report.issues))
}

#[test]
fn gear_and_personal_buffs_are_visible_without_coverage_warnings() {
    let mut req = hot(&["akekuri", "yvonne"]);
    q_slots_mut(&mut req)[0].weapon_id = "wpn_sword_0026".into();
    q_slots_mut(&mut req)[0].equip_ids = equips([44, 59, 51, 51]);
    let r = replay(
        &req,
        "yvonne",
        &[step(0, Ultimate), hold(14_200), step(1, Ultimate)],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let finisher = hit(&r, "yvonne_ult_finisher");
    for key in [
        "wpn_farsight_team_dmg",
        "suit_frontiers_team_dmg",
        "yvonne_shooter_rate",
    ] {
        let buff = span(&r, key);
        assert_eq!(buff.damage_window_end, None, "{key}");
        assert!(
            r.multi_lane
                .hits
                .iter()
                .any(|h| h.active_coverages.contains(&buff.buff_key)),
            "{key}"
        );
        assert!(!finisher.missed_coverages.contains(&buff.buff_key));
    }
    for key in ["wpn_farsight_team_dmg", "suit_frontiers_team_dmg"] {
        let buff = span(&r, key);
        assert!(
            r.cues[2].press_combat_ms < buff.end_combat_ms
                && buff.end_combat_ms <= finisher.combat_ms,
            "{key} press={} end={} finisher={}",
            r.cues[2].press_combat_ms,
            buff.end_combat_ms,
            finisher.combat_ms
        );
    }
    assert!(
        !r.issues
            .iter()
            .any(|i| i.code == AuditIssueCode::BuffCoverageDropped)
    );
}

#[test]
fn short_pre_press_vulnerability_can_cover_volleys_without_reaching_the_finisher() {
    let r = replay(
        &hot(&["arcane", "yvonne"]),
        "yvonne",
        &[
            step(0, Battle),
            step(0, InstructionActionKind::Combo),
            hold(1_000),
            step(1, Ultimate),
        ],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let buff = span(&r, "arcane_prison_cryst_vuln");
    let press = r.cues[3].press_combat_ms;
    let finisher = hit(&r, "yvonne_ult_finisher");
    assert_eq!(buff.damage_window_end, Some(DamageWindowEnd::Expiry));
    assert!(buff.start_combat_ms <= press && press < buff.end_combat_ms);
    assert!(finisher.is_anchor_hit && finisher.program_index == Some(3));
    assert!(buff.end_combat_ms - buff.start_combat_ms <= finisher.combat_ms - press);
    assert!(r.multi_lane.hits.iter().any(|h| h.slot == 1
        && h.combat_ms > press
        && h.active_coverages.contains(&buff.buff_key)));
    assert!(!finisher.missed_coverages.contains(&buff.buff_key));
    assert!(
        !r.issues
            .iter()
            .any(|i| i.code == AuditIssueCode::BuffCoverageDropped)
    );
}

fn prison_slashes(wait_ms: u32, section: SectionKind, round: u8) -> TierSolutionReport {
    let req = hot(&["arcane", "last_rite"]);
    replay(
        &req,
        "last_rite",
        &[
            step(0, Battle),
            step(0, InstructionActionKind::Combo),
            hold(wait_ms),
            ProgramInstruction {
                section,
                loop_round: round,
                ..step(1, Ultimate)
            },
        ],
    )
}

#[test]
fn multi_hit_tail_checks_short_vulnerability_across_sections() {
    let key = "arcane_prison_cryst_vuln";
    for section in [SectionKind::ChargeLoop, SectionKind::BurstPayoff] {
        let r = prison_slashes(3_000, section, 0);
        assert_eq!(r.cues[1].combo_source_slot, Some(0));
        let window = span(&r, key);
        let cue = &r.cues[3];
        let second = hit(&r, "last_rite_ult_slash_2");
        let last = hit(&r, "last_rite_ult_slash_3");
        assert!(window.start_combat_ms < cue.press_combat_ms);
        assert!(second.active_coverages.iter().any(|k| k == key));
        assert!(
            last.combat_ms >= window.end_combat_ms,
            "{window:?} {last:?}"
        );
        assert!(last.missed_coverages.iter().any(|k| k == key));
        assert_eq!(cue.slack_ms, Some(0));
        assert_eq!(r.tightest_slack_ms, Some(0));
        assert!(
            matches!(&cue.coverage_warning, Some(CoverageWarning::DroppedBuffs { entries })
            if entries.iter().any(|d| d.hit_key == last.hit_key && d.buff_key == key && !d.expired_before_press))
        );
    }
    let r = prison_slashes(2_000, SectionKind::BurstPayoff, 0);
    let tail = hit(&r, "last_rite_ult_slash_3");
    let rem = span(&r, key).end_combat_ms - tail.combat_ms;
    assert_eq!(r.cues[3].slack_ms, Some(rem as u32));
}

#[test]
fn team_attack_buff_crossing_into_burst_is_checked_on_the_last_hit() {
    let r = replay(
        &hot(&["liino", "last_rite"]),
        "last_rite",
        &[
            step(0, Ultimate),
            hold(14_000),
            ProgramInstruction {
                section: SectionKind::BurstPayoff,
                ..step(1, Ultimate)
            },
        ],
    );
    let buff = span(&r, "liino_team_atk");
    assert_eq!(buff.category, BuffCategory::Buff);
    assert!(r.cues[2].press_combat_ms < buff.end_combat_ms);
    let last = hit(&r, "last_rite_ult_slash_3");
    assert!(last.combat_ms >= buff.end_combat_ms);
    assert!(last.missed_coverages.contains(&buff.buff_key));
}

#[test]
fn canceled_stance_is_not_an_expired_payoff_window() {
    let r = replay(
        &hot(&["liino", "last_rite"]),
        "last_rite",
        &[
            step(0, Battle),
            hold(3_000),
            ProgramInstruction {
                form_id: Some("liino_cancel".into()),
                ..step(0, Battle)
            },
            step(1, Ultimate),
        ],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let buff = span(&r, "liino_team_atk");
    assert_eq!(buff.damage_window_end, Some(DamageWindowEnd::Removal));
    assert!(buff.end_combat_ms <= r.cues[3].press_combat_ms);
    assert!(
        !hit(&r, "last_rite_ult_slash_3")
            .missed_coverages
            .contains(&buff.buff_key)
    );
}

#[test]
fn charge_payoff_checks_expired_buildup_only_in_its_own_round() {
    for round in [0, 1] {
        let r = prison_slashes(7_000, SectionKind::ChargeLoop, round);
        assert!(span(&r, "arcane_prison_cryst_vuln").end_combat_ms <= r.cues[3].press_combat_ms);
        let missed = &hit(&r, "last_rite_ult_slash_1").missed_coverages;
        assert_eq!(
            missed.iter().any(|k| k == "arcane_prison_cryst_vuln"),
            round == 0
        );
    }
}

#[test]
fn corrosion_shred_expires_between_ultimate_slashes() {
    let req = hot(&["arcane", "last_rite"]);
    let r = replay(
        &req,
        "last_rite",
        &[
            step(0, Ultimate),
            hold(20_000),
            hold(4_000),
            step(1, Ultimate),
        ],
    );
    let shred = span(&r, "status_corrupt");
    assert_eq!(shred.category, BuffCategory::Shred);
    assert_eq!(shred.end_combat_ms - shred.start_combat_ms, 25_000);
    assert!(
        hit(&r, "last_rite_ult_slash_2")
            .active_coverages
            .contains(&shred.buff_key)
    );
    let last = hit(&r, "last_rite_ult_slash_3");
    assert!(last.missed_coverages.contains(&shred.buff_key));
    assert!(
        !last
            .missed_coverages
            .iter()
            .any(|k| k == "arcane_wisd_ult_amp")
    );
    assert_eq!(r.cues[3].slack_ms, Some(0));
}

#[test]
fn physical_anchor_ignores_expired_spell_vulnerability() {
    let req = hot(&["purrchena", "chen_qianyu"]);
    let r = replay(
        &req,
        "chen_qianyu",
        &[step(0, Ultimate), hold(20_000), step(1, Ultimate)],
    );
    let spell = span(&r, "purrchena_special");
    assert_eq!(spell.elem_filter, combat::api::ElemFilter::AllSpell);
    assert!(spell.end_combat_ms < r.cues[2].press_combat_ms);
    let last = hit(&r, "chen_qianyu_ult_final");
    assert!(last.is_anchor_hit && last.element == Elem::Physical);
    assert!(!last.missed_coverages.contains(&spell.buff_key));
    assert_eq!(r.cues[2].slack_ms, None);
    assert_eq!(r.tightest_slack_ms, None);
}

#[test]
fn derived_ultimate_replays_and_blocks_without_opener() {
    let req = hot(&["arcane"]);
    let canonical = ProgramInstruction {
        form_id: Some("ult_p2".into()),
        ..step(0, Ultimate)
    };
    let expected = replay(&req, "arcane", &[step(0, Ultimate), canonical.clone()]);
    assert!(expected.cues[1].blocked_reason.is_none());
    assert_eq!(expected.cues[1].action_key, "arcane_ult_p2");
    let blocked = replay(&req, "arcane", std::slice::from_ref(&canonical));
    assert!(blocked.cues[0].blocked_reason.is_some());
    assert_eq!(blocked.cues[0].form_id, "ult_p2");
    assert_eq!(blocked.cues[0].icon_kind, "ult_sub");
}

#[test]
fn ultimate_consuming_its_own_amp_is_covered_on_the_closing_tick() {
    let r = replay(
        &hot(&["arcane"]),
        "arcane",
        &[
            step(0, Ultimate),
            ProgramInstruction {
                form_id: Some("ult_p2".into()),
                ..step(0, Ultimate)
            },
        ],
    );
    let amp = span(&r, "arcane_wisd_ult_amp");
    let slash = hit(&r, "arcane_ult_p2");
    assert_eq!(slash.combat_ms, amp.end_combat_ms);
    assert!(slash.is_anchor_hit && slash.active_coverages.contains(&amp.buff_key));
    assert!(slash.missed_coverages.is_empty());
    assert!(r.cues[1].coverage_warning.is_none());
}

#[test]
fn plunge_attributes_delayed_tornadoes_and_measures_passive_battle_mastery() {
    let req = hot(&["last_rite", "tangtang"]);
    let r = replay(
        &req,
        "last_rite",
        &[step(1, Ultimate), step(0, InstructionActionKind::Plunge)],
    );
    let wave = hit(&r, "tangtang_ult_plunge_wave");
    assert!(wave.is_anchor_hit && wave.program_index == Some(1));
    let tornadoes: Vec<_> = r
        .multi_lane
        .hits
        .iter()
        .filter(|h| h.hit_key == "tangtang_plunge_tornado")
        .collect();
    assert_eq!(tornadoes.len(), 12);
    assert!(
        tornadoes
            .iter()
            .all(|h| h.slot == 1 && h.program_index == Some(1))
    );
    let plunge = &r.cues[1];
    assert_eq!(
        plunge.follow_up_operator_id.as_deref(),
        Some(q_slots(&req)[1].operator_id.as_str())
    );
    assert_eq!(plunge.direct_damage, hit(&r, "plunge").damage);
    let follow = wave.damage + tornadoes.iter().map(|h| h.damage).sum::<f64>();
    assert!((plunge.follow_up_damage - follow).abs() < 1e-6);
    let owner = &r.by_operator[1];
    assert!((owner.direct_damage - follow - r.cues[0].direct_damage).abs() < 1e-6);
    let battle = &r.mastery_by_slot[1].skills[1];
    assert_eq!(battle.casts, 0);
    assert!(battle.team_dps_gain_pct > 0.0 && battle.rank > 0);
    assert_eq!(
        r.mastery_by_slot[0].skills[0].casts,
        r.by_operator[0].attack_chains + 1
    );
}

#[test]
fn field_expiry_keeps_its_opening_instruction_and_anchor() {
    let req = hot(&["last_rite", "tangtang"]);
    let r = replay(&req, "last_rite", &[step(1, Ultimate), step(0, Battle)]);
    let wave = hit(&r, "tangtang_ult_wave");
    assert!(wave.is_anchor_hit && wave.program_index == Some(0));
    assert!(r.cues[0].direct_damage >= wave.damage);
    assert_eq!(r.cues[0].follow_up_damage, 0.0);
}

#[test]
fn partial_attack_chain_has_mastery_gain_and_blocked_plunge_is_not_a_cast() {
    let req = request(&["last_rite", "tangtang"], TRAINING);
    let r = replay(
        &req,
        "last_rite",
        &[hold(900), step(1, InstructionActionKind::Plunge)],
    );
    assert!(r.cues[1].blocked_reason.is_some() && !r.cues[1].is_off_field);
    assert_eq!(r.mastery_by_slot[1].skills[0].casts, 0);
    let partial = replay(&req, "last_rite", &[hold(900)]);
    assert_eq!(partial.by_operator[0].attack_chains, 0);
    assert!(partial.by_operator[0].direct_damage > 0.0);
    let attack = &partial.mastery_by_slot[0].skills[0];
    assert!(
        attack.team_dps_gain_pct > 0.0 && attack.rank > 0,
        "{attack:?}"
    );
}

fn check_windows(r: &TierSolutionReport) {
    assert_eq!(r.sections.first().unwrap().start_elapsed_ms, 0);
    assert_eq!(r.sections.last().unwrap().end_elapsed_ms, r.elapsed_ms);
    assert_eq!(
        r.sections.iter().map(|s| s.total_damage).sum::<f64>(),
        r.total_damage
    );
    let hits = &r.multi_lane.hits;
    assert_eq!(hits.iter().map(|h| h.damage).sum::<f64>(), r.total_damage);
    let mut expanded_damage = 0.0;
    let half_unit = (r.total_damage.next_up() - r.total_damage) / 2.0;
    let mut previous_end = 0;
    for s in &r.sections {
        assert_eq!(s.start_elapsed_ms, previous_end);
        assert_eq!(s.rounds.len(), s.repeat_count as usize);
        assert_eq!(
            s.rounds.iter().map(|round| round.total_damage).sum::<f64>(),
            s.total_damage
        );
        for (i, round) in s.rounds.iter().enumerate() {
            assert_eq!(round.round_index, i);
            assert_eq!(round.program_indices, s.round_program_indices[i]);
            assert_eq!(round.start_elapsed_ms, previous_end);
            previous_end = round.end_elapsed_ms;
            expanded_damage += round.total_damage;
            if round.start_elapsed_ms < round.end_elapsed_ms {
                let expected: f64 = hits
                    .iter()
                    .filter(|h| {
                        h.elapsed_ms < round.end_elapsed_ms || round.end_elapsed_ms == r.elapsed_ms
                    })
                    .map(|h| h.damage)
                    .sum();
                assert!((expanded_damage - expected).abs() <= half_unit);
            } else {
                assert_eq!(round.total_damage, 0.0);
            }
        }
        assert_eq!(s.end_elapsed_ms, previous_end);
    }
    assert_eq!(expanded_damage, r.total_damage);
}

#[test]
fn rounds_conserve_hits_across_delayed_presses_and_field_expiry() {
    let req = hot(&["last_rite", "tangtang"]);
    let delayed = ProgramInstruction {
        cue: CueConditionKind::AfterFinalStrike,
        ..step(1, Ultimate)
    };
    let r = replay(
        &req,
        "last_rite",
        &[
            delayed.clone(),
            hold(1500),
            ProgramInstruction {
                loop_round: 1,
                ..hold(4_000)
            },
            ProgramInstruction {
                section: SectionKind::BurstPayoff,
                ..step(0, Ultimate)
            },
        ],
    );
    check_windows(&r);
    assert_eq!(r.sections[0].kind, SectionKind::Opener);
    assert!(r.sections[0].total_damage > 0.0 && r.sections[0].rounds[0].program_indices.is_empty());
    let charge = &r.sections[1];
    assert_eq!(charge.rounds.len(), 2);
    let wave = hit(&r, "tangtang_ult_wave");
    assert_eq!(wave.program_index, Some(0));
    assert!(wave.elapsed_ms >= charge.rounds[1].start_elapsed_ms);
    assert!(charge.rounds[1].total_damage >= wave.damage);
    let r = replay(
        &req,
        "last_rite",
        &[ProgramInstruction {
            section: SectionKind::BurstPayoff,
            ..delayed
        }],
    );
    check_windows(&r);
    assert!(r.burst_damage > 0.0 && r.burst_damage < r.total_damage);
}

#[test]
fn empty_and_all_blocked_programs_keep_opening_damage_out_of_burst() {
    let req = hot(&["last_rite"]);
    let blocked = ProgramInstruction {
        section: SectionKind::BurstPayoff,
        ..step(0, InstructionActionKind::Plunge)
    };
    for program in [vec![], vec![blocked]] {
        let r = replay(&req, "last_rite", &program);
        assert!(r.cues.iter().all(|c| c.blocked_reason.is_some()));
        check_windows(&r);
        assert!(r.total_damage > 0.0);
        assert_eq!(r.sections[0].kind, SectionKind::Opener);
        assert_eq!(r.burst_damage, 0.0);
    }
}

#[test]
fn custom_hold_clamps_to_one_hundred_ms_through_twenty_seconds() {
    let req = request(&["last_rite"], TRAINING);
    for (input, expected) in [(50, 100), (20_000, 20_000), (21_000, 20_000)] {
        let r = replay(&req, "last_rite", &[hold(input)]);
        assert_eq!(r.cues[0].release_combat_ms, expected);
        assert_eq!(r.elapsed_ms, expected);
        check_windows(&r);
    }
}

#[test]
fn no_scalable_energy_is_unreachable_only_for_a_required_cast() {
    let req = request(&["last_rite"], TRAINING);
    let r = replay(&req, "last_rite", &[step(0, Ultimate)]);
    let c = &r.charge_by_slot[0];
    assert!(!r.feasible && c.ult_cost > 0.0);
    assert_eq!(
        c.base_from_battle + c.base_from_combo + c.base_from_sp_convert,
        0.0
    );
    assert_eq!(c.status, ChargeStatusCode::Unreachable);
    assert!(
        r.issues
            .iter()
            .any(|i| i.code == AuditIssueCode::ChargeUnreachable && i.value_b.is_none())
    );
    let r = replay(&req, "last_rite", &[hold(1_000)]);
    assert!(r.feasible);
    assert_eq!(r.charge_by_slot[0].status, ChargeStatusCode::NoTarget);
}

#[test]
fn combo_uses_the_controller_that_triggered_it_during_takeover() {
    let req = hot(&["last_rite", "laevatain", "perlica"]);
    let r = replay(
        &req,
        "last_rite",
        &[step(1, Ultimate), step(2, InstructionActionKind::Combo)],
    );
    assert!(r.feasible, "{:?}", r.issues);
    assert_eq!(r.main_control_slot, 0);
    assert_eq!(r.cues[1].combo_source_slot, Some(1));
}

#[test]
fn hybrid_laevatain_rossi_dream_preserves_feasibility_on_replay() {
    let ops = ["laevatain", "rossi", "wulfgard", "gilberta"];
    let mut req = request(&[], TRAINING);
    req.teams[0].members = MemberDomain::Fixed {
        slots: ops.iter().map(|slug| mk_op(slug)).collect(),
    };
    req.teams[0].gear_scope = GearScope::KeepWeapons;
    let base_slots = q_slots(&req).to_vec();
    let team = &req.teams[0];
    for t in tiers_of(&solve(&req)) {
        assert!(t.feasible, "{:?}", t.issues);
        let mut squad = base_slots.clone();
        for gear in &t.squad_loadout {
            let slot = &mut squad[gear.slot as usize];
            slot.weapon_id.clone_from(&gear.weapon_id);
            slot.equip_ids.clone_from(&gear.equip_ids);
        }
        let result = combat::replay(&CombatReplayRequest {
            tier: Some(t.tier),
            squad,
            target: team.target.clone(),
            scenario: team.scenario,
            timed_seconds: team.timed_seconds,
            main_control_operator_id: t.main_control_operator_id.clone(),
            pinned_combo_priority: None,
            program: t.program.clone(),
            benchmark_program: None,
        })
        .report
        .unwrap();
        assert!(result.feasible, "{:?}", result.issues);
        assert_eq!(result.tier, t.tier);
        assert_eq!(result.total_damage, t.total_damage);
    }
}

#[test]
fn comparison_has_no_percentage_for_new_damage() {
    let req = request(&["last_rite", "tangtang"], TRAINING);
    let team = &req.teams[0];
    let result = combat::replay(&CombatReplayRequest {
        squad: q_slots(&req).to_vec(),
        target: team.target.clone(),
        scenario: team.scenario,
        timed_seconds: team.timed_seconds,
        main_control_operator_id: "last_rite".into(),
        pinned_combo_priority: None,
        program: vec![step(1, Battle)],
        benchmark_program: Some(vec![]),
        tier: None,
    });
    let comparison = result.comparison.unwrap();
    let new = &comparison.by_operator[1];
    assert!(new.manual_damage > 0.0 && new.benchmark_damage == 0.0);
    assert_eq!(new.delta_pct, None);
    assert_eq!(comparison.elapsed_dps_delta_pct, None);
}

#[test]
fn long_solo_templates_keep_exact_rounds_on_replay() {
    for (op, expected_rounds) in [("rossi", Some(4u8)), ("mifu", None)] {
        let req = request(&[op], TRAINING);
        let resp = solve(&req);
        let t = &tiers_of(&resp)[0];
        assert!(t.feasible);
        assert!(
            t.charge_repeat_count >= 2,
            "{op}: {}",
            t.charge_repeat_count
        );
        if let Some(count) = expected_rounds {
            assert_eq!(t.charge_repeat_count, count, "{op}");
        }
        let expected = t.charge_repeat_count;
        let expected_var = t.has_tail_variation;
        for report in [t, &replay(&req, op, &t.program)] {
            assert_eq!(report.charge_repeat_count, expected, "{op}");
            assert_eq!(report.has_tail_variation, expected_var, "{op}");
            if expected_rounds.is_some() {
                assert!(!report.has_tail_variation, "{op}");
            }
            let rounds = &report.sections[0].round_program_indices;
            assert_eq!(rounds.len(), expected as usize, "{op}");
            for (i, round) in rounds.iter().enumerate() {
                assert!(
                    round
                        .iter()
                        .all(|&idx| report.cues[idx].loop_round as usize == i + 1),
                    "{op} round {i}"
                );
            }
        }
    }
    // Also verify an explicit 12-round solo template keeps all 12 exact rounds on replay.
    let mifu_req = request(&["mifu"], TRAINING);
    let mut long_prog = Vec::with_capacity(13);
    for round in 1..=12u8 {
        long_prog.push(ProgramInstruction {
            section: SectionKind::ChargeLoop,
            loop_round: round,
            ..step(0, Battle)
        });
    }
    long_prog.push(ProgramInstruction {
        section: SectionKind::BurstPayoff,
        loop_round: 0,
        ..step(0, Ultimate)
    });
    let rep = replay(&mifu_req, "mifu", &long_prog);
    assert_eq!(rep.charge_repeat_count, 12);
    assert!(!rep.has_tail_variation);
    let rounds = &rep.sections[0].round_program_indices;
    assert_eq!(rounds.len(), 12);
    for (i, round) in rounds.iter().enumerate() {
        assert!(
            round
                .iter()
                .all(|&idx| rep.cues[idx].loop_round as usize == i + 1)
        );
    }
}

#[test]
fn charge_loop_checks_non_ultimate_anchors_but_skips_builder_hits() {
    let req = hot(&["last_rite", "tangtang", "arcane"]);
    let r = replay(
        &req,
        "last_rite",
        &[
            step(2, Ultimate),
            hold(1000),
            step(2, Battle),
            step(1, Ultimate),
            step(0, InstructionActionKind::Plunge),
        ],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let wave = hit(&r, "tangtang_ult_plunge_wave");
    assert_eq!(wave.program_index, Some(4));
    assert!(wave.active_coverages.iter().any(|k| k == "status_corrupt"));
    assert!(r.cues[4].slack_ms.is_some_and(|ms| ms > 0));
    assert!(
        hit(&r, "battle")
            .active_coverages
            .iter()
            .any(|k| k == "status_corrupt")
    );
    assert_eq!(r.cues[2].slack_ms, None);
}

#[test]
fn charge_anchor_reports_incidental_drops_but_reserves_warnings_for_pools() {
    let r = replay(
        &hot(&["arcane", "typhoeus", "liino"]),
        "typhoeus",
        &[
            step(0, Battle),
            step(0, InstructionActionKind::Combo),
            hold(3_200),
            step(1, Battle),
            hold(3_000),
            step(2, Ultimate),
            hold(1_000),
            step(1, Ultimate),
        ],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let builder = &r.cues[3];
    let vuln = span(&r, "arcane_prison_nat_vuln");
    assert!(
        builder.press_combat_ms < vuln.end_combat_ms,
        "{} {vuln:?}",
        builder.press_combat_ms
    );
    assert!(
        hit(&r, "typhoeus_battle_fifth")
            .missed_coverages
            .contains(&vuln.buff_key)
    );
    assert_eq!(builder.slack_ms, Some(0));
    assert!(builder.coverage_warning.is_none());
    assert!(r.issues.iter().any(|i| i.program_index == Some(3)
        && i.code == AuditIssueCode::CoverageSlackInfo
        && i.severity == AuditSeverity::Info));
    assert!(r.tightest_slack_ms.is_some_and(|ms| ms > 0));

    let r = replay(
        &hot(&["si", "typhoeus"]),
        "typhoeus",
        &[step(0, Battle), hold(19_000), step(1, Battle)],
    );
    assert!(r.feasible, "{:?}", r.issues);
    assert!(
        matches!(&r.cues[2].coverage_warning, Some(CoverageWarning::DroppedBuffs { entries })
        if entries.iter().any(|e| e.buff_key == "si_ink_pool" && !e.expired_before_press))
    );
    assert!(r.issues.iter().any(|i| i.program_index == Some(2)
        && i.code == AuditIssueCode::BuffCoverageDropped
        && i.severity == AuditSeverity::Warn));
}

#[test]
fn corrosion_refresh_and_consumption_close_the_correct_spans() {
    let req = hot(&["arcane", "ardelia"]);
    let r = replay(
        &req,
        "arcane",
        &[
            step(0, Ultimate),
            step(1, InstructionActionKind::Combo),
            hold(1_000),
            step(1, Battle),
        ],
    );
    assert!(r.feasible, "{:?}", r.issues);
    let spans: Vec<_> = r
        .multi_lane
        .buff_spans
        .iter()
        .filter(|s| s.buff_key == "status_corrupt")
        .collect();
    assert_eq!(spans.len(), 2);
    assert_eq!(spans[0].owner_slot, Some(0));
    assert_eq!(spans[1].owner_slot, Some(1));
    assert_eq!(spans[0].end_combat_ms, spans[1].start_combat_ms);
    assert_eq!(spans[0].end_elapsed_ms, spans[1].start_elapsed_ms);
    let consume = hit(&r, "battle");
    assert_eq!(spans[1].end_combat_ms, consume.combat_ms);
    assert_eq!(spans[1].end_elapsed_ms, consume.elapsed_ms);
    assert!(!consume.active_coverages.contains(&spans[1].buff_key));
}

#[test]
fn limit_compares_independent_controllers_with_cancel_available() {
    let team = ["tangtang", "si", "liino", "arcane"];
    let mut req = request(&team, TRAINING);
    let auto = solve(&req);
    let auto_tiers = tiers_of(&auto);
    for op in team {
        req.teams[0].controller = ControllerDomain::Pinned {
            operator_id: op.into(),
        };
        let fixed = solve(&req);
        let fixed_lim = &tiers_of(&fixed)[2];
        assert!(fixed_lim.feasible);
        assert!(
            auto_tiers[2].elapsed_dps >= fixed_lim.elapsed_dps,
            "{op}: auto {}, pinned {}",
            auto_tiers[2].elapsed_dps,
            fixed_lim.elapsed_dps
        );
    }
    assert!(auto_tiers[2].elapsed_dps >= auto_tiers[1].elapsed_dps);
}

#[test]
fn hot_burst_casts_core_ultimates_instead_of_truncating() {
    let squad = ["laevatain", "rossi", "wulfgard", "gilberta"]
        .into_iter()
        .map(mk_op)
        .collect();
    let req = fixed_query(
        squad,
        default_target(),
        ScenarioMode::HotBurst,
        20.0,
        GearScope::KeepWeapons,
    );
    let result = solve(&req);
    for t in tiers_of(&result) {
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
        .map(mk_op)
        .collect();
    let req = fixed_query(
        squad,
        default_target(),
        ScenarioMode::HotBurst,
        20.0,
        GearScope::KeepWeapons,
    );
    let result = solve(&req);
    let tiers = tiers_of(&result);
    for t in tiers {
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
            .find(|c| c.slot == 3 && c.is_base_ult())
            .unwrap();
        let perlica_ult = t
            .cues
            .iter()
            .find(|c| c.slot == 1 && c.is_base_ult())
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
        let rossi_ult_hits: Vec<_> = t
            .multi_lane
            .hits
            .iter()
            .filter(|h| h.program_index == Some(rossi_ult.program_index) && !h.is_reaction)
            .collect();
        assert!(
            !rossi_ult_hits.is_empty(),
            "tier {:?} missing Rossi Ultimate hit ticks",
            t.tier
        );
        assert!(
            rossi_ult_hits.iter().all(|h| {
                h.active_coverages
                    .iter()
                    .any(|k| k.starts_with("gilberta_gravity_vuln"))
            }),
            "tier {:?} Rossi Ultimate hits missed gilberta_gravity_vuln coverage: {:?}",
            t.tier,
            rossi_ult_hits
                .iter()
                .map(|h| (h.combat_ms, &h.hit_key, &h.active_coverages))
                .collect::<Vec<_>>()
        );
    }
    assert!(
        tiers[2].total_damage + 1e-3 >= tiers[1].total_damage,
        "Limit ({:.1}) must not lose total_damage to Standard ({:.1})",
        tiers[2].total_damage,
        tiers[1].total_damage
    );
}

#[test]
fn mid_cast_pool_expiry_on_burst_anchor_emits_coverage_drop_warning() {
    let mut req = request(&["si", "last_rite"], TRAINING);
    req.teams[0].scenario = ScenarioMode::HotBurst;
    req.teams[0].timed_seconds = 30.0;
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
        .find(|c| c.slot == 1 && c.is_base_ult())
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

fn assert_clean_dps(t: &TierSolutionReport, floor: f64) {
    assert!(
        t.feasible && t.elapsed_dps >= floor,
        "{:?}: {} DPS, {:?}",
        t.tier,
        t.elapsed_dps,
        t.issues
    );
    assert!(
        t.issues.iter().all(|i| i.severity == AuditSeverity::Info),
        "{:?}: {:?}",
        t.tier,
        t.issues
    );
    assert!(
        t.cues
            .iter()
            .all(|c| c.coverage_warning.is_none() && c.blocked_reason.is_none())
    );
}

#[test]
fn natural_typhoeus_super_keeps_charging_anchors_without_burst_penalties() {
    let result = solve(&preset_request(
        ["typhoeus", "kay", "arcane", "liino"],
        ScenarioMode::Sustained,
    ));
    assert_clean_dps(&tiers_of(&result)[1], 110_000.0);
}

#[test]
fn cryst_si_last_rite_keeps_burst_ultimates_out_of_charge_loop_and_prunes_dead_ink_open() {
    let result = solve(&preset_request(
        ["si", "last_rite", "tangtang", "arcane"],
        ScenarioMode::Sustained,
    ));
    for t in tiers_of(&result) {
        let floor = if t.tier == TierKey::Easy {
            100_000.0
        } else {
            110_000.0
        };
        assert_clean_dps(t, floor);
        assert!(
            !t.cues
                .iter()
                .any(|c| c.section == SectionKind::ChargeLoop && c.is_base_ult()),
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
        let last_payoff = t
            .cues
            .iter()
            .rposition(|c| {
                matches!(c.action, Ultimate | InstructionActionKind::Plunge)
                    || c.form_id == "si_ink_close"
            })
            .unwrap();
        assert!(
            !t.cues[last_payoff + 1..].iter().any(|c| c.action == Battle),
            "{:?} starts charging again after the final payoff",
            t.tier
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
