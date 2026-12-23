use crate::combat::api::{Elem, ResolvedRole, RoleBadgeKey, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::CompiledSlotPanel;
use crate::combat::build::roles::resolve_slot_role_badge;
use crate::combat::catalog::CATALOG;
use crate::combat::operators::{
    CompileView, CompiledKitEnum, WorldView, compile_discovered_kit, query_operator_stances,
};

#[derive(Clone, Copy, Debug)]
pub struct CompiledTacticalItem {
    pub id: &'static str,
    pub threshold_ratio_milli: u16,
    pub energy_ratio_milli: u16,
    pub is_team: bool,
    pub max_charges: u8,
    pub cast_time_ms: u32,
    pub cooldown_ms: u32,
    pub recover_time_ms: u32,
    pub recover_upper_count: u8,
}

impl CompiledTacticalItem {
    fn from_loadout(loadout: &SlotLoadoutInput) -> Option<Self> {
        let item = CATALOG.tactical_item_by_id(loadout.tactical_item_id.as_deref()?)?;
        Some(Self {
            id: &item.id,
            threshold_ratio_milli: (item.threshold_ratio * 1000.0).round() as u16,
            energy_ratio_milli: (item.energy_ratio * 1000.0).round() as u16,
            is_team: item.is_team,
            max_charges: item.charges,
            cast_time_ms: item.cast_time_ms,
            cooldown_ms: item.cooldown_ms,
            recover_time_ms: item.recover_time_ms,
            recover_upper_count: item.recover_upper_count,
        })
    }
}

#[derive(Clone)]
pub struct SquadSlotStatic {
    pub slot: u8,
    pub level: u8,
    pub operator_id: &'static str,
    pub role: ResolvedRole,
    pub role_badge: Option<RoleBadgeKey>,
    pub panel: CompiledSlotPanel,
    pub kit: CompiledKitEnum,
    pub plunge_mult: f64,
    pub finisher_mult: Option<f64>,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
    pub tactical_item: Option<CompiledTacticalItem>,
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
            runtime_str: self.panel.report.str_val,
            runtime_agi: self.panel.report.agi_val,
            defense: self.panel.report.def,
            max_hp: self.panel.report.hp,
            shielded: false,
            controller_hp_ratio: 1.0,
            target_charging: false,
            target_vuln_elem_mask: 0,
            target_airborne: false,
            runtime_wisd: self.panel.report.wisd_val,
            runtime_will: self.panel.report.will_val,
            runtime_crit_rate: self.panel.report.crit_rate,
            runtime_arts_intensity: self.panel.arts_intensity_f64,
            target_count: 1,
            conditions: Default::default(),
            link_stacks: 0,
            cast_link_stacks: 0,
            target_inflict_elem: None,
            target_inflict_stacks: 0,
            conduct_remaining_ms: 0,
            target_break_stacks: 0,
            target_staggered: false,
            target_burning: false,
            target_conduct_level: 0,
            target_frozen: false,
            target_corrupt: false,
            secondary_aura: None,
            target_fracture: false,
            target_slowed: false,
            target_attachments: &[],
            active_fields: &[],
            target_damage_pool_remain_ms: 0,
            active_combo_prompt: None,
        }
    }
}

pub fn compile_squad_static(
    squad_inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
    roles: &[(ResolvedRole, Option<RoleBadgeKey>)],
) -> Vec<SquadSlotStatic> {
    let catalog = &*CATALOG;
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
            operator_id: cat_op.id.as_str(),
            role,
            role_badge,
            panel: panel.clone(),
            kit,
            plunge_mult,
            finisher_mult: cat_op.finisher_mult(input.skill_levels[0]),
            plunge_elem,
            accepts_sp_convert,
            tactical_item: CompiledTacticalItem::from_loadout(input),
        });
    }
    out
}

#[derive(Clone)]
pub struct PreCompiledSlotTemplate {
    pub slot: u8,
    pub level: u8,
    pub operator_id: &'static str,
    pub kits_by_stance: Vec<(StanceId, CompiledKitEnum)>,
    pub plunge_mult: f64,
    pub finisher_mult: Option<f64>,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
    pub tactical_item: Option<CompiledTacticalItem>,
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

#[derive(Clone)]
pub struct PreCompiledSquadTemplate {
    pub slot0_elem: Elem,
    pub slots: [Option<PreCompiledSlotTemplate>; 4],
}

impl PreCompiledSquadTemplate {
    pub fn build(
        squad_inputs: &[SlotLoadoutInput],
        base_panels: &[Option<CompiledSlotPanel>],
    ) -> Self {
        let catalog = &*CATALOG;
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
                operator_id: cat_op.id.as_str(),
                kits_by_stance,
                plunge_mult,
                finisher_mult: cat_op.finisher_mult(input.skill_levels[0]),
                plunge_elem,
                accepts_sp_convert,
                tactical_item: CompiledTacticalItem::from_loadout(input),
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
            let badge = resolve_slot_role_badge(panel, role);
            let kit = tmpl.kit_for_stance(panel.report.stance_id).clone();
            out.push(SquadSlotStatic {
                slot: tmpl.slot,
                level: tmpl.level,
                operator_id: tmpl.operator_id,
                role,
                role_badge: badge,
                panel: panel.clone(),
                kit,
                plunge_mult: tmpl.plunge_mult,
                finisher_mult: tmpl.finisher_mult,
                plunge_elem: tmpl.plunge_elem,
                accepts_sp_convert: tmpl.accepts_sp_convert,
                tactical_item: tmpl.tactical_item,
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
}
