use rustc_hash::FxHashMap;

use crate::combat::api::{
    CombatError, CombatErrorCode, CombatSolveRequest, DerivedPolicyMeta, GearScope, ResolvedRole,
    SkillSlotKey, SlotLoadoutInput, StanceId,
};
use crate::combat::build::domain::consumables::{
    best_cdr_potion, best_single_tactical_item, max_potion_charge_bonus,
};
use crate::combat::build::domain::{SlotChargeEnvelope, SlotEquipUniverse};
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::build::roles::resolve_squad_roles;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::world::{PreCompiledSquadTemplate, SquadSlotStatic};
use crate::combat::plan::beam::squad_has_zero_sp_cancel_toggle;
use crate::combat::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, select_controller_candidates,
};
use crate::combat::plan::scenario_horizon_ms;
use crate::par_map;

#[derive(Clone)]
pub(super) struct PreparedHypothesis {
    pub seed_squad: Vec<SquadSlotStatic>,
    pub consumable_seeds: Vec<Vec<SquadSlotStatic>>,
    pub envelopes: [SlotChargeEnvelope; 4],
    pub seed_envelopes: [SlotChargeEnvelope; 4],
    pub ctrl_candidates: Vec<u8>,
    pub has_zsp_cancel: bool,
    pub has_promoted_subcore: bool,
}

pub(super) struct SolveContext<'a> {
    pub req: &'a CombatSolveRequest,
    pub horizon_ms: Option<u64>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub squad_template: PreCompiledSquadTemplate,
    pub hypotheses: Vec<TacticalHypothesis>,
    pub prepared_hyps: Vec<PreparedHypothesis>,
}

impl<'a> SolveContext<'a> {
    pub(super) fn has_preferences(&self) -> bool {
        self.req
            .derived_policies
            .iter()
            .any(|p| p.mode == crate::combat::api::DerivedMovePolicyMode::Prefer)
    }

    /// The incumbent is the first weapon in its role group. Reuse the same
    /// tuple tables and hypothesis indices, but only its reachable stances
    /// and charge ceilings may compete for the fixed-weapon shortlist.
    pub(super) fn keep_weapons(&self, req: &'a CombatSolveRequest) -> Self {
        let team_auras = crate::combat::build::panel::collect_team_panel_auras(&req.squad);
        let mut hypotheses = self.hypotheses.clone();
        let mut prepared_hyps = self.prepared_hyps.clone();

        let mut rebuild_keys: Vec<(usize, ResolvedRole, StanceId)> = Vec::new();
        for (prep, hyp) in prepared_hyps.iter().zip(&hypotheses) {
            let valid = prep.seed_squad.iter().all(|member| {
                let slot = member.slot as usize;
                hyp.seed_inputs[slot].weapon_id == req.squad[slot].weapon_id
            });
            if !valid {
                continue;
            }
            for member in &prep.seed_squad {
                let slot = member.slot as usize;
                if hyp.universes[slot]
                    .as_ref()
                    .is_some_and(|u| u.weapon_ids.len() > 1)
                {
                    let key = (slot, hyp.universe_roles[slot], hyp.stances[slot]);
                    if !rebuild_keys.contains(&key) {
                        rebuild_keys.push(key);
                    }
                }
            }
        }
        let rebuilt_map: FxHashMap<
            (usize, ResolvedRole, StanceId),
            std::sync::Arc<SlotEquipUniverse>,
        > = par_map(&rebuild_keys, |&(slot, role, stance)| {
            SlotEquipUniverse::build(
                &req.squad[slot],
                role,
                GearScope::KeepWeapons,
                &team_auras,
                stance,
                vec![req.squad[slot].weapon_id.clone()],
            )
            .map(|u| ((slot, role, stance), std::sync::Arc::new(u)))
        })
        .into_iter()
        .flatten()
        .collect();

        for (prep, hyp) in prepared_hyps.iter_mut().zip(&mut hypotheses) {
            let mut valid = true;
            let mut rebuilt_any = false;
            for (dense, member) in prep.seed_squad.iter().enumerate() {
                let slot = member.slot as usize;
                if hyp.seed_inputs[slot].weapon_id != req.squad[slot].weapon_id {
                    prep.ctrl_candidates.clear();
                    valid = false;
                    break;
                }
                if hyp.universes[slot]
                    .as_ref()
                    .is_some_and(|u| u.weapon_ids.len() > 1)
                    && let Some(single_u) = rebuilt_map
                        .get(&(slot, hyp.universe_roles[slot], hyp.stances[slot]))
                        .cloned()
                {
                    hyp.seed_inputs[slot].clone_from(&single_u.baseline_0charge_loadout);
                    hyp.universes[slot] = Some(single_u);
                    rebuilt_any = true;
                }
                let u = hyp.universes[slot].as_ref().unwrap();
                prep.envelopes[dense] = u.incumbent_envelope;
                prep.seed_envelopes[dense] = u.seed_envelope;
                if hyp.promoted_from_subcore[slot] && req.gear_scope != GearScope::LockedOnly {
                    apply_subcore_charge_slopes(&mut prep.seed_envelopes[dense]);
                }
                if req.auto_consumables && !req.squad[slot].prebattle_potion_locked {
                    expand_potion_envelope(&mut prep.envelopes[dense], max_potion_charge_bonus());
                }
            }
            if valid && rebuilt_any {
                let seed_panels = compute_squad_panels(&hyp.seed_inputs);
                prep.seed_squad = self
                    .squad_template
                    .instantiate_with_roles(&seed_panels, &hyp.roles);
            }
        }
        Self {
            req,
            horizon_ms: self.horizon_ms,
            derived_policies: self.derived_policies.clone(),
            squad_template: self.squad_template.clone(),
            hypotheses,
            prepared_hyps,
        }
    }

