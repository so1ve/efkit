pub mod combat;
pub mod physics;
pub mod solver;
pub mod types;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn init_combat_catalog_json(raw_catalog_json: &str) -> String {
    match combat::init_catalog(raw_catalog_json) {
        Ok(()) => "{\"ok\":true}".to_string(),
        Err(e) => {
            let escaped = e.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{{\"ok\":false,\"error\":\"{escaped}\"}}")
        }
    }
}

#[wasm_bindgen]
pub fn compute_combat_panels_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::ComputePanelsRequest>(input_json) {
        Ok(req) => combat::compute_panels(&req),
        Err(err) => combat::api::ComputePanelsResponse {
            ok: false,
            error: Some(format!("面板请求解析失败: {err}")),
            panels: Vec::new(),
            derived_policies: Vec::new(),
            resolved_roles: Vec::new(),
            palette_by_slot: Vec::new(),
        },
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn solve_combat_v2_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatSolveV2Request>(input_json) {
        Ok(req) => combat::solve_v2(&req),
        Err(err) => {
            combat::api::CombatSolveV2Response::err(format!("V2战斗求解参数解析失败: {err}"))
        }
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn combat_solve_session_start_json(session_id: u32, input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatSolveV2Request>(input_json) {
        Ok(req) => combat::solve_session_start(session_id, &req),
        Err(err) => combat::plan::solve::CoordinatorStepWire::err(format!(
            "V2分片会话参数解析失败: {err}"
        )),
    };
    serde_json::to_string(&out)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"done\":true,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn combat_solve_session_resume_json(session_id: u32, results_json: &str) -> String {
    let out =
        match serde_json::from_str::<Vec<combat::plan::solve::SolveShardResult>>(results_json) {
            Ok(results) => combat::solve_session_resume(session_id, results),
            Err(err) => combat::plan::solve::CoordinatorStepWire::err(format!(
                "V2分片结果解析失败: {err}"
            )),
        };
    serde_json::to_string(&out)
        .unwrap_or_else(|e| format!("{{\"ok\":false,\"done\":true,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn combat_seed_worker_env_json(session_id: u32, input_json: &str) -> String {
    let res = serde_json::from_str::<combat::api::CombatSolveV2Request>(input_json)
        .map_err(|e| format!("Worker请求解析失败: {e}"))
        .and_then(|req| combat::seed_worker_solve_env(session_id, &req));
    match res {
        Ok(()) => "{\"ok\":true}".to_string(),
        Err(e) => {
            let escaped = e.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{{\"ok\":false,\"error\":\"{escaped}\"}}")
        }
    }
}

#[wasm_bindgen]
pub fn combat_exec_solve_shard_json(session_id: u32, task_json: &str) -> String {
    let res = serde_json::from_str::<combat::plan::solve::SolveShardTask>(task_json)
        .map_err(|e| format!("分片任务解析失败: {e}"))
        .and_then(|task| combat::exec_worker_solve_shard(session_id, &task));
    match res {
        Ok(out) => serde_json::to_string(&out)
            .unwrap_or_else(|e| format!("{{\"error\":\"分片序列化失败: {e}\"}}")),
        Err(e) => {
            let escaped = e.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{{\"error\":\"{escaped}\"}}")
        }
    }
}

#[wasm_bindgen]
pub fn replay_combat_v2_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatReplayV2Request>(input_json) {
        Ok(req) => combat::replay_v2(&req),
        Err(err) => {
            combat::api::CombatReplayV2Response::err(format!("V2手排回放参数解析失败: {err}"))
        }
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn compute_combat_tables_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatTablesV2Request>(input_json) {
        Ok(req) => combat::compute_tables_v2(&req),
        Err(err) => combat::api::CombatTablesV2Response::err(format!("V2拉表参数解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn solve_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<types::SolveInput>(input_json) {
        Ok(input) => solver::solve(&input),
        Err(err) => types::SolveOutput::err(format!("输入参数解析失败: {err}")),
    };

    serde_json::to_string(&out).unwrap_or_else(|e| format!("{{\"ok\":false,\"error\":\"{e}\"}}"))
}

#[wasm_bindgen]
pub fn evaluate_manual_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<types::EvaluateInput>(input_json) {
        Ok(input) => solver::evaluate_manual(&input),
        Err(err) => types::SolveOutput::err(format!("手动方案解析失败: {err}")),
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
                        if (1..=7).contains(&c) && t > op.clue_tier {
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
        assert_eq!(
            ops.len(),
            35,
            "Should include all 35 schedulable operators including 小刻 & 米米诺"
        );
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
                r.label,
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
            "With 6 +16% operators including 米米诺, center should reach +48% / +48%"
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
            priority: vec![
                Category::Clue,
                Category::OpExp,
                Category::WpExp,
                Category::Grow,
            ],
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
                println!(
                    "  Assist on {}: {} pts shift {} cycle={:?}",
                    r.label, ap.points, ap.shift, ap.cycle
                );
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
            zl_center.recovery_a,
            zl_center.recovery_b,
            zl_center.a,
            zl_center.b,
            zl_guest.a,
            zl_guest.b,
            zl_guest.daily_eq_hours,
            zl.production.total_exp_sanity
        );
        // Zero production loss: still full 95.72 sanity and 95.04 clue eq hours!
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
    fn test_v2_all_36_operators_registered_and_compile() {
        let cat = combat::catalog::global_catalog().expect("load embedded combat-catalog.json");
        assert_eq!(
            combat::operators::REGISTERED_CHAR_IDS.len(),
            36,
            "All 36 operators must have dedicated Rust modules"
        );
        for (name, op) in &cat.raw.operators {
            let idx = combat::operators::find_op_idx_by_char_id(&op.id)
                .unwrap_or_else(|| panic!("Missing Rust module for {} ({})", name, op.id));
            let eqs = [
                cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
                cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
                cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
                cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
            ];
            let slot = combat::api::SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: op
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: eqs,
                equip_forge: 3,
                role_intent: combat::api::RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            };
            let resp =
                combat::compute_panels(&combat::api::ComputePanelsRequest { squad: vec![slot] });
            assert!(resp.ok, "Panel computation failed for {name}");
            let panel = resp.panels[0].as_ref().expect("panel present");
            assert!(panel.panel_atk > 500.0, "Unexpected panel_atk for {name}");
            let _ = idx;
        }
    }

    #[test]
    fn test_v2_ice_team_three_tiers_single_combo_and_multi_slash_coverage() {
        use combat::api::*;

        let cat = combat::catalog::global_catalog().unwrap();
        let default_eqs = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let mk_op = |name: &str| {
            let op = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: op
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: default_eqs.clone(),
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };

        let squad = vec![mk_op("别礼"), mk_op("祀"), mk_op("汤汤"), mk_op("诀")];
        let target = TargetInput {
            enemy_id: cat.raw.enemies[0].id.clone(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };

        let solve_req = CombatSolveV2Request {
            squad: squad.clone(),
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 45.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: Vec::new(),
            pinned_program: None,
        };
        let raw_json = solve_combat_v2_json(&serde_json::to_string(&solve_req).unwrap());
        let resp: CombatSolveV2Response = serde_json::from_str(&raw_json).unwrap();
        assert!(resp.ok, "solve_v2 failed: {:?}", resp.error);
        assert_eq!(resp.tiers.len(), 3);

        let std_tier = &resp.tiers[1];
        assert_eq!(std_tier.tier, TierKey::Standard);
        assert!(
            std_tier.feasible,
            "Standard tier must be feasible: {:?} | charge={:?} | cues={:?}",
            std_tier.infeasible_reason,
            std_tier.charge_by_slot,
            std_tier
                .cues
                .iter()
                .map(|c| (&c.operator_name, &c.action_label, &c.blocked_reason))
                .collect::<Vec<_>>()
        );
        assert!(
            std_tier.elapsed_ms > std_tier.combat_ms + 2_000,
            "Dual clock must account for ultimate cutscene stops (elapsed={}, combat={})",
            std_tier.elapsed_ms,
            std_tier.combat_ms
        );
        assert!(
            std_tier.total_damage > 1_800_000.0,
            "Ice team 0+1 sustained cycle damage too low: {}",
            std_tier.total_damage
        );
        assert!(
            std_tier.charge_repeat_count <= 4,
            "Ice team 0+1 cycle should complete within <=4 charge rounds, got {}",
            std_tier.charge_repeat_count
        );
        assert!(
            resp.tiers[2].elapsed_dps + 1.0 >= resp.tiers[1].elapsed_dps
                && resp.tiers[1].elapsed_dps + 1.0 >= resp.tiers[0].elapsed_dps,
            "Expected Limit >= Standard >= Easy DPS, got Easy={}, Std={}, Limit={}",
            resp.tiers[0].elapsed_dps,
            resp.tiers[1].elapsed_dps,
            resp.tiers[2].elapsed_dps
        );
        assert!(
            !std_tier.multi_lane.controller_chains.is_empty(),
            "Controller bottom-lane normal attack chain must run continuously"
        );
        assert!(
            std_tier.cues.iter().all(|c| c.blocked_reason.is_none()),
            "Synthesized rotation must have 0 blocked cues"
        );

        // Check all 3 distinct slashes of 别礼 临终别礼 exist and have 0 missed coverages!
        let lastrite_slashes: Vec<&HitTickReport> = std_tier
            .multi_lane
            .hits
            .iter()
            .filter(|h| h.operator_name == "别礼" && h.label.starts_with("临终别礼 第"))
            .collect();
        assert_eq!(
            lastrite_slashes.len(),
            3,
            "别礼 Ult must emit 3 distinct post-cutscene slash impacts"
        );
        assert!(
            lastrite_slashes[2].combat_ms > lastrite_slashes[0].combat_ms + 1_200,
            "Slash 3 must occur >1.2s after Slash 1"
        );
        for sl in &lastrite_slashes {
            assert!(
                sl.missed_coverages.is_empty(),
                "Slash {} dropped coverage: {:?}",
                sl.label,
                sl.missed_coverages
            );
        }

        // Verify strict single-instance combo consumption:
        // Manual sequence trying to cast 祀 成竹在胸 TWICE off a SINGLE 噬冬 Cryo consume after 谁都不许扫兴 -20s CD MUST block the 2nd 成竹在胸!
        let fake_double_prog = vec![
            ProgramInstruction {
                id: "m1".into(),
                slot: 2,
                operator_id: String::new(),
                operator_name: "汤汤".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::Opener,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m2".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::Opener,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m3".into(),
                slot: 2,
                operator_id: String::new(),
                operator_name: "汤汤".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::Opener,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m4".into(),
                slot: 0,
                operator_id: String::new(),
                operator_name: "别礼".into(),
                action: InstructionActionKind::Combo,
                form_id: Some("combo".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m5".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Combo,
                form_id: Some("combo".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m6".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "m7".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Combo,
                form_id: Some("combo".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ];
        let mut fake_squad = squad.clone();
        // Put 祀 in slot 0 so her Ult reduces her own CD by -20s to test prompt exhaustion directly!
        fake_squad.swap(0, 1);
        let replay = combat::replay_v2(&CombatReplayV2Request {
            squad: fake_squad,
            target: target.clone(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 0.0,
            main_control_operator_id: String::new(),
            main_control_operator: "别礼".into(),
            program: fake_double_prog,
            benchmark_program: None,
        });
        let r_rep = replay.report.unwrap();
        assert!(
            r_rep.cues[4].blocked_reason.is_none(),
            "1st 成竹在胸 after 噬冬 should succeed: {:?}",
            r_rep.cues[4].blocked_reason
        );
        assert!(
            r_rep.cues[6].blocked_reason.is_some(),
            "2nd 成竹在胸 without a new Cryo/Fire consume MUST be blocked even after CD reset!"
        );

        // Theorycraft tables check
        let tbl = combat::compute_tables_v2(&CombatTablesV2Request {
            squad,
            target,
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            main_control_operator_id: std_tier.main_control_operator_id.clone(),
            main_control_operator: std_tier.main_control_operator.clone(),
            focus_slot: 0,
            program: std_tier.program.clone(),
        });
        assert!(tbl.ok);
        assert!(!tbl.charge_rows.is_empty());
        assert!(!tbl.weapon_rows.is_empty());
        assert!(!tbl.suit_rows.is_empty());
        assert_eq!(tbl.potential_rows.len(), 7);
    }

    #[test]
    fn test_v2_multi_archetype_offmeta_and_physical_teams() {
        use combat::api::*;

        let cat = combat::catalog::global_catalog().unwrap();
        let default_eqs = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let mk_op = |name: &str, wpn_override: Option<&str>, role: RoleIntent| {
            let op = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: wpn_override
                    .map(String::from)
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: default_eqs.clone(),
                equip_forge: 3,
                role_intent: role,
                weapon_locked: wpn_override.is_some(),
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let target = TargetInput {
            enemy_id: cat.raw.enemies[0].id.clone(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };

        // 1. Fire + Off-meta J.E.T. 小刻 (`wpn_lance_0011`) + PureSupport 狼卫 (must NOT steal Fire stacks!)
        let jet_wpn_id = cat
            .raw
            .weapons
            .values()
            .find(|w| w.skills.last().is_some_and(|s| s.id == "sk_wpn_lance_0011"))
            .map(|w| w.id.as_str())
            .unwrap();
        let fire_squad = vec![
            mk_op("莱万汀", None, RoleIntent::PrimaryCore),
            mk_op("小刻", Some(jet_wpn_id), RoleIntent::Auto),
            mk_op("狼卫", None, RoleIntent::PureSupport),
            mk_op("艾尔黛拉", None, RoleIntent::PureSupport),
        ];
        let fire_resp = combat::solve_v2(&CombatSolveV2Request {
            squad: fire_squad,
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        assert!(fire_resp.ok);
        let fire_std = &fire_resp.tiers[1];
        assert!(
            fire_std.feasible,
            "Fire tier must be feasible: {:?} | charge={:?} | cues={:?}",
            fire_std.infeasible_reason,
            fire_std.charge_by_slot,
            fire_std
                .cues
                .iter()
                .map(|c| (&c.operator_name, &c.action_label, &c.blocked_reason))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            fire_std.resolved_roles[1].resolved,
            ResolvedRole::SubCore,
            "Locked J.E.T. on 小刻 must auto-resolve to SubCore"
        );
        assert!(
            fire_std
                .cues
                .iter()
                .all(|c| !(c.operator_name == "狼卫" && c.form_id == "battle_consume")),
            "PureSupport 狼卫 must never steal reactions via consuming battle skill"
        );

        // 2. Physical Team (`管理员 / 黎风 / 骏卫 / 陈千语`)
        let phys_squad = vec![
            mk_op("管理员", None, RoleIntent::Auto),
            mk_op("黎风", None, RoleIntent::Auto),
            mk_op("骏卫", None, RoleIntent::Auto),
            mk_op("陈千语", None, RoleIntent::Auto),
        ];
        let phys_resp = combat::solve_v2(&CombatSolveV2Request {
            squad: phys_squad,
            target,
            scenario: ScenarioMode::Timed,
            timed_seconds: 35.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: None,
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        assert!(phys_resp.ok);
        assert!(phys_resp.tiers[1].combat_ms <= 35_050);
        assert!(phys_resp.tiers[1].total_damage > 500_000.0);
    }

    #[test]
    fn test_v2_sparse_squad_derived_policies_strict_forms_audit_and_non_stacking_gear() {
        use combat::api::*;

        let cat = combat::catalog::global_catalog().unwrap();
        let default_eqs = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let mk_op = |name: &str| {
            if name.is_empty() {
                return SlotLoadoutInput {
                    operator_id: String::new(),
                    operator_name: String::new(),
                    level: 90,
                    elite: 4,
                    potential: 0,
                    skill_levels: [12, 12, 12, 12],
                    weapon_id: String::new(),
                    weapon_level: 90,
                    weapon_ranks: [9, 9, 4],
                    equip_ids: default_eqs.clone(),
                    equip_forge: 3,
                    role_intent: RoleIntent::Auto,
                    weapon_locked: false,
                    equip_locked: [false; 4],
                    locked_suit_id: None,
                    extra_atk_pct: 0.0,
                    extra_elem_dmg: 0.0,
                    extra_crit_rate: 0.0,
                    extra_crit_dmg: 0.0,
                    extra_ult_charge: 0.0,
                    extra_arts_intensity: 0.0,
                };
            }
            let op = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: op
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: default_eqs.clone(),
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let target = TargetInput {
            enemy_id: cat.raw.enemies[0].id.clone(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };

        // 1. Sparse 3-operator squad with empty slot 02 (`[祀, "", 别礼, 汤汤]`): must not panic and must preserve slots 0, 2, 3!
        let sparse_squad = vec![mk_op("祀"), mk_op(""), mk_op("别礼"), mk_op("汤汤")];
        let sparse_res = combat::solve_v2(&CombatSolveV2Request {
            squad: sparse_squad.clone(),
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::WeaponsAndEquips,
            pinned_main_control: Some("别礼".to_string()),
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        assert!(sparse_res.ok, "sparse solve failed: {:?}", sparse_res.error);
        let sp_std = &sparse_res.tiers[1];
        assert_eq!(
            sp_std.main_control_slot, 2,
            "Pinned 别礼 in formation slot 03 must report main_control_slot == 2"
        );
        for span in &sp_std.multi_lane.actor_spans {
            assert_ne!(
                span.slot, 1,
                "Empty formation slot 1 must have no actor spans"
            );
        }
        for inst in &sp_std.program {
            assert_ne!(
                inst.slot, 1,
                "Empty formation slot 1 must have no program instructions"
            );
        }

        // 2. Derived action policies (`liino_toggle`, `sweetpie_pickup`, `camille_hunt`, `mimino_unit_detonate`) genuinely toggle!
        let nat_squad = vec![mk_op("提弗洛斯"), mk_op("小刻"), mk_op("诀"), mk_op("梨诺")];
        let nat_prefer = combat::solve_v2(&CombatSolveV2Request {
            squad: nat_squad.clone(),
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: vec![
                DerivedPolicyEntry {
                    key: "liino_toggle".into(),
                    mode: DerivedMovePolicyMode::Prefer,
                },
                DerivedPolicyEntry {
                    key: "kay_pickup".into(),
                    mode: DerivedMovePolicyMode::Prefer,
                },
            ],
            pinned_program: None,
        });
        assert!(nat_prefer.ok);
        let nat_std = &nat_prefer.tiers[1];
        assert!(
            nat_std.cues.iter().any(|c| c.form_id == "liino_cancel"),
            "Prefer liino_toggle must weave liino_cancel"
        );
        assert!(
            nat_std
                .cues
                .iter()
                .any(|c| c.action == InstructionActionKind::Pickup),
            "Prefer sweetpie_pickup must weave Pickup"
        );

        let nat_forbid = combat::solve_v2(&CombatSolveV2Request {
            squad: nat_squad,
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: vec![
                DerivedPolicyEntry {
                    key: "liino_toggle".into(),
                    mode: DerivedMovePolicyMode::Forbid,
                },
                DerivedPolicyEntry {
                    key: "kay_pickup".into(),
                    mode: DerivedMovePolicyMode::Forbid,
                },
            ],
            pinned_program: None,
        });
        for t in &nat_forbid.tiers {
            assert!(
                t.cues
                    .iter()
                    .all(|c| c.form_id != "liino_cancel"
                        && c.action != InstructionActionKind::Pickup),
                "Forbid must eliminate liino_cancel and Pickup across all tiers"
            );
        }

        let fire_cam_squad = vec![mk_op("莱万汀"), mk_op("祀"), mk_op("卡缪"), mk_op("诀")];
        let fire_cam = combat::solve_v2(&CombatSolveV2Request {
            squad: fire_cam_squad,
            target: target.clone(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: vec![DerivedPolicyEntry {
                key: "camille_hunt".into(),
                mode: DerivedMovePolicyMode::Prefer,
            }],
            pinned_program: None,
        });
        assert!(
            fire_cam.tiers[1]
                .cues
                .iter()
                .any(|c| c.form_id == "camille_hunt"),
            "camille_hunt must be synthesized after 卡缪 Ultimate"
        );

        let mim_squad = vec![
            mk_op("弭弗"),
            mk_op("米米诺"),
            mk_op("骏卫"),
            mk_op("管理员"),
        ];
        let mim_res = combat::solve_v2(&CombatSolveV2Request {
            squad: mim_squad,
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            derived_policies: vec![DerivedPolicyEntry {
                key: "mimino_unit_detonate".into(),
                mode: DerivedMovePolicyMode::Prefer,
            }],
            pinned_program: None,
        });
        assert!(
            mim_res.tiers[1]
                .cues
                .iter()
                .any(|c| c.form_id == "mimino_cancel"),
            "Prefer mimino_unit_detonate must weave mimino_cancel"
        );

        // 3. Explicit manual derived forms without prerequisite state MUST block (never fall back to 100-SP base battle!)
        //    AND expired-before-press buffs/pools MUST flag coverage_warning & slack_ms == 0!
        let ice_squad = vec![mk_op("别礼"), mk_op("祀"), mk_op("汤汤"), mk_op("诀")];
        let manual_prog = vec![
            ProgramInstruction {
                id: "t1".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("si_ink_open".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::Opener,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "t2".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "t3".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "祀".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "t4".into(),
                slot: 0,
                operator_id: String::new(),
                operator_name: "别礼".into(),
                action: InstructionActionKind::Hold,
                form_id: None,
                cue: CueConditionKind::Immediate,
                cue_value: 0,
                hold_kind: Some(HoldKind::PoolSettle),
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "t5".into(),
                slot: 0,
                operator_id: String::new(),
                operator_name: "别礼".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ];
        let manual_rep = combat::replay_v2(&CombatReplayV2Request {
            squad: ice_squad.clone(),
            target: target.clone(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 0.0,
            main_control_operator_id: String::new(),
            main_control_operator: "别礼".into(),
            program: manual_prog,
            benchmark_program: None,
        })
        .report
        .unwrap();
        assert!(
            manual_rep.cues[0]
                .blocked_reason
                .as_deref()
                .is_some_and(|r| r.contains("笔意")),
            "ink_open without 笔意 must block instead of falling back to 河山共影: {:?}",
            manual_rep.cues[0]
        );
        assert!(
            manual_rep.cues[4].coverage_warning.is_some() && manual_rep.cues[4].slack_ms == 0,
            "Expired 笔意 & 流华增幅 before 临终别礼 MUST trigger coverage_warning & slack_ms == 0: {:?}",
            manual_rep.cues[4].coverage_warning
        );

        // Verify cinematic shift on active BuffCoverageSpan (`end_elapsed_ms - start_elapsed_ms > end_combat_ms - start_combat_ms`)
        let pool_span = manual_rep
            .multi_lane
            .buff_spans
            .iter()
            .find(|b| b.category == "pool")
            .expect("pool span recorded");
        assert!(
            (pool_span.end_elapsed_ms - pool_span.start_elapsed_ms)
                >= (pool_span.end_combat_ms - pool_span.start_combat_ms) + 1_300,
            "Active pool span must shift end_elapsed_ms across 祀 Ultimate cutscene: {:?}",
            pool_span
        );

        // 4. Short 6.0s Timed Challenge must respect 6.0s horizon instead of clamping to 10.0s!
        let short_timed = combat::solve_v2(&CombatSolveV2Request {
            squad: ice_squad,
            target: target.clone(),
            scenario: ScenarioMode::Timed,
            timed_seconds: 6.0,
            gear_scope: GearScope::LockedOnly,
            pinned_main_control: None,
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        assert!(short_timed.ok);
        assert!(
            short_timed.tiers[1].combat_ms <= 6_050,
            "6.0s Timed challenge must stop at ~6000ms combat clock, got {}",
            short_timed.tiers[1].combat_ms
        );

        // 5. Same-suit team aura (`suit_atb01` 拓荒) worn by 2 supports must NOT double-stack!
        let tuohuang_eqs: Vec<String> = [0usize, 1, 2]
            .into_iter()
            .map(|part| {
                cat.equips_by_part[part]
                    .iter()
                    .map(|&i| &cat.raw.t4_equips[i])
                    .find(|e| e.suit_id == "suit_atb01")
                    .unwrap()
                    .id
                    .clone()
            })
            .collect();
        let th4 = [
            tuohuang_eqs[0].clone(),
            tuohuang_eqs[1].clone(),
            tuohuang_eqs[2].clone(),
            default_eqs[3].clone(),
        ];
        let mut one_th_squad = vec![mk_op("莱万汀"), mk_op("卡缪"), mk_op("佩丽卡")];
        one_th_squad[1].equip_ids = th4.clone();
        let mut two_th_squad = one_th_squad.clone();
        two_th_squad[2].equip_ids = th4;
        let th_prog = vec![
            ProgramInstruction {
                id: "g1".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "卡缪".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "g2".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "卡缪".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("camille_hunt".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "g3".into(),
                slot: 2,
                operator_id: String::new(),
                operator_name: "佩丽卡".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "g4".into(),
                slot: 0,
                operator_id: String::new(),
                operator_name: "莱万汀".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ];
        // Equip 佩丽卡 with a skill-SP-recovering weapon or compare 2nd wearer of 拓荒 (`卡缪` + `小刻` both recovering SP!)
        let mut s1 = vec![mk_op("莱万汀"), mk_op("卡缪"), mk_op("小刻")];
        s1[1].equip_ids = one_th_squad[1].equip_ids.clone();
        let mut s2 = s1.clone();
        s2[2].equip_ids = one_th_squad[1].equip_ids.clone();
        let p_th = vec![
            ProgramInstruction {
                id: "p1".into(),
                slot: 1,
                operator_id: String::new(),
                operator_name: "卡缪".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "p2".into(),
                slot: 2,
                operator_id: String::new(),
                operator_name: "小刻".into(),
                action: InstructionActionKind::Ultimate,
                form_id: Some("ult".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
            ProgramInstruction {
                id: "p3".into(),
                slot: 0,
                operator_id: String::new(),
                operator_name: "莱万汀".into(),
                action: InstructionActionKind::Battle,
                form_id: Some("battle".into()),
                cue: CueConditionKind::OnReady,
                cue_value: 0,
                hold_kind: None,
                hold_ms: None,
                section: SectionKind::BurstPayoff,
                loop_round: 0,
            },
        ];
        let _ = th_prog;
        let rep1 = combat::replay_v2(&CombatReplayV2Request {
            squad: s1,
            target: target.clone(),
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 0.0,
            main_control_operator_id: String::new(),
            main_control_operator: "莱万汀".into(),
            program: p_th.clone(),
            benchmark_program: None,
        })
        .report
        .unwrap();
        let rep2 = combat::replay_v2(&CombatReplayV2Request {
            squad: s2,
            target,
            scenario: ScenarioMode::HotBurst,
            timed_seconds: 0.0,
            main_control_operator_id: String::new(),
            main_control_operator: "莱万汀".into(),
            program: p_th,
            benchmark_program: None,
        })
        .report
        .unwrap();
        let bd1 = rep1.cues[2].primary_breakdown.as_ref().unwrap();
        let bd2 = rep2.cues[2].primary_breakdown.as_ref().unwrap();
        assert!(
            (bd1.dmg_bonus_mult - bd2.dmg_bonus_mult).abs() < 1e-6,
            "Two wearers of 拓荒 must NOT double-stack team dmg bonus on 莱万汀 ({} vs {})",
            bd1.dmg_bonus_mult,
            bd2.dmg_bonus_mult
        );
    }

    #[test]
    fn test_v2_general_solver_invariants_and_gear_optimality() {
        use std::time::Instant;
        use combat::api::*;

        let cat = combat::catalog::global_catalog().unwrap();
        let default_eqs = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let mk_op = |name: &str, role: RoleIntent| {
            let op = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: op
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: default_eqs.clone(),
                equip_forge: 3,
                role_intent: role,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let target = TargetInput {
            enemy_id: cat.raw.enemies[0].id.clone(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };

        // Helper: exhaustively verify 0 single-piece swap misses across ALL 200 T4 gold equips
        let check_zero_1piece_misses = |label: &str,
                                        base_inputs: &[SlotLoadoutInput],
                                        tier: &TierSolutionReport,
                                        scenario: ScenarioMode|
         -> usize {
            let mut misses = 0usize;
            let mut solved_sq = base_inputs.to_vec();
            for gc in &tier.squad_loadout {
                let sidx = gc.slot as usize;
                if sidx < solved_sq.len() {
                    solved_sq[sidx].weapon_id = gc.weapon_id.clone();
                    solved_sq[sidx].equip_ids = gc.equip_ids.clone();
                }
            }
            let main_op = tier.main_control_operator.clone();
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
                        let rep = combat::replay_v2(&CombatReplayV2Request {
                            squad: trial_sq,
                            target: target.clone(),
                            scenario,
                            timed_seconds: 0.0,
                            main_control_operator_id: String::new(),
                            main_control_operator: main_op.clone(),
                            program: tier.program.clone(),
                            benchmark_program: None,
                        });
                        // Match Standard tier's 4.0% charge cushion (`tier_charge_cushion(Standard) == 0.04`)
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
                        if let Some(r) = rep.report
                            && r.feasible
                            && meets_std_cushion(&r)
                            && r.elapsed_dps > tier.elapsed_dps + 1.0
                        {
                            let g = r.elapsed_dps - tier.elapsed_dps;
                            if g > best_gain {
                                best_gain = g;
                                best_cand = format!(
                                    "{}({}) -> {}({}) (+{:.1}/s)",
                                    cat.equip_by_id(&orig_id).map(|e| e.name.as_str()).unwrap_or(&orig_id),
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
                            solved_sq[slot_idx].operator_name
                        );
                        misses += 1;
                    }
                }
            }
            misses
        };

        // 1. User's Screenshot Squad: `01 祀 [主控] + 02 汤汤 + 03 诀 + 04 梨诺` (Sustained)
        let user_squad_locked_jue = vec![
            mk_op("祀", RoleIntent::Auto),
            mk_op("汤汤", RoleIntent::Auto),
            mk_op("诀", RoleIntent::PrimaryCore),
            mk_op("梨诺", RoleIntent::Auto),
        ];
        let t0 = Instant::now();
        let res_locked = combat::solve_v2(&CombatSolveV2Request {
            squad: user_squad_locked_jue.clone(),
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: Some("祀".into()),
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        let ms_locked = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(res_locked.ok && ms_locked < 10_000.0, "solve took {ms_locked:.1}ms");
        let std_locked = &res_locked.tiers[1];
        println!(
            "[USER CASE Locked 主C 诀] {:.0}/s (limit {:.0}/s) in {:.0}ms | 汤汤 suit={:?} eq={:?} | 诀 stance={:?} suit={:?}",
            std_locked.elapsed_dps,
            res_locked.tiers[2].elapsed_dps,
            ms_locked,
            std_locked.panels[1].active_suit_name,
            std_locked.squad_loadout[1]
                .equip_ids
                .iter()
                .map(|id| cat.equip_by_id(id).map(|e| e.name.as_str()).unwrap_or(id))
                .collect::<Vec<_>>(),
            std_locked.panels[2].stance_id,
            std_locked.panels[2].active_suit_name,
        );
        println!(
            "  [USER CASE cues ({}s/{}ms)] {:?}",
            std_locked.elapsed_ms as f64 / 1000.0,
            std_locked.combat_ms,
            std_locked
                .cues
                .iter()
                .map(|c| format!("{}:{:?}({})@{:.1}s", c.operator_name, c.action, c.form_id, c.press_combat_ms as f64 / 1000.0))
                .collect::<Vec<_>>()
        );
        println!(
            "  [USER CASE charge] {:?}",
            std_locked
                .charge_by_slot
                .iter()
                .map(|c| format!("{}:act={:.3}/req={:.3}(casts={})", c.operator_name, c.actual_eff, c.required_eff, c.ult_casts))
                .collect::<Vec<_>>()
        );
        let user_misses = check_zero_1piece_misses("祀汤诀梨(锁诀)", &user_squad_locked_jue, std_locked, ScenarioMode::Sustained);
        assert_eq!(user_misses, 0, "User screenshot squad must have 0 single-piece misses!");

        let user_squad_auto = vec![
            mk_op("祀", RoleIntent::Auto),
            mk_op("汤汤", RoleIntent::Auto),
            mk_op("诀", RoleIntent::Auto),
            mk_op("梨诺", RoleIntent::Auto),
        ];
        let t0 = Instant::now();
        let res_auto = combat::solve_v2(&CombatSolveV2Request {
            squad: user_squad_auto,
            target: target.clone(),
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: Some("祀".into()),
            derived_policies: Vec::new(),
            pinned_program: None,
        });
        let ms_auto = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(res_auto.ok && ms_auto < 10_000.0, "auto solve took {ms_auto:.1}ms");
        let std_auto = &res_auto.tiers[1];
        println!(
            "[USER CASE Auto Roles] {:.0}/s (limit {:.0}/s) in {:.0}ms | roles={:?} | 汤汤 suit={:?} | 诀 stance={:?}",
            std_auto.elapsed_dps,
            res_auto.tiers[2].elapsed_dps,
            ms_auto,
            std_auto.resolved_roles.iter().map(|r| (&r.operator_name, r.resolved)).collect::<Vec<_>>(),
            std_auto.panels[1].active_suit_name,
            std_auto.panels[2].stance_id,
        );

        // 2. Representative Multi-Archetype Invariant Suite:
        //    - Strict `< 10s` per-solve latency budget
        //    - Exhaustive 0 single-piece swap misses across all 200 T4 gold equips
        //    - Monotonic `DPS(WeaponsAndEquips) >= DPS(KeepWeapons)`
        //    - Zero-adhoc gameplay weave discovery (提弗洛斯 aerial resets, 伊冯 mid-Ult freeze, 弭弗 post-Ult 追形/开天)
        let benchmark_cases: Vec<(&str, [&str; 4], ScenarioMode, f64)> = vec![
            ("提刻诀梨", ["提弗洛斯", "小刻", "诀", "梨诺"], ScenarioMode::Sustained, 80_000.0),
            ("伊汤赛诀", ["伊冯", "汤汤", "赛希", "诀"], ScenarioMode::Sustained, 40_000.0),
            ("莱祀卡诀", ["莱万汀", "祀", "卡缪", "诀"], ScenarioMode::Sustained, 65_000.0),
            ("祀汤诀梨", ["祀", "汤汤", "诀", "梨诺"], ScenarioMode::Sustained, 58_000.0),
            ("弭陈黎骏(热)", ["弭弗", "陈千语", "黎风", "骏卫"], ScenarioMode::HotBurst, 100_000.0),
        ];

        let mut total_1piece_misses = 0usize;
        let mut total_wpn_regressions = 0usize;
        let mut max_solve_ms = 0.0_f64;

        for (label, names, scen, min_expected_dps) in &benchmark_cases {
            let sq = vec![
                mk_op(names[0], RoleIntent::Auto),
                mk_op(names[1], RoleIntent::Auto),
                mk_op(names[2], RoleIntent::Auto),
                mk_op(names[3], RoleIntent::Auto),
            ];

            let tk = Instant::now();
            let rk = combat::solve_v2(&CombatSolveV2Request {
                squad: sq.clone(),
                target: target.clone(),
                scenario: *scen,
                timed_seconds: 0.0,
                gear_scope: GearScope::KeepWeapons,
                pinned_main_control: None,
                derived_policies: Vec::new(),
                pinned_program: None,
            });
            let ms_k = tk.elapsed().as_secs_f64() * 1000.0;

            let tw = Instant::now();
            let rw = combat::solve_v2(&CombatSolveV2Request {
                squad: sq.clone(),
                target: target.clone(),
                scenario: *scen,
                timed_seconds: 0.0,
                gear_scope: GearScope::WeaponsAndEquips,
                pinned_main_control: None,
                derived_policies: Vec::new(),
                pinned_program: None,
            });
            let ms_w = tw.elapsed().as_secs_f64() * 1000.0;
            max_solve_ms = max_solve_ms.max(ms_k).max(ms_w);

            assert!(rk.ok && rw.ok);
            let k_std = &rk.tiers[1];
            let w_std = &rw.tiers[1];
            let misses = check_zero_1piece_misses(label, &sq, k_std, *scen);
            total_1piece_misses += misses;
            if w_std.elapsed_dps + 1.0 < k_std.elapsed_dps {
                println!(
                    "  [WPN REGRESSION] {label}: Keep={:.0} > Wpn={:.0}",
                    k_std.elapsed_dps, w_std.elapsed_dps
                );
                total_wpn_regressions += 1;
            }
            println!(
                "[INVARIANT {label:<8}] Keep={:>7.0}/s ({ms_k:>4.0}ms) | Wpn={:>7.0}/s ({ms_w:>4.0}ms) | 1pc_miss={misses} | ctrl={}",
                k_std.elapsed_dps,
                w_std.elapsed_dps,
                k_std.main_control_operator
            );
            assert!(
                k_std.elapsed_dps >= *min_expected_dps,
                "{label} DPS {:.0} below expected floor {:.0}",
                k_std.elapsed_dps,
                min_expected_dps
            );
            assert!(
                ms_k < 10_000.0 && ms_w < 10_000.0,
                "{label} exceeded 10s budget: keep={ms_k:.0}ms wpn={ms_w:.0}ms"
            );
            if *label == "弭陈黎骏(热)" {
                assert!(
                    k_std
                        .cues
                        .iter()
                        .any(|c| c.form_id == "mifu_s2" || c.form_id == "mifu_s3"),
                    "弭弗 HotBurst must automatically weave post-Ult 追形/开天!"
                );
            }
        }

        assert_eq!(
            std_auto.panels[1].active_suit_id.as_deref(),
            Some("suit_attri01"),
            "汤汤 in 祀汤诀梨 must wear 碾骨 3件 (suit_attri01) rather than physical scatter"
        );
        println!(
            "=== SUMMARY: 1-piece misses = {total_1piece_misses}/20 | weapon regressions = {total_wpn_regressions}/5 | max_solve_ms = {max_solve_ms:.0}ms ==="
        );
        assert_eq!(total_1piece_misses, 0, "Expected 0 single-piece swap misses!");
        assert_eq!(total_wpn_regressions, 0, "Expected 0 WeaponsAndEquips < KeepWeapons regressions!");
    }

    #[test]
    fn test_v2_parallel_vs_serial_deterministic_parity() {
        use combat::api::*;

        let cat = combat::catalog::global_catalog().unwrap();
        let default_eqs = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let mk_op = |name: &str| {
            let op = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: op.id.clone(),
                operator_name: op.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: op
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| op.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: default_eqs.clone(),
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let target = TargetInput {
            enemy_id: cat.raw.enemies[0].id.clone(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };

        let cases = [
            (
                "祀汤诀梨(KeepWeapons)",
                vec![mk_op("祀"), mk_op("汤汤"), mk_op("诀"), mk_op("梨诺")],
                GearScope::KeepWeapons,
            ),
            (
                "庄佩诀梨(WeaponsAndEquips)",
                vec![mk_op("庄方宜"), mk_op("佩丽卡"), mk_op("诀"), mk_op("梨诺")],
                GearScope::WeaponsAndEquips,
            ),
        ];

        for (label, squad, gear_scope) in cases {
            let req = CombatSolveV2Request {
                squad,
                target: target.clone(),
                scenario: ScenarioMode::Sustained,
                timed_seconds: 0.0,
                gear_scope,
                pinned_main_control: None,
                derived_policies: Vec::new(),
                pinned_program: None,
            };
            let t_par = Instant::now();
            let par_resp = combat::plan::solve::solve_combat_v2(cat, &req);
            let par_ms = t_par.elapsed().as_secs_f64() * 1000.0;

            let t_ser = Instant::now();
            let ser_resp = combat::plan::solve::solve_combat_v2_serial(cat, &req);
            let ser_ms = t_ser.elapsed().as_secs_f64() * 1000.0;

            let par_json = serde_json::to_string(&par_resp).unwrap();
            let ser_json = serde_json::to_string(&ser_resp).unwrap();
            println!(
                "[PARITY {label}] serial={ser_ms:.1}ms | parallel={par_ms:.1}ms ({:.2}x) | sims={}",
                ser_ms / par_ms.max(0.1),
                par_resp.sims_evaluated
            );
            assert_eq!(
                par_json, ser_json,
                "Multi-threaded and serial solver output differed on {label}"
            );
        }
    }

    #[test]
    fn test_broken_dmg_bonus_is_additive_in_dmg_bonus_zone() {
        use combat::api::*;
        let cat = combat::catalog::global_catalog().unwrap();
        let op = cat.operator_by_name("庄方宜").unwrap();
        let mk_input = |name: &str| {
            let o = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: o.id.clone(),
                operator_name: o.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: o.default_weapon_id.clone(),
                weapon_level: 90,
                weapon_ranks: [1, 1, 1],
                equip_ids: [String::new(), String::new(), String::new(), String::new()],
                equip_forge: 0,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let inputs = vec![mk_input(&op.name)];
        let panels = combat::build::panel::compute_squad_panels(cat, &inputs);
        let tmpl = combat::engine::world::PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        // Zero out all other dmg bonuses and test pure additive behavior of broken_dmg_bonus.
        let r = &mut squad[0].panel.report;
        r.all_dmg_bonus = 0.20;
        r.all_skill_dmg_bonus = 0.0;
        r.normal_attack_dmg_bonus = 0.0;
        r.battle_skill_dmg_bonus = 0.0;
        r.combo_skill_dmg_bonus = 0.0;
        r.ult_skill_dmg_bonus = 0.0;
        r.spell_dmg_bonus = 0.0;
        r.elem_dmg_bonus = Default::default();
        r.broken_dmg_bonus = 0.50;
        squad[0].panel.suit_passive = combat::equipment::suits::CompiledSuitPassive::default();
        squad[0].panel.weapon_passive = combat::equipment::weapons::CompiledWeaponPassive::default();

        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 0.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };
        let hit = combat::operators::HitOrder::new(
            Elem::Pulse,
            1.0,
            combat::operators::HitSkillKind::Other,
            "test_hit",
            0.0,
        );
        let mut facts = Vec::new();

        // Unstaggered: broken_dmg_bonus must have zero effect and zero sensitivity.
        let mut w_un = combat::engine::world::WorldState::new(
            &squad,
            &target,
            ScenarioMode::Sustained,
            0,
            false,
            0,
        );
        let dmg_un = combat::engine::damage::deal_hit_damage(
            &mut w_un,
            0,
            &squad,
            &hit,
            false,
            &mut facts,
        );
        assert_eq!(w_un.slots[0].stats.sensitivity.d_broken_dmg, 0.0);

        // Staggered: stagger_mult stays 1.3 and broken_dmg_bonus adds to dmg_bonus_mult (1.0 + 0.20 + 0.50).
        let mut w_st = combat::engine::world::WorldState::new(
            &squad,
            &target,
            ScenarioMode::Sustained,
            0,
            true,
            1,
        );
        w_st.target.stagger_until_ms = 10_000;
        w_st.trace.active_program_index = Some(0);
        w_st.trace.active_press_slot = Some(0);
        let dmg_st = combat::engine::damage::deal_hit_damage(
            &mut w_st,
            0,
            &squad,
            &hit,
            false,
            &mut facts,
        );
        let expected_ratio = 1.3 * (1.0 + 0.20 + 0.50) / (1.0 + 0.20);
        assert!(
            (dmg_st / dmg_un - expected_ratio).abs() < 1e-6,
            "Expected additive broken_dmg_bonus ratio {expected_ratio:.6}, got {:.6}",
            dmg_st / dmg_un
        );
        assert!(w_st.slots[0].stats.sensitivity.d_broken_dmg > 0.0);
        let bd = w_st.trace.step_buckets[0].primary_breakdown.as_ref().unwrap();
        assert!((bd.stagger_mult - 1.3).abs() < 1e-9);
        assert!((bd.dmg_bonus_mult - 1.7).abs() < 1e-9);
    }

    #[test]
    fn test_rangliu_stacks_only_on_conduct_or_corrupt_consume() {
        use combat::api::*;
        let cat = combat::catalog::global_catalog().unwrap();
        let op = cat.operator_by_name("庄方宜").unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
            operator_name: op.name.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [1, 1, 1],
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 0,
            role_intent: RoleIntent::Auto,
            weapon_locked: false,
            equip_locked: [false; 4],
            locked_suit_id: None,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }];
        let panels = combat::build::panel::compute_squad_panels(cat, &inputs);
        let tmpl = combat::engine::world::PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        squad[0].panel.suit_passive = combat::equipment::suits::CompiledSuitPassive {
            suit_id: "suit_expend_spell01".to_string(),
            suit_name: "壤流".to_string(),
            kind: combat::equipment::suits::SuitProcKind::Rangliu,
            val1: 0.15,
            val2: 0.0,
            dur_ms: 25_000,
        };
        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 100.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };
        let mut w = combat::engine::world::WorldState::new(
            &squad,
            &target,
            ScenarioMode::Sustained,
            0,
            false,
            0,
        );
        let mut facts = Vec::new();

        // 1. Ordinary arts infliction consume must NOT grant Rangliu stacks.
        w.target.inflict_elem = Some(Elem::Pulse);
        w.target.inflict_stacks = 2;
        combat::engine::reactions::consume_arts_infliction(
            &mut w, 0, &squad, None, 0, true, combat::operators::TargetScope::Single, &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

        // 2. Frozen consume must NOT grant Rangliu stacks.
        w.target.frozen_until_ms = 10_000;
        combat::engine::reactions::consume_arts_anomalies(
            &mut w, 0, &squad, false, false, true, false, false, &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

        // 3. Cross-element apply consuming 2 infliction stacks creates level-2 Corrupt.
        w.target.inflict_elem = Some(Elem::Pulse);
        w.target.inflict_stacks = 2;
        combat::engine::reactions::apply_arts_infliction(
            &mut w,
            0,
            &squad,
            Elem::Natural,
            false,
            combat::operators::TargetScope::Single,
            &mut facts,
        );
        assert_eq!(w.target.corrupt_level, 2);
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 0);

        // Consuming level-2 Corrupt grants 2 Rangliu stacks and resets corrupt_level.
        combat::engine::reactions::consume_arts_anomalies(
            &mut w, 0, &squad, false, false, false, true, false, &mut facts,
        );
        assert_eq!(w.target.corrupt_level, 0);
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 2);

        // 4. Consuming level-3 Conduct adds up to cap (3 stacks).
        combat::engine::reactions::trigger_forced_arts_anomaly(
            &mut w,
            0,
            &squad,
            combat::operators::ArtsAnomalyKind::Conduct,
            10_000,
            1.0,
            2,
            false,
            combat::operators::TargetScope::Single,
            &mut facts,
        );
        assert_eq!(w.target.conduct_level, 3);
        combat::engine::reactions::consume_arts_anomalies(
            &mut w, 0, &squad, false, true, false, false, false, &mut facts,
        );
        assert_eq!(w.slots[0].suit_rt.stacks.count(w.clock.combat_ms), 3);
    }

    #[test]
    fn test_select_controller_candidates_prefers_cores_over_support() {
        use combat::api::*;
        let cat = combat::catalog::global_catalog().unwrap();
        let mk_input = |name: &str| {
            let o = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: o.id.clone(),
                operator_name: o.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: o
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| o.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: [String::new(), String::new(), String::new(), String::new()],
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let inputs = vec![
            mk_input("祀"),
            mk_input("汤汤"),
            mk_input("诀"),
            mk_input("梨诺"),
        ];
        let panels = combat::build::panel::compute_squad_panels(cat, &inputs);
        let tmpl = combat::engine::world::PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::SubCore,
                ResolvedRole::SubCore,
                ResolvedRole::PrimaryCore,
                ResolvedRole::PureSupport,
            ],
        );
        let cands = combat::plan::contract::select_controller_candidates(&squad, None);
        assert_eq!(cands.len(), 2, "expected 2 controller candidates, got {cands:?}");
        assert!(
            !cands.contains(&3),
            "PureSupport 梨诺 (slot 3) must not displace core/subcore candidates: {cands:?}"
        );
    }
}
