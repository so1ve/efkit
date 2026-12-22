use std::time::Instant;

use endfield_solver::combat::operators::OperatorId;
use endfield_solver::dijiang::solver::solve;
use endfield_solver::dijiang::types::*;

fn load_real_operators() -> Vec<OperatorRosterInput> {
    OperatorId::ALL
        .iter()
        .filter(|&&op| op != OperatorId::Endministrator)
        .map(|&op| OperatorRosterInput {
            id: op.as_char_id().to_string(),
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
    assert!(ops.iter().any(|o| o.id == OperatorId::Kay.as_char_id()));
    assert!(ops.iter().any(|o| o.id == OperatorId::Mimino.as_char_id()));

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