    pub(super) fn enable_consumables(&mut self, req: &'a CombatSolveRequest) {
        self.req = req;
        let tactical = best_single_tactical_item();
        let cdr = best_cdr_potion();
        let charge_bonus = max_potion_charge_bonus();
        for (hyp, prep) in self.hypotheses.iter().zip(&mut self.prepared_hyps) {
            let mut inputs = hyp.seed_inputs.clone();
            let mut tactical_changed = false;
            for (dense, member) in prep.seed_squad.iter().enumerate() {
                let slot = &mut inputs[member.slot as usize];
                if !slot.prebattle_potion_locked {
                    expand_potion_envelope(&mut prep.envelopes[dense], charge_bonus);
                    if req.gear_scope == GearScope::LockedOnly {
                        expand_potion_envelope(&mut prep.seed_envelopes[dense], charge_bonus);
                    }
                }
                if !slot.tactical_item_locked
                    && member.accepts_sp_convert
                    && let Some(id) = tactical
                {
                    slot.tactical_item_id = Some(id.to_owned());
                    tactical_changed = true;
                }
            }
            if tactical_changed {
                let panels = compute_squad_panels(&inputs);
                prep.consumable_seeds.push(
                    self.squad_template
                        .instantiate_with_roles(&panels, &hyp.roles),
                );
            }
            if let Some(id) = cdr {
                let mut changed = false;
                for member in &prep.seed_squad {
                    let slot = &mut inputs[member.slot as usize];
                    if !slot.prebattle_potion_locked
                        && CATALOG.raw.operators[member.operator_id]
                            .skill_cd(SkillSlotKey::Combo, slot.skill_levels[2])
                            > 0.0
                    {
                        slot.prebattle_potion_id = Some(id.to_owned());
                        changed = true;
                    }
                }
                if changed {
                    let panels = compute_squad_panels(&inputs);
                    prep.consumable_seeds.push(
                        self.squad_template
                            .instantiate_with_roles(&panels, &hyp.roles),
                    );
                }
            }
        }
    }

