use crate::combat::api::{
    ChargeGearTierRowReport, ChargeStatusCode, CombatError, CombatErrorCode, CombatTablesRequest,
    CombatTablesResponse, PotentialLadderRowReport, SuitTableRowReport, TierKey,
    WeaponPotentialTierReport, WeaponTableRowReport,
};
use crate::combat::build::domain::{
    EquipTupleQuery, count_charge_pieces, enumerate_equip_tuples_for_suit,
    score_panel_with_sensitivity, weapon_has_wisd_will_threshold,
};
use crate::combat::build::panel::{collect_team_panel_auras, compute_squad_panels};
use crate::combat::build::roles::resolve_squad_roles;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::observers::SimObservers;
use crate::combat::engine::scheduler::{execute_program, execute_program_observed};
use crate::combat::engine::world::{compile_squad_static, set_squad_controller_slot};
use crate::combat::equipment::SlotDamageSensitivity;
use crate::combat::operators::find_op_idx_by_char_id;
use crate::combat::plan::{scenario_horizon_ms, scenario_primary_metric};
use crate::combat::report::energy::program_charge_reports;

#[derive(Clone, Copy)]
struct VariantMetrics {
    panel_atk: f64,
    ult_charge_eff: f64,
    effective_ult_cost: f64,
    personal_damage: f64,
    team_elapsed_dps: f64,
    team_primary_metric: f64,
    meets_charge: bool,
}

/// Decomposes a weapon's 3-skill rank array into `(r0, r1, r2, ess3)` matching
/// both weapon potential comparison rows and the potential ladder.
fn decompose_weapon_ranks(weapon_ranks: [u8; 3]) -> (u8, u8, u8, u8) {
    let r0 = weapon_ranks[0].clamp(1, 9);
    let r1 = weapon_ranks[1].clamp(1, 9);
    let r2 = weapon_ranks[2].clamp(1, 9);
    let ess3 = if r0 >= 8 && r1 >= 8 {
        r2.saturating_sub(1).min(3)
    } else if r0 <= 4 && r1 <= 4 {
        0
    } else {
        r2.saturating_sub(1).min(1)
    };
    (r0, r1, r2, ess3)
}

