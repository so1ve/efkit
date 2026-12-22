use rustc_hash::FxHashSet;

use crate::combat::api::{
    AttrKey, ChargeStatusKind, GearScope, InstructionActionKind, ProgramInstruction, ResolvedRole,
    ScenarioMode, SlotLoadoutInput, StanceId, TargetInput,
};
use crate::combat::build::domain::{
    HillClimbCtx, ShortlistQuery, SlotEquipUniverse, count_charge_pieces,
    enumerate_weapon_candidates, hill_climb_equips_exact, panel_satisfies_suit_lock,
};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels,
};
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::engine::scheduler::{SimStepper, SimulationResult, execute_program};
use crate::combat::engine::world::{
    PreCompiledSquadTemplate, SlotDamageSensitivity, SquadSlotStatic, WorldState,
};
use crate::combat::equipment::suits::{
    SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG, SUIT_BUFF_FRONTIERS_TEAM_DMG, SUIT_BUFF_LYNX_DMG_RED,
    SuitProcKind,
};
use crate::combat::operators::MoveList;
use crate::combat::plan::beam::sanitize_candidate_via_dry_run;
use crate::combat::plan::contract::TacticalHypothesis;
use crate::combat::plan::energy::compute_slot_charge_reports;

pub(super) type LoadoutOptOutcome = (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64, bool);

pub(super) struct LoadoutOptRequest<'a> {
    pub catalog: &'static CombatCatalogIndex,
    pub squad_template: &'a PreCompiledSquadTemplate,
    pub hyp: &'a TacticalHypothesis,
    pub gear_scope: GearScope,
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub controller_slot: u8,
    pub raw_program: &'a [ProgramInstruction],
    pub charge_cushion: f64,
    pub preserve_exact_program: bool,
    pub deep_polish: bool,
}

fn slot_triggered_team_aura_suit(
    world: &WorldState,
    dense_slot: u8,
    suit_kind: SuitProcKind,
) -> bool {
    match suit_kind {
        SuitProcKind::EternalXiranite => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG),
        SuitProcKind::Frontiers => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == SUIT_BUFF_FRONTIERS_TEAM_DMG),
        SuitProcKind::Lynx => world
            .buffs
            .iter()
            .any(|b| b.owner_slot == dense_slot && b.key == SUIT_BUFF_LYNX_DMG_RED),
        _ => false,
    }
}

fn slot_support_scaling_stat(s: &SquadSlotStatic) -> i32 {
    let r = &s.panel.report;
    let attrs = s.kit.build_profile().support_scaling_attrs;
    if attrs.is_empty() {
        return r.will_val.max(r.wisd_val);
    }
    let mut sum = 0i32;
    for &ak in attrs {
        sum += match ak {
            AttrKey::Str => r.str_val,
            AttrKey::Agi => r.agi_val,
            AttrKey::Wisd => r.wisd_val,
            AttrKey::Will => r.will_val,
        };
    }
    sum
}

/// Tiny (`< 0.05` DPS) tie-breaker applied ONLY so strictly zero-DPS-difference ties prefer
/// active non-duplicate team-aura 3pc sets, valid 3pc sets, and trimming unneeded charge pieces,
/// without EVER overriding any real `>= 0.1` DPS gain!
fn squad_micro_tie_bonus(
    catalog: &'static CombatCatalogIndex,
    sq: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
    sim: &SimulationResult,
) -> f64 {
    let mut bonus = 0.0_f64;
    for (d_idx, s) in sq.iter().enumerate() {
        let sk = s.panel.suit_passive.kind;
        let dup_aura = matches!(
            sk,
            SuitProcKind::EternalXiranite | SuitProcKind::Frontiers | SuitProcKind::Lynx
        ) && sq
            .iter()
            .enumerate()
            .any(|(od, os)| od != d_idx && os.panel.suit_passive.kind == sk);

        if !dup_aura && slot_triggered_team_aura_suit(&sim.world, d_idx as u8, sk) {
            bonus += 0.015;
        }
        let is_beginner = s.panel.report.active_suit_id.as_deref() == Some("suit_generaltype");
        if sk != SuitProcKind::None && !is_beginner && !dup_aura {
            bonus += 0.008;
        }
        let cp = inputs
            .get(s.slot as usize)
            .map(|inp| count_charge_pieces(catalog, &inp.equip_ids))
            .unwrap_or(0);
        bonus -= (cp as f64) * 0.003;
        if s.role == ResolvedRole::PureSupport {
            bonus += (slot_support_scaling_stat(s) as f64) * 1e-5;
        }
    }
    bonus
}

