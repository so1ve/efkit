use crate::combat::api::{
    ChargeGearTierRowReport, CombatTablesV2Request, CombatTablesV2Response,
    PotentialLadderRowReport, ScenarioMode, SuitTableRowReport, WeaponPotentialTierReport,
    WeaponTableRowReport,
};
use crate::combat::build::domain::{
    count_charge_pieces, enumerate_equip_tuples_for_suit, score_panel_with_sensitivity,
};
use crate::combat::build::panel::{collect_team_panel_auras, compute_squad_panels};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::scheduler::execute_program;
use crate::combat::engine::world::compile_squad_static;
use crate::combat::operators::find_op_idx_by_char_id;
use crate::combat::plan::contract::resolve_squad_roles;
use crate::combat::plan::energy::compute_slot_charge_reports;

pub fn compute_theorycraft_tables(
    catalog: &CombatCatalogIndex,
    req: &CombatTablesV2Request,
) -> CombatTablesV2Response {
    if req.squad.is_empty() {
        return CombatTablesV2Response::err("队伍不能为空");
    }
    let focus_idx = (req.focus_slot as usize).min(req.squad.len() - 1);
    let focus_in = &req.squad[focus_idx];
    let Some(cat_op) = catalog.resolve_operator(focus_in.operator_key()) else {
        return CombatTablesV2Response::err(format!("未找到干员 {}", focus_in.operator_key()));
    };
    let Some(op_idx) = find_op_idx_by_char_id(&cat_op.id) else {
        return CombatTablesV2Response::err(format!("未注册干员模块 {}", cat_op.id));
    };

    let horizon_ms = if req.scenario == ScenarioMode::Timed {
        Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
    } else {
        None
    };

    // Baseline evaluation on current squad & program
    let base_panels = compute_squad_panels(catalog, &req.squad);
    let (base_roles, _, _) = resolve_squad_roles(catalog, &req.squad, &base_panels);
    let base_squad = compile_squad_static(catalog, &req.squad, &base_panels, &base_roles);
    if base_squad.is_empty() {
        return CombatTablesV2Response::err("队伍中没有有效干员");
    }
    let ctrl_slot = base_squad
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

    let Some(focus_static_pos) = base_squad.iter().position(|s| s.slot as usize == focus_idx)
    else {
        return CombatTablesV2Response::err("聚焦槽位为空");
    };
    let focus_role = base_squad[focus_static_pos].role;

    let base_sim = execute_program(
        &base_squad,
        &req.target,
        req.scenario,
        horizon_ms,
        ctrl_slot,
        &req.program,
        false,
    );
    let charge_reports =
        compute_slot_charge_reports(&base_squad, &base_sim.world, &req.program, req.scenario);
    let req_charge_eff = charge_reports
        .get(focus_static_pos)
        .map(|c| c.required_eff)
        .unwrap_or(1.0);

    let eval_variant =
        |mod_squad_in: &[crate::combat::api::SlotLoadoutInput]| -> (f64, f64, f64, f64, f64) {
            let panels = compute_squad_panels(catalog, mod_squad_in);
            let (roles, _, _) = resolve_squad_roles(catalog, mod_squad_in, &panels);
            let sq = compile_squad_static(catalog, mod_squad_in, &panels, &roles);
            let Some(fs) = sq.get(focus_static_pos) else {
                return (0.0, 1.0, 100.0, 0.0, 0.0);
            };
            let panel_atk = fs.panel.report.panel_atk;
            let eff = fs.panel.report.ult_charge_eff;
            let ucost = fs.panel.report.effective_ult_cost;

            let sim = execute_program(
                &sq,
                &req.target,
                req.scenario,
                horizon_ms,
                ctrl_slot,
                &req.program,
                false,
            );
            let st = &sim.world.slots[focus_static_pos].stats;
            let personal = st.direct_damage + st.reaction_damage + st.true_damage;
            let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
            let team_dps = sim.world.total_damage / el_sec;
            (panel_atk, eff, ucost, personal, team_dps)
        };

    let (_, _, _, base_personal, base_team_dps) = eval_variant(&req.squad);
    let rel_pct = |val: f64, base: f64| -> f64 {
        if base > 1e-6 {
            (val / base) * 100.0
        } else {
            100.0
        }
    };

    // 1. Charge Gear Staircase Table (`0..=4` charge pieces)
    let forge_idx = focus_in.equip_forge.min(3) as usize;
    let cur_suit_id = base_squad[focus_static_pos]
        .panel
        .report
        .active_suit_id
        .clone();
    let mut charge_pool: Vec<[String; 4]> = vec![focus_in.equip_ids.clone()];
    charge_pool.extend(enumerate_equip_tuples_for_suit(
        catalog,
        cat_op,
        op_idx,
        forge_idx,
        [false; 4],
        &focus_in.equip_ids,
        cur_suit_id.as_deref(),
    ));
    // Also include `suit_usp02` (长息) and scatter (`None`) so high charge piece tiers are always populated
    if cur_suit_id.as_deref() != Some("suit_usp02") {
        charge_pool.extend(enumerate_equip_tuples_for_suit(
            catalog,
            cat_op,
            op_idx,
            forge_idx,
            [false; 4],
            &focus_in.equip_ids,
            Some("suit_usp02"),
        ));
    }
    charge_pool.extend(enumerate_equip_tuples_for_suit(
        catalog,
        cat_op,
        op_idx,
        forge_idx,
        [false; 4],
        &focus_in.equip_ids,
        None,
    ));

    let team_auras = collect_team_panel_auras(catalog, &req.squad);
    let focus_sens = base_sim.world.slots[focus_static_pos].stats.sensitivity;
    let focus_anom = base_sim.world.slots[focus_static_pos].stats.anomaly_procs;
    let base_total_dmg = base_sim.world.total_damage.max(1.0);
    let mut best_by_cp: [Option<([String; 4], f64)>; 5] = [None, None, None, None, None];
    let mut scratch_slot = focus_in.clone();
    for eqs in charge_pool {
        let cp = (count_charge_pieces(catalog, &eqs) as usize).min(4);
        scratch_slot.equip_ids = eqs.clone();
        if let Some(p) = crate::combat::build::panel::compute_single_slot_panel(
            catalog,
            &scratch_slot,
            &team_auras,
        ) {
            let same_suit_bonus = if p.report.active_suit_id == cur_suit_id {
                1.02
            } else {
                1.0
            };
            let proxy = score_panel_with_sensitivity(
                &p,
                &focus_sens,
                focus_anom,
                focus_role,
                base_total_dmg,
            ) * same_suit_bonus
                + p.report.ult_charge_eff * 25.0;
            let is_cur = eqs == focus_in.equip_ids;
            let replace = match &best_by_cp[cp] {
                None => true,
                Some((prev_eq, prev_sc)) => {
                    is_cur || (*prev_eq != focus_in.equip_ids && proxy > *prev_sc)
                }
            };
            if replace {
                best_by_cp[cp] = Some((eqs, proxy));
            }
        }
    }

    let mut charge_rows = Vec::new();
    let mut mod_squad = req.squad.clone();
    for (cp, entry) in best_by_cp.into_iter().enumerate() {
        let Some((eqs, _)) = entry else {
            continue;
        };
        mod_squad[focus_idx].equip_ids = eqs.clone();
        let (patk, eff, _, pers, tdps) = eval_variant(&mod_squad);
        let panels_tmp = compute_squad_panels(catalog, &mod_squad);
        let suit_name = panels_tmp[focus_idx]
            .as_ref()
            .and_then(|p| p.report.active_suit_name.clone())
            .unwrap_or_else(|| "散搭无套装".to_string());
        let eq_names = [
            catalog
                .equip_by_id(&eqs[0])
                .map(|e| e.name.clone())
                .unwrap_or_default(),
            catalog
                .equip_by_id(&eqs[1])
                .map(|e| e.name.clone())
                .unwrap_or_default(),
            catalog
                .equip_by_id(&eqs[2])
                .map(|e| e.name.clone())
                .unwrap_or_default(),
            catalog
                .equip_by_id(&eqs[3])
                .map(|e| e.name.clone())
                .unwrap_or_default(),
        ];
        charge_rows.push(ChargeGearTierRowReport {
            tier_label: format!("{cp}件充能装备"),
            suit_name,
            is_current: eqs == focus_in.equip_ids,
            equip_ids: eqs,
            equip_names: eq_names,
            charge_pieces: cp as u8,
            ult_charge_eff: eff,
            panel_atk: patk,
            personal_damage: pers,
            team_elapsed_dps: tdps,
            rel_personal_pct: rel_pct(pers, base_personal),
            rel_team_pct: rel_pct(tdps, base_team_dps),
            meets_requirement: eff + 1e-4 >= req_charge_eff,
        });
    }

    // 2. Weapon Comparison Table (1 row per compatible 5★/6★ weapon, pre-evaluating 0潜..5潜 tiers)
    let mut compat_weapons: Vec<&crate::combat::catalog::CatalogWeapon> = catalog
        .raw
        .weapons
        .values()
        .filter(|w| {
            w.weapon_type == cat_op.weapon_type && (w.rarity >= 5 || w.id == focus_in.weapon_id)
        })
        .collect();
    compat_weapons.sort_by(|a, b| b.rarity.cmp(&a.rarity).then_with(|| a.id.cmp(&b.id)));

    // Decompose focus slot's current weapon_ranks into essence bonuses + weapon potential (0..=5)
    let r0 = focus_in.weapon_ranks[0].clamp(1, 9);
    let r1 = focus_in.weapon_ranks[1].clamp(1, 9);
    let r2 = focus_in.weapon_ranks[2].clamp(1, 9);
    let ess3 = if r0 >= 8 && r1 >= 8 {
        r2.saturating_sub(1).min(3)
    } else if r0 <= 4 && r1 <= 4 {
        0
    } else {
        r2.saturating_sub(1).min(1)
    };
    let cur_wpn_pot = r2.saturating_sub(1 + ess3).min(5);
    let sig_wpn_id = cat_op.recommended_weapons.first().map(|s| s.as_str());

    let mut weapon_rows = Vec::new();
    mod_squad = req.squad.clone();
    for wpn in compat_weapons {
        let skill_summary = wpn
            .skills
            .iter()
            .map(|s| {
                s.name
                    .replace('\u{00b7}', " ")
                    .replace("提升 大", "")
                    .replace("提升 中", "")
                    .replace("提升 小", "")
                    .replace("终结技充能效率", "充能")
                    .replace("源石技艺强度", "技艺")
            })
            .collect::<Vec<_>>()
            .join(" / ");

        let mut tiers = Vec::with_capacity(6);
        for pot in 0..=5u8 {
            let ranks = [r0, r1, (1 + ess3 + pot).clamp(1, 9)];
            mod_squad[focus_idx].weapon_id = wpn.id.clone();
            mod_squad[focus_idx].weapon_ranks = ranks;
            let (patk, eff, _, pers, tdps) = eval_variant(&mod_squad);
            tiers.push(WeaponPotentialTierReport {
                potential: pot,
                weapon_ranks: ranks,
                panel_atk: patk,
                ult_charge_eff: eff,
                personal_damage: pers,
                team_elapsed_dps: tdps,
                rel_personal_pct: rel_pct(pers, base_personal),
                rel_team_pct: rel_pct(tdps, base_team_dps),
                meets_charge: eff + 1e-4 >= req_charge_eff,
            });
        }

        let is_cur_wpn = wpn.id == focus_in.weapon_id;
        let is_sig = sig_wpn_id == Some(wpn.id.as_str());
        let is_rec = cat_op.recommended_weapons.iter().any(|id| id == &wpn.id);
        weapon_rows.push(WeaponTableRowReport {
            weapon_id: wpn.id.clone(),
            weapon_name: wpn.name.replace('\u{00b7}', " "),
            rarity: wpn.rarity,
            skill_summary,
            default_potential: cur_wpn_pot,
            is_signature: is_sig,
            is_recommended: is_rec,
            is_current_weapon: is_cur_wpn,
            tiers,
        });
    }
    weapon_rows.sort_by(|a, b| {
        let da = a
            .tiers
            .get(cur_wpn_pot as usize)
            .map(|t| t.team_elapsed_dps)
            .unwrap_or(0.0);
        let db = b
            .tiers
            .get(cur_wpn_pot as usize)
            .map(|t| t.team_elapsed_dps)
            .unwrap_or(0.0);
        db.total_cmp(&da)
    });

    // 3. Equipment Suit Comparison Table (includes all active 3pc suits including 生物辅助 & 集成实训, plus scatter)
    let mut suit_rows = Vec::new();
    mod_squad = req.squad.clone();
    let focus_stance = base_squad[focus_static_pos].panel.report.stance_id;
    let mut suit_targets: Vec<Option<&str>> = catalog
        .active_suit_ids
        .iter()
        .map(|s| Some(s.as_str()))
        .collect();
    suit_targets.push(None);

    for target_sid in suit_targets {
        let tuples = enumerate_equip_tuples_for_suit(
            catalog,
            cat_op,
            op_idx,
            forge_idx,
            [false; 4],
            &focus_in.equip_ids,
            target_sid,
        );
        // Rank feasible tuples for `target_sid` by exact trajectory sensitivity, then pick
        // the true team-DPS winner among the top-3 finalists via real `execute_program`!
        let mut ranked_eqs: Vec<(bool, f64, f64, [String; 4])> = Vec::new();
        for eqs in tuples {
            scratch_slot = focus_in.clone();
            scratch_slot.equip_ids = eqs.clone();
            let Some(p) = crate::combat::build::panel::compute_single_slot_panel(
                catalog,
                &scratch_slot,
                &team_auras,
            ) else {
                continue;
            };
            let activates_target = match target_sid {
                Some(sid) => p.report.active_suit_id.as_deref() == Some(sid),
                None => p.report.active_suit_id.is_none(),
            };
            if !activates_target {
                continue;
            }
            if focus_stance != crate::combat::api::StanceId::Default
                && p.report.stance_id != focus_stance
            {
                continue;
            }
            let meets = p.report.ult_charge_eff + 1e-4 >= req_charge_eff;
            let sens_score = score_panel_with_sensitivity(
                &p,
                &focus_sens,
                focus_anom,
                focus_role,
                base_total_dmg,
            );
            let eff = p.report.ult_charge_eff;
            ranked_eqs.push((meets, eff, sens_score, eqs));
        }

        if ranked_eqs.is_empty() {
            continue;
        }
        ranked_eqs.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| {
                    if !a.0 && !b.0 {
                        b.1.total_cmp(&a.1)
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| b.2.total_cmp(&a.2))
        });

        let mut best_sim_row: Option<([String; 4], (f64, f64, f64, f64, f64))> = None;
        for (_, _, _, cand_eq) in ranked_eqs.into_iter().take(3) {
            mod_squad[focus_idx].equip_ids = cand_eq.clone();
            let res = eval_variant(&mod_squad);
            if best_sim_row
                .as_ref()
                .is_none_or(|(_, prev)| res.4 > prev.4 + 1e-5)
            {
                best_sim_row = Some((cand_eq, res));
            }
        }
        let Some((chosen_eq, (patk, eff, _, pers, tdps))) = best_sim_row else {
            continue;
        };
        let (sid_str, sname_str) = match target_sid {
            Some(sid) => {
                let sname = catalog
                    .raw
                    .suits
                    .get(sid)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| sid.to_string());
                (sid.to_string(), sname)
            }
            None => ("scatter".to_string(), "散搭极品 (无套装)".to_string()),
        };
        let cp = count_charge_pieces(catalog, &chosen_eq);
        let summary = if cp > 0 {
            format!("含 {cp} 件充能部位")
        } else {
            "全直伤输出部位".to_string()
        };
        let is_cur = cur_suit_id.as_deref() == target_sid;

        suit_rows.push(SuitTableRowReport {
            suit_id: sid_str,
            suit_name: sname_str,
            equip_ids: chosen_eq,
            equip_summary: summary,
            panel_atk: patk,
            ult_charge_eff: eff,
            personal_damage: pers,
            team_elapsed_dps: tdps,
            rel_personal_pct: rel_pct(pers, base_personal),
            rel_team_pct: rel_pct(tdps, base_team_dps),
            meets_charge: eff + 1e-4 >= req_charge_eff,
            is_current: is_cur,
        });
    }
    suit_rows.sort_by(|a, b| b.team_elapsed_dps.total_cmp(&a.team_elapsed_dps));

    // 4. Operator & Weapon Potential Ladder (`0潜+0潜` -> `5潜+0潜` -> `5潜+满潜`)
    let ladder: &[(u8, u8, &str)] = &[
        (0, 1, "干员0潜 + 武器0潜 (0+1基准)"),
        (1, 1, "干员1潜 + 武器0潜"),
        (2, 1, "干员2潜 + 武器0潜"),
        (3, 1, "干员3潜 + 武器0潜"),
        (4, 1, "干员4潜 + 武器0潜"),
        (5, 1, "干员满潜 + 武器0潜"),
        (5, 6, "干员满潜 + 武器满潜 (5+6)"),
    ];
    let mut potential_rows = Vec::new();
    mod_squad = req.squad.clone();
    let cur_ref = focus_in.weapon_ranks[2].saturating_sub(3).clamp(1, 6);
    let mut p0r1_pers = 0.0;
    let mut p0r1_team = 0.0;
    let mut prev_team = 0.0;

    for (step_i, &(pot, refine, default_note)) in ladder.iter().enumerate() {
        mod_squad[focus_idx].potential = pot;
        mod_squad[focus_idx].weapon_ranks = [9, 9, 3 + refine];
        let (patk, _, ucost, pers, tdps) = eval_variant(&mod_squad);
        if step_i == 0 {
            p0r1_pers = pers.max(1.0);
            p0r1_team = tdps.max(1.0);
            prev_team = tdps.max(1.0);
        }
        let step_gain = if step_i == 0 || prev_team <= 1e-6 {
            0.0
        } else {
            ((tdps - prev_team) / prev_team) * 100.0
        };
        prev_team = tdps.max(1.0);

        let pot_name = if pot > 0 && refine == 1 {
            cat_op
                .potentials
                .iter()
                .find(|p| p.level == pot)
                .map(|p| p.name.as_str())
                .unwrap_or(default_note)
        } else {
            default_note
        };

        potential_rows.push(PotentialLadderRowReport {
            label: format!("{pot}+{refine}"),
            potential: pot,
            refine,
            note: pot_name.to_string(),
            effective_ult_cost: ucost,
            panel_atk: patk,
            personal_damage: pers,
            team_elapsed_dps: tdps,
            rel_from_p0r1_personal_pct: (pers / p0r1_pers) * 100.0,
            rel_from_p0r1_team_pct: (tdps / p0r1_team) * 100.0,
            step_gain_pct: step_gain,
            is_current: focus_in.potential == pot && cur_ref == refine,
        });
    }

    CombatTablesV2Response {
        ok: true,
        error: None,
        focus_operator_id: cat_op.id.clone(),
        focus_operator: cat_op.name.clone(),
        required_charge_eff: req_charge_eff,
        charge_rows,
        weapon_rows,
        suit_rows,
        potential_rows,
    }
}
