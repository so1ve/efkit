use std::time::Instant;

use endfield_dijiang_solver::solver::{evaluate_manual, solve};
use endfield_dijiang_solver::types::*;
use endfield_operators::OperatorId;

fn load_real_operators() -> Vec<OperatorRosterInput> {
    OperatorId::ALL
        .iter()
        .filter(|&&op| op != OperatorId::Endministrator)
        .map(|&op| OperatorRosterInput {
            id: op,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        })
        .collect()
}

fn default_full_input(ops: Vec<OperatorRosterInput>) -> SolveInput {
    SolveInput {
        operators: ops,
        levels: FacilityLevels {
            center: 5,
            mfg1: 3,
            mfg2: 3,
            grow: 3,
            guest: 3,
        },
        mfg: [MfgKind::OpExp, MfgKind::WpExp],
        grow: GrowAllocation {
            crystal: 9,
            fungus: 0,
            mineral: 0,
        },
        priority: vec![
            Category::Clue,
            Category::OpExp,
            Category::WpExp,
            Category::Grow,
        ],
        objective: ObjectiveMode::Lexicographic,
        weights: ObjectiveWeights::default(),
        assist: false,
        clue_policy: CluePolicy::default(), // Balanced16, Clue 7 weight = 0
        locks: vec![],
        max_nodes: 2_000_000,
    }
}

#[test]
fn test_full_roster_maxed_and_clue7_avoided() {
    let ops = load_real_operators();
    assert_eq!(
        ops.len(),
        35,
        "Should include all 35 schedulable operators including Kay & Mimino"
    );
    assert!(ops.iter().any(|o| o.id == OperatorId::Kay));
    assert!(ops.iter().any(|o| o.id == OperatorId::Mimino));

    let input = default_full_input(ops);

    let t0 = Instant::now();
    let out = solve(&input);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;

    println!(
        "No-assist solve: {:.2} ms | nodes={} | centers={} | complete={} | verified={}",
        ms, out.nodes_visited, out.centers_evaluated, out.search_complete, out.verified
    );
    println!("Production: {:?}", out.production);
    println!("Clues: {:?}", out.clue_distribution);
    for r in &out.rooms {
        println!(
            "  {:?} h={} A={:?} B={:?} eq={:.2} stable=({},{}) curves={}",
            r.room_key,
            r.hour,
            r.a,
            r.b,
            r.daily_eq_hours,
            r.stable_a,
            r.stable_b,
            r.mood_curves.len()
        );
    }

    assert!(out.ok, "Solve failed: {:?}", out.error);
    assert!(
        out.verified,
        "Verification failed: {:?}",
        out.verification_notes
    );
    let center = out.center.as_ref().unwrap();
    println!(
        "  Center h={} A={:?}(+{:.0}%) B={:?}(+{:.0}%)",
        center.hour,
        center.a,
        center.recovery_a * 100.0,
        center.b,
        center.recovery_b * 100.0
    );
    assert!(
        (center.recovery_a - 0.48).abs() < 1e-6 && (center.recovery_b - 0.48).abs() < 1e-6,
        "With 6 +16% operators including Mimino, center should reach +48% / +48%"
    );
    assert_eq!(
        center.hour, 12,
        "Symmetric +48% / +48% center should use 12h / 12h"
    );
    let cd = out.clue_distribution.as_ref().unwrap();
    assert!(
        !cd.clue7_boosted,
        "Clue 7 should NOT be boosted in Balanced16 mode!"
    );
    assert!(out.production.total_exp_sanity > 90.0);
    for r in &out.rooms {
        assert_eq!(r.mood_curves.len(), r.a.len() + r.b.len());
        for curve in &r.mood_curves {
            assert_eq!(curve.hourly.len(), 25);
        }
    }
}

#[test]
fn test_full_roster_with_friend_assist() {
    let ops = load_real_operators();
    let input = SolveInput {
        assist: true,
        ..default_full_input(ops)
    };

    let t0 = Instant::now();
    let out = solve(&input);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "With-assist solve: {:.2} ms | nodes={} | centers={} | total_sanity={:.2} | clue={:.3}",
        ms,
        out.nodes_visited,
        out.centers_evaluated,
        out.production.total_exp_sanity,
        out.production.clue_daily
    );
    for r in &out.rooms {
        if let Some(ref ap) = r.assist {
            println!(
                "  Assist on {:?}: {} pts shift {} cycle={:?}",
                r.room_key, ap.points, ap.shift, ap.cycle
            );
        }
    }
    assert!(out.ok);
    assert!(out.verified);
}

