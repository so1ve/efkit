use crate::api::{
    ChargeGearTierRowReport, ChargeStatusCode, CombatError, CombatErrorCode, CombatTablesRequest,
    CombatTablesResponse, PotentialLadderRowReport, SlotLoadoutInput, StanceId, SuitTableRowReport,
    TierKey, WeaponPotentialTierReport, WeaponTableRowReport,
};
use crate::build::panel::{
    SlotPreGearBase, TeamPanelAuraEntry, collect_team_panel_auras, compute_squad_panels,
};
use crate::build::pareto::{
    SlotEquipUniverse, build_slot_monotonicity_profile, count_charge_pieces,
};
use crate::build::regions::weapon_has_wisd_will_partition;
use crate::build::sensitivity::{SuitIrExpectedBonuses, score_fast_panel_with_sensitivity};
use crate::catalog::{CATALOG, CatalogOperator, CatalogWeapon, SuitStaticBonus};
use crate::engine::damage::SlotDamageSensitivity;
use crate::engine::observers::SensitivitySink;
use crate::engine::scheduler::{execute_program, execute_program_observed};
use crate::engine::world::{compile_squad_static, find_slot_by_operator_key};
use crate::kits::{compile_suit_ir, compile_weapon_ir};
use crate::report::energy::program_charge_reports;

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

#[inline]
fn rel_pct(val: f64, base: f64) -> f64 {
    if base > 1e-6 {
        (val / base) * 100.0
    } else {
        100.0
    }
}

struct TablesCtx<'a> {
    req: &'a CombatTablesRequest,
    focus_idx: usize,
    focus_static_pos: usize,
    focus_in: &'a SlotLoadoutInput,
    cat_op: &'static CatalogOperator,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    focus_stance: StanceId,
    cur_suit_id: Option<String>,
    req_charge_eff: f64,
    has_threshold_tactical: bool,
    team_auras: Vec<TeamPanelAuraEntry>,
    equip_universe: SlotEquipUniverse,
    focus_sens: SlotDamageSensitivity,
    focus_anom: u32,
    focus_damage_share: f64,
    base_total_dmg: f64,
    base_personal: f64,
    base_team_metric: f64,
}

impl<'a> TablesCtx<'a> {
    fn suit_static_and_expected(suit_id: Option<&str>) -> (SuitStaticBonus, SuitIrExpectedBonuses) {
        suit_id
            .and_then(|sid| CATALOG.raw.suits.get(sid))
            .map(|suit| {
                (
                    suit.static_bonus,
                    SuitIrExpectedBonuses::from_suit_ir(&compile_suit_ir(&suit.id, &suit.bb)),
                )
            })
            .unwrap_or_default()
    }

    fn eval_variant(&self, mod_squad_in: &[SlotLoadoutInput]) -> VariantMetrics {
        let panels = compute_squad_panels(mod_squad_in);
        let sq = compile_squad_static(mod_squad_in, &panels);
        let Some(fs) = sq.get(self.focus_static_pos) else {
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
            &self.req.target,
            self.req.scenario,
            self.horizon_ms,
            self.ctrl_slot,
            &self.req.program,
        );
        let variant_charges = program_charge_reports(
            &sq,
            &sim.world,
            &self.req.program,
            self.req.scenario,
            TierKey::Standard.charge_cushion(),
            false,
        );
        let meets_charge = variant_charges.get(self.focus_static_pos).is_some_and(|c| {
            !matches!(
                c.status,
                ChargeStatusCode::Deficit | ChargeStatusCode::Unreachable
            )
        });
        let st = &sim.world.active_slots()[self.focus_static_pos].stats;
        let personal = st.direct_damage + st.reaction_damage + st.true_damage;
        let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        let team_dps = sim.world.total_damage / el_sec;
        let team_primary_metric = self
            .req
            .scenario
            .primary_metric(sim.world.total_damage, sim.world.clock.elapsed_ms);
        VariantMetrics {
            panel_atk,
            ult_charge_eff: eff,
            effective_ult_cost: ucost,
            personal_damage: personal,
            team_elapsed_dps: team_dps,
            team_primary_metric,
            meets_charge,
        }
    }

