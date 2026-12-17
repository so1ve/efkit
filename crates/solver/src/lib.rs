pub mod combat;
pub mod physics;
pub mod solver;
pub mod types;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn solve_combat_json(input_json: &str) -> String {
    let parsed: Result<combat::CombatSolveRequest, _> = serde_json::from_str(input_json);
    let out = match parsed {
        Ok(req) => combat::solve_combat(&req),
        Err(err) => combat::CombatSolveResponse {
            ok: false,
            error: Some(format!("战斗求解参数解析失败: {err}")),
            equip_ids_by_slot: vec![],
            timeline: None,
            total_damage: 0.0,
            dps: 0.0,
            burst_damage: 0.0,
            duration_seconds: 0.0,
            sims_evaluated: 0,
            nodes_visited: 0,
        },
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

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

    #[test]
    fn test_combat_gear_and_beam_search_via_public_json_api() {
        let mk_panel = |atk: f64, chg: f64, cost: f64, suit: u8, will_stance: bool, wpn: u8| {
            serde_json::json!({
                "base_atk_total": atk / 1.5,
                "permanent_atk_pct": 0.5,
                "flat_atk": 0.0,
                "ability_atk_scalar": 0.0,
                "panel_atk": atk,
                "wisd": if will_stance { 320.0 } else { 580.0 },
                "will": if will_stance { 680.0 } else { 260.0 },
                "crit_rate": 0.15,
                "crit_dmg": 0.50,
                "ult_charge_eff": chg,
                "effective_ult_cost": cost / chg,
                "arts_intensity": 80.0,
                "combo_cd_reduction": 0.0,
                "poise_bonus": 0.0,
                "broken_dmg_bonus": 0.0,
                "normal_atk_bonus": 0.0,
                "battle_dmg_bonus": 0.25,
                "combo_dmg_bonus": 0.35,
                "ult_dmg_bonus": 0.35,
                "all_skill_bonus": 0.0,
                "all_dmg_bonus": 0.0,
                "spell_dmg_bonus": 0.20,
                "elem_dmg_bonus": [0.0, 0.0, 0.0, 0.35, 0.20],
                "suit_code": suit,
                "suit_val1": 0.16,
                "suit_val2": 0.35,
                "suit_dur": 15.0,
                "stance_is_will": will_stance,
                "wpn_code": wpn,
                "wpn_vals": [0.30, 0.16, 0.12, 0.16, 0.0, 0.0, 0.0, 0.0]
            })
        };

        let mk_slot = |name: &str,
                       op_code: u8,
                       elem: u8,
                       role: u8,
                       b_rule: u8,
                       tags: u32,
                       skills: serde_json::Value,
                       cur_idx: usize,
                       cands: serde_json::Value| {
            serde_json::json!({
                "name": name,
                "op_code": op_code,
                "element": elem,
                "role": role,
                "battle_rule": b_rule,
                "ult_rule": 0,
                "potential": 0,
                "level": 90,
                "battle_tags_mask": tags,
                "skills": skills,
                "current_cand_idx": cur_idx,
                "candidates": cands
            })
        };

        let s0 = mk_slot(
            "祀",
            1,
            3,
            1,
            0,
            4,
            serde_json::json!({
                "attack_mult": 3.2,
                "attack_poise": 16.0,
                "attack_atb": 20.0,
                "battle_mult": 1.5,
                "jsspsi_ink_rate": 0.16,
                "combo_base_cd": 14.0,
                "combo_mult": 9.77,
                "combo_poise": 12.0,
                "combo_usp": 15.0,
                "jsspsi_combo_base_mult": 4.97,
                "jsspsi_combo_per_layer_mult": 1.20,
                "ult_base_cost": 90.0,
                "ult_cd": 15.0,
                "ult_mult": 7.5,
                "jsspsi_amp": 0.36
            }),
            1,
            serde_json::json!([
                { "equip_ids": ["b_off", "h_off", "e1_off", "e2_off"], "charge_piece_mask": 0, "panel": mk_panel(4600.0, 1.000, 90.0, 2, false, 7) },
                { "equip_ids": ["b_chg", "h_chg", "e1_chg", "e2_chg"], "charge_piece_mask": 15, "panel": mk_panel(3800.0, 1.464, 90.0, 9, false, 7) }
            ]),
        );
        let s1 = mk_slot(
            "别礼",
            2,
            3,
            0,
            0,
            4,
            serde_json::json!({
                "attack_phys": true,
                "attack_mult": 4.2,
                "attack_poise": 20.0,
                "attack_atb": 19.0,
                "battle_mult": 4.8,
                "lastrite_sp_return": 30.0,
                "lastrite_usp": 16.0,
                "combo_base_cd": 12.0,
                "combo_mult": 8.4,
                "combo_poise": 12.0,
                "combo_usp": 70.0,
                "lastrite_combo_usp_base": 40.0,
                "lastrite_combo_usp_per_layer": 15.0,
                "lastrite_combo_base_mult": 4.8,
                "lastrite_combo_per_layer_mult": 3.6,
                "ult_base_cost": 240.0,
                "ult_cd": 20.0,
                "ult_mult": 24.0
            }),
            1,
            serde_json::json!([
                { "equip_ids": ["lr_b_off", "lr_h_off", "lr_e1_off", "lr_e2_off"], "charge_piece_mask": 0, "panel": mk_panel(5100.0, 1.000, 240.0, 4, false, 9) },
                { "equip_ids": ["lr_b_chg", "lr_h_chg", "lr_e1_chg", "lr_e2_chg"], "charge_piece_mask": 3, "panel": mk_panel(4300.0, 1.246, 240.0, 4, false, 9) }
            ]),
        );
        let s2 = mk_slot(
            "汤汤",
            3,
            3,
            1,
            0,
            4,
            serde_json::json!({
                "attack_mult": 3.0,
                "attack_poise": 14.0,
                "attack_atb": 18.0,
                "battle_mult": 7.8,
                "tang_water_mult": 2.7,
                "tang_tornado_mult": 4.5,
                "tang_vuln_1": 0.10,
                "tang_vuln_2": 0.15,
                "combo_base_cd": 12.0,
                "combo_mult": 3.6,
                "combo_poise": 12.0,
                "combo_usp": 12.0,
                "ult_base_cost": 80.0,
                "ult_cd": 15.0,
                "ult_mult": 4.8,
                "tang_field_mult": 4.8,
                "tang_natural_wave_mult": 6.0,
                "tang_plunge_wave_mult": 10.5
            }),
            1,
            serde_json::json!([
                { "equip_ids": ["tt_b_off", "tt_h_off", "tt_e1_off", "tt_e2_off"], "charge_piece_mask": 0, "panel": mk_panel(4500.0, 1.000, 80.0, 3, false, 10) },
                { "equip_ids": ["tt_b_chg", "tt_h_chg", "tt_e1_chg", "tt_e2_chg"], "charge_piece_mask": 3, "panel": mk_panel(3900.0, 1.246, 80.0, 9, false, 10) }
            ]),
        );
        let s3 = mk_slot(
            "诀",
            4,
            4,
            3,
            2,
            8,
            serde_json::json!({
                "attack_mult": 2.8,
                "attack_poise": 14.0,
                "attack_atb": 18.0,
                "battle_mult": 4.5,
                "jue_wisd_battle_mult": 7.5,
                "jue_will_battle_mult": 4.5,
                "combo_base_cd": 18.0,
                "combo_mult": 3.0,
                "combo_poise": 12.0,
                "combo_usp": 10.0,
                "jue_prison_det_mult": 9.3,
                "jue_touch_mult": 1.2,
                "jue_boom_mult": 1.8,
                "ult_base_cost": 120.0,
                "ult_cd": 15.0,
                "ult_mult": 2.7,
                "jue_cluster_mult": 5.4,
                "jue_p2_wisd_mult": 21.6,
                "jue_p2_will_mult": 5.4
            }),
            0,
            serde_json::json!([
                { "equip_ids": ["jue_b_off", "jue_h_off", "jue_e1_off", "jue_e2_off"], "charge_piece_mask": 0, "panel": mk_panel(3900.0, 1.000, 120.0, 1, true, 5) },
                { "equip_ids": ["jue_b_chg", "jue_h_chg", "jue_e1_chg", "jue_e2_chg"], "charge_piece_mask": 15, "panel": mk_panel(3400.0, 1.464, 120.0, 9, true, 5) }
            ]),
        );

        let mk_req = |mode: &str, cur_idxs: [usize; 4]| {
            let mut slots = [s0.clone(), s1.clone(), s2.clone(), s3.clone()];
            for i in 0..4 {
                slots[i]["current_cand_idx"] = serde_json::json!(cur_idxs[i]);
            }
            serde_json::json!({
                "mode": mode,
                "start_mode": "cold",
                "horizon_seconds": 0.0,
                "charge_rounds": 3,
                "main_control_slot": 0,
                "primary_carry_slot": 1,
                "max_resistance": 90.0,
                "beam_width": 48,
                "target": {
                    "def": 100.0,
                    "poise": 300.0,
                    "break_atb": 100.0,
                    "res": [0.0, 0.0, 0.0, 0.0, 0.0]
                },
                "micro": {
                    "liino_toggle_charge": true,
                    "jue_prison_pull_and_detonate": true,
                    "tang_plunge_detonate": true,
                    "jsspsi_ink_soul_detonate": true,
                    "sweetpie_field_pickup": true,
                    "early_bomb_and_derived_tech": true
                },
                "slots": slots
            })
        };

        let t0 = Instant::now();
        let gear_raw = solve_combat_json(&mk_req("optimize_gear", [1, 1, 1, 0]).to_string());
        let gear_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let gear_resp: serde_json::Value = serde_json::from_str(&gear_raw).unwrap();
        assert_eq!(gear_resp["ok"], true, "optimize_gear failed: {gear_raw}");
        assert_eq!(gear_resp["equip_ids_by_slot"][0][0], "b_off");
        assert_eq!(gear_resp["equip_ids_by_slot"][1][0], "lr_b_off");
        assert_eq!(gear_resp["equip_ids_by_slot"][2][0], "tt_b_off");
        assert_eq!(gear_resp["equip_ids_by_slot"][3][0], "jue_b_chg");
        assert!(gear_resp["timeline"].is_null());

        let t1 = Instant::now();
        let beam_raw =
            solve_combat_json(&mk_req("beam_search_rotation", [0, 0, 0, 1]).to_string());
        let beam_ms = t1.elapsed().as_secs_f64() * 1000.0;
        let beam_resp: serde_json::Value = serde_json::from_str(&beam_raw).unwrap();
        println!(
            "Rust combat gear ({:.2} ms, sims={}) + beam ({:.2} ms, nodes={}) | dmg={:.0} | dps={:.0}",
            gear_ms,
            gear_resp["sims_evaluated"],
            beam_ms,
            beam_resp["nodes_visited"],
            beam_resp["total_damage"].as_f64().unwrap_or(0.0),
            beam_resp["dps"].as_f64().unwrap_or(0.0)
        );
        assert_eq!(beam_resp["ok"], true, "beam_search_rotation failed: {beam_raw}");
        let tl = beam_resp["timeline"].as_array().unwrap();
        assert!(!tl.is_empty(), "Beam search should return a valid timeline");
        assert!(beam_resp["total_damage"].as_f64().unwrap() > 1_500_000.0);
    }
}