#[test]
fn test_clue_snipe_zero_loss_frees_center_ops_and_strong_snipe_boosts_target() {
    let ops = load_real_operators();
    let zero_loss_in = SolveInput {
        clue_policy: CluePolicy {
            mode: ClueBalanceMode::Balanced16,
            weights: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
            speed_tolerance: 0.0,
            snipe_clues: vec![1, 2],
            snipe_mode: ClueSnipeMode::ZeroLoss,
        },
        ..default_full_input(ops)
    };
    let zl = solve(&zero_loss_in);
    assert!(zl.ok && zl.verified);
    let zl_guest = zl
        .rooms
        .iter()
        .find(|r| r.room_key == RoomKey::Reception)
        .unwrap();
    let zl_center = zl.center.as_ref().unwrap();
    println!(
        "ZeroLoss snipe [1,2]: center=({}+{}) A={:?} B={:?} | guest A={:?} B={:?} eq={:.2} | sanity={:.2}",
        zl_center.recovery_a,
        zl_center.recovery_b,
        zl_center.a,
        zl_center.b,
        zl_guest.a,
        zl_guest.b,
        zl_guest.daily_eq_hours,
        zl.production.total_exp_sanity
    );
    assert!((zl.production.total_exp_sanity - 95.72).abs() < 0.05);
    assert!((zl_guest.daily_eq_hours - 95.04).abs() < 0.05);
    let zl_boosters: Vec<u8> = zl
        .clue_distribution
        .as_ref()
        .unwrap()
        .active_boosters
        .iter()
        .map(|b| b.clue_index)
        .collect();
    assert!(
        zl_boosters.contains(&1) && zl_boosters.contains(&2),
        "Should include both Clue 1 & Clue 2 boosters, got {:?}",
        zl_boosters
    );

    let strong_in = SolveInput {
        clue_policy: CluePolicy {
            mode: ClueBalanceMode::Balanced16,
            weights: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
            speed_tolerance: 0.0,
            snipe_clues: vec![4],
            snipe_mode: ClueSnipeMode::Strong,
        },
        ..zero_loss_in
    };
    let st = solve(&strong_in);
    assert!(st.ok && st.verified);
    let st_guest = st
        .rooms
        .iter()
        .find(|r| r.room_key == RoomKey::Reception)
        .unwrap();
    let st_c4 = st.clue_distribution.as_ref().unwrap().per_clue[3];
    let zl_c4 = zl.clue_distribution.as_ref().unwrap().per_clue[3];
    println!(
        "Strong snipe [4]: guest h={} A={:?} B={:?} eq={:.2} | clue4: {:.3} -> {:.3} (+{:.1}%) | sanity={:.2}",
        st_guest.hour,
        st_guest.a,
        st_guest.b,
        st_guest.daily_eq_hours,
        zl_c4,
        st_c4,
        (st_c4 / zl_c4 - 1.0) * 100.0,
        st.production.total_exp_sanity
    );
    assert!(
        st_c4 > zl_c4 * 1.35,
        "Strong snipe should boost Clue 4 by >35%"
    );
}

#[test]
fn test_malformed_and_partial_priority_never_panics() {
    let ops = load_real_operators();
    let cases = [
        (
            "empty lex",
            vec![],
            ObjectiveMode::Lexicographic,
            [MfgKind::OpExp, MfgKind::WpExp],
        ),
        (
            "empty weighted",
            vec![],
            ObjectiveMode::Weighted,
            [MfgKind::OpExp, MfgKind::WpExp],
        ),
        (
            "partial single lex",
            vec![Category::Grow],
            ObjectiveMode::Lexicographic,
            [MfgKind::OpExp, MfgKind::WpExp],
        ),
        (
            "partial paired lex",
            vec![Category::Grow],
            ObjectiveMode::Lexicographic,
            [MfgKind::OpExp, MfgKind::OpExp],
        ),
        (
            "duplicates weighted",
            vec![Category::Clue, Category::Clue, Category::WpExp],
            ObjectiveMode::Weighted,
            [MfgKind::OpExp, MfgKind::WpExp],
        ),
    ];

    for (label, priority, objective, mfg) in cases {
        let input = SolveInput {
            priority,
            objective,
            mfg,
            max_nodes: 200_000,
            ..default_full_input(ops.clone())
        };
        let out = solve(&input);
        assert!(out.ok, "{label}: solve failed: {:?}", out.error);
        assert!(
            out.verified,
            "{label}: verification failed: {:?}",
            out.verification_notes
        );
        assert_eq!(out.rooms.len(), 4, "{label}: all 4 rooms must be scheduled");
    }
}

fn solve_output_to_manual(input: &SolveInput, out: &SolveOutput) -> EvaluateInput {
    let center = out.center.as_ref().expect("center result");
    let mut assignments = vec![ManualRoomAssignment {
        room_key: RoomKey::ControlCenter,
        hour: center.hour,
        a: center.a.clone(),
        b: center.b.clone(),
        assist: None,
    }];
    for r in &out.rooms {
        assignments.push(ManualRoomAssignment {
            room_key: r.room_key,
            hour: r.hour,
            a: r.a.clone(),
            b: r.b.clone(),
            assist: r.assist.clone(),
        });
    }
    EvaluateInput {
        operators: input.operators.clone(),
        levels: input.levels,
        mfg: input.mfg,
        grow: input.grow,
        assist: input.assist,
        clue_policy: input.clue_policy.clone(),
        assignments,
    }
}

