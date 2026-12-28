use rustc_hash::FxHashSet;

use crate::combat::api::{
    AttrKey, ChargeStatusCode, GearScope, InstructionActionKind, ProgramInstruction, ResolvedRole,
    ScenarioMode, SlotLoadoutInput, StanceId, TargetInput,
};
use crate::combat::build::domain::consumables::{
    best_cdr_potion, best_single_tactical_item, best_team_tactical_item,
    enumerate_prebattle_potion_candidates, enumerate_tactical_item_candidates, is_stat_potion,
    max_charge_potion,
};
use crate::combat::build::domain::{
    HillClimbCtx, ShortlistQuery, SlotEquipUniverse, count_charge_pieces, hill_climb_equips_exact,
    panel_satisfies_suit_constraint, rank_stat_potions, weapon_has_wisd_will_threshold,
};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels,
};
use crate::combat::catalog::CATALOG;
use crate::combat::engine::observers::SensitivitySink;
use crate::combat::engine::scheduler::{
    SimStepper, SimulationResult, execute_program, execute_program_observed,
};
use crate::combat::engine::world::{PreCompiledSquadTemplate, SquadSlotStatic, WorldState};
use crate::combat::equipment::SlotDamageSensitivity;
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::operators::{MoveList, TeamPanelAura, resolve_instruction_slot};
use crate::combat::plan::beam::{
    sanitize_candidate_via_dry_run, sanitize_candidate_with_sensitivity,
    sustained_controller_closed,
};
use crate::combat::plan::contract::TacticalHypothesis;
use crate::combat::plan::scenario_primary_metric;
use crate::combat::report::energy::{charge_target, program_charge_intervals, tight_charge_factor};

pub(super) type LoadoutOptOutcome = (Vec<SlotLoadoutInput>, Vec<ProgramInstruction>, f64);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LoadoutPass {
    Screen,
    Finalist,
    Reoptimize,
    PolishGear,
    UpgradeWeapons,
    RecheckWeapons,
    ExactProgram,
}

pub(super) struct LoadoutOptRequest<'a> {
    pub incumbent_loadout: &'a [SlotLoadoutInput],
    pub squad_template: &'a PreCompiledSquadTemplate,
    pub hyp: &'a TacticalHypothesis,
    pub gear_scope: GearScope,
    pub auto_consumables: bool,
    pub target: &'a TargetInput,
    pub scenario: ScenarioMode,
    pub horizon_ms: Option<u64>,
    pub controller_slot: u8,
    pub raw_program: &'a [ProgramInstruction],
    pub charge_cushion: f64,
    pub pass: LoadoutPass,
}

impl LoadoutOptRequest<'_> {
    #[inline]
    fn require_primary_ult_closure(&self) -> bool {
        self.pass != LoadoutPass::ExactProgram
    }
}

#[inline]
fn is_threshold_tactical_item(id: Option<&str>) -> bool {
    id.and_then(|id| CATALOG.tactical_item_by_id(id))
        .is_some_and(|item| item.threshold_ratio < 1.0 - 1e-6)
}

#[inline]
fn squad_has_threshold_tactical_item(inputs: &[SlotLoadoutInput]) -> bool {
    inputs
        .iter()
        .any(|s| is_threshold_tactical_item(s.tactical_item_id.as_deref()))
}

#[inline]
fn is_charge_potion(id: Option<&str>) -> bool {
    id.and_then(|id| CATALOG.prebattle_potion_by_id(id))
        .is_some_and(|p| p.ult_charge_eff > 0.0)
}

fn slot_triggered_team_aura_suit(
    world: &WorldState,
    dense_slot: u8,
    suit: &CompiledSuitPassive,
) -> bool {
    let Some(buff_key) = suit.team_aura_buff_key() else {
        return false;
    };
    world
        .buffs
        .iter()
        .any(|b| b.owner_slot == dense_slot && b.key == buff_key)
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
    sq: &[SquadSlotStatic],
    inputs: &[SlotLoadoutInput],
    sim: &SimulationResult,
) -> f64 {
    let mut bonus = 0.0_f64;
    for (d_idx, s) in sq.iter().enumerate() {
        let sp = &s.panel.suit_passive;
        let dup_aura = sp.is_team_aura_suit()
            && sq
                .iter()
                .enumerate()
                .any(|(od, os)| od != d_idx && os.panel.suit_passive.same_suit_as(sp));

        if !dup_aura && slot_triggered_team_aura_suit(&sim.world, d_idx as u8, sp) {
            bonus += 0.015;
        }
        if sp.is_active() && !sp.is_starter_suit() && !dup_aura {
            bonus += 0.008;
        }
        let cp = inputs
            .get(s.slot as usize)
            .map(|inp| count_charge_pieces(&inp.equip_ids))
            .unwrap_or(0);
        bonus -= (cp as f64) * 0.003;
        if s.role == ResolvedRole::PureSupport {
            bonus += (slot_support_scaling_stat(s) as f64) * 1e-5;
        }
    }
    bonus
}

fn consumable_tie_bonus(squad: &[SquadSlotStatic], inputs: &[SlotLoadoutInput]) -> f64 {
    squad
        .iter()
        .map(|member| {
            let slot = &inputs[member.slot as usize];
            -0.0005 * f64::from(slot.tactical_item_id.is_some())
                - 0.0001 * f64::from(slot.prebattle_potion_id.is_some())
        })
        .sum()
}

fn probe_program_with_virtual_charge(
    squad: &[SquadSlotStatic],
    target: &TargetInput,
    scenario: ScenarioMode,
    horizon_ms: Option<u64>,
    ctrl_slot: u8,
    program: &[ProgramInstruction],
    max_effs: [f64; 4],
) -> (SimulationResult, [SlotDamageSensitivity; 4]) {
    let mut sens = [SlotDamageSensitivity::default(); 4];
    let mut observers = SensitivitySink(&mut sens);
    let mut stepper = SimStepper::new_observed(
        squad,
        target,
        scenario,
        horizon_ms,
        ctrl_slot,
        &mut observers,
    );
    stepper.world.virtual_max_charge_eff = Some(max_effs);
    let mut exec_mask = Vec::with_capacity(program.len());
    let mut scratch = MoveList::default();
    for (idx, inst) in program.iter().enumerate() {
        let ok = stepper.step_instruction_observed(idx, inst, &mut scratch, &mut observers);
        exec_mask.push(ok);
    }
    let sim = stepper.finish_observed(exec_mask, &mut observers);
    (sim, sens)
}

fn scheduled_ults_for(sq: &[SquadSlotStatic], prog: &[ProgramInstruction]) -> [u32; 4] {
    let mut counts = [0u32; 4];
    for inst in prog {
        if inst.is_base_ult()
            && let Some(d_idx) = resolve_instruction_slot(
                sq,
                inst.slot,
                &inst.operator_id,
                |s| s.slot,
                |s| s.operator_id,
            )
            && d_idx < 4
        {
            counts[d_idx] += 1;
        }
    }
    counts
}

// The program is fixed within a search, so completed counts compare the
// same fraction of its instructions. Damage cannot outweigh a missing step.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(super) enum LoadoutScore {
    Incomplete {
        completed: usize,
        negative_gap: f64,
        damage_rate: f64,
        consumable_tie: f64,
    },
    Complete {
        damage_rate: f64,
        consumable_tie: f64,
        gear_tie: f64,
    },
}

