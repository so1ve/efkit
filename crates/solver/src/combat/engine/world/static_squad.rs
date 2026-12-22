use crate::combat::api::{Elem, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::catalog::CombatCatalogIndex;
use crate::combat::operators::{
    CompileView, CompiledKitEnum, WorldView, compile_discovered_kit, query_operator_stances,
};

#[derive(Clone)]
pub struct SquadSlotStatic {
    pub slot: u8,
    pub level: u8,
    pub operator_name: String,
    pub operator_id: String,
    pub role: ResolvedRole,
    pub role_badge: Option<String>,
    pub panel: CompiledSlotPanel,
    pub kit: CompiledKitEnum,
    pub plunge_mult: f64,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
}

impl SquadSlotStatic {
    pub fn probe_world_view(&self, my_slot: u8, slot0_elem: Elem) -> WorldView<'static> {
        WorldView {
            my_slot,
            controller_slot: my_slot,
            slot0_elem,
            combat_ms: 0,
            sp_milli: 200_000,
            my_energy_milli: self.panel.ult_cost_milli,
            my_ult_cost_milli: self.panel.ult_cost_milli,
            my_combo_cd_remain_ms: 0,
            my_ult_cd_remain_ms: 0,
            my_actor_busy_remain_ms: 0,
            runtime_wisd: self.panel.report.wisd_val,
            runtime_will: self.panel.report.will_val,
            runtime_crit_rate: self.panel.report.crit_rate,
            runtime_arts_intensity: self.panel.arts_intensity_f64,
            target_count: 1,
            target_inflict_elem: None,
            target_inflict_stacks: 0,
            target_last_arts_elem: None,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
            extra_inflict_elem: None,
            extra_inflict_stacks: 0,
            extra_burning: false,
            extra_corrupt: false,
            target_fracture: false,
            target_immobilized: false,
            target_slowed: false,
            target_has_phys_vuln: false,
            target_attachments: &[],
            active_fields: &[],
            target_has_damage_pool_owned_by_me: false,
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
        }
    }
}

pub fn compile_squad_static(
    catalog: &'static CombatCatalogIndex,
    squad_inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<String>)],
) -> Vec<SquadSlotStatic> {
    let mut out = Vec::with_capacity(4);
    for (idx, (input, opt_panel)) in squad_inputs.iter().zip(panels.iter()).take(4).enumerate() {
        let Some(panel) = opt_panel.as_ref() else {
            continue;
        };
        let Some(cat_op) = catalog.resolve_operator(input.operator_key()) else {
            continue;
        };
        let kit = compile_discovered_kit(
            panel.op_idx,
            CompileView {
                op: cat_op,
                elite: input.elite,
                potential: input.potential.min(5),
                skill_levels: input.skill_levels,
                wisd: panel.report.wisd_val,
                will: panel.report.will_val,
            },
        );
        let (_, _, _, _, plunge_mult, atk_is_phys) =
            cat_op.standard_attack_compile(input.skill_levels[0]);
        let plunge_elem = if atk_is_phys {
            Elem::Physical
        } else {
            cat_op.element
        };
        let accepts_sp_convert = kit.accepts_team_sp_convert();
        let (role, role_badge) = roles
            .get(idx)
            .cloned()
            .unwrap_or((ResolvedRole::SubCore, None));

        out.push(SquadSlotStatic {
            slot: idx as u8,
            level: input.level.clamp(1, 90),
            operator_name: cat_op.name.clone(),
            operator_id: cat_op.id.clone(),
            role,
            role_badge,
            panel: panel.clone(),
            kit,
            plunge_mult,
            plunge_elem,
            accepts_sp_convert,
        });
    }
    out
}

pub struct PreCompiledSlotTemplate {
    pub slot: u8,
    pub level: u8,
    pub operator_name: String,
    pub operator_id: String,
    pub kits_by_stance: Vec<(StanceId, CompiledKitEnum)>,
    pub plunge_mult: f64,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
}

impl PreCompiledSlotTemplate {
    #[inline]
    pub fn kit_for_stance(&self, stance_id: StanceId) -> &CompiledKitEnum {
        self.kits_by_stance
            .iter()
            .find(|(sid, _)| *sid == stance_id)
            .map(|(_, k)| k)
            .unwrap_or(&self.kits_by_stance[0].1)
    }
}

pub struct PreCompiledSquadTemplate {
    pub slot0_elem: Elem,
    pub slots: [Option<PreCompiledSlotTemplate>; 4],
}