#[test]
fn test_invalid_facility_levels_rejected_in_solve_and_evaluate_manual() {
    let ops = load_real_operators();
    let base = default_full_input(ops);
    let valid_out = solve(&base);
    assert!(valid_out.ok);

    let bad_levels = [
        (
            "center=0",
            FacilityLevels {
                center: 0,
                ..base.levels
            },
        ),
        (
            "center=6",
            FacilityLevels {
                center: 6,
                ..base.levels
            },
        ),
        (
            "mfg1=0",
            FacilityLevels {
                mfg1: 0,
                ..base.levels
            },
        ),
        (
            "mfg1=4",
            FacilityLevels {
                mfg1: 4,
                ..base.levels
            },
        ),
        (
            "mfg2=0",
            FacilityLevels {
                mfg2: 0,
                ..base.levels
            },
        ),
        (
            "mfg2=5",
            FacilityLevels {
                mfg2: 5,
                ..base.levels
            },
        ),
        (
            "grow=4",
            FacilityLevels {
                grow: 4,
                ..base.levels
            },
        ),
        (
            "guest=4",
            FacilityLevels {
                guest: 4,
                ..base.levels
            },
        ),
    ];

    for (label, levels) in bad_levels {
        let mut s_in = base.clone();
        s_in.levels = levels;
        let s_out = solve(&s_in);
        assert!(!s_out.ok, "{label}: solve must reject invalid levels");
        assert!(s_out.error.is_some());

        let mut e_in = solve_output_to_manual(&base, &valid_out);
        e_in.levels = levels;
        let e_out = evaluate_manual(&e_in);
        assert!(
            !e_out.ok,
            "{label}: evaluate_manual must reject invalid levels"
        );
        assert!(e_out.error.is_some());
    }
}

#[test]
fn test_evaluate_manual_rejects_over_capacity_rooms_and_center_before_simulating() {
    let ops = load_real_operators();
    let base = default_full_input(ops);
    let solved = solve(&base);
    assert!(solved.ok && solved.verified);

    // Downgrade Mfg1 from Lv.3 to Lv.1 while keeping 3 operators in Mfg1
    let mut over_mfg = solve_output_to_manual(&base, &solved);
    over_mfg.levels.mfg1 = 1;
    let out_mfg = evaluate_manual(&over_mfg);
    assert!(!out_mfg.ok, "over-capacity Mfg1 must be rejected");
    let err_mfg = out_mfg.error.as_ref().unwrap();
    assert_eq!(err_mfg.code, DijiangErrorCode::LockExceedsSlots);
    assert_eq!(err_mfg.room, Some(RoomKey::Manufacture1));
    assert_eq!(err_mfg.limit, Some(1));

    // Downgrade Control Center to Lv.1 (1 slot/shift) while keeping 3 operators per shift
    let mut over_center = solve_output_to_manual(&base, &solved);
    over_center.levels.center = 1;
    let out_center = evaluate_manual(&over_center);
    assert!(
        !out_center.ok,
        "over-capacity ControlCenter must be rejected"
    );
    let err_center = out_center.error.as_ref().unwrap();
    assert_eq!(err_center.code, DijiangErrorCode::LockExceedsSlots);
    assert_eq!(err_center.room, Some(RoomKey::ControlCenter));
    assert_eq!(err_center.limit, Some(1));

    // Exceeding 6 total crew in a room must reject cleanly without panicking
    let mut over_six = solve_output_to_manual(&base, &solved);
    let extra_ids: Vec<OperatorId> = base.operators.iter().take(7).map(|o| o.id).collect();
    if let Some(mfg1) = over_six
        .assignments
        .iter_mut()
        .find(|a| a.room_key == RoomKey::Manufacture1)
    {
        mfg1.a = extra_ids[0..4].to_vec();
        mfg1.b = extra_ids[4..7].to_vec();
    }
    let out_six = evaluate_manual(&over_six);
    assert!(
        !out_six.ok,
        ">6 crew in a room must be rejected without panic"
    );
}

