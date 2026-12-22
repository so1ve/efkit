use crate::combat::api::{
    CombatError, CombatErrorCode, CombatSolveRequest, DerivedPolicyMeta, GearScope, ResolvedRole,
    ScenarioMode, SlotLoadoutInput, SlotRoleReport,
};
use crate::combat::build::panel::{CompiledSlotPanel, compute_squad_panels};
use crate::combat::build::roles::resolve_squad_roles;
use crate::combat::catalog::CATALOG;
use crate::combat::engine::world::{PreCompiledSquadTemplate, SquadSlotStatic};
use crate::combat::plan::beam::squad_has_zero_sp_cancel_toggle;
use crate::combat::plan::contract::{
    TacticalHypothesis, enumerate_tactical_hypotheses, select_controller_candidates,
};

pub(super) struct PreparedHypothesis {
    pub seed_squad: Vec<SquadSlotStatic>,
    pub ctrl_candidates: Vec<u8>,
    pub has_zsp_cancel: bool,
}

pub(super) struct SolveContext<'a> {
    pub req: &'a CombatSolveRequest,
    pub horizon_ms: Option<u64>,
    pub base_panels: Vec<Option<CompiledSlotPanel>>,
    pub base_roles: [ResolvedRole; 4],
    pub base_role_reports: Vec<SlotRoleReport>,
    pub derived_policies: Vec<DerivedPolicyMeta>,
    pub squad_template: PreCompiledSquadTemplate,
    pub hypotheses: Vec<TacticalHypothesis>,
    pub prepared_hyps: Vec<PreparedHypothesis>,
}

impl<'a> SolveContext<'a> {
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

        let horizon_ms = if req.scenario == ScenarioMode::Timed {
            Some((req.timed_seconds.max(3.0) * 1000.0).round() as u64)
        } else {
            None
        };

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
        let (raw_base_roles, base_role_reports, derived_policies) =
            resolve_squad_roles(&canon_squad, &base_panels);
        let mut base_roles = [ResolvedRole::PureSupport; 4];
        for (idx, (r, _)) in raw_base_roles.iter().take(4).enumerate() {
            base_roles[idx] = *r;
        }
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
                PreparedHypothesis {
                    seed_squad,
                    ctrl_candidates,
                    has_zsp_cancel,
                }
            })
            .collect();

        Ok(Self {
            req,
            horizon_ms,
            base_panels,
            base_roles,
            base_role_reports,
            derived_policies,
            squad_template,
            hypotheses,
            prepared_hyps,
        })
    }
}
