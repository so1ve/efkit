use rustc_hash::FxHashMap;

use crate::combat::api::{AttrKey, Elem, ElemResMap, OperatorPanelReport, SlotLoadoutInput};
use crate::combat::catalog::{CatalogOperator, CombatCatalogIndex};
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::weapons::{
    CompiledWeaponPassive, WeaponDmgTarget, weapon_passive_static_policy,
};
use crate::combat::operators::{
    AuraSourceView, DiscoveredOpIdx, PanelAccum, SelfPanelView, TeamPanelAura,
    apply_self_panel_passives, find_op_idx_by_char_id, query_stance_label, query_team_panel_aura,
};

#[derive(Clone, Debug)]
pub struct CompiledSlotPanel {
    pub op_idx: DiscoveredOpIdx,
    pub report: OperatorPanelReport,
    pub raw_attrs: [f64; 4],
    pub raw_ability_atk_scalar: f64,
    pub arts_intensity_f64: f64,
    pub ult_cost_milli: i64,
    pub weapon_passive: CompiledWeaponPassive,
    pub suit_passive: CompiledSuitPassive,
}

pub fn collect_team_panel_auras(
    catalog: &CombatCatalogIndex,
    squad: &[SlotLoadoutInput],
) -> Vec<(usize, TeamPanelAura)> {
    let mut auras = Vec::new();
    for (slot_idx, slot) in squad.iter().enumerate() {
        if slot.is_empty_slot() {
            continue;
        }
        let Some(op) = catalog.resolve_operator(slot.operator_key()) else {
            continue;
        };
        let Some(op_idx) = find_op_idx_by_char_id(&op.id) else {
            continue;
        };
        if let Some(aura) = query_team_panel_aura(
            op_idx,
            AuraSourceView {
                catalog_op: op,
                elite: slot.elite,
                potential: slot.potential.min(5),
            },
        ) {
            auras.push((slot_idx, aura));
        }
    }
    auras
}

pub fn compute_squad_panels(
    catalog: &CombatCatalogIndex,
    squad: &[SlotLoadoutInput],
) -> Vec<Option<CompiledSlotPanel>> {
    let auras = collect_team_panel_auras(catalog, squad);
    squad
        .iter()
        .map(|slot| {
            if slot.is_empty_slot() {
                return None;
            }
            compute_single_slot_panel(catalog, slot, &auras)
        })
        .collect()
}