#[test]
fn test_solve_and_evaluate_manual_match_100_percent_after_center_fill() {
    let ops = load_real_operators();

    // Test both full roster (with and without assist) and a roster that leaves center recovery ops unused
    let cases = [
        ("full no-assist", default_full_input(ops.clone())),
        (
            "full with-assist",
            SolveInput {
                assist: true,
                ..default_full_input(ops.clone())
            },
        ),
        (
            "full with-assist snipe 4",
            SolveInput {
                assist: true,
                clue_policy: CluePolicy {
                    snipe_clues: vec![4],
                    snipe_mode: ClueSnipeMode::Strong,
                    ..CluePolicy::default()
                },
                ..default_full_input(ops.clone())
            },
        ),
        (
            "lv3 center with extra recovery ops",
            SolveInput {
                levels: FacilityLevels {
                    center: 3,
                    mfg1: 2,
                    mfg2: 2,
                    grow: 1,
                    guest: 1,
                },
                grow: GrowAllocation {
                    crystal: 3,
                    fungus: 0,
                    mineral: 0,
                },
                assist: true,
                ..default_full_input(ops)
            },
        ),
    ];

    for (label, input) in cases {
        let solved = solve(&input);
        assert!(solved.ok && solved.verified, "{label}: solve failed");
        let eval_in = solve_output_to_manual(&input, &solved);
        let manual = evaluate_manual(&eval_in);
        assert!(
            manual.ok && manual.verified,
            "{label}: evaluate_manual failed: {:?} {:?}",
            manual.error,
            manual.verification_notes
        );

        let sc = solved.center.as_ref().unwrap();
        let mc = manual.center.as_ref().unwrap();
        assert!(
            (sc.recovery_a - mc.recovery_a).abs() < 1e-6,
            "{label}: recovery_a mismatch"
        );
        assert!(
            (sc.recovery_b - mc.recovery_b).abs() < 1e-6,
            "{label}: recovery_b mismatch"
        );
        assert!(
            (solved.production.total_exp_sanity - manual.production.total_exp_sanity).abs() < 1e-6,
            "{label}: sanity mismatch"
        );
        assert!(
            (solved.production.clue_daily - manual.production.clue_daily).abs() < 1e-6,
            "{label}: clue_daily mismatch"
        );
        for (sr, mr) in solved.rooms.iter().zip(manual.rooms.iter()) {
            assert_eq!(sr.room_key, mr.room_key);
            assert!(
                (sr.daily_eq_hours - mr.daily_eq_hours).abs() < 1e-6,
                "{label} {:?}: daily_eq_hours mismatch",
                sr.room_key
            );
            for (scv, mcv) in sr.mood_curves.iter().zip(mr.mood_curves.iter()) {
                assert_eq!(
                    scv.burned_out, mcv.burned_out,
                    "{label} {:?} {}: burned_out mismatch",
                    sr.room_key, scv.operator_id
                );
            }
        }
    }
}

#[test]
fn test_zero_loss_snipe_preserves_daily_factory_output_baseline() {
    let ops = load_real_operators();
    let daily_in = default_full_input(ops.clone());
    let daily = solve(&daily_in);
    assert!(daily.ok && daily.verified);

    for snipe_clues in [vec![4], vec![1], vec![6], vec![1, 2]] {
        let snipe_in = SolveInput {
            clue_policy: CluePolicy {
                snipe_clues: snipe_clues.clone(),
                snipe_mode: ClueSnipeMode::ZeroLoss,
                ..CluePolicy::default()
            },
            ..daily_in.clone()
        };
        let snipe = solve(&snipe_in);
        assert!(snipe.ok && snipe.verified, "snipe {:?} failed", snipe_clues);
        assert!(
            snipe.production.op_exp_daily >= daily.production.op_exp_daily - 0.1,
            "ZeroLoss snipe {:?} dropped op_exp_daily: {} < {}",
            snipe_clues,
            snipe.production.op_exp_daily,
            daily.production.op_exp_daily
        );
        assert!(
            snipe.production.wp_exp_daily >= daily.production.wp_exp_daily - 0.1,
            "ZeroLoss snipe {:?} dropped wp_exp_daily: {} < {}",
            snipe_clues,
            snipe.production.wp_exp_daily,
            daily.production.wp_exp_daily
        );
        assert!(
            snipe.production.clue_daily >= daily.production.clue_daily - 0.002,
            "ZeroLoss snipe {:?} dropped clue_daily: {} < {}",
            snipe_clues,
            snipe.production.clue_daily,
            daily.production.clue_daily
        );
    }
}