    fn build_charge_rows(&self) -> Vec<ChargeGearTierRowReport> {
        let Some(base) = SlotPreGearBase::from_slot(
            self.cat_op,
            self.focus_in,
            &self.focus_in.weapon_id,
            &self.team_auras,
        ) else {
            return Vec::new();
        };
        let has_multi_region = !base.op_ir.build_regions.is_empty();
        let cur_cp = (count_charge_pieces(&self.focus_in.equip_ids) as usize).min(4);
        let mut best_by_cp: [Option<([String; 4], f64)>; 5] = [None, None, None, None, None];
        best_by_cp[cur_cp] = Some((self.focus_in.equip_ids.clone(), f64::INFINITY));

        let mut suit_targets: Vec<Option<&str>> = vec![self.cur_suit_id.as_deref()];
        for suit in CATALOG
            .raw
            .suits
            .values()
            .filter(|s| s.static_bonus.ult_charge_eff > 0.0)
        {
            if self.cur_suit_id.as_deref() != Some(suit.id.as_str()) {
                suit_targets.push(Some(suit.id.as_str()));
            }
        }
        if self.cur_suit_id.is_some() {
            suit_targets.push(None);
        }

        for target_sid in suit_targets {
            let Some(group) = self
                .equip_universe
                .groups
                .iter()
                .find(|g| g.suit_id == target_sid)
            else {
                continue;
            };
            let (suit_static, suit_expected) = Self::suit_static_and_expected(target_sid);
            let same_suit_bonus = if target_sid == self.cur_suit_id.as_deref() {
                1.02
            } else {
                1.0
            };
            let mut local_best: [Option<([&'static str; 4], f64)>; 5] = [None; 5];
            group.for_each_tuple(|ids, cp_u8, vec| {
                let cp = (cp_u8 as usize).min(4);
                if cp == cur_cp {
                    return;
                }
                let p = base.eval_fast_equip_vec(has_multi_region, &suit_static, vec);
                let proxy = score_fast_panel_with_sensitivity(
                    self.cat_op.element,
                    &p,
                    &suit_expected,
                    &self.focus_sens,
                    self.focus_anom,
                    self.focus_damage_share,
                    self.base_total_dmg,
                ) * same_suit_bonus
                    + p.ult_charge_eff * 25.0;
                if local_best[cp].is_none_or(|(_, prev)| proxy > prev) {
                    local_best[cp] = Some((ids, proxy));
                }
            });
            for cp in 0..5 {
                if let Some((ids, proxy)) = local_best[cp]
                    && best_by_cp[cp]
                        .as_ref()
                        .is_none_or(|(_, prev)| proxy > *prev)
                {
                    best_by_cp[cp] = Some((ids.map(str::to_string), proxy));
                }
            }
        }

        let mut charge_rows = Vec::new();
        let mut mod_squad = self.req.squad.clone();
        for (cp, entry) in best_by_cp.into_iter().enumerate() {
            let Some((eqs, _)) = entry else {
                continue;
            };
            mod_squad[self.focus_idx].equip_ids = eqs.clone();
            let m = self.eval_variant(&mod_squad);
            let panels_tmp = compute_squad_panels(&mod_squad);
            let suit_id = panels_tmp[self.focus_idx]
                .as_ref()
                .and_then(|p| p.report.active_suit_id.clone());
            charge_rows.push(ChargeGearTierRowReport {
                suit_id,
                is_current: eqs == self.focus_in.equip_ids,
                equip_ids: eqs,
                charge_pieces: cp as u8,
                ult_charge_eff: m.ult_charge_eff,
                panel_atk: m.panel_atk,
                personal_damage: m.personal_damage,
                team_elapsed_dps: m.team_elapsed_dps,
                rel_personal_pct: rel_pct(m.personal_damage, self.base_personal),
                rel_team_pct: rel_pct(m.team_primary_metric, self.base_team_metric),
                meets_requirement: m.meets_charge,
            });
        }
        charge_rows
    }

    fn build_weapon_rows(&self, r0: u8, r1: u8, r2: u8, ess3: u8) -> Vec<WeaponTableRowReport> {
        let mut compat_weapons: Vec<&CatalogWeapon> = CATALOG
            .raw
            .weapons
            .values()
            .filter(|w| {
                w.weapon_type == self.cat_op.weapon_type
                    && (w.rarity >= 5 || w.id == self.focus_in.weapon_id)
            })
            .collect();
        compat_weapons.sort_by(|a, b| b.rarity.cmp(&a.rarity).then_with(|| a.id.cmp(&b.id)));

        let cur_wpn_pot = r2.saturating_sub(1 + ess3).min(5);
        let sig_wpn_id = self.cat_op.recommended_weapons.first().map(|s| s.as_str());

        let mut weapon_rows_ranked = Vec::new();
        let mut mod_squad = self.req.squad.clone();
        for wpn in compat_weapons {
            let mut tiers = Vec::with_capacity(6);
            let mut sort_metric = 0.0;
            for pot in 0..=5u8 {
                let ranks = [r0, r1, (1 + ess3 + pot).clamp(1, 9)];
                mod_squad[self.focus_idx].weapon_id = wpn.id.clone();
                mod_squad[self.focus_idx].weapon_ranks = ranks;
                let m = self.eval_variant(&mod_squad);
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
                    rel_personal_pct: rel_pct(m.personal_damage, self.base_personal),
                    rel_team_pct: rel_pct(m.team_primary_metric, self.base_team_metric),
                    meets_charge: m.meets_charge,
                });
            }

            weapon_rows_ranked.push((
                sort_metric,
                WeaponTableRowReport {
                    weapon_id: wpn.id.clone(),
                    rarity: wpn.rarity,
                    default_potential: cur_wpn_pot,
                    is_signature: sig_wpn_id == Some(wpn.id.as_str()),
                    is_recommended: self
                        .cat_op
                        .recommended_weapons
                        .iter()
                        .any(|id| id == &wpn.id),
                    is_current_weapon: wpn.id == self.focus_in.weapon_id,
                    tiers,
                },
            ));
        }
        weapon_rows_ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        weapon_rows_ranked.into_iter().map(|(_, r)| r).collect()
    }

    fn build_suit_rows(&self) -> Vec<SuitTableRowReport> {
        let Some(base) = SlotPreGearBase::from_slot(
            self.cat_op,
            self.focus_in,
            &self.focus_in.weapon_id,
            &self.team_auras,
        ) else {
            return Vec::new();
        };
        let has_multi_region = !base.op_ir.build_regions.is_empty();
        let mut suit_rows_ranked = Vec::new();
        let mut mod_squad = self.req.squad.clone();
        let mut suit_targets: Vec<Option<&str>> = CATALOG
            .active_suit_ids
            .iter()
            .map(|s| Some(s.as_str()))
            .collect();
        suit_targets.push(None);

        let cmp_cand = |a: &(bool, f64, f64, [&'static str; 4]),
                        b: &(bool, f64, f64, [&'static str; 4])| {
            b.0.cmp(&a.0)
                .then_with(|| {
                    if !a.0 && !b.0 {
                        b.1.total_cmp(&a.1)
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
                .then_with(|| b.2.total_cmp(&a.2))
        };

        for target_sid in suit_targets {
            let Some(group) = self
                .equip_universe
                .groups
                .iter()
                .find(|g| g.suit_id == target_sid)
            else {
                continue;
            };
            let (suit_static, suit_expected) = Self::suit_static_and_expected(target_sid);
            // Keep top 3 per `(wisd_val >= will_val)` partition in O(1) memory, plus lowest-charge option for threshold tacticals.
            type SuitPartCand = (bool, f64, f64, [&'static str; 4]);
            let mut top_parts: [Vec<SuitPartCand>; 2] =
                [Vec::with_capacity(4), Vec::with_capacity(4)];
            let mut low_charge_cand: Option<(i32, f64, [&'static str; 4])> = None;

            group.for_each_tuple(|ids, _cp, vec| {
                let p = base.eval_fast_equip_vec(has_multi_region, &suit_static, vec);
                if self.focus_stance != StanceId::Default && p.stance_id != self.focus_stance {
                    return;
                }
                let meets = p.ult_charge_eff + 1e-4 >= self.req_charge_eff;
                let part_idx = usize::from(p.final_attrs[2] < p.final_attrs[3]);
                let sens_score = score_fast_panel_with_sensitivity(
                    self.cat_op.element,
                    &p,
                    &suit_expected,
                    &self.focus_sens,
                    self.focus_anom,
                    self.focus_damage_share,
                    self.base_total_dmg,
                );
                let cand = (meets, p.ult_charge_eff, sens_score, ids);
                let top = &mut top_parts[part_idx];
                if (top.len() < 3 || cmp_cand(&cand, top.last().unwrap()).is_lt())
                    && !top.iter().any(|c| c.3 == ids)
                {
                    let pos = top.partition_point(|c| cmp_cand(c, &cand).is_le());
                    if pos < 3 {
                        top.insert(pos, cand);
                        if top.len() > 3 {
                            top.pop();
                        }
                    }
                }
                if self.has_threshold_tactical {
                    let eff_key = (p.ult_charge_eff * 100.0).round() as i32;
                    if low_charge_cand.is_none_or(|(pe, ps, _)| {
                        eff_key < pe || (eff_key == pe && sens_score > ps)
                    }) {
                        low_charge_cand = Some((eff_key, sens_score, ids));
                    }
                }
            });

            let mut eval_cands: Vec<[String; 4]> = Vec::new();
            for top in &top_parts {
                for (_, _, _, ids) in top {
                    let eq = ids.map(str::to_string);
                    if !eval_cands.contains(&eq) {
                        eval_cands.push(eq);
                    }
                }
            }
            if let Some((_, _, ids)) = low_charge_cand {
                let eq = ids.map(str::to_string);
                if !eval_cands.contains(&eq) {
                    eval_cands.push(eq);
                }
            }
            if eval_cands.is_empty() {
                continue;
            }

            let mut best_sim_row: Option<([String; 4], VariantMetrics)> = None;
            for cand_eq in eval_cands {
                mod_squad[self.focus_idx].equip_ids = cand_eq.clone();
                let res = self.eval_variant(&mod_squad);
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
                    rel_personal_pct: rel_pct(m.personal_damage, self.base_personal),
                    rel_team_pct: rel_pct(m.team_primary_metric, self.base_team_metric),
                    meets_charge: m.meets_charge,
                    is_current: self.cur_suit_id.as_deref() == target_sid,
                },
            ));
        }
        suit_rows_ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        suit_rows_ranked.into_iter().map(|(_, r)| r).collect()
    }

    fn build_potential_rows(
        &self,
        r0: u8,
        r1: u8,
        r2: u8,
        ess3: u8,
    ) -> Vec<PotentialLadderRowReport> {
        let ladder: &[(u8, u8)] = &[(0, 1), (1, 1), (2, 1), (3, 1), (4, 1), (5, 1), (5, 6)];
        let mut potential_rows = Vec::with_capacity(ladder.len());
        let mut mod_squad = self.req.squad.clone();
        let cur_ranks = [r0, r1, r2];
        let mut p0r1_pers = 0.0;
        let mut p0r1_team = 0.0;
        let mut prev_team = 0.0;

        for (step_i, &(pot, refine)) in ladder.iter().enumerate() {
            let row_ranks = [r0, r1, (1 + ess3 + refine.saturating_sub(1)).clamp(1, 9)];
            mod_squad[self.focus_idx].potential = pot;
            mod_squad[self.focus_idx].weapon_ranks = row_ranks;
            let m = self.eval_variant(&mod_squad);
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
                is_current: self.focus_in.potential == pot && cur_ranks == row_ranks,
            });
        }
        potential_rows
    }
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
    let horizon_ms = req.scenario.horizon_ms(req.timed_seconds);

    let base_panels = compute_squad_panels(&req.squad);
    let base_squad = compile_squad_static(&req.squad, &base_panels);
    if base_squad.is_empty() {
        return CombatTablesResponse::err(CombatError::simple(CombatErrorCode::EmptySquad));
    }
    let ctrl_slot =
        find_slot_by_operator_key(&base_squad, &req.main_control_operator_id).unwrap_or(0) as u8;
    let Some(focus_static_pos) = base_squad.iter().position(|s| s.slot as usize == focus_idx)
    else {
        return CombatTablesResponse::err(CombatError::simple(CombatErrorCode::EmptyFocusSlot));
    };

    let mut base_sens = [SlotDamageSensitivity::default(); 4];
    let base_sim = execute_program_observed(
        &base_squad,
        &req.target,
        req.scenario,
        horizon_ms,
        ctrl_slot,
        &req.program,
        &mut SensitivitySink(&mut base_sens),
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
            .is_some_and(|item| item.is_threshold_triggered())
    });

    let has_wpn_threshold = catalog
        .raw
        .weapons
        .get(&focus_in.weapon_id)
        .is_some_and(|w| {
            weapon_has_wisd_will_partition(&compile_weapon_ir(w, &focus_in.weapon_ranks))
        });
    let mono_profile = build_slot_monotonicity_profile(
        cat_op,
        &base_squad[focus_static_pos].program.summary,
        has_wpn_threshold,
        has_threshold_tactical,
    );
    let mut unlocked_focus = focus_in.clone();
    unlocked_focus.equip_locked = [false; 4];
    unlocked_focus.locked_suit_id = None;
    let mut all_suits: Vec<Option<&'static str>> = catalog
        .active_suit_ids
        .iter()
        .map(|s| Some(s.as_str()))
        .collect();
    all_suits.push(None);
    let equip_universe =
        SlotEquipUniverse::build(cat_op, &unlocked_focus, &mono_profile, &all_suits);

    let focus_stats = &base_sim.world.active_slots()[focus_static_pos].stats;
    let focus_personal_raw =
        focus_stats.direct_damage + focus_stats.reaction_damage + focus_stats.true_damage;
    let base_total_dmg = base_sim.world.total_damage.max(1.0);
    let focus_damage_share = (focus_personal_raw / base_total_dmg).clamp(0.0, 1.0);

    let mut ctx = TablesCtx {
        req,
        focus_idx,
        focus_static_pos,
        focus_in,
        cat_op,
        horizon_ms,
        ctrl_slot,
        focus_stance: base_squad[focus_static_pos].panel.report.stance_id,
        cur_suit_id: base_squad[focus_static_pos]
            .panel
            .report
            .active_suit_id
            .clone(),
        req_charge_eff,
        has_threshold_tactical,
        team_auras: collect_team_panel_auras(&req.squad),
        equip_universe,
        focus_sens: base_sens[focus_static_pos],
        focus_anom: focus_stats.anomaly_procs,
        focus_damage_share,
        base_total_dmg,
        base_personal: 0.0,
        base_team_metric: 0.0,
    };
    let base_metrics = ctx.eval_variant(&req.squad);
    ctx.base_personal = base_metrics.personal_damage;
    ctx.base_team_metric = base_metrics.team_primary_metric;

    let (r0, r1, r2, ess3) = decompose_weapon_ranks(focus_in.weapon_ranks);
    CombatTablesResponse {
        ok: true,
        error: None,
        focus_operator_id: cat_op.id.clone(),
        required_charge_eff: req_charge_eff,
        charge_rows: ctx.build_charge_rows(),
        weapon_rows: ctx.build_weapon_rows(r0, r1, r2, ess3),
        suit_rows: ctx.build_suit_rows(),
        potential_rows: ctx.build_potential_rows(r0, r1, r2, ess3),
    }
}
