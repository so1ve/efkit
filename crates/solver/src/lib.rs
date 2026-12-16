pub mod physics;
pub mod solver;
pub mod types;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn solve_json(input_json: &str) -> String {
    let parsed: Result<types::SolveInput, _> = serde_json::from_str(input_json);
    let out = match parsed {
        Ok(input) => solver::solve(&input),
        Err(err) => types::SolveOutput {
            ok: false,
            error: Some(format!("输入参数解析失败: {err}")),
            nodes_visited: 0,
            centers_evaluated: 0,
            search_complete: false,
            verified: false,
            verification_notes: vec![],
            center: None,
            rooms: vec![],
            clue_distribution: None,
            production: types::ProductionSummary {
                op_exp_daily: 0.0,
                op_exp_sanity: 0.0,
                wp_exp_daily: 0.0,
                wp_exp_sanity: 0.0,
                total_exp_sanity: 0.0,
                clue_daily: 0.0,
                grow_items: vec![],
            },
        },
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn evaluate_manual_json(input_json: &str) -> String {
    let parsed: Result<types::EvaluateInput, _> = serde_json::from_str(input_json);
    let out = match parsed {
        Ok(input) => solver::evaluate_manual(&input),
        Err(err) => types::SolveOutput {
            ok: false,
            error: Some(format!("手动方案解析失败: {err}")),
            nodes_visited: 0,
            centers_evaluated: 0,
            search_complete: false,
            verified: false,
            verification_notes: vec![],
            center: None,
            rooms: vec![],
            clue_distribution: None,
            production: types::ProductionSummary {
                op_exp_daily: 0.0,
                op_exp_sanity: 0.0,
                wp_exp_daily: 0.0,
                wp_exp_sanity: 0.0,
                total_exp_sanity: 0.0,
                clue_daily: 0.0,
                grow_items: vec![],
            },
        },
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;
    use std::time::Instant;

    fn load_real_operators() -> Vec<OperatorInput> {
        let raw = include_str!("../../../src/data/ship-data.json");
        let v: serde_json::Value = serde_json::from_str(raw).unwrap();
        let mut ops = Vec::new();
        for o in v["operators"].as_array().unwrap() {
            let skills = o["shipSkills"].as_array();
            if skills.map(|a| a.is_empty()).unwrap_or(true) {
                continue;
            }
            let mut op = OperatorInput {
                id: o["charId"].as_str().unwrap().to_string(),
                name: o["name"].as_str().unwrap().to_string(),
                elite: 4,
                ..Default::default()
            };
            for s in skills.unwrap() {
                let room_type = s["roomType"].as_u64().unwrap_or(99);
                let eff = &s["effect"];
                let key = eff["key"].as_str().unwrap_or("");
                let desc = s["desc"].as_str().unwrap_or("");
                let rate = eff["rate"].as_f64().unwrap_or(0.0);
                match (room_type, key) {
                    (0, "MoodRecoveryAll") => op.center_recovery = op.center_recovery.max(rate),
                    (1, "RoomMoodConsumeDown") => op.mfg_mood_down = op.mfg_mood_down.max(rate),
                    (1, "ManufactureEfficiencyUp") => {
                        if desc.contains("干员经验") {
                            op.mfg_op_exp = op.mfg_op_exp.max(rate);
                        } else if desc.contains("武器经验") {
                            op.mfg_wp_exp = op.mfg_wp_exp.max(rate);
                        }
                    }
                    (2, "RoomMoodConsumeDown") => op.grow_mood_down = op.grow_mood_down.max(rate),
                    (2, "GrowSpeedUp") => {
                        if desc.contains("晶植") {
                            op.grow_crystal = op.grow_crystal.max(rate);
                        } else if desc.contains("菌类") {
                            op.grow_fungus = op.grow_fungus.max(rate);
                        } else if desc.contains("矿物") {
                            op.grow_mineral = op.grow_mineral.max(rate);
                        }
                    }
                    (3 | 5, "ClueEfficiencyUp") => {
                        op.guest_efficiency = op.guest_efficiency.max(rate)
                    }
                    (3 | 5, "RoomMoodConsumeDown") => {
                        op.guest_mood_down = op.guest_mood_down.max(rate)
                    }
                    (3 | 5, "ClueProbabilityUp") => {
                        let c = eff["clueIndex"].as_u64().unwrap_or(0) as u8;
                        let t = eff["tier"].as_u64().unwrap_or(1) as u8;
                        if c >= 1 && c <= 7 && t > op.clue_tier {
                            op.clue_index = c;
                            op.clue_tier = t;
                        }
                    }
                    _ => {}
                }
            }
            ops.push(op);
        }
        ops
    }

    #[test]
    fn test_full_roster_maxed_and_clue7_avoided() {
        let ops = load_real_operators();
        assert_eq!(ops.len(), 35, "Should include all 35 schedulable operators including 小刻 & 米米诺");
        assert!(ops.iter().any(|o| o.name == "小刻"));
        assert!(ops.iter().any(|o| o.name == "米米诺"));

        let input = SolveInput {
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
            priority: vec![Category::Clue, Category::OpExp, Category::WpExp, Category::Grow],
            objective: ObjectiveMode::Lexicographic,
            weights: ObjectiveWeights::default(),
            assist: false,
            clue_policy: CluePolicy::default(), // Balanced16, Clue 7 weight = 0
            locks: vec![],
            max_nodes: 2_000_000,
        };

        let t0 = Instant::now();
        let out = solver::solve(&input);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;

        println!(
            "No-assist solve: {:.2} ms | nodes={} | centers={} | complete={} | verified={}",
            ms, out.nodes_visited, out.centers_evaluated, out.search_complete, out.verified
        );
        println!("Production: {:?}", out.production);
        println!("Clues: {:?}", out.clue_distribution);
        for r in &out.rooms {
            println!(
                "  {} h={} A={:?} B={:?} eq={:.2} stable=({},{}) curves={}",
                r.label, r.hour, r.a, r.b, r.daily_eq_hours, r.stable_a, r.stable_b, r.mood_curves.len()
            );
        }

        assert!(out.ok, "Solve failed: {:?}", out.error);
        assert!(out.verified, "Verification failed: {:?}", out.verification_notes);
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
            "With 6 +16% operators including 米米诺, center should reach +48% / +48%"
        );
        assert_eq!(center.hour, 12, "Symmetric +48% / +48% center should use 12h / 12h");
        let cd = out.clue_distribution.as_ref().unwrap();
        assert!(!cd.clue7_boosted, "Clue 7 should NOT be boosted in Balanced16 mode!");
        assert!(out.production.total_exp_sanity > 90.0);
        // Verify every room has exact 24h mood curves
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
            priority: vec![Category::Clue, Category::OpExp, Category::WpExp, Category::Grow],
            objective: ObjectiveMode::Lexicographic,
            weights: ObjectiveWeights::default(),
            assist: true,
            clue_policy: CluePolicy::default(),
            locks: vec![],
            max_nodes: 2_000_000,
        };

        let t0 = Instant::now();
        let out = solver::solve(&input);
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
                println!("  Assist on {}: {} pts shift {} cycle={:?}", r.label, ap.points, ap.shift, ap.cycle);
            }
        }
        assert!(out.ok);
        assert!(out.verified);
    }

    #[test]
    fn test_clue_snipe_zero_loss_frees_center_ops_and_strong_snipe_boosts_target() {
        let ops = load_real_operators();
        // 1) Zero-loss snipe for Clues 1 & 2: Center should free 阿列什(1) & 艾维文娜(2) using 卡契尔(+12%)!
        let zero_loss_in = SolveInput {
            operators: ops.clone(),
            levels: FacilityLevels { center: 5, mfg1: 3, mfg2: 3, grow: 3, guest: 3 },
            mfg: [MfgKind::OpExp, MfgKind::WpExp],
            grow: GrowAllocation { crystal: 9, fungus: 0, mineral: 0 },
            priority: vec![Category::Clue, Category::OpExp, Category::WpExp, Category::Grow],
            objective: ObjectiveMode::Lexicographic,
            weights: ObjectiveWeights::default(),
            assist: false,
            clue_policy: CluePolicy {
                mode: ClueBalanceMode::Balanced16,
                weights: [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0],
                speed_tolerance: 0.0,
                snipe_clues: vec![1, 2],
                snipe_mode: ClueSnipeMode::ZeroLoss,
            },
            locks: vec![],
            max_nodes: 2_000_000,
        };
        let zl = solver::solve(&zero_loss_in);
        assert!(zl.ok && zl.verified);
        let zl_guest = zl.rooms.iter().find(|r| r.room_key == "guest").unwrap();
        let zl_center = zl.center.as_ref().unwrap();
        println!(
            "ZeroLoss snipe [1,2]: center=({}+{}) A={:?} B={:?} | guest A={:?} B={:?} eq={:.2} | sanity={:.2}",
            zl_center.recovery_a, zl_center.recovery_b, zl_center.a, zl_center.b,
            zl_guest.a, zl_guest.b, zl_guest.daily_eq_hours, zl.production.total_exp_sanity
        );
        // Zero production loss: still full 95.72 sanity and 95.04 clue eq hours!
        assert!((zl.production.total_exp_sanity - 95.72).abs() < 0.05);
        assert!((zl_guest.daily_eq_hours - 95.04).abs() < 0.05);
        let zl_boosters: Vec<u8> = zl.clue_distribution.as_ref().unwrap().active_boosters.iter().map(|b| b.clue_index).collect();
        assert!(zl_boosters.contains(&1) && zl_boosters.contains(&2), "Should include both Clue 1 & Clue 2 boosters, got {:?}", zl_boosters);

        // 2) Strong snipe for Clue 4 (余烬): puts 余烬 in Reception Room's long shift and dramatically boosts Clue 4!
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
        let st = solver::solve(&strong_in);
        assert!(st.ok && st.verified);
        let st_guest = st.rooms.iter().find(|r| r.room_key == "guest").unwrap();
        let st_c4 = st.clue_distribution.as_ref().unwrap().per_clue[3];
        let zl_c4 = zl.clue_distribution.as_ref().unwrap().per_clue[3];
        println!(
            "Strong snipe [4]: guest h={} A={:?} B={:?} eq={:.2} | clue4: {:.3} -> {:.3} (+{:.1}%) | sanity={:.2}",
            st_guest.hour, st_guest.a, st_guest.b, st_guest.daily_eq_hours,
            zl_c4, st_c4, (st_c4 / zl_c4 - 1.0) * 100.0, st.production.total_exp_sanity
        );
        assert!(st_c4 > zl_c4 * 1.35, "Strong snipe should boost Clue 4 by >35%");
    }
}