#[test]
fn test_strong_snipe_retains_non_dominated_reception_shift_hours() {
    // Repro D02: Reception Lv.1, A locked Arclight (Clue 6 booster), B locked Perlica, no assist, Strong snipe Clue 6.
    let ops = vec![
        OperatorRosterInput {
            id: OperatorId::Arclight,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::Perlica,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
    ];
    let levels = FacilityLevels {
        center: 1,
        mfg1: 1,
        mfg2: 1,
        grow: 0,
        guest: 1,
    };
    let clue_policy = CluePolicy {
        mode: ClueBalanceMode::Balanced16,
        weights: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
        speed_tolerance: 0.0,
        snipe_clues: vec![6],
        snipe_mode: ClueSnipeMode::Strong,
    };
    let input = SolveInput {
        operators: ops.clone(),
        levels,
        mfg: [MfgKind::OpExp, MfgKind::WpExp],
        grow: GrowAllocation::default(),
        priority: vec![
            Category::Clue,
            Category::OpExp,
            Category::WpExp,
            Category::Grow,
        ],
        objective: ObjectiveMode::Lexicographic,
        weights: ObjectiveWeights::default(),
        assist: false,
        clue_policy: clue_policy.clone(),
        locks: vec![RoomLock {
            room_key: RoomKey::Reception,
            hour: None,
            locked_a: vec![OperatorId::Arclight],
            locked_b: vec![OperatorId::Perlica],
        }],
        max_nodes: 200_000,
    };

    let auto = solve(&input);
    assert!(
        auto.ok && auto.verified,
        "strong snipe solve failed: {:?}",
        auto.error
    );
    let auto_c6 = auto.clue_distribution.as_ref().unwrap().per_clue[5];

    // Check against every locked hour 1..=23 via evaluate_manual
    let mut best_manual_c6 = 0.0f64;
    for h in 1..=23u8 {
        let eval_in = EvaluateInput {
            operators: ops.clone(),
            levels,
            mfg: [MfgKind::OpExp, MfgKind::WpExp],
            grow: GrowAllocation::default(),
            assist: false,
            clue_policy: clue_policy.clone(),
            assignments: vec![
                ManualRoomAssignment {
                    room_key: RoomKey::ControlCenter,
                    hour: 12,
                    a: vec![],
                    b: vec![],
                    assist: None,
                },
                ManualRoomAssignment {
                    room_key: RoomKey::Reception,
                    hour: h,
                    a: vec![OperatorId::Arclight],
                    b: vec![OperatorId::Perlica],
                    assist: None,
                },
            ],
        };
        let m = evaluate_manual(&eval_in);
        if m.ok && m.verified {
            best_manual_c6 = best_manual_c6.max(m.clue_distribution.as_ref().unwrap().per_clue[5]);
        }
    }
    assert!(
        auto_c6 >= 0.275 && auto_c6 >= best_manual_c6 - 0.002,
        "Strong snipe dropped better shift hour: auto={auto_c6:.3}, best_manual={best_manual_c6:.3}"
    );
}

#[test]
fn test_friend_assist_clue_distribution_accumulates_actual_shift_output() {
    // Repro D03: Reception Lv.1, A=Arclight 16h with 1 assist point, B=Perlica 8h -> Clue 6 must be 0.295 (not 0.290).
    let ops = vec![
        OperatorRosterInput {
            id: OperatorId::Arclight,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::Perlica,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
    ];
    let eval_in = EvaluateInput {
        operators: ops,
        levels: FacilityLevels {
            center: 1,
            mfg1: 1,
            mfg2: 1,
            grow: 0,
            guest: 1,
        },
        mfg: [MfgKind::OpExp, MfgKind::WpExp],
        grow: GrowAllocation::default(),
        assist: true,
        clue_policy: CluePolicy::default(),
        assignments: vec![
            ManualRoomAssignment {
                room_key: RoomKey::ControlCenter,
                hour: 12,
                a: vec![],
                b: vec![],
                assist: None,
            },
            ManualRoomAssignment {
                room_key: RoomKey::Reception,
                hour: 16,
                a: vec![OperatorId::Arclight],
                b: vec![OperatorId::Perlica],
                assist: Some(AssistResult {
                    points: 1,
                    shift: Shift::A,
                    cycle: vec![vec![OperatorId::Arclight]],
                }),
            },
        ],
    };
    let out = evaluate_manual(&eval_in);
    assert!(out.ok && out.verified);
    let rec = out
        .rooms
        .iter()
        .find(|r| r.room_key == RoomKey::Reception)
        .unwrap();
    assert!((rec.daily_eq_hours - 33.6).abs() < 0.05);
    let c6 = out.clue_distribution.as_ref().unwrap().per_clue[5];
    assert!(
        (c6 - 0.295).abs() <= 0.001,
        "Assisted shift A 16h Clue 6 expected 0.295, got {c6:.3}"
    );
}

#[test]
fn test_multiday_assist_rotation_b_shift_overnight_mood_is_continuous() {
    // Repro D04: Empty center, h=5, B shift = 3 E0 ops rotating 1 assist point.
    let ops = vec![
        OperatorRosterInput {
            id: OperatorId::Perlica,
            owned: true,
            elite: 0,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::ChenQianyu,
            owned: true,
            elite: 0,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::Wulfgard,
            owned: true,
            elite: 0,
            active_skill_ids: None,
        },
    ];
    let eval_in = EvaluateInput {
        operators: ops,
        levels: FacilityLevels {
            center: 1,
            mfg1: 3,
            mfg2: 1,
            grow: 0,
            guest: 0,
        },
        mfg: [MfgKind::OpExp, MfgKind::WpExp],
        grow: GrowAllocation::default(),
        assist: true,
        clue_policy: CluePolicy::default(),
        assignments: vec![
            ManualRoomAssignment {
                room_key: RoomKey::ControlCenter,
                hour: 12,
                a: vec![],
                b: vec![],
                assist: None,
            },
            ManualRoomAssignment {
                room_key: RoomKey::Manufacture1,
                hour: 5,
                a: vec![],
                b: vec![
                    OperatorId::Perlica,
                    OperatorId::ChenQianyu,
                    OperatorId::Wulfgard,
                ],
                assist: Some(AssistResult {
                    points: 1,
                    shift: Shift::B,
                    cycle: vec![
                        vec![OperatorId::Perlica],
                        vec![OperatorId::ChenQianyu],
                        vec![OperatorId::Wulfgard],
                    ],
                }),
            },
        ],
    };

    let out = evaluate_manual(&eval_in);
    assert!(out.ok && out.verified);
    let mfg1 = out
        .rooms
        .iter()
        .find(|r| r.room_key == RoomKey::Manufacture1)
        .unwrap();
    assert_eq!(mfg1.mood_curves.len(), 3);
    for curve in &mfg1.mood_curves {
        // Resting window [0, 5] must be monotonically non-decreasing (no cliff drop at t=5!)
        for hr in 0..5 {
            assert!(
                curve.hourly[hr + 1] + 1e-4 >= curve.hourly[hr],
                "{}: overnight rest mood dropped from {} at {}h to {} at {}h (hourly={:?})",
                curve.operator_id,
                curve.hourly[hr],
                hr,
                curve.hourly[hr + 1],
                hr + 1,
                &curve.hourly[0..=5]
            );
        }
    }
    let perlica = mfg1
        .mood_curves
        .iter()
        .find(|c| c.operator_id == OperatorId::Perlica)
        .unwrap();
    assert!(
        perlica.hourly[0] < 0.25 && (perlica.hourly[5] - perlica.hourly[0] - 0.60).abs() < 0.02,
        "Perlica overnight recovery should rise smoothly by +0.60 over 5h, got {:?}",
        &perlica.hourly[0..=5]
    );
}

#[test]
fn test_small_roster_partial_staffing_succeeds_across_sizes() {
    // Repro D06: 2 E0 operators on maxed 30-slot facilities must succeed and staff Reception A/B for ~1.375 clues/day.
    let two_e0 = vec![
        OperatorRosterInput {
            id: OperatorId::Perlica,
            owned: true,
            elite: 0,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::ChenQianyu,
            owned: true,
            elite: 0,
            active_skill_ids: None,
        },
    ];
    let out2 = solve(&default_full_input(two_e0));
    assert!(
        out2.ok && out2.verified,
        "2-op solve failed: {:?}",
        out2.error
    );
    assert!(
        out2.production.clue_daily >= 1.37,
        "2 E0 ops should achieve ~1.375 clues/day in Reception, got {}",
        out2.production.clue_daily
    );

    // Verify partial staffing succeeds across 1, 5, 12, 20, 29 operators (with & without assist)
    let all_ops = load_real_operators();
    for &n in &[1usize, 5, 12, 20, 29] {
        for &assist in &[false, true] {
            let input = SolveInput {
                assist,
                ..default_full_input(all_ops[..n].to_vec())
            };
            let out = solve(&input);
            assert!(
                out.ok && out.verified,
                "n={n}, assist={assist} failed: {:?} {:?}",
                out.error,
                out.verification_notes
            );
            // Parity check with evaluate_manual
            let manual = evaluate_manual(&solve_output_to_manual(&input, &out));
            assert!(
                manual.ok && manual.verified,
                "n={n}, assist={assist} manual parity failed"
            );
        }
    }
}

#[test]
fn test_parse_locks_rejects_duplicate_room_and_unowned_locked_operator() {
    let ops = load_real_operators();

    // Duplicate room_key locks must be rejected cleanly
    let dup_room = SolveInput {
        locks: vec![
            RoomLock {
                room_key: RoomKey::Reception,
                hour: Some(13),
                locked_a: vec![OperatorId::Arclight],
                locked_b: vec![],
            },
            RoomLock {
                room_key: RoomKey::Reception,
                hour: Some(8),
                locked_a: vec![OperatorId::Perlica],
                locked_b: vec![],
            },
        ],
        ..default_full_input(ops.clone())
    };
    let out_dup = solve(&dup_room);
    assert!(!out_dup.ok);
    let err_dup = out_dup.error.as_ref().unwrap();
    assert_eq!(err_dup.code, DijiangErrorCode::InvalidInput);
    assert_eq!(err_dup.room, Some(RoomKey::Reception));

    // Unowned locked operator must be rejected explicitly with UnknownRosterOperator
    let without_arclight: Vec<OperatorRosterInput> = ops
        .into_iter()
        .filter(|o| o.id != OperatorId::Arclight)
        .collect();
    let unowned_lock = SolveInput {
        locks: vec![RoomLock {
            room_key: RoomKey::Reception,
            hour: Some(12),
            locked_a: vec![OperatorId::Arclight],
            locked_b: vec![],
        }],
        ..default_full_input(without_arclight)
    };
    let out_unowned = solve(&unowned_lock);
    assert!(!out_unowned.ok);
    let err_unowned = out_unowned.error.as_ref().unwrap();
    assert_eq!(err_unowned.code, DijiangErrorCode::UnknownRosterOperator);
    assert_eq!(err_unowned.operator_id, Some(OperatorId::Arclight));
}

#[test]
fn test_mood_curves_half_open_shift_intervals_no_overlap_at_swap() {
    let ops = load_real_operators();
    let out = solve(&default_full_input(ops));
    assert!(out.ok && out.verified);
    let center = out.center.as_ref().unwrap();
    assert_eq!(center.hour, 12);

    let a_curve = center
        .mood_curves
        .iter()
        .find(|c| c.shift == Shift::A)
        .expect("center shift A curve");
    let b_curve = center
        .mood_curves
        .iter()
        .find(|c| c.shift == Shift::B)
        .expect("center shift B curve");

    let state_at = |curve: &OperatorMoodCurve, target_t: f64| -> MoodState {
        curve
            .keyframes
            .iter()
            .find(|p| (p.t - target_t).abs() < 1e-3)
            .expect("keyframe at integer hour")
            .state
    };

    assert_eq!(state_at(a_curve, 0.0), MoodState::Working);
    assert_eq!(state_at(b_curve, 0.0), MoodState::Resting);
    assert_eq!(state_at(a_curve, 11.0), MoodState::Working);
    assert_eq!(state_at(b_curve, 11.0), MoodState::Resting);
    // At exact 12:00 swap boundary: A is Resting, B is Working (half-open [0, 12) and [12, 24))
    assert_eq!(state_at(a_curve, 12.0), MoodState::Resting);
    assert_eq!(state_at(b_curve, 12.0), MoodState::Working);
}

#[test]
fn test_p0_6_evaluate_manual_rejects_cross_shift_and_cross_room_duplicates_and_invalid_hours() {
    let ops = load_real_operators();
    let base = default_full_input(ops);
    let solved = solve(&base);
    assert!(solved.ok && solved.verified);

    let perlica = OperatorId::Perlica;

    // 1. Same operator in Shift A and Shift B of the same facility room -> DuplicateLockedOperator
    let mut same_room_ab = solve_output_to_manual(&base, &solved);
    for a in &mut same_room_ab.assignments {
        a.a.clear();
        a.b.clear();
    }
    let mfg1 = same_room_ab
        .assignments
        .iter_mut()
        .find(|a| a.room_key == RoomKey::Manufacture1)
        .unwrap();
    mfg1.a = vec![perlica];
    mfg1.b = vec![perlica];
    let out_same_room = evaluate_manual(&same_room_ab);
    assert!(!out_same_room.ok);
    let err_same_room = out_same_room.error.as_ref().unwrap();
    assert_eq!(
        err_same_room.code,
        DijiangErrorCode::DuplicateLockedOperator
    );
    assert_eq!(err_same_room.room, Some(RoomKey::Manufacture1));
    assert_eq!(err_same_room.operator_id, Some(perlica));

    // 2. Same operator in Control Center Shift A and Control Center Shift B -> DuplicateLockedOperator
    let mut center_ab = same_room_ab.clone();
    for a in &mut center_ab.assignments {
        a.a.clear();
        a.b.clear();
    }
    let cc = center_ab
        .assignments
        .iter_mut()
        .find(|a| a.room_key == RoomKey::ControlCenter)
        .unwrap();
    cc.a = vec![perlica];
    cc.b = vec![perlica];
    let out_center_ab = evaluate_manual(&center_ab);
    assert!(!out_center_ab.ok);
    let err_center_ab = out_center_ab.error.as_ref().unwrap();
    assert_eq!(
        err_center_ab.code,
        DijiangErrorCode::DuplicateLockedOperator
    );
    assert_eq!(err_center_ab.room, Some(RoomKey::ControlCenter));

    // 3. Same operator across Control Center and Reception -> DuplicateLockedOperator
    let mut cross_room = same_room_ab.clone();
    for a in &mut cross_room.assignments {
        a.a.clear();
        a.b.clear();
    }
    cross_room
        .assignments
        .iter_mut()
        .find(|a| a.room_key == RoomKey::ControlCenter)
        .unwrap()
        .a = vec![perlica];
    cross_room
        .assignments
        .iter_mut()
        .find(|a| a.room_key == RoomKey::Reception)
        .unwrap()
        .b = vec![perlica];
    let out_cross_room = evaluate_manual(&cross_room);
    assert!(!out_cross_room.ok);
    let err_cross_room = out_cross_room.error.as_ref().unwrap();
    assert_eq!(
        err_cross_room.code,
        DijiangErrorCode::DuplicateLockedOperator
    );
    assert_eq!(err_cross_room.room, Some(RoomKey::Reception));

    // 4. Invalid room hours (0 and 24/25) -> InvalidLockHour instead of silent clamping
    for bad_hour in [0u8, 24u8, 25u8] {
        let mut bad_hr_in = solve_output_to_manual(&base, &solved);
        bad_hr_in
            .assignments
            .iter_mut()
            .find(|a| a.room_key == RoomKey::Manufacture1)
            .unwrap()
            .hour = bad_hour;
        let out_bad_hr = evaluate_manual(&bad_hr_in);
        assert!(
            !out_bad_hr.ok,
            "room hour={bad_hour} must be rejected instead of clamped"
        );
        let err_bad_hr = out_bad_hr.error.as_ref().unwrap();
        assert_eq!(err_bad_hr.code, DijiangErrorCode::InvalidLockHour);
        assert_eq!(err_bad_hr.room, Some(RoomKey::Manufacture1));
        assert_eq!(err_bad_hr.value, Some(u32::from(bad_hour)));
    }
}

#[test]
fn test_p0_7_zero_plot_growth_chamber_ignores_stale_locks_without_blacklisting_operators() {
    let perlica = OperatorId::Perlica;
    let single_op = vec![OperatorRosterInput {
        id: perlica,
        owned: true,
        elite: 4,
        active_skill_ids: None,
    }];

    // levels.grow = 3, but grow.total() == 0 -> GrowthChamber is disabled
    let base_zero_grow = SolveInput {
        grow: GrowAllocation {
            crystal: 0,
            fungus: 0,
            mineral: 0,
        },
        ..default_full_input(single_op)
    };
    let unlocked_out = solve(&base_zero_grow);
    assert!(unlocked_out.ok && unlocked_out.verified);

    let with_stale_grow_lock = SolveInput {
        locks: vec![RoomLock {
            room_key: RoomKey::GrowthChamber,
            hour: Some(12),
            locked_a: vec![perlica],
            locked_b: vec![],
        }],
        ..base_zero_grow
    };
    let locked_out = solve(&with_stale_grow_lock);
    assert!(
        locked_out.ok && locked_out.verified,
        "stale lock on 0-plot GrowthChamber must be ignored: {:?}",
        locked_out.error
    );
    assert!(
        (locked_out.production.clue_daily - unlocked_out.production.clue_daily).abs() < 1e-6,
        "operator locked in 0-plot GrowthChamber must not be blacklisted from active rooms: got {}, expected {}",
        locked_out.production.clue_daily,
        unlocked_out.production.clue_daily
    );

    // Also verify on full 35-operator roster with Clue specialist locked in 0-plot GrowthChamber
    let full_zero_grow = SolveInput {
        grow: GrowAllocation::default(),
        ..default_full_input(load_real_operators())
    };
    let full_base_out = solve(&full_zero_grow);
    let full_stale_lock_out = solve(&SolveInput {
        locks: vec![RoomLock {
            room_key: RoomKey::GrowthChamber,
            hour: None,
            locked_a: vec![OperatorId::Arclight, OperatorId::Perlica],
            locked_b: vec![OperatorId::Laevatain],
        }],
        ..full_zero_grow
    });
    assert!(full_stale_lock_out.ok && full_stale_lock_out.verified);
    assert!(
        (full_stale_lock_out.production.total_exp_sanity
            - full_base_out.production.total_exp_sanity)
            .abs()
            < 1e-6
            && (full_stale_lock_out.production.clue_daily - full_base_out.production.clue_daily)
                .abs()
                < 1e-6,
        "stale GrowthChamber locks with grow.total() == 0 must not degrade active production: {:?} vs {:?}",
        full_stale_lock_out.production,
        full_base_out.production
    );
}

#[test]
fn test_json_ffi_operator_id_and_shift_serialization() {
    let ops = vec![
        OperatorRosterInput {
            id: OperatorId::Arclight,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
        OperatorRosterInput {
            id: OperatorId::Perlica,
            owned: true,
            elite: 4,
            active_skill_ids: None,
        },
    ];
    let eval_in = EvaluateInput {
        operators: ops,
        levels: FacilityLevels {
            center: 1,
            mfg1: 1,
            mfg2: 1,
            grow: 0,
            guest: 1,
        },
        mfg: [MfgKind::OpExp, MfgKind::WpExp],
        grow: GrowAllocation::default(),
        assist: true,
        clue_policy: CluePolicy::default(),
        assignments: vec![
            ManualRoomAssignment {
                room_key: RoomKey::ControlCenter,
                hour: 12,
                a: vec![],
                b: vec![],
                assist: None,
            },
            ManualRoomAssignment {
                room_key: RoomKey::Reception,
                hour: 16,
                a: vec![OperatorId::Arclight],
                b: vec![OperatorId::Perlica],
                assist: Some(AssistResult {
                    points: 1,
                    shift: Shift::A,
                    cycle: vec![vec![OperatorId::Arclight]],
                }),
            },
        ],
    };

    let req_json = serde_json::to_string(&eval_in).unwrap();
    assert!(req_json.contains("\"chr_0007_ikut\""));
    assert!(req_json.contains("\"shift\":\"A\""));

    let resp_json = endfield_dijiang_solver::evaluate_manual_json(&req_json);
    assert!(resp_json.contains("\"chr_0007_ikut\""));
    assert!(resp_json.contains("\"shift\":\"A\""));
    let parsed: SolveOutput = serde_json::from_str(&resp_json).unwrap();
    assert!(parsed.ok && parsed.verified);

    let invalid_json = r#"{"operators":[{"id":"bad_operator_id","owned":true,"elite":4}]}"#;
    let err_out: SolveOutput =
        serde_json::from_str(&endfield_dijiang_solver::solve_json(invalid_json)).unwrap();
    assert!(!err_out.ok);
    assert_eq!(
        err_out.error.as_ref().map(|e| e.code),
        Some(DijiangErrorCode::InvalidInput)
    );
}