    pub(super) fn build(req: &'a CombatSolveRequest) -> Result<Self, CombatError> {
        let catalog = &*CATALOG;
        let active_count = req
            .squad
            .iter()
            .take(4)
            .filter(|s| !s.is_empty_slot())
            .count();
        if active_count == 0 {
            return Err(CombatError::simple(CombatErrorCode::EmptySquad));
        }

        let horizon_ms = scenario_horizon_ms(req.scenario, req.timed_seconds);

        let canon_squad: Vec<SlotLoadoutInput> = req
            .squad
            .iter()
            .map(|s| {
                let mut c = s.clone();
                if req.auto_consumables {
                    clear_unlocked_consumables(&mut c);
                }
                if req.gear_scope != GearScope::LockedOnly
                    && !c.is_empty_slot()
                    && !c.equip_locked.iter().any(|&b| b)
                    && c.locked_suit_id.is_none()
                {
                    c.equip_ids = [
                        catalog.raw.t4_equips[catalog.equips_by_part[0][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[1][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]]
                            .id
                            .clone(),
                        catalog.raw.t4_equips[catalog.equips_by_part[2][0]]
                            .id
                            .clone(),
                    ];
                }
                c
            })
            .collect();
        let base_panels = compute_squad_panels(&canon_squad);
        let (_, _, derived_policies) = resolve_squad_roles(&canon_squad, &base_panels);
        let squad_template = PreCompiledSquadTemplate::build(&canon_squad, &base_panels);

        let hypotheses =
            enumerate_tactical_hypotheses(&squad_template, &canon_squad, req.gear_scope);
        let prepared_hyps: Vec<PreparedHypothesis> = hypotheses
            .iter()
            .map(|hyp| {
                let seed_panels = compute_squad_panels(&hyp.seed_inputs);
                let seed_squad = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
                let ctrl_candidates =
                    select_controller_candidates(&seed_squad, req.pinned_main_control.as_deref());
                let has_zsp_cancel = squad_has_zero_sp_cancel_toggle(&seed_squad);
                let has_promoted_subcore = hyp.promoted_from_subcore.iter().any(|&b| b);
                // Beam and world state are dense. Only the loadout API uses original slots.
                let mut envelopes = [SlotChargeEnvelope::default(); 4];
                let mut seed_envelopes = envelopes;
                for (dense, member) in seed_squad.iter().enumerate() {
                    let slot = member.slot as usize;
                    let universe = hyp.universes[slot].as_ref().unwrap();
                    envelopes[dense] = universe.charge_envelope;
                    seed_envelopes[dense] = if req.gear_scope == GearScope::LockedOnly {
                        SlotChargeEnvelope {
                            max_eff: 1.0,
                            max_3pc_eff: 1.0,
                            ..universe.seed_envelope
                        }
                    } else {
                        let mut env = universe.seed_envelope;
                        if hyp.promoted_from_subcore[slot] {
                            apply_subcore_charge_slopes(&mut env);
                        }
                        env
                    };
                }
                PreparedHypothesis {
                    seed_squad,
                    consumable_seeds: Vec::new(),
                    envelopes,
                    seed_envelopes,
                    ctrl_candidates,
                    has_zsp_cancel,
                    has_promoted_subcore,
                }
            })
            .collect();

        Ok(Self {
            req,
            horizon_ms,
            derived_policies,
            squad_template,
            hypotheses,
            prepared_hyps,
        })
    }
}

pub(super) fn clear_unlocked_consumables(slot: &mut SlotLoadoutInput) {
    if !slot.tactical_item_locked {
        slot.tactical_item_id = None;
    }
    if !slot.prebattle_potion_locked {
        slot.prebattle_potion_id = None;
    }
}

fn expand_potion_envelope(envelope: &mut SlotChargeEnvelope, bonus: f64) {
    envelope.max_eff += bonus;
    envelope.max_3pc_eff += bonus;
}

fn apply_subcore_charge_slopes(envelope: &mut SlotChargeEnvelope) {
    envelope.mild_slope = 0.12;
    envelope.steep_slope = 0.38;
    envelope.max_3pc_eff = envelope
        .max_3pc_eff
        .max((envelope.free_0chg_eff + 0.36).min(envelope.max_eff));
}
