use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, ResolvedRole, RoleBadgeKey, RoleIntent,
    SlotLoadoutInput, SlotRoleReport,
};
use crate::combat::build::panel::{CompiledSlotPanel, score_panel_damage_proxy};
use crate::combat::catalog::CATALOG;
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::{
    CompileView, CompiledKitEnum, DefaultRoleClass, TeamStaticView, compile_discovered_kit,
};

pub type ResolvedSquadRoles = (
    Vec<(ResolvedRole, Option<RoleBadgeKey>)>,
    Vec<SlotRoleReport>,
    Vec<DerivedPolicyMeta>,
);

#[inline]
pub fn resolve_slot_role(
    kit: &CompiledKitEnum,
    tv: TeamStaticView,
    weapon_passive: &CompiledWeaponPassive,
    intent: RoleIntent,
) -> ResolvedRole {
    let mut auto_role = match kit.default_role_class(tv) {
        DefaultRoleClass::PrimaryCore => ResolvedRole::PrimaryCore,
        DefaultRoleClass::SubCore => ResolvedRole::SubCore,
        DefaultRoleClass::PureSupport => ResolvedRole::PureSupport,
    };
    if auto_role == ResolvedRole::PureSupport
        && kit.build_profile().can_flex_to_core
        && weapon_passive.promotes_flex_support_to_sub_core()
    {
        auto_role = ResolvedRole::SubCore;
    }
    match intent {
        RoleIntent::Auto => auto_role,
        RoleIntent::PrimaryCore => ResolvedRole::PrimaryCore,
        RoleIntent::SubCore => ResolvedRole::SubCore,
        RoleIntent::PureSupport => ResolvedRole::PureSupport,
    }
}

#[inline]
pub fn resolve_slot_role_badge(
    panel: &CompiledSlotPanel,
    role: ResolvedRole,
) -> Option<RoleBadgeKey> {
    let mut badge = panel.report.stance_badge;
    if badge.is_none()
        && panel.weapon_passive.promotes_flex_support_to_sub_core()
        && role != ResolvedRole::PureSupport
    {
        badge = panel.weapon_passive.flex_role_badge();
    }
    badge
}

pub fn resolve_squad_roles(
    inputs: &[SlotLoadoutInput],
    panels: &[Option<CompiledSlotPanel>],
) -> ResolvedSquadRoles {
    let catalog = &*CATALOG;
    let slot0_elem = panels
        .first()
        .and_then(|p| p.as_ref())
        .map(|p| p.report.element)
        .unwrap_or(Elem::Physical);

    let mut raw_roles: Vec<(ResolvedRole, Option<RoleBadgeKey>)> = Vec::with_capacity(inputs.len());
    let mut slot_triggers: Vec<Option<ComboTriggerKind>> = Vec::with_capacity(inputs.len());
    let mut derived_policies: Vec<DerivedPolicyMeta> = Vec::new();

    for (inp, opt_panel) in inputs.iter().zip(panels.iter()).take(4) {
        let Some(panel) = opt_panel.as_ref() else {
            raw_roles.push((ResolvedRole::PureSupport, None));
            slot_triggers.push(None);
            continue;
        };
        let Some(cat_op) = catalog.resolve_operator(inp.operator_key()) else {
            raw_roles.push((ResolvedRole::PureSupport, None));
            slot_triggers.push(None);
            continue;
        };
        let kit = compile_discovered_kit(
            panel.op_idx,
            CompileView {
                op: cat_op,
                elite: inp.elite,
                potential: inp.potential.min(5),
                skill_levels: inp.skill_levels,
                wisd: panel.report.wisd_val,
                will: panel.report.will_val,
            },
        );
        let tv = TeamStaticView { slot0_elem };
        kit.derived_policies(tv, &mut derived_policies);

        let resolved = resolve_slot_role(&kit, tv, &panel.weapon_passive, inp.role_intent);
        let badge = resolve_slot_role_badge(panel, resolved);
        raw_roles.push((resolved, badge));
        slot_triggers.push(Some(kit.combo_trigger()));
    }

    let explicit_primary = inputs
        .iter()
        .zip(panels.iter())
        .take(4)
        .any(|(inp, p)| p.is_some() && inp.role_intent == RoleIntent::PrimaryCore);
    if explicit_primary {
        for idx in 0..raw_roles.len().min(4) {
            if panels.get(idx).and_then(|p| p.as_ref()).is_some()
                && raw_roles[idx].0 == ResolvedRole::PrimaryCore
                && inputs[idx].role_intent == RoleIntent::Auto
            {
                raw_roles[idx].0 = ResolvedRole::SubCore;
            }
        }
    } else {
        let auto_primaries: Vec<usize> = (0..raw_roles.len().min(4))
            .filter(|&i| {
                panels.get(i).and_then(|p| p.as_ref()).is_some()
                    && raw_roles[i].0 == ResolvedRole::PrimaryCore
            })
            .collect();
        if auto_primaries.len() > 1 {
            let keep_idx = auto_primaries
                .iter()
                .copied()
                .min_by_key(|&i| {
                    let multi_stance = u8::from(
                        panels[i]
                            .as_ref()
                            .is_some_and(|p| p.report.stance_badge.is_some()),
                    );
                    (multi_stance, i)
                })
                .unwrap_or(auto_primaries[0]);
            for idx in auto_primaries {
                if idx != keep_idx {
                    raw_roles[idx].0 = ResolvedRole::SubCore;
                }
            }
        }
    }

    let has_primary = inputs
        .iter()
        .zip(panels.iter())
        .zip(raw_roles.iter())
        .any(|((_, p), (r, _))| p.is_some() && *r == ResolvedRole::PrimaryCore);

    if !has_primary {
        let mut best_slot: Option<(usize, u8, f64)> = None;
        for (idx, (inp, opt_panel)) in inputs.iter().zip(panels.iter()).take(4).enumerate() {
            if inp.role_intent == RoleIntent::PureSupport {
                continue;
            }
            if let Some(panel) = opt_panel.as_ref() {
                let role_tier = u8::from(raw_roles[idx].0 == ResolvedRole::SubCore);
                let score = score_panel_damage_proxy(panel, ResolvedRole::PrimaryCore);
                if best_slot.is_none_or(|(_, bt, bs)| (role_tier, score) > (bt, bs)) {
                    best_slot = Some((idx, role_tier, score));
                }
            }
        }
        if let Some((bidx, _, _)) = best_slot {
            raw_roles[bidx].0 = ResolvedRole::PrimaryCore;
        }
    }

    let mut role_reports = Vec::new();
    for (idx, ((inp, opt_panel), (res, badge))) in inputs
        .iter()
        .zip(panels.iter())
        .zip(raw_roles.iter())
        .take(4)
        .enumerate()
    {
        let Some(panel) = opt_panel.as_ref() else {
            continue;
        };
        let panel_rep = &panel.report;
        let combo_trigger = slot_triggers[idx].expect("panel slot must have combo trigger");
        role_reports.push(SlotRoleReport {
            slot: idx as u8,
            operator_id: panel_rep.operator_id.clone(),
            intent: inp.role_intent,
            resolved: *res,
            badge: *badge,
            combo_trigger,
        });
    }

    (raw_roles, role_reports, derived_policies)
}