fn probe_program_with_virtual_charge(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: &[ProgramInstruction],
    max_effs: [f64; 4],
) -> SimulationResult {
    let mut stepper = SimStepper::new(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        false,
        program.len(),
    );
    stepper.world.virtual_max_charge_eff = Some(max_effs);
    let mut empty_cues = Vec::new();
    let mut exec_mask = Vec::with_capacity(program.len());
    let mut scratch = MoveList {
        items: Vec::with_capacity(8),
    };
    for (idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction(idx, inst, false, &mut empty_cues, &mut scratch);
        exec_mask.push(ok);
    }
    stepper.finish(empty_cues, exec_mask)
}

fn scheduled_ults_for(sq: &[SquadSlotStatic], prog: &[ProgramInstruction]) -> [u32; 4] {
    std::array::from_fn(|d_idx| {
        let Some(s) = sq.get(d_idx) else {
            return 0;
        };
        prog.iter()
            .filter(|inst| {
                inst.action == InstructionActionKind::Ultimate
                    && (inst.matches_operator(&s.operator_id, &s.operator_name)
                        || inst.slot == s.slot)
            })
            .count() as u32
    })
}

fn score_real_sim(
    req: &LoadoutOptRequest<'_>,
    inputs: &[SlotLoadoutInput],
    sq: &[SquadSlotStatic],
    prog: &[ProgramInstruction],
    sim: &SimulationResult,
    sched_ults: &[u32; 4],
) -> Option<f64> {
    if sim.any_blocked && !req.preserve_exact_program {
        return None;
    }
    let crs = compute_slot_charge_reports(sq, &sim.world, prog, req.scenario);
    let has_any_primary = sq.iter().any(|s| s.role == ResolvedRole::PrimaryCore);
    let any_primary_cast_ult = sq.iter().enumerate().any(|(i, s)| {
        s.role == ResolvedRole::PrimaryCore && sim.world.slots[i].stats.ult_casts > 0
    });
    for (d_idx, _s) in sq.iter().enumerate() {
        let need_u = sched_ults[d_idx];
        if need_u > 0
            && sim.world.slots[d_idx].stats.ult_casts < need_u
            && !req.preserve_exact_program
        {
            return None;
        }
        if req.scenario == ScenarioMode::Sustained
            && has_any_primary
            && !any_primary_cast_ult
            && !req.preserve_exact_program
        {
            return None;
        }
        if let Some(cr) = crs.get(d_idx)
            && !req.preserve_exact_program
        {
            if cr.status == ChargeStatusKind::Deficit {
                return None;
            }
            if req.charge_cushion > 1e-4
                && cr.required_eff > 1.0005
                && cr.actual_eff + 1e-4 < cr.required_eff + req.charge_cushion
            {
                return None;
            }
        }
    }
    let el_sec = (sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
    let base_metric = if req.scenario == ScenarioMode::Timed {
        sim.world.total_damage / (req.horizon_ms.unwrap_or(15_000).max(1000) as f64 / 1000.0)
    } else {
        sim.world.total_damage / el_sec
    };
    let blocked_pen = if req.preserve_exact_program && sim.any_blocked {
        let ok_cnt = sim.executed_mask.iter().filter(|&&b| b).count() as f64;
        let tot_cnt = prog.len().max(1) as f64;
        0.25 + 0.55 * (ok_cnt / tot_cnt)
    } else {
        1.0
    };
    Some(base_metric * blocked_pen + squad_micro_tie_bonus(req.catalog, sq, inputs, sim))
}

struct LoadoutOptCtx<'a> {
    req: &'a LoadoutOptRequest<'a>,
    best_inputs: Vec<SlotLoadoutInput>,
    active_prog: Vec<ProgramInstruction>,
    req_charge_effs: [f64; 4],
    slot_sens: [SlotDamageSensitivity; 4],
    slot_anom: [u32; 4],
    probe_team_dmg: f64,
    force_stances: [Option<StanceId>; 4],
    sched_ults: [u32; 4],
    best_score: f64,
    slot_order: Vec<usize>,
    sims_counter: &'a mut u32,
}