impl LoadoutScore {
    pub(super) fn from_execution(
        feasible: bool,
        completed: usize,
        charges: &[crate::combat::api::SlotChargeReport],
        damage_rate: f64,
    ) -> Self {
        if feasible {
            Self::Complete {
                damage_rate,
                consumable_tie: 0.0,
                gear_tie: 0.0,
            }
        } else {
            let negative_gap = charges
                .iter()
                .map(|cr| (cr.actual_eff - cr.required_eff).min(0.0))
                .sum();
            Self::Incomplete {
                completed,
                negative_gap,
                damage_rate,
                consumable_tie: 0.0,
            }
        }
    }
}

fn score_real_sim(
    req: &LoadoutOptRequest<'_>,
    inputs: &[SlotLoadoutInput],
    sq: &[SquadSlotStatic],
    prog: &[ProgramInstruction],
    sim: &SimulationResult,
    sched_ults: &[u32; 4],
) -> Option<LoadoutScore> {
    let charges = program_charge_intervals(
        sq,
        &sim.world,
        prog,
        req.scenario,
        req.charge_cushion,
        req.require_primary_ult_closure(),
    );
    let mut complete = !sim.any_blocked;
    let mut tight = 0;
    let mut negative_gap = 0.0;
    for ((_, state, charge), &scheduled) in charges.zip(sched_ults) {
        complete &= charge.status != ChargeStatusCode::Deficit
            && state.stats.ult_casts >= scheduled
            && (!req.auto_consumables || scheduled == 0 || !charge.status.is_shortfall());
        tight += u8::from(charge.status == ChargeStatusCode::Tight);
        negative_gap += (charge.actual_eff - charge.required_eff).min(0.0);
    }
    if req.pass != LoadoutPass::ExactProgram {
        let missing_primary = req.scenario == ScenarioMode::Sustained
            && sq.iter().any(|s| s.role == ResolvedRole::PrimaryCore)
            && !sq
                .iter()
                .zip(sim.world.active_slots())
                .any(|(s, state)| s.role == ResolvedRole::PrimaryCore && state.stats.ult_casts > 0);
        let unclosed_ctrl =
            req.scenario == ScenarioMode::Sustained && !sustained_controller_closed(&sim.world);
        if !req.auto_consumables && (!complete || missing_primary || unclosed_ctrl) {
            return None;
        }
        complete &= !missing_primary && !unclosed_ctrl;
    }
    let base_metric = scenario_primary_metric(
        req.scenario,
        sim.world.total_damage,
        sim.world.clock.elapsed_ms,
    );
    let gear_score = base_metric * tight_charge_factor(tight, req.charge_cushion)
        + squad_micro_tie_bonus(sq, inputs, sim);
    let consumable_tie = if req.auto_consumables {
        consumable_tie_bonus(sq, inputs)
    } else {
        0.0
    };
    if complete {
        return Some(LoadoutScore::Complete {
            damage_rate: if req.auto_consumables
                || req.scenario == ScenarioMode::Sustained && req.pass == LoadoutPass::PolishGear
            {
                base_metric
            } else {
                gear_score
            },
            consumable_tie,
            gear_tie: gear_score,
        });
    }
    Some(LoadoutScore::Incomplete {
        completed: sim.executed_mask.iter().filter(|&&ok| ok).count(),
        negative_gap,
        damage_rate: if req.auto_consumables {
            base_metric
        } else {
            gear_score
        },
        consumable_tie,
    })
}

struct LoadoutOptCtx<'a> {
    req: &'a LoadoutOptRequest<'a>,
    best_inputs: Vec<SlotLoadoutInput>,
    incumbent_score: Option<LoadoutScore>,
    active_prog: Vec<ProgramInstruction>,
    req_charge_effs: [f64; 4],
    slot_sens: [SlotDamageSensitivity; 4],
    slot_anom: [u32; 4],
    probe_team_dmg: f64,
    force_stances: [Option<StanceId>; 4],
    sched_ults: [u32; 4],
    best_score: LoadoutScore,
    slot_order: Vec<usize>,
    sims_counter: &'a mut u32,
}

struct ConsumableTrial {
    inputs: Vec<SlotLoadoutInput>,
    squad: Vec<SquadSlotStatic>,
    sim: SimulationResult,
    score: LoadoutScore,
}

fn keep_better_consumable_trial(
    best: &mut Option<ConsumableTrial>,
    trial: Option<ConsumableTrial>,
) {
    if let Some(trial) = trial
        && best.as_ref().is_none_or(|best| trial.score > best.score)
    {
        *best = Some(trial);
    }
}

impl<'a> LoadoutOptCtx<'a> {
    fn evaluate_consumable_trial(
        &self,
        inputs: Vec<SlotLoadoutInput>,
        base_squad: &[SquadSlotStatic],
        auras: &[(usize, TeamPanelAura)],
        sims: &mut u32,
    ) -> Option<ConsumableTrial> {
        let mut squad = base_squad.to_vec();
        for member in &mut squad {
            let slot = member.slot as usize;
            let input = &inputs[slot];
            let base = &self.best_inputs[slot];
            let changed = input.tactical_item_id != base.tactical_item_id
                || input.prebattle_potion_id != base.prebattle_potion_id
                || input.equip_ids != base.equip_ids;
            let updated = if changed {
                Some(compute_single_slot_panel(input, auras)?)
            } else {
                None
            };
            let panel = updated.as_ref().unwrap_or(&member.panel);
            let equips_unchanged =
                input.equip_ids == base.equip_ids || self.req.gear_scope == GearScope::LockedOnly;
            if panel.report.stance_id != self.req.hyp.stances[slot]
                || !panel_satisfies_suit_constraint(input, panel, equips_unchanged)
            {
                return None;
            }
            if let Some(panel) = updated {
                self.req
                    .squad_template
                    .update_slot_entry_panel(member, slot, panel);
            }
        }
        *sims += 1;
        let sim = execute_program(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
        );
        let score = score_real_sim(
            self.req,
            &inputs,
            &squad,
            &self.active_prog,
            &sim,
            &self.sched_ults,
        )?;
        Some(ConsumableTrial {
            inputs,
            squad,
            sim,
            score,
        })
    }

    fn accept_consumable_trial(
        &mut self,
        trial: Option<ConsumableTrial>,
    ) -> Option<Vec<SquadSlotStatic>> {
        let trial = trial.filter(|t| t.score > self.best_score)?;
        let mut sensitivity = [SlotDamageSensitivity::default(); 4];
        *self.sims_counter += 1;
        let sim = execute_program_observed(
            &trial.squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
            &mut SensitivitySink(&mut sensitivity),
        );
        self.refresh_from_sim(&trial.squad, &sim, &sensitivity);
        self.best_inputs = trial.inputs;
        self.best_score = trial.score;
        Some(trial.squad)
    }

    fn adapt_consumable_equips(
        &self,
        inputs: &mut [SlotLoadoutInput],
        slot: usize,
        req_eff: f64,
        auras: &[(usize, TeamPanelAura)],
    ) -> bool {
        let Some(univ) = self.req.hyp.universes[slot]
            .as_deref()
            .filter(|u| !u.is_fully_locked)
        else {
            return false;
        };
        let Some(equips) = univ
            .best_tuple_by_sensitivity(&ShortlistQuery {
                base_slot: &inputs[slot],
                weapon_id: &inputs[slot].weapon_id,
                req_eff,
                include_below_req_eff: false,
                role: self.req.hyp.roles[slot],
                sens: &self.slot_sens[slot],
                anomaly_procs: self.slot_anom[slot],
                team_total_damage: self.probe_team_dmg,
                team_auras: auras,
                force_stance: self.force_stances[slot],
                per_suit_cap: 1,
            })
            .filter(|eq| *eq != inputs[slot].equip_ids)
        else {
            return false;
        };
        inputs[slot].equip_ids = equips;
        true
    }