impl PreCompiledSquadTemplate {
    pub fn build(
        catalog: &'static CombatCatalogIndex,
        squad_inputs: &[SlotLoadoutInput],
        base_panels: &[Option<CompiledSlotPanel>],
    ) -> Self {
        let slot0_elem = base_panels
            .first()
            .and_then(|p| p.as_ref())
            .map(|p| p.report.element)
            .unwrap_or(Elem::Physical);

        let mut slots: [Option<PreCompiledSlotTemplate>; 4] = [None, None, None, None];
        for (idx, (input, opt_panel)) in squad_inputs
            .iter()
            .zip(base_panels.iter())
            .take(4)
            .enumerate()
        {
            let Some(panel) = opt_panel.as_ref() else {
                continue;
            };
            let Some(cat_op) = catalog.resolve_operator(input.operator_key()) else {
                continue;
            };
            let stances = query_operator_stances(panel.op_idx);
            let mut kits_by_stance = Vec::with_capacity(stances.len().max(1));
            if stances.is_empty() {
                let kit = compile_discovered_kit(
                    panel.op_idx,
                    CompileView {
                        op: cat_op,
                        elite: input.elite,
                        potential: input.potential.min(5),
                        skill_levels: input.skill_levels,
                        wisd: 0,
                        will: 0,
                    },
                );
                kits_by_stance.push((StanceId::Default, kit));
            } else {
                for st in stances {
                    let (probe_wisd, probe_will) = st.condition.probe_wisd_will();
                    let kit = compile_discovered_kit(
                        panel.op_idx,
                        CompileView {
                            op: cat_op,
                            elite: input.elite,
                            potential: input.potential.min(5),
                            skill_levels: input.skill_levels,
                            wisd: probe_wisd,
                            will: probe_will,
                        },
                    );
                    kits_by_stance.push((st.id, kit));
                }
            }

            let (_, _, _, _, plunge_mult, atk_is_phys) =
                cat_op.standard_attack_compile(input.skill_levels[0]);
            let plunge_elem = if atk_is_phys {
                Elem::Physical
            } else {
                cat_op.element
            };
            let accepts_sp_convert = kits_by_stance[0].1.accepts_team_sp_convert();
            slots[idx] = Some(PreCompiledSlotTemplate {
                slot: idx as u8,
                level: input.level.clamp(1, 90),
                operator_name: cat_op.name.clone(),
                operator_id: cat_op.id.clone(),
                kits_by_stance,
                plunge_mult,
                plunge_elem,
                accepts_sp_convert,
            });
        }

        Self { slot0_elem, slots }
    }

    pub fn instantiate_with_roles(
        &self,
        panels: &[Option<CompiledSlotPanel>],
        explicit_roles: &[ResolvedRole; 4],
    ) -> Vec<SquadSlotStatic> {
        let mut out = Vec::with_capacity(4);
        for idx in 0..4 {
            let Some(tmpl) = self.slots[idx].as_ref() else {
                continue;
            };
            let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) else {
                continue;
            };
            let role = explicit_roles[idx];
            let mut badge = panel.report.active_stance.clone();
            if badge.is_none()
                && panel.weapon_passive.kind
                    == crate::combat::equipment::weapons::WeaponProcKind::Jet
                && role != ResolvedRole::PureSupport
            {
                badge = Some("J.E.T.副C".to_string());
            }
            let kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
            out.push(SquadSlotStatic {
                slot: tmpl.slot,
                level: tmpl.level,
                operator_name: tmpl.operator_name.clone(),
                operator_id: tmpl.operator_id.clone(),
                role,
                role_badge: badge,
                panel: panel.clone(),
                kit,
                plunge_mult: tmpl.plunge_mult,
                plunge_elem: tmpl.plunge_elem,
                accepts_sp_convert: tmpl.accepts_sp_convert,
            });
        }
        out
    }

    #[inline]
    pub fn update_slot_entry_panel(
        &self,
        entry: &mut SquadSlotStatic,
        slot_idx: usize,
        panel: CompiledSlotPanel,
    ) {
        if entry.panel.report.stance_id != panel.report.stance_id
            && let Some(tmpl) = self.slots.get(slot_idx).and_then(|s| s.as_ref())
        {
            entry.kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
        }
        entry.panel = panel;
    }

    pub fn instantiate(
        &self,
        inputs: &[SlotLoadoutInput],
        panels: &[Option<CompiledSlotPanel>],
    ) -> Vec<SquadSlotStatic> {
        use crate::combat::api::RoleIntent;
        use crate::combat::build::domain::score_panel_damage_proxy;
        use crate::combat::operators::{DefaultRoleClass, TeamStaticView};

        let mut raw_roles: [ResolvedRole; 4] = [ResolvedRole::PureSupport; 4];

        for idx in 0..4 {
            let Some(tmpl) = self.slots[idx].as_ref() else {
                continue;
            };
            let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) else {
                continue;
            };
            let inp = &inputs[idx];
            let kit = tmpl.kit_for_stance(panel.report.stance_id);
            let tv = TeamStaticView {
                slot0_elem: self.slot0_elem,
                _marker: std::marker::PhantomData,
            };
            let mut auto_role = match kit.default_role_class(tv) {
                DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
                DefaultRoleClass::SubCore => ResolvedRole::SubCore,
                DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
            };
            if auto_role == ResolvedRole::PureSupport
                && kit.build_profile().can_flex_to_core
                && panel.weapon_passive.kind
                    == crate::combat::equipment::weapons::WeaponProcKind::Jet
            {
                auto_role = ResolvedRole::SubCore;
            }
            raw_roles[idx] = match inp.role_intent {
                RoleIntent::Auto => auto_role,
                RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
                RoleIntent::SubCore => ResolvedRole::SubCore,
                RoleIntent::PureSupport => ResolvedRole::PureSupport,
            };
        }

        let has_primary = (0..4).any(|idx| {
            panels.get(idx).and_then(|p| p.as_ref()).is_some()
                && raw_roles[idx] == ResolvedRole::PrimaryCore
        });
        if !has_primary {
            let mut best_slot: Option<(usize, u8, f64)> = None;
            for (idx, &role) in raw_roles.iter().enumerate() {
                let Some(inp) = inputs.get(idx) else {
                    continue;
                };
                if inp.role_intent == RoleIntent::PureSupport {
                    continue;
                }
                if let Some(panel) = panels.get(idx).and_then(|p| p.as_ref()) {
                    let role_tier = u8::from(role == ResolvedRole::SubCore);
                    let score = score_panel_damage_proxy(panel, ResolvedRole::PrimaryCore);
                    if best_slot.is_none_or(|(_, bt, bs)| (role_tier, score) > (bt, bs)) {
                        best_slot = Some((idx, role_tier, score));
                    }
                }
            }
            if let Some((bidx, _, _)) = best_slot {
                raw_roles[bidx] = ResolvedRole::PrimaryCore;
            }
        }

        self.instantiate_with_roles(panels, &raw_roles)
    }
}