impl<'a> LoadoutOptCtx<'a> {
    fn refresh_from_sim(&mut self, sq: &[SquadSlotStatic], sim: &SimulationResult) {
        let crs = compute_slot_charge_reports(sq, &sim.world, &self.active_prog, self.req.scenario);
        self.probe_team_dmg = sim.world.total_damage.max(1.0);
        for (d_idx, s) in sq.iter().enumerate() {
            let sidx = s.slot as usize;
            if sidx < 4 {
                let r = crs.get(d_idx).map(|c| c.required_eff).unwrap_or(1.0);
                self.req_charge_effs[sidx] = if r > 1.0005 {
                    r + self.req.charge_cushion
                } else {
                    1.0
                };
                self.slot_sens[sidx] = sim.world.slots[d_idx].stats.sensitivity;
                self.slot_anom[sidx] = sim.world.slots[d_idx].stats.anomaly_procs;
            }
        }
    }

    fn run_coordinate_ascent_passes(&mut self, ascent_passes: usize) {
        if ascent_passes == 0 {
            return;
        }
        let per_suit_cap = if self.req.deep_polish { 2 } else { 1 };
        let fixed_auras_ascent = collect_team_panel_auras(self.req.catalog, &self.best_inputs);
        let init_ascent_panels = compute_squad_panels(self.req.catalog, &self.best_inputs);
        let mut ascent_sq = self
            .req
            .squad_template
            .instantiate_with_roles(&init_ascent_panels, &self.req.hyp.roles);
        let mut ascent_rejected: [FxHashSet<[String; 4]>; 4] =
            std::array::from_fn(|_| FxHashSet::default());

        let slot_order = self.slot_order.clone();
        for _pass in 0..ascent_passes {
            let mut pass_improved = false;
            for &slot_idx in &slot_order {
                let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                    continue;
                };
                if univ.is_fully_locked {
                    continue;
                }
                let cand_tuples = univ.shortlist_feasible_tuples_by_sensitivity(
                    self.req.catalog,
                    &ShortlistQuery {
                        base_slot: &self.best_inputs[slot_idx],
                        weapon_id: &self.best_inputs[slot_idx].weapon_id,
                        req_eff: self.req_charge_effs[slot_idx],
                        role: self.req.hyp.roles[slot_idx],
                        sens: &self.slot_sens[slot_idx],
                        anomaly_procs: self.slot_anom[slot_idx],
                        team_total_damage: self.probe_team_dmg,
                        team_auras: &fixed_auras_ascent,
                        force_stance: self.force_stances[slot_idx],
                        per_suit_cap,
                    },
                );

                let orig_eqs = self.best_inputs[slot_idx].equip_ids.clone();
                ascent_rejected[slot_idx].insert(orig_eqs.clone());
                let mut win_eqs: Option<([String; 4], SimulationResult, CompiledSlotPanel)> = None;

                for eqs in cand_tuples {
                    if eqs == orig_eqs || ascent_rejected[slot_idx].contains(&eqs) {
                        continue;
                    }
                    self.best_inputs[slot_idx].equip_ids = eqs.clone();
                    let Some(slot_panel) = compute_single_slot_panel(
                        self.req.catalog,
                        &self.best_inputs[slot_idx],
                        &fixed_auras_ascent,
                    ) else {
                        ascent_rejected[slot_idx].insert(eqs);
                        continue;
                    };
                    if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req.squad_template.update_slot_entry_panel(
                            entry,
                            slot_idx,
                            slot_panel.clone(),
                        );
                    }
                    *self.sims_counter += 1;
                    let sim = execute_program(
                        &ascent_sq,
                        self.req.target,
                        self.req.scenario,
                        self.req.horizon_ms,
                        self.req.controller_slot,
                        &self.active_prog,
                        false,
                    );
                    if let Some(sc) = score_real_sim(
                        self.req,
                        &self.best_inputs,
                        &ascent_sq,
                        &self.active_prog,
                        &sim,
                        &self.sched_ults,
                    ) && sc > self.best_score + 1e-5
                    {
                        self.best_score = sc;
                        win_eqs = Some((eqs, sim, slot_panel));
                    } else {
                        ascent_rejected[slot_idx].insert(eqs);
                    }
                }

                if let Some((w_eq, w_sim, w_panel)) = win_eqs {
                    self.best_inputs[slot_idx].equip_ids = w_eq;
                    for (i, rej) in ascent_rejected.iter_mut().enumerate() {
                        if i != slot_idx {
                            rej.clear();
                        }
                    }
                    if let Some(entry) = ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req
                            .squad_template
                            .update_slot_entry_panel(entry, slot_idx, w_panel);
                    }
                    self.refresh_from_sim(&ascent_sq, &w_sim);
                    pass_improved = true;
                } else {
                    self.best_inputs[slot_idx].equip_ids = orig_eqs;
                    if let Some(orig_p) = compute_single_slot_panel(
                        self.req.catalog,
                        &self.best_inputs[slot_idx],
                        &fixed_auras_ascent,
                    ) && let Some(entry) =
                        ascent_sq.iter_mut().find(|s| s.slot as usize == slot_idx)
                    {
                        self.req
                            .squad_template
                            .update_slot_entry_panel(entry, slot_idx, orig_p);
                    }
                }
            }
            if !pass_improved {
                break;
            }
        }
    }

    fn run_hill_climb_with_mask(&mut self, slot_mask: u8) {
        let fixed_auras = collect_team_panel_auras(self.req.catalog, &self.best_inputs);
        let hc_panels = compute_squad_panels(self.req.catalog, &self.best_inputs);
        let mut working_sq = self
            .req
            .squad_template
            .instantiate_with_roles(&hc_panels, &self.req.hyp.roles);
        {
            *self.sims_counter += 1;
            let sim = execute_program(
                &working_sq,
                self.req.target,
                self.req.scenario,
                self.req.horizon_ms,
                self.req.controller_slot,
                &self.active_prog,
                false,
            );
            self.refresh_from_sim(&working_sq, &sim);
        }
        let mut cached_eqs: [[String; 4]; 4] = std::array::from_fn(|i| {
            self.best_inputs
                .get(i)
                .map(|s| s.equip_ids.clone())
                .unwrap_or_default()
        });
        let univ_refs: [Option<&SlotEquipUniverse>; 4] =
            std::array::from_fn(|i| self.req.hyp.universes[i].as_deref());
        let req = self.req;
        let active_prog = &self.active_prog;
        let sched_ults = &self.sched_ults;
        let sims_counter = &mut *self.sims_counter;

        hill_climb_equips_exact(
            req.catalog,
            &HillClimbCtx {
                universes: &univ_refs,
                roles: &req.hyp.roles,
                slot_sens: &self.slot_sens,
                slot_anom: &self.slot_anom,
                team_total_damage: self.probe_team_dmg,
                force_stances: &self.force_stances,
                req_charge_effs: &self.req_charge_effs,
                slot_mask,
            },
            &mut self.best_inputs,
            &mut self.best_score,
            |edited_slot, trial_inputs, trial_panel| {
                let mut panel_opt = Some(trial_panel);
                for entry in &mut working_sq {
                    let si = entry.slot as usize;
                    if cached_eqs[si] != trial_inputs[si].equip_ids {
                        if si == edited_slot {
                            if let Some(p) = panel_opt.take() {
                                req.squad_template.update_slot_entry_panel(entry, si, p);
                                cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                            }
                        } else if let Some(p) =
                            compute_single_slot_panel(req.catalog, &trial_inputs[si], &fixed_auras)
                        {
                            req.squad_template.update_slot_entry_panel(entry, si, p);
                            cached_eqs[si].clone_from(&trial_inputs[si].equip_ids);
                        }
                    }
                }
                *sims_counter += 1;
                let sim = execute_program(
                    &working_sq,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    active_prog,
                    false,
                );
                score_real_sim(
                    req,
                    trial_inputs,
                    &working_sq,
                    active_prog,
                    &sim,
                    sched_ults,
                )
            },
        );
    }

    /// Monotonic Weapon + Joint Equip Re-Adaptation Search (`WeaponsAndEquips`):
    /// starts directly from the exact 1-piece-optimal `KeepWeapons` baseline so
    /// `WeaponsAndEquips >= KeepWeapons` is strictly guaranteed, then re-climbs ONLY slots whose weapon changed.
    fn run_weapon_upgrade_and_reclimb(&mut self) {
        let mut changed_wpn_mask = 0u8;

        // Refresh sensitivities before weapon search
        {
            let panels = compute_squad_panels(self.req.catalog, &self.best_inputs);
            let sq = self
                .req
                .squad_template
                .instantiate_with_roles(&panels, &self.req.hyp.roles);
            *self.sims_counter += 1;
            let sim = execute_program(
                &sq,
                self.req.target,
                self.req.scenario,
                self.req.horizon_ms,
                self.req.controller_slot,
                &self.active_prog,
                false,
            );
            self.refresh_from_sim(&sq, &sim);
        }

        let slot_order = self.slot_order.clone();
        for &slot_idx in &slot_order {
            if self.best_inputs[slot_idx].weapon_locked {
                continue;
            }
            let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            let Some(cat_op) = self
                .req
                .catalog
                .resolve_operator(self.best_inputs[slot_idx].operator_key())
            else {
                continue;
            };
            let w_cands = enumerate_weapon_candidates(
                self.req.catalog,
                cat_op,
                &self.best_inputs[slot_idx],
                self.req.gear_scope,
                self.req.hyp.roles[slot_idx] == ResolvedRole::PureSupport,
            );
            if w_cands.len() <= 1 {
                continue;
            }

            let auras = collect_team_panel_auras(self.req.catalog, &self.best_inputs);
            let orig_wid = self.best_inputs[slot_idx].weapon_id.clone();
            let orig_eqs = self.best_inputs[slot_idx].equip_ids.clone();
            let mut best_wpn_choice: Option<(String, [String; 4])> = None;

            for wid in w_cands {
                if wid == orig_wid {
                    continue;
                }
                let mut adapted_eqs = univ.shortlist_feasible_tuples_by_sensitivity(
                    self.req.catalog,
                    &ShortlistQuery {
                        base_slot: &self.best_inputs[slot_idx],
                        weapon_id: &wid,
                        req_eff: self.req_charge_effs[slot_idx],
                        role: self.req.hyp.roles[slot_idx],
                        sens: &self.slot_sens[slot_idx],
                        anomaly_procs: self.slot_anom[slot_idx],
                        team_total_damage: self.probe_team_dmg,
                        team_auras: &auras,
                        force_stance: self.force_stances[slot_idx],
                        per_suit_cap: 1,
                    },
                );
                adapted_eqs.truncate(1);
                if adapted_eqs.is_empty() {
                    adapted_eqs.push(orig_eqs.clone());
                }

                self.best_inputs[slot_idx].weapon_id.clone_from(&wid);
                for eqs in adapted_eqs {
                    self.best_inputs[slot_idx].equip_ids = eqs.clone();
                    if let Some(p) = compute_single_slot_panel(
                        self.req.catalog,
                        &self.best_inputs[slot_idx],
                        &auras,
                    ) {
                        if !panel_satisfies_suit_lock(&self.best_inputs[slot_idx], &p) {
                            continue;
                        }
                        if p.report.ult_charge_eff + 1e-4 < self.req_charge_effs[slot_idx]
                            && !self.req.preserve_exact_program
                        {
                            continue;
                        }
                    }
                    let panels = compute_squad_panels(self.req.catalog, &self.best_inputs);
                    let sq = self
                        .req
                        .squad_template
                        .instantiate_with_roles(&panels, &self.req.hyp.roles);
                    *self.sims_counter += 1;
                    let sim = execute_program(
                        &sq,
                        self.req.target,
                        self.req.scenario,
                        self.req.horizon_ms,
                        self.req.controller_slot,
                        &self.active_prog,
                        false,
                    );
                    if let Some(sc) = score_real_sim(
                        self.req,
                        &self.best_inputs,
                        &sq,
                        &self.active_prog,
                        &sim,
                        &self.sched_ults,
                    ) && sc > self.best_score + 1e-5
                    {
                        self.best_score = sc;
                        best_wpn_choice = Some((wid.clone(), eqs));
                    }
                }
            }

            if let Some((w_id, w_eq)) = best_wpn_choice {
                self.best_inputs[slot_idx].weapon_id = w_id;
                self.best_inputs[slot_idx].equip_ids = w_eq;
                changed_wpn_mask |= 1u8 << slot_idx;
            } else {
                self.best_inputs[slot_idx].weapon_id = orig_wid;
                self.best_inputs[slot_idx].equip_ids = orig_eqs;
            }
        }

        if changed_wpn_mask != 0 {
            self.run_hill_climb_with_mask(changed_wpn_mask);
        }
    }

    fn finalize_and_validate(self) -> LoadoutOptOutcome {
        let fin_panels = compute_squad_panels(self.req.catalog, &self.best_inputs);
        let fin_sq = self
            .req
            .squad_template
            .instantiate_with_roles(&fin_panels, &self.req.hyp.roles);
        *self.sims_counter += 1;
        let fin_sim = execute_program(
            &fin_sq,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
            false,
        );
        if !self.req.preserve_exact_program && fin_sim.any_blocked {
            let (clean_p, clean_s) = sanitize_candidate_via_dry_run(
                &fin_sq,
                self.req.target,
                self.req.scenario,
                self.req.horizon_ms,
                self.req.controller_slot,
                self.active_prog,
            );
            let dps = clean_s.world.total_damage
                / ((clean_s.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
            return (self.best_inputs, clean_p, dps * 0.25, false);
        }
        let sched_ults = scheduled_ults_for(&fin_sq, &self.active_prog);
        let fin_valid = score_real_sim(
            self.req,
            &self.best_inputs,
            &fin_sq,
            &self.active_prog,
            &fin_sim,
            &sched_ults,
        )
        .is_some();
        let raw_dps = fin_sim.world.total_damage
            / ((fin_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
        let fin_dps = if fin_valid || self.req.preserve_exact_program {
            raw_dps
        } else {
            raw_dps * 0.25
        };
        let prog_unmodified = self.active_prog.len() == self.req.raw_program.len();

        (
            self.best_inputs,
            self.active_prog,
            fin_dps,
            fin_valid && prog_unmodified,
        )
    }
}

/// Optimizes equipment (and weapons when `gear_scope == WeaponsAndEquips`, with strict monotonic
/// `KeepWeapons` lower bound!) for a candidate `raw_program`.
/// When `deep_polish == true`, runs multi-pass coordinate ascent + exact 1-piece & off-piece-shift
/// hill climbing to convergence.
pub(super) fn optimize_loadout_for_program(
    req: &LoadoutOptRequest<'_>,
    sims_counter: &mut u32,
) -> LoadoutOptOutcome {
    let mut best_inputs = req.hyp.seed_inputs.clone();
    let n_slots = best_inputs.len().min(4);

    if req.gear_scope == GearScope::LockedOnly {
        let panels = compute_squad_panels(req.catalog, &best_inputs);
        let sq = req
            .squad_template
            .instantiate_with_roles(&panels, &req.hyp.roles);
        *sims_counter += 1;
        let (prog, sim) = if req.preserve_exact_program {
            (
                req.raw_program.to_vec(),
                execute_program(
                    &sq,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    req.raw_program,
                    false,
                ),
            )
        } else {
            sanitize_candidate_via_dry_run(
                &sq,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                req.raw_program.to_vec(),
            )
        };
        let dps = sim.world.total_damage / ((sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0);
        return (best_inputs, prog, dps, !sim.any_blocked);
    }

    // 1. Virtual-charge probe on realistic 0-charge 3pc baseline to extract exact per-slot
    //    `required_eff` and full-trajectory hit sensitivity Jacobian (`SlotDamageSensitivity`)!
    let base_panels = compute_squad_panels(req.catalog, &best_inputs);
    let base_sq = req
        .squad_template
        .instantiate_with_roles(&base_panels, &req.hyp.roles);
    *sims_counter += 1;
    let probe_sim = probe_program_with_virtual_charge(
        &base_sq,
        req.target,
        req.scenario,
        req.horizon_ms,
        req.controller_slot,
        req.raw_program,
        [3.0; 4],
    );
    let probe_charge =
        compute_slot_charge_reports(&base_sq, &probe_sim.world, req.raw_program, req.scenario);

    let mut req_charge_effs = [1.0_f64; 4];
    let mut slot_sens = [SlotDamageSensitivity::default(); 4];
    let mut slot_anom = [0u32; 4];
    for (d_idx, s) in base_sq.iter().enumerate() {
        let sidx = s.slot as usize;
        if sidx < 4 {
            let raw_req = probe_charge
                .get(d_idx)
                .map(|c| c.required_eff)
                .unwrap_or(1.0);
            req_charge_effs[sidx] = if raw_req > 1.0005 {
                raw_req + req.charge_cushion
            } else {
                1.0
            };
            slot_sens[sidx] = probe_sim.world.slots[d_idx].stats.sensitivity;
            slot_anom[sidx] = probe_sim.world.slots[d_idx].stats.anomaly_procs;
        }
    }
    let probe_team_dmg = probe_sim.world.total_damage.max(1.0);

    let force_stances: [Option<StanceId>; 4] = std::array::from_fn(|i| {
        if req.hyp.stances[i] == StanceId::Default {
            None
        } else {
            Some(req.hyp.stances[i])
        }
    });

    let warm_wpn_only = req.gear_scope == GearScope::WeaponsAndEquips
        && req.deep_polish
        && !req.preserve_exact_program;

    // Pre-seed each unlocked slot with its top sensitivity-ranked charge-feasible 3+1 tuple
    // (skipped when `warm_wpn_only`, where `hyp.seed_inputs` is already the converged `KeepWeapons` winner!)
    if !warm_wpn_only {
        let team_auras = collect_team_panel_auras(req.catalog, &best_inputs);
        for slot_idx in 0..n_slots {
            let Some(univ) = req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            let shortlist = univ.shortlist_feasible_tuples_by_sensitivity(
                req.catalog,
                &ShortlistQuery {
                    base_slot: &best_inputs[slot_idx],
                    weapon_id: &best_inputs[slot_idx].weapon_id,
                    req_eff: req_charge_effs[slot_idx],
                    role: req.hyp.roles[slot_idx],
                    sens: &slot_sens[slot_idx],
                    anomaly_procs: slot_anom[slot_idx],
                    team_total_damage: probe_team_dmg,
                    team_auras: &team_auras,
                    force_stance: force_stances[slot_idx],
                    per_suit_cap: 1,
                },
            );
            if let Some(first_eq) = shortlist.first() {
                best_inputs[slot_idx].equip_ids.clone_from(first_eq);
            }
        }
    }

    // Establish sanitized active program on the charge-adapted squad
    let init_panels = compute_squad_panels(req.catalog, &best_inputs);
    let init_sq = req
        .squad_template
        .instantiate_with_roles(&init_panels, &req.hyp.roles);
    *sims_counter += 1;
    let (active_prog, init_sim) = if req.preserve_exact_program {
        (
            req.raw_program.to_vec(),
            execute_program(
                &init_sq,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                req.raw_program,
                false,
            ),
        )
    } else {
        sanitize_candidate_via_dry_run(
            &init_sq,
            req.target,
            req.scenario,
            req.horizon_ms,
            req.controller_slot,
            req.raw_program.to_vec(),
        )
    };

    let sched_ults = scheduled_ults_for(&init_sq, &active_prog);
    let best_score = score_real_sim(
        req,
        &best_inputs,
        &init_sq,
        &active_prog,
        &init_sim,
        &sched_ults,
    )
    .unwrap_or_else(|| {
        let el_sec = (init_sim.world.clock.elapsed_ms.max(500) as f64) / 1000.0;
        (init_sim.world.total_damage / el_sec) * 0.20
    });

    // Order slots: PureSupport (back -> front) -> SubCore -> PrimaryCore
    let mut slot_order: Vec<usize> = (0..n_slots).collect();
    slot_order.sort_by_key(|&idx| {
        let r = match req.hyp.roles[idx] {
            ResolvedRole::PureSupport => 0,
            ResolvedRole::SubCore => 1,
            ResolvedRole::PrimaryCore => 2,
        };
        (r, std::cmp::Reverse(idx))
    });

    let mut ctx = LoadoutOptCtx {
        req,
        best_inputs,
        active_prog,
        req_charge_effs,
        slot_sens,
        slot_anom,
        probe_team_dmg,
        force_stances,
        sched_ults,
        best_score,
        slot_order,
        sims_counter,
    };
    ctx.refresh_from_sim(&init_sq, &init_sim);

    // 2. Multi-Suit Coordinate Ascent (`KeepWeapons` baseline first!)
    let ascent_passes = if warm_wpn_only {
        0
    } else if req.deep_polish {
        2
    } else {
        1
    };
    ctx.run_coordinate_ascent_passes(ascent_passes);

    // 3. Exact 1-Piece Swap & Suit-Preserving Off-Piece-Shift Hill Climbing (`KeepWeapons` baseline)
    if req.deep_polish && !warm_wpn_only {
        ctx.run_hill_climb_with_mask(0x0F);
    }

    // 4. Monotonic Weapon + Joint Equip Re-Adaptation Search (`WeaponsAndEquips`)
    if req.gear_scope == GearScope::WeaponsAndEquips && req.deep_polish {
        ctx.run_weapon_upgrade_and_reclimb();
    }

    ctx.finalize_and_validate()
}