    fn adapt_lowest_charge_equips(
        &self,
        inputs: &mut [SlotLoadoutInput],
        slot: usize,
        auras: &[(usize, TeamPanelAura)],
    ) -> bool {
        let Some(univ) = self.req.hyp.universes[slot]
            .as_deref()
            .filter(|u| !u.is_fully_locked)
        else {
            return false;
        };
        let Some(equips) = univ
            .lowest_charge_tuple_by_sensitivity(&ShortlistQuery {
                base_slot: &inputs[slot],
                weapon_id: &inputs[slot].weapon_id,
                req_eff: 1.0,
                include_below_req_eff: false,
                role: self.req.hyp.roles[slot],
                sens: &self.slot_sens[slot],
                anomaly_procs: self.slot_anom[slot],
                team_total_damage: self.probe_team_dmg,
                team_auras: auras,
                force_stance: self.force_stances[slot],
                per_suit_cap: 1,
            })
            .filter(|eq| *eq != inputs[slot].equip_ids)
        else {
            return false;
        };
        inputs[slot].equip_ids = equips;
        true
    }

    fn seed_blocked_program(&mut self, squad: &[SquadSlotStatic], sim: &SimulationResult) {
        let charges: smallvec::SmallVec<[_; 4]> = program_charge_intervals(
            squad,
            &sim.world,
            &self.active_prog,
            self.req.scenario,
            self.req.charge_cushion,
            self.req.require_primary_ult_closure(),
        )
        .collect();
        let needs_energy =
            charges
                .iter()
                .zip(self.sched_ults)
                .any(|((_, state, charge), scheduled)| {
                    scheduled > state.stats.ult_casts.min(255)
                        || charge.status == ChargeStatusCode::Deficit
                });
        let tactical = needs_energy.then(best_single_tactical_item).flatten();
        let team_tactical = needs_energy.then(best_team_tactical_item).flatten();
        let max_charge = max_charge_potion();
        let cdr = best_cdr_potion();
        let mut inputs = self.best_inputs.clone();
        let mut team_inputs = self.best_inputs.clone();
        let mut low_charge_inputs = self.best_inputs.clone();
        let auras = collect_team_panel_auras(&inputs);
        let mut changed = false;
        let mut team_changed = false;
        let mut low_charge_changed = false;
        for (d_idx, (member, _, charge)) in charges.into_iter().enumerate() {
            let slot = member.slot as usize;
            let input = &mut inputs[slot];
            if !input.tactical_item_locked
                && input.tactical_item_id.is_none()
                && member.accepts_sp_convert
            {
                if let Some(id) = tactical {
                    input.tactical_item_id = Some(id.to_owned());
                    changed = true;
                    low_charge_inputs[slot].tactical_item_id = Some(id.to_owned());
                    low_charge_changed = true;
                }
                if let Some(tid) = team_tactical {
                    team_inputs[slot].tactical_item_id = Some(tid.to_owned());
                    team_changed = true;
                }
            }
            if is_threshold_tactical_item(low_charge_inputs[slot].tactical_item_id.as_deref()) {
                if !low_charge_inputs[slot].prebattle_potion_locked
                    && is_charge_potion(low_charge_inputs[slot].prebattle_potion_id.as_deref())
                {
                    low_charge_inputs[slot].prebattle_potion_id = None;
                    low_charge_changed = true;
                }
                if self.req.gear_scope != GearScope::LockedOnly {
                    low_charge_changed |=
                        self.adapt_lowest_charge_equips(&mut low_charge_inputs, slot, &auras);
                }
            }
            if input.prebattle_potion_locked {
                continue;
            }
            let blocked_combo =
                self.active_prog
                    .iter()
                    .zip(&sim.executed_mask)
                    .any(|(inst, &ok)| {
                        !ok && inst.action == InstructionActionKind::Combo
                            && resolve_instruction_slot(
                                squad,
                                inst.slot,
                                &inst.operator_id,
                                |s| s.slot,
                                |s| s.operator_id,
                            ) == Some(d_idx)
                    });
            let potion = if blocked_combo && cdr.is_some() {
                cdr
            } else if charge.status.is_shortfall() {
                max_charge.map(|p| p.id.as_str())
            } else {
                None
            };
            if let Some(id) = potion
                && input.prebattle_potion_id.as_deref() != Some(id)
            {
                input.prebattle_potion_id = Some(id.to_owned());
                self.adapt_consumable_equips(&mut inputs, slot, self.req_charge_effs[slot], &auras);
                changed = true;
                team_inputs[slot].prebattle_potion_id = Some(id.to_owned());
                self.adapt_consumable_equips(
                    &mut team_inputs,
                    slot,
                    self.req_charge_effs[slot],
                    &auras,
                );
                team_changed = true;
                if blocked_combo && cdr == Some(id) {
                    low_charge_inputs[slot].prebattle_potion_id = Some(id.to_owned());
                    low_charge_changed = true;
                }
            }
        }
        let mut sims = 0;
        let mut best = None;
        if changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(inputs, squad, &auras, &mut sims),
            );
        }
        if team_changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(team_inputs, squad, &auras, &mut sims),
            );
        }
        if low_charge_changed {
            keep_better_consumable_trial(
                &mut best,
                self.evaluate_consumable_trial(low_charge_inputs, squad, &auras, &mut sims),
            );
        }
        *self.sims_counter += sims;
        self.accept_consumable_trial(best);
    }

    fn optimize_consumables(&mut self) -> bool {
        if !self.req.auto_consumables {
            return false;
        }
        let is_screen = self.req.pass == LoadoutPass::Screen
            || (matches!(
                self.req.pass,
                LoadoutPass::Reoptimize | LoadoutPass::UpgradeWeapons | LoadoutPass::RecheckWeapons
            ) && matches!(self.best_score, LoadoutScore::Complete { .. }));
        let screen_single_tactical = best_single_tactical_item();
        let screen_team_tactical = best_team_tactical_item();
        let screen_max_charge = max_charge_potion().map(|p| p.id.as_str());
        let screen_best_cdr = best_cdr_potion();
        let mut changed = false;
        let auras = collect_team_panel_auras(&self.best_inputs);
        let mut squad = self.req.squad_template.instantiate_with_roles(
            &compute_squad_panels(&self.best_inputs),
            &self.req.hyp.roles,
        );
        let slot_order = self.slot_order.clone();
        let any_slot_needs_energy = self.req_charge_effs.iter().any(|&e| e > 1.0005)
            || !matches!(self.best_score, LoadoutScore::Complete { .. });
        let mut screen_team_tactical_trials = 0usize;
        for &slot in &slot_order {
            let Some(template) = &self.req.squad_template.slots[slot] else {
                continue;
            };
            if self.best_inputs[slot].tactical_item_locked || !template.accepts_sp_convert {
                continue;
            }
            let slot_casts_ult = self
                .active_prog
                .iter()
                .any(|p| p.slot as usize == slot && p.is_base_ult())
                || (self.req.require_primary_ult_closure()
                    && self.req.hyp.roles[slot] == ResolvedRole::PrimaryCore);
            let ids = if is_screen {
                let slot_needs_self_energy = slot_casts_ult
                    && (self.req_charge_effs[slot] > 1.0005
                        || !matches!(self.best_score, LoadoutScore::Complete { .. }));
                let mut reps = Vec::with_capacity(3);
                if self.best_inputs[slot].tactical_item_id.is_some() {
                    reps.push(None);
                }
                if slot_needs_self_energy && let Some(id) = screen_single_tactical {
                    reps.push(Some(id));
                }
                if (any_slot_needs_energy || screen_team_tactical_trials < 1)
                    && screen_team_tactical_trials < 2
                    && let Some(id) = screen_team_tactical
                    && !reps.contains(&Some(id))
                {
                    reps.push(Some(id));
                    screen_team_tactical_trials += 1;
                }
                reps
            } else {
                enumerate_tactical_item_candidates(template.accepts_sp_convert)
                    .into_iter()
                    .filter(|&id| {
                        slot_casts_ult
                            || id
                                .and_then(|tid| CATALOG.tactical_item_by_id(tid))
                                .is_none_or(|item| item.is_team)
                    })
                    .collect()
            };
            let trials = crate::par_map(&ids, |&id| {
                if id == self.best_inputs[slot].tactical_item_id.as_deref() {
                    return (0, None);
                }
                let mut sims = 0;
                let mut inputs = self.best_inputs.clone();
                inputs[slot].tactical_item_id = id.map(str::to_owned);
                let mut best =
                    self.evaluate_consumable_trial(inputs.clone(), &squad, &auras, &mut sims);
                let mut adapted = false;
                let mut target_inputs = inputs.clone();
                if self.req.gear_scope != GearScope::LockedOnly
                    && let Some(trial) = &best
                {
                    let charges = program_charge_intervals(
                        &trial.squad,
                        &trial.sim.world,
                        &self.active_prog,
                        self.req.scenario,
                        self.req.charge_cushion,
                        self.req.require_primary_ult_closure(),
                    );
                    for (member, _, charge) in charges {
                        let m_slot = member.slot as usize;
                        let target = charge_target(charge.required_eff, self.req.charge_cushion);
                        if target + 1e-4 < self.req_charge_effs[m_slot] {
                            adapted |= self.adapt_consumable_equips(
                                &mut target_inputs,
                                m_slot,
                                target,
                                &auras,
                            );
                        }
                    }
                }
                if adapted {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(target_inputs, &squad, &auras, &mut sims),
                    );
                }
                // Threshold tactical items (<50% energy) can fail to trigger when charge
                // gear or a charge potion pushes energy above 50% too early. Test dropping
                // charge alongside the tactical item as well.
                if (!is_screen || !matches!(self.best_score, LoadoutScore::Complete { .. }))
                    && is_threshold_tactical_item(id)
                {
                    let is_team = id
                        .and_then(|tid| CATALOG.tactical_item_by_id(tid))
                        .is_some_and(|item| item.is_team);
                    let mut low_inputs = inputs;
                    let mut low_changed = false;
                    if !low_inputs[slot].prebattle_potion_locked
                        && is_charge_potion(low_inputs[slot].prebattle_potion_id.as_deref())
                    {
                        low_inputs[slot].prebattle_potion_id = None;
                        low_changed = true;
                    }
                    if self.req.gear_scope != GearScope::LockedOnly {
                        for m_slot in 0..low_inputs.len().min(4) {
                            if m_slot == slot || is_team {
                                low_changed |= self.adapt_lowest_charge_equips(
                                    &mut low_inputs,
                                    m_slot,
                                    &auras,
                                );
                            }
                        }
                    }
                    if low_changed {
                        keep_better_consumable_trial(
                            &mut best,
                            self.evaluate_consumable_trial(low_inputs, &squad, &auras, &mut sims),
                        );
                    }
                }
                (sims, best)
            });
            if let Some(winner) = self.accept_consumable_trials(trials) {
                squad = winner;
                changed = true;
            }
        }
        for &slot in &slot_order {
            let Some(template) = &self.req.squad_template.slots[slot] else {
                continue;
            };
            if self.best_inputs[slot].prebattle_potion_locked {
                continue;
            }
            let elem = CATALOG.raw.operators[template.operator_id].element;
            let ids = enumerate_prebattle_potion_candidates(elem, self.req.hyp.roles[slot]);
            let input = &self.best_inputs[slot];
            let stat_potions = rank_stat_potions(
                &ShortlistQuery {
                    base_slot: input,
                    weapon_id: &input.weapon_id,
                    req_eff: self.req_charge_effs[slot],
                    include_below_req_eff: false,
                    role: self.req.hyp.roles[slot],
                    sens: &self.slot_sens[slot],
                    anomaly_procs: self.slot_anom[slot],
                    team_total_damage: self.probe_team_dmg,
                    team_auras: &auras,
                    force_stance: Some(self.req.hyp.stances[slot]),
                    per_suit_cap: 1,
                },
                &ids,
            );
            let stat_cap = if is_screen { 1 } else { 2 };
            let slot_needs_charge = self.req_charge_effs[slot] > 1.0005
                || !matches!(self.best_score, LoadoutScore::Complete { .. });
            let slot_casts_combo = self
                .active_prog
                .iter()
                .any(|p| p.slot as usize == slot && p.action == InstructionActionKind::Combo);
            let slot_has_threshold_stance = self.req.gear_scope != GearScope::LockedOnly
                && (self.force_stances[slot].is_some()
                    || weapon_has_wisd_will_threshold(&input.weapon_id));
            let top_all_attrs_id = is_screen
                .then(|| {
                    ids.iter()
                        .flatten()
                        .filter_map(|&id| CATALOG.prebattle_potion_by_id(id))
                        .filter(|p| p.all_attrs > 0.0)
                        .max_by(|a, b| a.all_attrs.total_cmp(&b.all_attrs))
                        .map(|p| p.id.as_str())
                })
                .flatten();
            let ids: Vec<_> = ids
                .into_iter()
                .filter(|&id| {
                    let Some(pid) = id else {
                        return !is_screen || input.prebattle_potion_id.is_some();
                    };
                    let Some(p) = CATALOG.prebattle_potion_by_id(pid) else {
                        return true;
                    };
                    if is_screen {
                        stat_potions.iter().take(stat_cap).any(|&sid| sid == p.id)
                            || (slot_needs_charge && screen_max_charge == Some(p.id.as_str()))
                            || (slot_casts_combo && screen_best_cdr == Some(p.id.as_str()))
                            || (slot_has_threshold_stance
                                && top_all_attrs_id == Some(p.id.as_str()))
                            || (p.def_pct != 0.0 && self.req.target.conditions.enemy_attacks)
                    } else {
                        !is_stat_potion(p)
                            || stat_potions.iter().take(stat_cap).any(|&sid| sid == p.id)
                            || (p.def_pct != 0.0 && self.req.target.conditions.enemy_attacks)
                            || (p.all_attrs != 0.0 && self.req.gear_scope != GearScope::LockedOnly)
                    }
                })
                .collect();
            let trials = crate::par_map(&ids, |&id| {
                if id == self.best_inputs[slot].prebattle_potion_id.as_deref() {
                    return (0, None);
                }
                let mut sims = 0;
                let mut inputs = self.best_inputs.clone();
                inputs[slot].prebattle_potion_id = id.map(str::to_owned);
                let mut best =
                    self.evaluate_consumable_trial(inputs.clone(), &squad, &auras, &mut sims);
                let mut adapted_inputs = inputs.clone();
                let adapted = self.req.gear_scope != GearScope::LockedOnly
                    && id
                        .and_then(|id| CATALOG.prebattle_potion_by_id(id))
                        .is_some_and(|p| p.ult_charge_eff > 0.0 || p.all_attrs > 0.0)
                    && self.adapt_consumable_equips(
                        &mut adapted_inputs,
                        slot,
                        self.req_charge_effs[slot],
                        &auras,
                    );
                if adapted {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(adapted_inputs, &squad, &auras, &mut sims),
                    );
                }
                if !is_screen
                    && self.req.gear_scope != GearScope::LockedOnly
                    && squad_has_threshold_tactical_item(&inputs)
                    && self.adapt_lowest_charge_equips(&mut inputs, slot, &auras)
                {
                    keep_better_consumable_trial(
                        &mut best,
                        self.evaluate_consumable_trial(inputs, &squad, &auras, &mut sims),
                    );
                }
                (sims, best)
            });
            if let Some(winner) = self.accept_consumable_trials(trials) {
                squad = winner;
                changed = true;
            }
        }
        changed
    }

    fn accept_consumable_trials(
        &mut self,
        trials: Vec<(u32, Option<ConsumableTrial>)>,
    ) -> Option<Vec<SquadSlotStatic>> {
        let mut best = None;
        for (sims, trial) in trials {
            *self.sims_counter += sims;
            keep_better_consumable_trial(&mut best, trial);
        }
        self.accept_consumable_trial(best)
    }

    fn trim_redundant_consumables(&mut self) {
        if !self.req.auto_consumables {
            return;
        }
        let auras = collect_team_panel_auras(&self.best_inputs);
        let mut squad = self.req.squad_template.instantiate_with_roles(
            &compute_squad_panels(&self.best_inputs),
            &self.req.hyp.roles,
        );
        let mut sims = 0;
        for slot in self.slot_order.clone() {
            let input = &self.best_inputs[slot];
            if !input.tactical_item_locked && input.tactical_item_id.is_some() {
                let mut trial = self.best_inputs.clone();
                trial[slot].tactical_item_id = None;
                let trial = self.evaluate_consumable_trial(trial, &squad, &auras, &mut sims);
                if let Some(winner) = self.accept_consumable_trial(trial) {
                    squad = winner;
                }
            }
            let input = &self.best_inputs[slot];
            if !input.prebattle_potion_locked && input.prebattle_potion_id.is_some() {
                let mut trial = self.best_inputs.clone();
                trial[slot].prebattle_potion_id = None;
                let trial = self.evaluate_consumable_trial(trial, &squad, &auras, &mut sims);
                if let Some(winner) = self.accept_consumable_trial(trial) {
                    squad = winner;
                }
            }
        }
        *self.sims_counter += sims;
    }

    fn refresh_from_sim(
        &mut self,
        sq: &[SquadSlotStatic],
        sim: &SimulationResult,
        sim_sens: &[SlotDamageSensitivity; 4],
    ) {
        let charges = program_charge_intervals(
            sq,
            &sim.world,
            &self.active_prog,
            self.req.scenario,
            self.req.charge_cushion,
            self.req.require_primary_ult_closure(),
        );
        self.probe_team_dmg = sim.world.total_damage.max(1.0);
        for (d_idx, (s, state, charge)) in charges.enumerate() {
            let sidx = s.slot as usize;
            if sidx < 4 {
                self.req_charge_effs[sidx] =
                    charge_target(charge.required_eff, self.req.charge_cushion);
                self.slot_sens[sidx] = sim_sens[d_idx];
                self.slot_anom[sidx] = state.stats.anomaly_procs;
            }
        }
    }

    fn run_coordinate_ascent_passes(&mut self, ascent_passes: usize) {
        if ascent_passes == 0 {
            return;
        }
        let per_suit_cap = if self.req.pass != LoadoutPass::Screen {
            2
        } else {
            1
        };
        let fixed_auras_ascent = collect_team_panel_auras(&self.best_inputs);
        let init_ascent_panels = compute_squad_panels(&self.best_inputs);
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
                let cand_tuples = univ.shortlist_feasible_tuples_by_sensitivity(&ShortlistQuery {
                    base_slot: &self.best_inputs[slot_idx],
                    weapon_id: &self.best_inputs[slot_idx].weapon_id,
                    req_eff: self.req_charge_effs[slot_idx],
                    include_below_req_eff: is_threshold_tactical_item(
                        self.best_inputs[slot_idx].tactical_item_id.as_deref(),
                    ),
                    role: self.req.hyp.roles[slot_idx],
                    sens: &self.slot_sens[slot_idx],
                    anomaly_procs: self.slot_anom[slot_idx],
                    team_total_damage: self.probe_team_dmg,
                    team_auras: &fixed_auras_ascent,
                    force_stance: self.force_stances[slot_idx],
                    per_suit_cap,
                });

                let orig_eqs = self.best_inputs[slot_idx].equip_ids.clone();
                ascent_rejected[slot_idx].insert(orig_eqs.clone());
                let mut win_eqs: Option<(
                    [String; 4],
                    SimulationResult,
                    [SlotDamageSensitivity; 4],
                    CompiledSlotPanel,
                )> = None;

                for eqs in cand_tuples {
                    if eqs == orig_eqs || ascent_rejected[slot_idx].contains(&eqs) {
                        continue;
                    }
                    self.best_inputs[slot_idx].equip_ids = eqs.clone();
                    let Some(slot_panel) =
                        compute_single_slot_panel(&self.best_inputs[slot_idx], &fixed_auras_ascent)
                    else {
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
                    let mut trial_sens = [SlotDamageSensitivity::default(); 4];
                    let sim = execute_program_observed(
                        &ascent_sq,
                        self.req.target,
                        self.req.scenario,
                        self.req.horizon_ms,
                        self.req.controller_slot,
                        &self.active_prog,
                        &mut SensitivitySink(&mut trial_sens),
                    );
                    if let Some(sc) = score_real_sim(
                        self.req,
                        &self.best_inputs,
                        &ascent_sq,
                        &self.active_prog,
                        &sim,
                        &self.sched_ults,
                    ) && sc > self.best_score
                    {
                        self.best_score = sc;
                        win_eqs = Some((eqs, sim, trial_sens, slot_panel));
                    } else {
                        ascent_rejected[slot_idx].insert(eqs);
                    }
                }

                if let Some((w_eq, w_sim, w_sens, w_panel)) = win_eqs {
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
                    self.refresh_from_sim(&ascent_sq, &w_sim, &w_sens);
                    pass_improved = true;
                } else {
                    self.best_inputs[slot_idx].equip_ids = orig_eqs;
                    if let Some(orig_p) =
                        compute_single_slot_panel(&self.best_inputs[slot_idx], &fixed_auras_ascent)
                        && let Some(entry) =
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

    fn refresh_sensitivities(&mut self) {
        let panels = compute_squad_panels(&self.best_inputs);
        let squad = self
            .req
            .squad_template
            .instantiate_with_roles(&panels, &self.req.hyp.roles);
        *self.sims_counter += 1;
        let mut sens = [SlotDamageSensitivity::default(); 4];
        let sim = execute_program_observed(
            &squad,
            self.req.target,
            self.req.scenario,
            self.req.horizon_ms,
            self.req.controller_slot,
            &self.active_prog,
            &mut SensitivitySink(&mut sens),
        );
        self.refresh_from_sim(&squad, &sim, &sens);
    }

    fn run_hill_climb(&mut self) {
        let fixed_auras = collect_team_panel_auras(&self.best_inputs);
        self.refresh_sensitivities();
        let univ_refs: [Option<&SlotEquipUniverse>; 4] =
            std::array::from_fn(|i| self.req.hyp.universes[i].as_deref());
        let req = self.req;
        let active_prog = &self.active_prog;
        let sched_ults = &self.sched_ults;
        let sims_counter = &mut *self.sims_counter;

        let allow_below_req_eff = squad_has_threshold_tactical_item(&self.best_inputs);
        hill_climb_equips_exact(
            &HillClimbCtx {
                universes: &univ_refs,
                roles: &req.hyp.roles,
                slot_sens: &self.slot_sens,
                slot_anom: &self.slot_anom,
                team_total_damage: self.probe_team_dmg,
                force_stances: &self.force_stances,
                req_charge_effs: &self.req_charge_effs,
                allow_below_req_eff,
            },
            &mut self.best_inputs,
            &mut self.best_score,
            |slot, inputs, trials| {
                let panels = compute_squad_panels(inputs);
                let squad = req
                    .squad_template
                    .instantiate_with_roles(&panels, &req.hyp.roles);
                let dense = squad.iter().position(|s| s.slot as usize == slot).unwrap();
                *sims_counter += trials.len() as u32;
                crate::par_map(trials, |eqs| {
                    let mut trial = inputs.to_vec();
                    trial[slot].equip_ids.clone_from(eqs);
                    let panel = compute_single_slot_panel(&trial[slot], &fixed_auras)?;
                    let mut sq = squad.clone();
                    req.squad_template
                        .update_slot_entry_panel(&mut sq[dense], slot, panel);
                    let sim = execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        active_prog,
                    );
                    score_real_sim(req, &trial, &sq, active_prog, &sim, sched_ults)
                })
            },
        );
    }

    fn upgrade_weapons(&mut self) -> bool {
        let mut changed = false;

        let slot_order = self.slot_order.clone();
        for &slot_idx in &slot_order {
            if self.best_inputs[slot_idx].weapon_locked {
                continue;
            }
            let Some(univ) = self.req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.weapon_ids.len() <= 1 {
                continue;
            }

            let auras = collect_team_panel_auras(&self.best_inputs);
            let orig_wid = &self.best_inputs[slot_idx].weapon_id;
            let orig_eqs = &self.best_inputs[slot_idx].equip_ids;
            let trial_wids: Vec<_> = univ
                .weapon_ids
                .iter()
                .filter(|wid| *wid != orig_wid)
                .collect();

            let base_inputs = &self.best_inputs;
            let req = self.req;
            let req_eff = self.req_charge_effs[slot_idx];
            let sens = &self.slot_sens[slot_idx];
            let anom = self.slot_anom[slot_idx];
            let team_dmg = self.probe_team_dmg;
            let force_stance = self.force_stances[slot_idx];
            let active_prog = &self.active_prog;
            let sched_ults = &self.sched_ults;

            let evals = crate::par_map(&trial_wids, |&wid| {
                let threshold_tactical =
                    is_threshold_tactical_item(base_inputs[slot_idx].tactical_item_id.as_deref());
                // The final sweep compares single weapon swaps on the winning equips.
                let adapted_eqs = if req.pass == LoadoutPass::RecheckWeapons {
                    Vec::new()
                } else {
                    univ.shortlist_feasible_tuples_by_sensitivity(&ShortlistQuery {
                        base_slot: &base_inputs[slot_idx],
                        weapon_id: wid,
                        req_eff,
                        include_below_req_eff: threshold_tactical,
                        role: req.hyp.roles[slot_idx],
                        sens,
                        anomaly_procs: anom,
                        team_total_damage: team_dmg,
                        team_auras: &auras,
                        force_stance,
                        per_suit_cap: 1,
                    })
                };
                let adapted_cap = if weapon_has_wisd_will_threshold(wid) || threshold_tactical {
                    2
                } else {
                    1
                };
                let choices = std::iter::once(orig_eqs.clone()).chain(
                    adapted_eqs
                        .into_iter()
                        .filter(|eq| eq != orig_eqs)
                        .take(adapted_cap),
                );

                let mut trial_inputs = base_inputs.clone();
                trial_inputs[slot_idx].weapon_id.clone_from(wid);
                let mut local_sims = 0u32;
                let mut scored = Vec::with_capacity(1 + adapted_cap);
                for eqs in choices {
                    let equips_unchanged = eqs == *orig_eqs;
                    trial_inputs[slot_idx].equip_ids = eqs.clone();
                    let panels = compute_squad_panels(&trial_inputs);
                    let Some(p) = &panels[slot_idx] else {
                        continue;
                    };
                    if !panel_satisfies_suit_constraint(
                        &trial_inputs[slot_idx],
                        p,
                        equips_unchanged,
                    ) || p.report.stance_id != req.hyp.stances[slot_idx]
                        || (!threshold_tactical
                            && req.pass != LoadoutPass::ExactProgram
                            && p.report.ult_charge_eff + 1e-4 < req_eff - req.charge_cushion)
                    {
                        continue;
                    }
                    let sq = req
                        .squad_template
                        .instantiate_with_roles(&panels, &req.hyp.roles);
                    local_sims += 1;
                    let sim = execute_program(
                        &sq,
                        req.target,
                        req.scenario,
                        req.horizon_ms,
                        req.controller_slot,
                        active_prog,
                    );
                    if let Some(sc) =
                        score_real_sim(req, &trial_inputs, &sq, active_prog, &sim, sched_ults)
                    {
                        scored.push((sc, wid.clone(), eqs));
                    }
                }
                (local_sims, scored)
            });

            let mut best_wpn_choice: Option<(String, [String; 4])> = None;
            for (local_sims, scored) in evals {
                *self.sims_counter += local_sims;
                for (sc, wid, eqs) in scored {
                    if sc > self.best_score {
                        self.best_score = sc;
                        best_wpn_choice = Some((wid, eqs));
                    }
                }
            }

            if let Some((w_id, w_eq)) = best_wpn_choice {
                self.best_inputs[slot_idx].weapon_id = w_id;
                self.best_inputs[slot_idx].equip_ids = w_eq;
                changed = true;
            }
        }

        changed
    }

    fn finalize_and_validate(mut self) -> LoadoutOptOutcome {
        if !matches!(self.req.pass, LoadoutPass::Screen | LoadoutPass::PolishGear) {
            self.trim_redundant_consumables();
        }
        let fin_panels = compute_squad_panels(&self.best_inputs);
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
        );
        let sched_ults = scheduled_ults_for(&fin_sq, &self.active_prog);
        let score = score_real_sim(
            self.req,
            &self.best_inputs,
            &fin_sq,
            &self.active_prog,
            &fin_sim,
            &sched_ults,
        );
        if let Some(incumbent) = self.incumbent_score
            && Some(incumbent) > score
        {
            let metric = match incumbent {
                LoadoutScore::Complete { damage_rate, .. } => damage_rate,
                LoadoutScore::Incomplete { damage_rate, .. } => damage_rate * 0.25,
            };
            return (
                self.req.incumbent_loadout.to_vec(),
                self.req.raw_program.to_vec(),
                metric,
            );
        }
        if self.req.pass != LoadoutPass::ExactProgram && fin_sim.any_blocked {
            let (clean_p, clean_s) = sanitize_candidate_via_dry_run(
                &fin_sq,
                self.req.target,
                self.req.scenario,
                self.req.horizon_ms,
                self.req.controller_slot,
                self.active_prog,
            );
            let metric = scenario_primary_metric(
                self.req.scenario,
                clean_s.world.total_damage,
                clean_s.world.clock.elapsed_ms,
            );
            return (self.best_inputs, clean_p, metric * 0.25);
        }
        (
            self.best_inputs,
            self.active_prog,
            screen_score(self.req.scenario, score, &fin_sim),
        )
    }
}

