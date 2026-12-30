use endfield_combat_solver::api::*;
use endfield_combat_solver::catalog::CATALOG;

pub fn default_equips() -> [String; 4] {
    let cat = &*CATALOG;
    [
        cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
        cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
    ]
}

pub fn default_target() -> TargetInput {
    let cat = &*CATALOG;
    TargetInput {
        enemy_id: cat.raw.enemies[0].id.clone(),
        level: 90,
        def: 100.0,
        poise: 300.0,
        res: ElemResMap::default(),
        target_count: 1,
        conditions: Default::default(),
    }
}

pub fn mk_op(key: &str, role: RoleIntent) -> SlotLoadoutInput {
    let cat = &*CATALOG;
    let op = cat
        .resolve_operator(key)
        .unwrap_or_else(|| panic!("unknown operator key: {key}"));
    SlotLoadoutInput {
        operator_id: op.id.clone(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12, 12, 12, 12],
        weapon_id: op
            .recommended_weapons
            .first()
            .cloned()
            .unwrap_or_else(|| op.default_weapon_id.clone()),
        weapon_level: 90,
        weapon_ranks: [9, 9, 4],
        weapon_pool: None,
        equip_ids: default_equips(),
        equip_forge: 3,
        role_intent: role,
        weapon_locked: false,
        equip_locked: [false; 4],
        locked_suit_id: None,
        tactical_item_id: None,
        tactical_item_locked: false,
        prebattle_potion_id: None,
        prebattle_potion_locked: false,
        extra_atk_pct: 0.0,
        extra_elem_dmg: 0.0,
        extra_crit_rate: 0.0,
        extra_crit_dmg: 0.0,
        extra_ult_charge: 0.0,
        extra_arts_intensity: 0.0,
    }
}
