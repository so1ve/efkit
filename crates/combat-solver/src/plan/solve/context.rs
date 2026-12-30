use crate::api::{
    CombatError, CombatErrorCode, CombatSolveRequest, DerivedPolicyMeta, GearScope,
    SlotLoadoutInput,
};
use crate::build::domain::consumables::{
    best_cdr_potion, best_single_tactical_item, best_team_tactical_item, max_potion_charge_bonus,
};
use crate::build::domain::{PreCompiledSquadTemplate, SlotChargeEnvelope};
use crate::build::panel::compute_squad_panels;
use crate::build::roles::resolve_squad_roles;
use crate::catalog::CATALOG;
use crate::engine::world::SquadSlotStatic;
use crate::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, select_controller_candidates,
};

#[derive(Clone)]
pub(super) struct PreparedHypothesis {
    pub seed_squad: Vec<SquadSlotStatic>,
    pub tactical_seed: Option<Vec<SquadSlotStatic>>,
    pub tactical_seed_inputs: Option<Vec<SlotLoadoutInput>>,
    pub envelopes: [SlotChargeEnvelope; 4],
    pub ctrl_candidates: Vec<u8>,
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
            .any(|p| p.mode == crate::api::DerivedMovePolicyMode::Prefer)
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

        let horizon_ms = req.scenario.horizon_ms(req.timed_seconds);

        let canon_squad: Vec<SlotLoadoutInput> = req
            .squad
            .iter()
            .map(|s| {
                let mut c = s.clone();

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
        let squad_template = PreCompiledSquadTemplate::build(&canon_squad, &base_panels)
            .with_pinned_combo_priority(req.pinned_combo_priority.as_deref());

        let hypotheses = enumerate_tactical_hypotheses(
            &squad_template,
            &canon_squad,
            req.gear_scope,
            req.weapon_copy_limits.as_ref(),
        );
        let prepared_hyps: Vec<PreparedHypothesis> = hypotheses
            .iter()
            .map(|hyp| {
                let seed_panels = compute_squad_panels(&hyp.seed_inputs);
                let seed_squad = squad_template.instantiate_with_roles(&seed_panels, &hyp.roles);
                let ctrl_candidates =
                    select_controller_candidates(&seed_squad, req.pinned_main_control.as_deref());
                // Beam and world state are dense. Only the loadout API uses original slots.
                let mut envelopes = [SlotChargeEnvelope::default(); 4];
                let mut tactical_inputs = hyp.seed_inputs.clone();
                let mut changed = false;
                for (dense, member) in seed_squad.iter().enumerate() {
                    let slot = member.slot as usize;
                    let universe = hyp.universes[slot].as_ref().unwrap();
                    envelopes[dense] = universe.charge_envelope;
                    let input = &mut tactical_inputs[slot];
                    if req.auto_consumables {
                        if !input.prebattle_potion_locked {
                            let current = input
                                .prebattle_potion_id
                                .as_deref()
                                .and_then(|id| catalog.prebattle_potion_by_id(id))
                                .map_or(0.0, |p| p.ult_charge_eff);
                            expand_potion_envelope(
                                &mut envelopes[dense],
                                (max_potion_charge_bonus() - current).max(0.0),
                            );
                        }
                        if !input.prebattle_potion_locked
                            && let Some(cdr) = best_cdr_potion()
                            && input.prebattle_potion_id.as_deref() != Some(cdr)
                        {
                            input.prebattle_potion_id = Some(cdr.to_owned());
                            changed = true;
                        }
                        if !input.tactical_item_locked
                            && member.accepts_sp_convert
                            && let Some(id) =
                                (if member.role == crate::api::ResolvedRole::PureSupport {
                                    best_team_tactical_item()
                                } else {
                                    best_single_tactical_item()
                                })
                            && input.tactical_item_id.as_deref() != Some(id)
                        {
                            input.tactical_item_id = Some(id.to_owned());
                            changed = true;
                        }
                    }
                }
                let tactical_seed = changed.then(|| {
                    squad_template
                        .instantiate_with_roles(&compute_squad_panels(&tactical_inputs), &hyp.roles)
                });
                let tactical_seed_inputs = changed.then_some(tactical_inputs);
                PreparedHypothesis {
                    seed_squad,
                    tactical_seed,
                    tactical_seed_inputs,
                    envelopes,
                    ctrl_candidates,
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

fn expand_potion_envelope(envelope: &mut SlotChargeEnvelope, bonus: f64) {
    envelope.max_eff += bonus;
    envelope.max_3pc_eff += bonus;
}