fn screen_score(
    scenario: ScenarioMode,
    score: Option<LoadoutScore>,
    sim: &SimulationResult,
) -> f64 {
    match score {
        Some(LoadoutScore::Complete { damage_rate, .. }) => damage_rate,
        _ => {
            scenario_primary_metric(scenario, sim.world.total_damage, sim.world.clock.elapsed_ms)
                * 0.25
        }
    }
}

pub(super) fn optimize_loadout_for_program(
    req: &LoadoutOptRequest<'_>,
    sims_counter: &mut u32,
) -> LoadoutOptOutcome {
    let mut best_inputs = req.hyp.seed_inputs.clone();
    let n_slots = best_inputs.len().min(4);

    if req.gear_scope == GearScope::LockedOnly && !req.auto_consumables {
        let panels = compute_squad_panels(&best_inputs);
        let sq = req
            .squad_template
            .instantiate_with_roles(&panels, &req.hyp.roles);
        *sims_counter += 1;
        let (prog, sim) = if req.pass == LoadoutPass::ExactProgram {
            (
                req.raw_program.to_vec(),
                execute_program(
                    &sq,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    req.raw_program,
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
        let score = score_real_sim(
            req,
            &best_inputs,
            &sq,
            &prog,
            &sim,
            &scheduled_ults_for(&sq, &prog),
        );
        return (best_inputs, prog, screen_score(req.scenario, score, &sim));
    }

    // Candidate zero is independent of charge seeding and gear shortlists. The
    // original request already satisfies its individual item and weapon locks.
    let incumbent_panels = compute_squad_panels(req.incumbent_loadout);
    let incumbent = incumbent_panels
        .iter()
        .enumerate()
        .take(4)
        .all(|(i, p)| {
            p.as_ref().is_none_or(|p| {
                p.report.stance_id == req.hyp.stances[i]
                    && crate::combat::build::domain::panel_satisfies_suit_lock(
                        &req.incumbent_loadout[i],
                        p,
                    )
            })
        })
        .then(|| {
            let squad = req
                .squad_template
                .instantiate_with_roles(&incumbent_panels, &req.hyp.roles);
            *sims_counter += 1;
            let sim = execute_program(
                &squad,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                req.raw_program,
            );
            score_real_sim(
                req,
                req.incumbent_loadout,
                &squad,
                req.raw_program,
                &sim,
                &scheduled_ults_for(&squad, req.raw_program),
            )
        })
        .flatten();

    // 1. Virtual-charge probe on realistic 0-charge 3pc baseline to extract exact per-slot
    //    `required_eff` and full-trajectory hit sensitivity Jacobian (`SlotDamageSensitivity`)!
    let base_panels = compute_squad_panels(&best_inputs);
    let base_sq = req
        .squad_template
        .instantiate_with_roles(&base_panels, &req.hyp.roles);
    *sims_counter += 1;
    let (probe_sim, probe_sens) = probe_program_with_virtual_charge(
        &base_sq,
        req.target,
        req.scenario,
        req.horizon_ms,
        req.controller_slot,
        req.raw_program,
        [3.0; 4],
    );
    let probe_charge = program_charge_intervals(
        &base_sq,
        &probe_sim.world,
        req.raw_program,
        req.scenario,
        req.charge_cushion,
        req.require_primary_ult_closure(),
    );

    let mut req_charge_effs = [1.0_f64; 4];
    let mut slot_sens = [SlotDamageSensitivity::default(); 4];
    let mut slot_anom = [0u32; 4];
    for (d_idx, (s, state, charge)) in probe_charge.enumerate() {
        let sidx = s.slot as usize;
        if sidx < 4 {
            req_charge_effs[sidx] = charge_target(charge.required_eff, req.charge_cushion);
            slot_sens[sidx] = probe_sens[d_idx];
            slot_anom[sidx] = state.stats.anomaly_procs;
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

    let warm_only = matches!(
        req.pass,
        LoadoutPass::PolishGear | LoadoutPass::UpgradeWeapons | LoadoutPass::RecheckWeapons
    );
    let warm_wpn_only = matches!(
        req.pass,
        LoadoutPass::UpgradeWeapons | LoadoutPass::RecheckWeapons
    );

    let pre_seed_inputs = best_inputs.clone();
    // Pre-seed each unlocked slot with its top sensitivity-ranked charge-feasible 3+1 tuple
    // (skipped when warm-starting from an already-converged loadout, or on `Reoptimize` when
    // the warm-start tuple already meets the updated charge target and stance).
    if !warm_only {
        let team_auras = collect_team_panel_auras(&best_inputs);
        for slot_idx in 0..n_slots {
            let Some(univ) = req.hyp.universes[slot_idx].as_deref() else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            if req.pass == LoadoutPass::Reoptimize
                && let Some(cur_p) = compute_single_slot_panel(&best_inputs[slot_idx], &team_auras)
                && cur_p.report.stance_id == req.hyp.stances[slot_idx]
                && panel_satisfies_suit_constraint(&best_inputs[slot_idx], &cur_p, true)
                && (is_threshold_tactical_item(best_inputs[slot_idx].tactical_item_id.as_deref())
                    || cur_p.report.ult_charge_eff + 1e-4 >= req_charge_effs[slot_idx])
            {
                continue;
            }
            let seed = univ.seed_tuple_by_sensitivity(&ShortlistQuery {
                base_slot: &best_inputs[slot_idx],
                weapon_id: &best_inputs[slot_idx].weapon_id,
                req_eff: req_charge_effs[slot_idx],
                include_below_req_eff: false,
                role: req.hyp.roles[slot_idx],
                sens: &slot_sens[slot_idx],
                anomaly_procs: slot_anom[slot_idx],
                team_total_damage: probe_team_dmg,
                team_auras: &team_auras,
                force_stance: force_stances[slot_idx],
                per_suit_cap: 1,
            });
            if let Some(equips) = seed {
                best_inputs[slot_idx].equip_ids = equips;
            }
        }
    }

    // Realize charge borrowed by the beam before the dry run can drop an
    // ultimate. Keep the incumbent weapon if it already meets the requirement.
    let mut borrowed_charge_weapon = false;
    if req.gear_scope == GearScope::WeaponsAndEquips
        && !warm_only
        && req.pass != LoadoutPass::ExactProgram
    {
        let auras = collect_team_panel_auras(&best_inputs);
        for (i, slot) in best_inputs.iter_mut().enumerate().take(4) {
            let Some(u) = req.hyp.universes[i].as_ref() else {
                continue;
            };
            if u.max_charge_loadout.weapon_id != slot.weapon_id
                && req_charge_effs[i] > 1.0005
                && let Some(panel) = compute_single_slot_panel(slot, &auras)
                && panel.report.ult_charge_eff + 1e-4 < req_charge_effs[i]
                && u.charge_envelope.max_eff > panel.report.ult_charge_eff
            {
                slot.weapon_id.clone_from(&u.max_charge_loadout.weapon_id);
                slot.equip_ids.clone_from(&u.max_charge_loadout.equip_ids);
                borrowed_charge_weapon = true;
            }
        }
    }

    // Establish sanitized active program on the charge-adapted squad
    let init_panels = compute_squad_panels(&best_inputs);
    let init_sq = req
        .squad_template
        .instantiate_with_roles(&init_panels, &req.hyp.roles);
    *sims_counter += 1;
    let mut init_sens = [SlotDamageSensitivity::default(); 4];
    let (active_prog, init_sim) =
        if req.auto_consumables || req.pass == LoadoutPass::ExactProgram || warm_only {
            (
                req.raw_program.to_vec(),
                execute_program_observed(
                    &init_sq,
                    req.target,
                    req.scenario,
                    req.horizon_ms,
                    req.controller_slot,
                    req.raw_program,
                    &mut SensitivitySink(&mut init_sens),
                ),
            )
        } else {
            sanitize_candidate_with_sensitivity(
                &init_sq,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                req.raw_program.to_vec(),
                &mut init_sens,
            )
        };

    let sched_ults = scheduled_ults_for(&init_sq, &active_prog);
    let mut best_score = score_real_sim(
        req,
        &best_inputs,
        &init_sq,
        &active_prog,
        &init_sim,
        &sched_ults,
    )
    .unwrap_or(LoadoutScore::Incomplete {
        completed: 0,
        negative_gap: f64::NEG_INFINITY,
        damage_rate: 0.0,
        consumable_tie: 0.0,
    });
    let mut init_sq = init_sq;
    let mut init_sim = init_sim;
    // When a threshold tactical item is equipped, pre-seeding toward higher charge can
    // push energy above 50% early and lose an entire trigger. Keep the lower-charge
    // baseline seed if it outperforms the charge-adapted seed on the real simulation.
    if !warm_only
        && squad_has_threshold_tactical_item(&pre_seed_inputs)
        && pre_seed_inputs
            .iter()
            .zip(&best_inputs)
            .any(|(a, b)| a.equip_ids != b.equip_ids || a.weapon_id != b.weapon_id)
    {
        let mut pre_sens = [SlotDamageSensitivity::default(); 4];
        *sims_counter += 1;
        let pre_sim = execute_program_observed(
            &base_sq,
            req.target,
            req.scenario,
            req.horizon_ms,
            req.controller_slot,
            &active_prog,
            &mut SensitivitySink(&mut pre_sens),
        );
        if let Some(pre_score) = score_real_sim(
            req,
            &pre_seed_inputs,
            &base_sq,
            &active_prog,
            &pre_sim,
            &sched_ults,
        ) && pre_score > best_score
        {
            best_inputs = pre_seed_inputs;
            best_score = pre_score;
            init_sq = base_sq;
            init_sim = pre_sim;
            init_sens = pre_sens;
        }
    }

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
        incumbent_score: incumbent,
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
    ctx.refresh_from_sim(&init_sq, &init_sim, &init_sens);

    // Give the original program a chance to use consumables before sanitizing
    // instructions that the seed squad cannot execute.
    let mut optimized = false;
    if req.auto_consumables && init_sim.any_blocked {
        ctx.seed_blocked_program(&init_sq, &init_sim);
        if req.pass != LoadoutPass::Screen || req.gear_scope == GearScope::LockedOnly {
            ctx.optimize_consumables();
            optimized = true;
        }
        if init_sim.any_blocked
            && !matches!(ctx.best_score, LoadoutScore::Complete { .. })
            && req.pass != LoadoutPass::ExactProgram
            && !warm_wpn_only
        {
            let panels = compute_squad_panels(&ctx.best_inputs);
            let squad = req
                .squad_template
                .instantiate_with_roles(&panels, &req.hyp.roles);
            let (program, sim) = sanitize_candidate_with_sensitivity(
                &squad,
                req.target,
                req.scenario,
                req.horizon_ms,
                req.controller_slot,
                ctx.active_prog,
                &mut init_sens,
            );
            *ctx.sims_counter += 1;
            ctx.active_prog = program;
            ctx.sched_ults = scheduled_ults_for(&squad, &ctx.active_prog);
            ctx.best_score = score_real_sim(
                req,
                &ctx.best_inputs,
                &squad,
                &ctx.active_prog,
                &sim,
                &ctx.sched_ults,
            )
            .expect("auto consumables score incomplete programs");
            ctx.refresh_from_sim(&squad, &sim, &init_sens);
            optimized = false;
        }
    }

    if req.gear_scope == GearScope::LockedOnly {
        if !optimized {
            ctx.optimize_consumables();
        }
        return ctx.finalize_and_validate();
    }

    if req.pass == LoadoutPass::PolishGear {
        ctx.run_hill_climb();
        return ctx.finalize_and_validate();
    }

    // 2. Multi-Suit Coordinate Ascent (`KeepWeapons` baseline first!)
    let defer_hill_climb_until_after_consumables = req.auto_consumables
        && !optimized
        && !matches!(req.pass, LoadoutPass::Screen | LoadoutPass::Reoptimize)
        && !warm_wpn_only;
    let ascent_passes = if warm_wpn_only {
        0
    } else if matches!(req.pass, LoadoutPass::Screen | LoadoutPass::Reoptimize)
        || defer_hill_climb_until_after_consumables
    {
        1
    } else {
        2
    };
    ctx.run_coordinate_ascent_passes(ascent_passes);

    // 3. Exact 1-Piece Swap & Suit-Preserving Off-Piece-Shift Hill Climbing (`KeepWeapons` baseline)
    if req.pass == LoadoutPass::ExactProgram && !defer_hill_climb_until_after_consumables {
        ctx.run_hill_climb();
    }

    // 4. Monotonic Weapon + Joint Equip Re-Adaptation Search (`WeaponsAndEquips`)
    let mut weapons_upgraded = false;
    if req.gear_scope == GearScope::WeaponsAndEquips
        && (warm_wpn_only
            || req.pass == LoadoutPass::ExactProgram
            || (borrowed_charge_weapon
                && !matches!(req.pass, LoadoutPass::Screen | LoadoutPass::Reoptimize)))
    {
        if !warm_wpn_only {
            ctx.refresh_sensitivities();
        }
        if ctx.upgrade_weapons() {
            weapons_upgraded = true;
            ctx.refresh_sensitivities();
            let post_wpn_ascent = if req.auto_consumables && req.pass == LoadoutPass::UpgradeWeapons
            {
                1
            } else {
                2
            };
            ctx.run_coordinate_ascent_passes(post_wpn_ascent);
            if !req.auto_consumables || req.pass != LoadoutPass::UpgradeWeapons {
                ctx.run_hill_climb();
            }
            if req.pass == LoadoutPass::RecheckWeapons {
                ctx.refresh_sensitivities();
                ctx.upgrade_weapons();
            }
        }
    }
    if warm_wpn_only && !weapons_upgraded && ctx.incumbent_score <= Some(ctx.best_score) {
        return (
            ctx.best_inputs,
            ctx.active_prog,
            screen_score(req.scenario, Some(ctx.best_score), &init_sim),
        );
    }

    // Screen rankings use the realized loadout. Only deeper passes do
    // another round of gear swaps after choosing consumables.
    let consumables_changed = !optimized && ctx.optimize_consumables();
    if req.pass != LoadoutPass::Screen && consumables_changed {
        ctx.refresh_sensitivities();
        ctx.run_coordinate_ascent_passes(1);
    }
    if defer_hill_climb_until_after_consumables && req.pass == LoadoutPass::ExactProgram {
        ctx.run_hill_climb();
    }

    ctx.finalize_and_validate()
}