pub fn compute_single_slot_panel(
    catalog: &CombatCatalogIndex,
    loadout: &SlotLoadoutInput,
    team_auras: &[(usize, TeamPanelAura)],
) -> Option<CompiledSlotPanel> {
    let op: &CatalogOperator = catalog.resolve_operator(loadout.operator_key())?;
    let op_idx = find_op_idx_by_char_id(&op.id)?;

    let lv_idx = (loadout.level.max(1).min(90) - 1) as usize;
    let base_op_atk = op.base_curves.atk.get(lv_idx).copied().unwrap_or(300.0);
    let base_op_hp = op.base_curves.hp.get(lv_idx).copied().unwrap_or(5000.0);
    let mut hp = base_op_hp;

    let mut raw_attrs = [
        op.base_curves.str.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.agi.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.wisd.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.will.get(lv_idx).copied().unwrap_or(100.0),
    ];

    for s in 0..(loadout.elite.min(4) as usize) {
        raw_attrs[op.main_attr.idx()] += op.attr_node_bonuses[s];
    }
    let base_attrs = [
        raw_attrs[0].floor() as i32,
        raw_attrs[1].floor() as i32,
        raw_attrs[2].floor() as i32,
        raw_attrs[3].floor() as i32,
    ];

    let mut ult_cost_mult = 1.0_f64;
    let mut potential_combo_cd_delta = 0.0_f64;
    let pot_lv = loadout.potential.min(5);
    let mut pct_attrs = [0.0_f64; 4];

    let mut permanent_atk_pct = loadout.extra_atk_pct / 100.0;
    let mut flat_atk = 0.0_f64;
    let mut equip_def = 0_i32;
    let mut extra_def = 0.0_f64;
    let mut heal_output_bonus = 0.0_f64;
    let mut dmg_taken_scalar = 1.0_f64;
    let mut crit_rate = 0.05 + loadout.extra_crit_rate / 100.0;
    let crit_dmg = 0.5 + loadout.extra_crit_dmg / 100.0;
    let mut ult_charge_eff = 1.0 + loadout.extra_ult_charge / 100.0;
    let mut arts_intensity = loadout.extra_arts_intensity;
    let mut combo_cd_reduction = 0.0_f64;
    let mut poise_bonus = 0.0_f64;
    let mut broken_dmg_bonus = 0.0_f64;
    let mut normal_attack_dmg_bonus = 0.0_f64;
    let mut battle_skill_dmg_bonus = 0.0_f64;
    let mut combo_skill_dmg_bonus = 0.0_f64;
    let mut ult_skill_dmg_bonus = 0.0_f64;
    let mut all_skill_dmg_bonus = 0.0_f64;
    let mut all_dmg_bonus = 0.0_f64;
    let mut spell_dmg_bonus = 0.0_f64;
    let mut elem_dmg = [0.0_f64; 5];
    elem_dmg[op.element.idx()] += loadout.extra_elem_dmg / 100.0;

    // Cross-operator passive field auras (strictly via OperatorKit::team_panel_aura)
    let mut applied_aura_sources = 0u16;
    for (_src_slot, aura) in team_auras {
        // Note: in Endfield each operator's field talent applies once even if self is the aura owner
        if (aura.professions_mask & (1u16 << op.profession)) != 0 && applied_aura_sources == 0 {
            ult_charge_eff += aura.ult_charge_eff_add;
            applied_aura_sources += 1;
        }
    }

    // Potentials P1..P5
    if pot_lv > 0 {
        for p in &op.potentials {
            if p.level > pot_lv {
                continue;
            }
            if let Some(mult) = p.ult_cost_mult
                && mult > 0.0
            {
                ult_cost_mult *= mult;
            }
            if let Some(delta) = p.combo_cd_delta {
                potential_combo_cd_delta += delta;
            }
            for am in &p.attr_mods {
                match am.attr.as_str() {
                    "Str" => raw_attrs[AttrKey::Str.idx()] += am.value,
                    "Agi" => raw_attrs[AttrKey::Agi.idx()] += am.value,
                    "Wisd" => raw_attrs[AttrKey::Wisd.idx()] += am.value,
                    "Will" => raw_attrs[AttrKey::Will.idx()] += am.value,
                    "MaxHp" => {
                        if am.value < 5.0 {
                            hp *= 1.0 + am.value;
                        } else {
                            hp += am.value;
                        }
                    }
                    "CriticalRate" => crit_rate += am.value,
                    "Def" => extra_def += am.value,
                    "HealOutputIncrease" => heal_output_bonus += am.value,
                    "NormalAttackDamageIncrease" => normal_attack_dmg_bonus += am.value,
                    "NormalSkillDamageIncrease" => battle_skill_dmg_bonus += am.value,
                    "PhysicalDamageIncrease" => elem_dmg[Elem::Physical.idx()] += am.value,
                    "FireDamageIncrease" => elem_dmg[Elem::Fire.idx()] += am.value,
                    "PulseDamageIncrease" => elem_dmg[Elem::Pulse.idx()] += am.value,
                    "CrystDamageIncrease" => elem_dmg[Elem::Cryst.idx()] += am.value,
                    "NaturalDamageIncrease" => elem_dmg[Elem::Natural.idx()] += am.value,
                    "PhysicalAndSpellInflictionEnhance" => arts_intensity += am.value,
                    _ => {}
                }
            }
        }
    }

    // Weapon base ATK + 3 skills
    let w_lv_idx = (loadout.weapon_level.max(1).min(90) - 1) as usize;
    let mut base_weapon_atk = 0.0_f64;
    let mut weapon_skill_id = String::new();
    let mut weapon_passive = CompiledWeaponPassive::default();

    if let Some(wpn) = catalog.raw.weapons.get(&loadout.weapon_id) {
        base_weapon_atk = wpn.base_atk.get(w_lv_idx).copied().unwrap_or(400.0);
        let sk_len = wpn.skills.len();
        for (idx, sk) in wpn.skills.iter().enumerate() {
            if sk.ranks.is_empty() {
                continue;
            }
            let rank_in = loadout.weapon_ranks.get(idx).copied().unwrap_or(4).max(1) as usize;
            let rank_idx = (rank_in - 1).min(sk.ranks.len() - 1);
            let bb: &FxHashMap<String, f64> = &sk.ranks[rank_idx];
            let is_passive = idx + 1 == sk_len;

            let policy = if is_passive {
                weapon_skill_id = sk.id.clone();
                weapon_passive = CompiledWeaponPassive::compile(&wpn.id, &wpn.name, &sk.id, bb);
                Some(weapon_passive_static_policy(&sk.id))
            } else {
                None
            };

            let is_perm = |key: &str| -> bool {
                match policy {
                    None => true,
                    Some(pol) => pol.permanent_keys.contains(&key),
                }
            };
            let get_perm = |key: &str| -> Option<f64> {
                if !is_perm(key) {
                    return None;
                }
                bb.get(key).copied().filter(|&v| v != 0.0)
            };

            if let Some(v) = get_perm("str") {
                raw_attrs[AttrKey::Str.idx()] += v;
            }
            if let Some(v) = get_perm("agi") {
                raw_attrs[AttrKey::Agi.idx()] += v;
            }
            if let Some(v) = get_perm("wisd") {
                raw_attrs[AttrKey::Wisd.idx()] += v;
            }
            if let Some(v) = get_perm("will") {
                raw_attrs[AttrKey::Will.idx()] += v;
            }
            if let Some(v) = get_perm("mainattr") {
                raw_attrs[op.main_attr.idx()] += v;
            }
            if let Some(v) = get_perm("primary_attr_up") {
                pct_attrs[op.main_attr.idx()] += v;
            }
            if let Some(v) = get_perm("second_attr_up") {
                pct_attrs[op.sub_attr.idx()] += v;
            }
            if let Some(v) = get_perm("all_attr_up") {
                for slot_pct in &mut pct_attrs {
                    *slot_pct += v;
                }
            }

            let mut add_wpn_atk = |val: f64| {
                if val < 2.0 {
                    permanent_atk_pct += val;
                } else {
                    flat_atk += val;
                }
            };
            if let Some(v) = get_perm("atk") {
                add_wpn_atk(v);
            }
            if let Some(v) = get_perm("atk_up") {
                add_wpn_atk(v);
            }
            if let Some(v) = get_perm("atk_up1") {
                add_wpn_atk(v);
            }
            if let Some(v) = get_perm("crirate") {
                crit_rate += v;
            }
            if let Some(v) = get_perm("crit_up") {
                crit_rate += v;
            }
            if let Some(v) = get_perm("usgs") {
                ult_charge_eff += v;
            }
            if let Some(v) = get_perm("usp") {
                ult_charge_eff += v;
            }
            if let Some(v) = get_perm("hp_up") {
                hp *= 1.0 + v;
            }
            if let Some(v) = get_perm("heal") {
                heal_output_bonus += v;
            }
            if let Some(v) = get_perm("heal_up") {
                heal_output_bonus += v;
            }
            if let Some(v) = get_perm("ultimate_gain_up") {
                ult_charge_eff += v;
            }
            if let Some(v) = get_perm("physpell") {
                arts_intensity += v;
            }
            if let Some(v) = get_perm("phy_spell_up") {
                arts_intensity += v;
            }
            if let Some(v) = get_perm("poise_up") {
                poise_bonus += v;
            }

            if let Some(v) = get_perm("phydam") {
                elem_dmg[Elem::Physical.idx()] += v;
            }
            if let Some(v) = get_perm("phy_dmg_up") {
                if let Some(pol) = policy
                    && pol.battle_and_ult_phys_only
                {
                    if op.element == Elem::Physical || op.skills.battle.desc.contains("物理伤害")
                    {
                        battle_skill_dmg_bonus += v;
                    }
                    if op.element == Elem::Physical || op.skills.ultimate.desc.contains("物理伤害")
                    {
                        ult_skill_dmg_bonus += v;
                    }
                } else {
                    elem_dmg[Elem::Physical.idx()] += v;
                }
            }
            if let Some(v) = get_perm("phy_damage_up") {
                elem_dmg[Elem::Physical.idx()] += v;
            }
            if let Some(v) = get_perm("firedam") {
                elem_dmg[Elem::Fire.idx()] += v;
            }
            if let Some(v) = get_perm("fire_dmg_up") {
                elem_dmg[Elem::Fire.idx()] += v;
            }
            if let Some(v) = get_perm("electrondam") {
                elem_dmg[Elem::Pulse.idx()] += v;
            }
            if let Some(v) = get_perm("pulse_dmg_up") {
                elem_dmg[Elem::Pulse.idx()] += v;
            }
            if let Some(v) = get_perm("crystdam") {
                elem_dmg[Elem::Cryst.idx()] += v;
            }
            if let Some(v) = get_perm("cryst_dmg_up") {
                elem_dmg[Elem::Cryst.idx()] += v;
            }
            if let Some(v) = get_perm("naturaldam") {
                elem_dmg[Elem::Natural.idx()] += v;
            }
            if let Some(v) = get_perm("nature_dmg_up") {
                elem_dmg[Elem::Natural.idx()] += v;
            }
            if let Some(v) = get_perm("spelldam") {
                spell_dmg_bonus += v;
            }
            if let Some(v) = get_perm("spell_dmg_up") {
                spell_dmg_bonus += v;
            }
            if let Some(v) = get_perm("normal_atk_up") {
                normal_attack_dmg_bonus += v;
            }
            if let Some(v) = get_perm("combo_dmg_up") {
                combo_skill_dmg_bonus += v;
            }
            if let Some(v) = get_perm("dmg_up") {
                let target = policy
                    .map(|p| p.dmg_target)
                    .unwrap_or(WeaponDmgTarget::AllSkill);
                match target {
                    WeaponDmgTarget::BattleSkill => battle_skill_dmg_bonus += v,
                    WeaponDmgTarget::ComboSkill => combo_skill_dmg_bonus += v,
                    WeaponDmgTarget::UltSkill => ult_skill_dmg_bonus += v,
                    WeaponDmgTarget::BrokenEnemy => broken_dmg_bonus += v,
                    WeaponDmgTarget::AllSkill => all_skill_dmg_bonus += v,
                }
            }
        }
    }

    // 4 T4 Equipment Pieces (+0..+3 forging)
    let forge_idx = loadout.equip_forge.min(3) as usize;
    let mut suit_counts: [(&str, u8); 4] = [("", 0); 4];
    let mut suit_unique = 0usize;

    for eid in &loadout.equip_ids {
        let Some(eq) = catalog.equip_by_id(eid) else {
            continue;
        };
        equip_def += eq.base_def;
        if !eq.suit_id.is_empty() {
            let mut found = false;
            for entry in suit_counts.iter_mut().take(suit_unique) {
                if entry.0 == eq.suit_id {
                    entry.1 += 1;
                    found = true;
                    break;
                }
            }
            if !found && suit_unique < 4 {
                suit_counts[suit_unique] = (eq.suit_id.as_str(), 1);
                suit_unique += 1;
            }
        }

        for m in &eq.mods {
            let val = m.values[forge_idx];
            match m.attr.as_str() {
                "Str" => raw_attrs[AttrKey::Str.idx()] += val,
                "Agi" => raw_attrs[AttrKey::Agi.idx()] += val,
                "Wisd" => raw_attrs[AttrKey::Wisd.idx()] += val,
                "Will" => raw_attrs[AttrKey::Will.idx()] += val,
                "Main" => {
                    if val < 2.0 {
                        pct_attrs[op.main_attr.idx()] += val;
                    } else {
                        raw_attrs[op.main_attr.idx()] += val;
                    }
                }
                "Sub" => {
                    if val < 2.0 {
                        pct_attrs[op.sub_attr.idx()] += val;
                    } else {
                        raw_attrs[op.sub_attr.idx()] += val;
                    }
                }
                "Atk" => {
                    if val < 2.0 {
                        permanent_atk_pct += val;
                    } else {
                        flat_atk += val;
                    }
                }
                "MaxHp" => {
                    if val < 5.0 {
                        hp *= 1.0 + val;
                    } else {
                        hp += val;
                    }
                }
                "CriticalRate" => crit_rate += val,
                "UltimateSpGainScalar" => ult_charge_eff += val,
                "PhysicalAndSpellInflictionEnhance" => arts_intensity += val,
                "NormalAttackDamageIncrease" => normal_attack_dmg_bonus += val,
                "NormalSkillDamageIncrease" => battle_skill_dmg_bonus += val,
                "ComboSkillDamageIncrease" => combo_skill_dmg_bonus += val,
                "UltimateSkillDamageIncrease" => ult_skill_dmg_bonus += val,
                "AllSkillDamageIncrease" => all_skill_dmg_bonus += val,
                "SpellDamageIncrease" => spell_dmg_bonus += val,
                "PhysicalDamageIncrease" => elem_dmg[Elem::Physical.idx()] += val,
                "FireAndNaturalDamageIncrease" => {
                    elem_dmg[Elem::Fire.idx()] += val;
                    elem_dmg[Elem::Natural.idx()] += val;
                }
                "CrystAndPulseDamageIncrease" => {
                    elem_dmg[Elem::Cryst.idx()] += val;
                    elem_dmg[Elem::Pulse.idx()] += val;
                }
                "DamageToBrokenUnitIncrease" => broken_dmg_bonus += val,
                "HealOutputIncrease" => heal_output_bonus += val,
                "AllDamageTakenScalar" => {
                    if val > 0.0 && val < 1.0 {
                        dmg_taken_scalar *= val;
                    }
                }
                _ => {}
            }
        }
    }

    let mut active_suit = None;
    for &(sid, cnt) in suit_counts.iter().take(suit_unique) {
        if let Some(suit) = catalog.raw.suits.get(sid)
            && cnt >= suit.equip_count
        {
            active_suit = Some(suit);
            break;
        }
    }

    let mut suit_passive = CompiledSuitPassive::default();
    if let Some(suit) = active_suit {
        let bb = &suit.bb;
        suit_passive = CompiledSuitPassive::compile(&suit.id, &suit.name, bb);
        if let Some(&v) = bb.get("str_up") {
            raw_attrs[AttrKey::Str.idx()] += v;
        }
        if let Some(&v) = bb.get("agi_up") {
            raw_attrs[AttrKey::Agi.idx()] += v;
        }
        if let Some(&v) = bb.get("wisd_up") {
            raw_attrs[AttrKey::Wisd.idx()] += v;
        }
        if let Some(&v) = bb.get("will_up") {
            raw_attrs[AttrKey::Will.idx()] += v;
        }
        if let Some(&v) = bb.get("hp_up") {
            hp += v;
        }
        if let Some(&v) = bb.get("comboskill_cooldown") {
            combo_cd_reduction += (1.0 - v).max(0.0);
        }
        if let Some(&v) = bb.get("ultimate_gain_up") {
            ult_charge_eff += v;
        }
        if let Some(&v) = bb.get("phy_spell_up")
            && suit.id != "suit_spellburst"
        {
            arts_intensity += v;
        }
        if let Some(&v) = bb.get("crit_up") {
            crit_rate += v;
        }
        if let Some(&v) = bb.get("poise_up") {
            poise_bonus += v;
        }

        match suit.id.as_str() {
            "suit_atk02"
            | "suit_attri01"
            | "suit_crush_fracture"
            | "suit_expend_spell01"
            | "suit_poise01" => {
                if let Some(&v) = bb.get("atk_up") {
                    permanent_atk_pct += v;
                }
            }
            "suit_burst01" => {
                if let Some(&v) = bb.get("skill_dmg_up") {
                    all_skill_dmg_bonus += v;
                }
            }
            "suit_generaltype" => {
                if let Some(&v) = bb.get("dmg_up") {
                    all_dmg_bonus += v;
                }
                if let Some(&v) = bb.get("dmg_taken_down")
                    && v > 0.0
                    && v < 1.0
                {
                    dmg_taken_scalar *= v;
                }
            }
            "suit_heal01" => {
                if let Some(&v) = bb.get("heal_up") {
                    heal_output_bonus += v;
                }
            }
            "suit_spellburst" => {
                if let Some(&v) = bb.get("spell_dmg_up") {
                    spell_dmg_bonus += v;
                }
            }
            _ => {}
        }
    }

    let final_attrs = [
        (raw_attrs[0] * (1.0 + pct_attrs[0])).floor() as i32,
        (raw_attrs[1] * (1.0 + pct_attrs[1])).floor() as i32,
        (raw_attrs[2] * (1.0 + pct_attrs[2])).floor() as i32,
        (raw_attrs[3] * (1.0 + pct_attrs[3])).floor() as i32,
    ];

    let mut passives = PanelAccum::default();
    apply_self_panel_passives(
        op_idx,
        SelfPanelView {
            catalog_op: op,
            elite: loadout.elite,
            potential: pot_lv,
            str_val: final_attrs[0],
            agi_val: final_attrs[1],
            wisd_val: final_attrs[2],
            will_val: final_attrs[3],
        },
        &mut passives,
    );
    permanent_atk_pct += passives.permanent_atk_pct;
    broken_dmg_bonus += passives.broken_dmg_bonus;
    crit_rate += passives.crit_rate;
    arts_intensity += passives.arts_intensity;

    let main_stat_val = final_attrs[op.main_attr.idx()];
    let sub_stat_val = final_attrs[op.sub_attr.idx()];
    let bc = &catalog.raw.battle_const;
    let ability_atk_scalar =
        (main_stat_val as f64) * bc.atk_rate_of_main + (sub_stat_val as f64) * bc.atk_rate_of_sub;
    let raw_ability_atk_scalar = raw_attrs[op.main_attr.idx()] * bc.atk_rate_of_main
        + raw_attrs[op.sub_attr.idx()] * bc.atk_rate_of_sub;
    let base_atk_total = base_op_atk + base_weapon_atk;
    let panel_atk =
        (base_atk_total * (1.0 + permanent_atk_pct) + flat_atk) * (1.0 + ability_atk_scalar);

    hp += (final_attrs[0] as f64) * bc.efficiency_of_str;
    let total_def = equip_def + (extra_def.round() as i32);
    let max_res_frac = (bc.max_resistance / 100.0).clamp(0.0, 0.99);
    let phys_res = ((final_attrs[1] as f64) * bc.efficiency_of_agi).clamp(0.0, max_res_frac);
    let spell_res = ((final_attrs[2] as f64) * bc.efficiency_of_wisd).clamp(0.0, max_res_frac);
    let heal_taken_bonus = (final_attrs[3] as f64) * bc.recover_efficiency_of_will;
    let dmg_taken_reduction = (1.0 - dmg_taken_scalar).max(0.0);
    let active_stance =
        query_stance_label(op_idx, final_attrs[2], final_attrs[3]).map(String::from);

    let base_ult_cost = if op.skills.ultimate.ult_cost > 0.0 {
        op.skills.ultimate.ult_cost.max(60.0)
    } else {
        100.0
    };
    let effective_ult_cost = (base_ult_cost * ult_cost_mult * 10.0).round() / 10.0;
    let ult_cost_milli = (effective_ult_cost * 1000.0).round() as i64;

    let report = OperatorPanelReport {
        operator_id: op.id.clone(),
        operator_name: op.name.clone(),
        element: op.element,
        main_attr: op.main_attr,
        sub_attr: op.sub_attr,
        base_op_atk: base_op_atk.round() as i32,
        base_weapon_atk: base_weapon_atk.round() as i32,
        base_atk_total: base_atk_total.round() as i32,
        base_hp: base_op_hp.round() as i32,
        hp: hp.round() as i32,
        equip_def,
        def: total_def,
        base_attrs,
        str_val: final_attrs[0],
        agi_val: final_attrs[1],
        wisd_val: final_attrs[2],
        will_val: final_attrs[3],
        main_stat_val,
        sub_stat_val,
        ability_atk_scalar,
        permanent_atk_pct,
        flat_atk,
        panel_atk,
        crit_rate: crit_rate.clamp(0.0, 1.0),
        crit_dmg,
        ult_charge_eff,
        effective_ult_cost,
        potential_combo_cd_delta,
        arts_intensity: arts_intensity.round() as i32,
        combo_cd_reduction,
        poise_bonus,
        broken_dmg_bonus,
        heal_output_bonus,
        heal_taken_bonus,
        dmg_taken_reduction,
        phys_res,
        spell_res,
        normal_attack_dmg_bonus,
        battle_skill_dmg_bonus,
        combo_skill_dmg_bonus,
        ult_skill_dmg_bonus,
        all_skill_dmg_bonus,
        all_dmg_bonus,
        spell_dmg_bonus,
        elem_dmg_bonus: ElemResMap::from_array(elem_dmg),
        active_suit_id: active_suit.map(|s| s.id.clone()),
        active_suit_name: active_suit.map(|s| s.name.clone()),
        active_stance,
        weapon_skill_id,
    };

    Some(CompiledSlotPanel {
        op_idx,
        report,
        raw_attrs,
        raw_ability_atk_scalar,
        arts_intensity_f64: arts_intensity,
        ult_cost_milli,
        weapon_passive,
        suit_passive,
    })
}