pub fn compute_theorycraft_tables(req: &CombatTablesRequest) -> CombatTablesResponse {
    let catalog = &*CATALOG;
    if req.squad.is_empty() {
        return CombatTablesResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }
    let focus_idx = (req.focus_slot as usize).min(req.squad.len() - 1);
    let focus_in = &req.squad[focus_idx];
    let Some(cat_op) = catalog.resolve_operator(focus_in.operator_key()) else {
        return CombatTablesResponse::err(CombatError::unknown_operator(focus_in.operator_key()));
    };
    let op_idx = find_op_idx_by_char_id(&cat_op.id).unwrap();

    let horizon_ms = scenario_horizon_ms(req.scenario, req.timed_seconds);

    // Baseline evaluation on current squad & program
    let base_panels = compute_squad_panels(&req.squad);
    let (base_roles, _, _) = resolve_squad_roles(&req.squad, &base_panels);
    let mut base_squad = compile_squad_static(&req.squad, &base_panels, &base_roles);
    if base_squad.is_empty() {
        return CombatTablesResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }
    let ctrl_key = req.main_control_operator_id.trim();
    let ctrl_slot = base_squad
        .iter()
        .position(|s| {
            !ctrl_key.is_empty()
                && (s.operator_id == ctrl_key
                    || crate::combat::operators::OperatorId::from_id_or_alias(ctrl_key)
                        .is_some_and(|op| op.as_char_id() == s.operator_id))
        })
        .unwrap_or(0) as u8;
    set_squad_controller_slot(&mut base_squad, ctrl_slot);

    let Some(focus_static_pos) = base_squad.iter().position(|s| s.slot as usize == focus_idx)
    else {
        return CombatTablesResponse::err(CombatError::simple(CombatErrorCode::EmptyFocusSlot));
    };
    let focus_role = base_squad[focus_static_pos].role;

    let mut base_sens = [SlotDamageSensitivity::default(); 4];
    let base_sim = execute_program_observed(
        &base_squad,
        &req.target,
        req.scenario,
        horizon_ms,
        ctrl_slot,
        &req.program,
        &mut SimObservers::with_sensitivity(&mut base_sens),
    );
    let charge_reports = program_charge_reports(
        &base_squad,
        &base_sim.world,
        &req.program,
        req.scenario,
        TierKey::Standard.charge_cushion(),
        false,
    );
    let req_charge_eff = charge_reports
        .get(focus_static_pos)
        .map(|c| c.required_eff)
        .unwrap_or(1.0);
    let has_threshold_tactical = req.squad.iter().any(|s| {
        s.tactical_item_id
            .as_deref()
            .and_then(|id| catalog.tactical_item_by_id(id))
            .is_some_and(|item| item.threshold_ratio < 1.0 - 1e-6)
    });

    let eval_variant = |mod_squad_in: &[crate::combat::api::SlotLoadoutInput]| -> VariantMetrics {
        let panels = compute_squad_panels(mod_squad_in);
        let (roles, _, _) = resolve_squad_roles(mod_squad_in, &panels);
        let mut sq = compile_squad_static(mod_squad_in, &panels, &roles);
        set_squad_controller_slot(&mut sq, ctrl_slot);
        let Some(fs) = sq.get(focus_static_pos) else {
            return VariantMetrics {
                panel_atk: 0.0,
                ult_charge_eff: 1.0,
                effective_ult_cost: 100.0,
                personal_damage: 0.0,
                team_elapsed_dps: 0.0,
                team_primary_metric: 0.0,
                meets_charge: false,
            };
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
        );
        let variant_charges = program_charge_reports(
            &sq,
            &sim.world,
            &req.program,
            req.scenario,
            TierKey::Standard.charge_cushion(),
            false,
        );
        let meets_charge = variant_charges.get(focus_static_pos).is_some_and(|c| {
            !matches!(
                c.status,
                ChargeStatusCode::Deficit | ChargeStatusCode::Unreachable
            )
        });
        let st = &sim.world.active_slots()[focus_static_pos].stats;
        let personal = st.direct_damage + st.reaction_damage + st.true_damage;
        let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        let team_dps = sim.world.total_damage / el_sec;
        let team_primary_metric = scenario_primary_metric(
            req.scenario,
            sim.world.total_damage,
            sim.world.clock.elapsed_ms,
        );
        VariantMetrics {
            panel_atk,
            ult_charge_eff: eff,
            effective_ult_cost: ucost,
            personal_damage: personal,
            team_elapsed_dps: team_dps,
            team_primary_metric,
            meets_charge,
        }
    };

    let base_metrics = eval_variant(&req.squad);
    let base_personal = base_metrics.personal_damage;
    let base_team_metric = base_metrics.team_primary_metric;
    let rel_pct = |val: f64, base: f64| -> f64 {
        if base > 1e-6 {
            (val / base) * 100.0
        } else {
            100.0
        }
    };

    // 1. Charge Gear Staircase Table (`0..=4` charge pieces)
    let forge_idx = focus_in.equip_forge.min(3) as usize;
    let has_wpn_threshold = weapon_has_wisd_will_threshold(&focus_in.weapon_id);
    let cur_suit_id = base_squad[focus_static_pos]
        .panel
        .report
        .active_suit_id
        .clone();
    let mut charge_pool: Vec<[String; 4]> = vec![focus_in.equip_ids.clone()];
    let mk_query = |target_suit_id| EquipTupleQuery {
        op: cat_op,
        op_idx,
        forge_idx,
        equip_locked: [false; 4],
        incumbent_equips: &focus_in.equip_ids,
        target_suit_id,
        has_weapon_stance_threshold: has_wpn_threshold,
    };
    charge_pool.extend(enumerate_equip_tuples_for_suit(&mk_query(
        cur_suit_id.as_deref(),
    )));
    // Also include `suit_usp02` and scatter (`None`) so high charge piece tiers are always populated
    if cur_suit_id.as_deref() != Some("suit_usp02") {
        charge_pool.extend(enumerate_equip_tuples_for_suit(&mk_query(Some(
            "suit_usp02",
        ))));
    }
    charge_pool.extend(enumerate_equip_tuples_for_suit(&mk_query(None)));

    let team_auras = collect_team_panel_auras(&req.squad);
    let focus_sens = base_sens[focus_static_pos];
    let focus_anom = base_sim.world.active_slots()[focus_static_pos]
        .stats
        .anomaly_procs;
    let base_total_dmg = base_sim.world.total_damage.max(1.0);
    let mut best_by_cp: [Option<([String; 4], f64)>; 5] = [None, None, None, None, None];
    let mut scratch_slot = focus_in.clone();
    for eqs in charge_pool {
        let cp = (count_charge_pieces(&eqs) as usize).min(4);
        scratch_slot.equip_ids = eqs.clone();
        if let Some(p) =
            crate::combat::build::panel::compute_single_slot_panel(&scratch_slot, &team_auras)
        {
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
        let m = eval_variant(&mod_squad);
        let panels_tmp = compute_squad_panels(&mod_squad);
        let suit_id = panels_tmp[focus_idx]
            .as_ref()
            .and_then(|p| p.report.active_suit_id.clone());
        charge_rows.push(ChargeGearTierRowReport {
            suit_id,
            is_current: eqs == focus_in.equip_ids,
            equip_ids: eqs,
            charge_pieces: cp as u8,
            ult_charge_eff: m.ult_charge_eff,
            panel_atk: m.panel_atk,
            personal_damage: m.personal_damage,
            team_elapsed_dps: m.team_elapsed_dps,
            rel_personal_pct: rel_pct(m.personal_damage, base_personal),
            rel_team_pct: rel_pct(m.team_primary_metric, base_team_metric),
            meets_requirement: m.meets_charge,
        });
    }

    // 2. Weapon Comparison Table (1 row per compatible 5-star/6-star weapon, pre-evaluating P0..P5 tiers)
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
    let (r0, r1, r2, ess3) = decompose_weapon_ranks(focus_in.weapon_ranks);
    let cur_wpn_pot = r2.saturating_sub(1 + ess3).min(5);
    let sig_wpn_id = cat_op.recommended_weapons.first().map(|s| s.as_str());

    let mut weapon_rows_ranked = Vec::new();
    mod_squad = req.squad.clone();
    for wpn in compat_weapons {
        let mut tiers = Vec::with_capacity(6);
        let mut sort_metric = 0.0;
        for pot in 0..=5u8 {
            let ranks = [r0, r1, (1 + ess3 + pot).clamp(1, 9)];
            mod_squad[focus_idx].weapon_id = wpn.id.clone();
            mod_squad[focus_idx].weapon_ranks = ranks;
            let m = eval_variant(&mod_squad);
            if pot == cur_wpn_pot {
                sort_metric = m.team_primary_metric;
            }
            tiers.push(WeaponPotentialTierReport {
                potential: pot,
                weapon_ranks: ranks,
                panel_atk: m.panel_atk,
                ult_charge_eff: m.ult_charge_eff,
                personal_damage: m.personal_damage,
                team_elapsed_dps: m.team_elapsed_dps,
                rel_personal_pct: rel_pct(m.personal_damage, base_personal),
                rel_team_pct: rel_pct(m.team_primary_metric, base_team_metric),
                meets_charge: m.meets_charge,
            });
        }

        let is_cur_wpn = wpn.id == focus_in.weapon_id;
        let is_sig = sig_wpn_id == Some(wpn.id.as_str());
        let is_rec = cat_op.recommended_weapons.iter().any(|id| id == &wpn.id);
        weapon_rows_ranked.push((
            sort_metric,
            WeaponTableRowReport {
                weapon_id: wpn.id.clone(),
                rarity: wpn.rarity,
                default_potential: cur_wpn_pot,
                is_signature: is_sig,
                is_recommended: is_rec,
                is_current_weapon: is_cur_wpn,
                tiers,
            },
        ));
    }
    weapon_rows_ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let weapon_rows: Vec<WeaponTableRowReport> =
        weapon_rows_ranked.into_iter().map(|(_, r)| r).collect();

    // 3. Equipment Suit Comparison Table (includes all active 3pc suits plus scatter)
    let mut suit_rows_ranked = Vec::new();
    mod_squad = req.squad.clone();
    let focus_stance = base_squad[focus_static_pos].panel.report.stance_id;
    let mut suit_targets: Vec<Option<&str>> = catalog
        .active_suit_ids
        .iter()
        .map(|s| Some(s.as_str()))
        .collect();
    suit_targets.push(None);

    for target_sid in suit_targets {
        let tuples = enumerate_equip_tuples_for_suit(&EquipTupleQuery {
            op: cat_op,
            op_idx,
            forge_idx,
            equip_locked: [false; 4],
            incumbent_equips: &focus_in.equip_ids,
            target_suit_id: target_sid,
            has_weapon_stance_threshold: has_wpn_threshold,
        });
        let mut ranked_eqs: Vec<(bool, bool, f64, f64, [String; 4])> = Vec::new();
        for eqs in tuples {
            scratch_slot = focus_in.clone();
            scratch_slot.equip_ids = eqs.clone();
            let Some(p) =
                crate::combat::build::panel::compute_single_slot_panel(&scratch_slot, &team_auras)
            else {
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
            let wisd_gte_will = p.report.wisd_val >= p.report.will_val;
            let sens_score = score_panel_with_sensitivity(
                &p,
                &focus_sens,
                focus_anom,
                focus_role,
                base_total_dmg,
            );
            let eff = p.report.ult_charge_eff;
            ranked_eqs.push((meets, wisd_gte_will, eff, sens_score, eqs));
        }

        if ranked_eqs.is_empty() {
            continue;
        }
        ranked_eqs.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| {
                    if !a.0 && !b.0 {
                        b.2.total_cmp(&a.2)
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| b.3.total_cmp(&a.3))
        });

        let mut eval_cands: Vec<[String; 4]> = Vec::new();
        for want_wisd_gte_will in [true, false] {
            let mut count_in_part = 0usize;
            for (_, wisd_gte_will, _, _, eqs) in &ranked_eqs {
                if *wisd_gte_will == want_wisd_gte_will && !eval_cands.contains(eqs) {
                    eval_cands.push(eqs.clone());
                    count_in_part += 1;
                    if count_in_part >= 3 {
                        break;
                    }
                }
            }
        }
        if has_threshold_tactical
            && let Some(low_eq) = ranked_eqs
                .iter()
                .min_by(|a, b| {
                    ((a.2 * 100.0).round() as i32)
                        .cmp(&((b.2 * 100.0).round() as i32))
                        .then_with(|| b.3.total_cmp(&a.3))
                })
                .map(|(_, _, _, _, eqs)| eqs)
            && !eval_cands.contains(low_eq)
        {
            eval_cands.push(low_eq.clone());
        }

        let mut best_sim_row: Option<([String; 4], VariantMetrics)> = None;
        for cand_eq in eval_cands {
            mod_squad[focus_idx].equip_ids = cand_eq.clone();
            let res = eval_variant(&mod_squad);
            if best_sim_row.as_ref().is_none_or(|(_, prev)| {
                (res.meets_charge && !prev.meets_charge)
                    || (res.meets_charge == prev.meets_charge
                        && res.team_primary_metric > prev.team_primary_metric + 1e-5)
            }) {
                best_sim_row = Some((cand_eq, res));
            }
        }
        let Some((chosen_eq, m)) = best_sim_row else {
            continue;
        };
        let cp = count_charge_pieces(&chosen_eq);
        let is_cur = cur_suit_id.as_deref() == target_sid;

        suit_rows_ranked.push((
            m.team_primary_metric,
            SuitTableRowReport {
                suit_id: target_sid.map(str::to_string),
                equip_ids: chosen_eq,
                charge_pieces: cp,
                panel_atk: m.panel_atk,
                ult_charge_eff: m.ult_charge_eff,
                personal_damage: m.personal_damage,
                team_elapsed_dps: m.team_elapsed_dps,
                rel_personal_pct: rel_pct(m.personal_damage, base_personal),
                rel_team_pct: rel_pct(m.team_primary_metric, base_team_metric),
                meets_charge: m.meets_charge,
                is_current: is_cur,
            },
        ));
    }
    suit_rows_ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let suit_rows: Vec<SuitTableRowReport> = suit_rows_ranked.into_iter().map(|(_, r)| r).collect();

    // 4. Operator & Weapon Potential Ladder (`P0R1` -> `P5R1` -> `P5R6`)
    let ladder: &[(u8, u8)] = &[(0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (5, 1), (5, 6)];
    let mut potential_rows = Vec::new();
    mod_squad = req.squad.clone();
    let cur_ranks = [r0, r1, r2];
    let mut p0r1_pers = 0.0;
    let mut p0r1_team = 0.0;
    let mut prev_team = 0.0;

    for (step_i, &(pot, refine)) in ladder.iter().enumerate() {
        let row_ranks = [r0, r1, (1 + ess3 + refine.saturating_sub(1)).clamp(1, 9)];
        mod_squad[focus_idx].potential = pot;
        mod_squad[focus_idx].weapon_ranks = row_ranks;
        let m = eval_variant(&mod_squad);
        if step_i == 0 {
            p0r1_pers = m.personal_damage.max(1.0);
            p0r1_team = m.team_primary_metric.max(1.0);
            prev_team = m.team_primary_metric.max(1.0);
        }
        let step_gain = if step_i == 0 || prev_team <= 1e-6 {
            0.0
        } else {
            ((m.team_primary_metric - prev_team) / prev_team) * 100.0
        };
        prev_team = m.team_primary_metric.max(1.0);

        potential_rows.push(PotentialLadderRowReport {
            potential: pot,
            refine,
            effective_ult_cost: m.effective_ult_cost,
            panel_atk: m.panel_atk,
            personal_damage: m.personal_damage,
            team_elapsed_dps: m.team_elapsed_dps,
            rel_from_p0r1_personal_pct: (m.personal_damage / p0r1_pers) * 100.0,
            rel_from_p0r1_team_pct: (m.team_primary_metric / p0r1_team) * 100.0,
            step_gain_pct: step_gain,
            is_current: focus_in.potential == pot && cur_ranks == row_ranks,
        });
    }

    CombatTablesResponse {
        ok: true,
        error: None,
        focus_operator_id: cat_op.id.clone(),
        required_charge_eff: req_charge_eff,
        charge_rows,
        weapon_rows,
        suit_rows,
        potential_rows,
    }
}
