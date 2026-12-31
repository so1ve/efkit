use rustc_hash::FxHashMap;

use crate::api::{AttrKey, Elem, ElemResMap, OperatorPanelReport, SlotLoadoutInput, StanceId};
use crate::build::domain::{EQUIP_VEC_DIMS, PieceAxis};
use crate::catalog::{
    CATALOG, CatalogOperator, CatalogSuit, CatalogWeapon, EquipStatKind, SuitStaticBonus,
};
use crate::equipment::suits::CompiledSuitPassive;
use crate::equipment::weapons::{
    CompiledWeaponPassive, WeaponDmgTarget, weapon_passive_static_policy,
};
use crate::operators::{
    AuraSourceView, OperatorId, PanelAccum, SelfPanelView, TeamPanelAura,
    apply_self_panel_passives, query_active_stance, query_team_panel_aura,
};

use super::CompiledSlotPanel;

pub(super) trait StatSink {
    fn add_raw_attr(&mut self, attr: AttrKey, val: f64);
    fn add_pct_attr(&mut self, attr: AttrKey, val: f64);
    fn add_perm_atk_pct(&mut self, val: f64);
    fn add_flat_atk(&mut self, val: f64);
    fn add_hp_flat(&mut self, val: f64);
    fn add_hp_pct(&mut self, val: f64);
    fn add_crit_rate(&mut self, val: f64);
    fn add_ult_charge_eff(&mut self, val: f64);
    fn add_arts_intensity(&mut self, val: f64);
    fn add_combo_cd_reduction(&mut self, val: f64);
    fn add_poise_bonus(&mut self, val: f64);
    fn add_heal_output(&mut self, val: f64);
    fn mul_dmg_taken_scalar(&mut self, scalar: f64);
    fn add_normal_atk_dmg(&mut self, val: f64);
    fn add_battle_skill_dmg(&mut self, val: f64);
    fn add_combo_skill_dmg(&mut self, val: f64);
    fn add_ult_skill_dmg(&mut self, val: f64);
    fn add_all_skill_dmg(&mut self, val: f64);
    fn add_all_dmg(&mut self, val: f64);
    fn add_spell_dmg(&mut self, val: f64);
    fn add_elem_dmg(&mut self, elem: Elem, val: f64);
    fn add_broken_dmg(&mut self, val: f64);
}

#[inline]
pub(super) fn apply_equip_mod(
    kind: EquipStatKind,
    val: f64,
    op: &CatalogOperator,
    sink: &mut impl StatSink,
) {
    match kind {
        EquipStatKind::Str => sink.add_raw_attr(AttrKey::Str, val),
        EquipStatKind::Agi => sink.add_raw_attr(AttrKey::Agi, val),
        EquipStatKind::Wisd => sink.add_raw_attr(AttrKey::Wisd, val),
        EquipStatKind::Will => sink.add_raw_attr(AttrKey::Will, val),
        EquipStatKind::MainFlat => sink.add_raw_attr(op.main_attr, val),
        EquipStatKind::MainPct => sink.add_pct_attr(op.main_attr, val),
        EquipStatKind::SubFlat => sink.add_raw_attr(op.sub_attr, val),
        EquipStatKind::SubPct => sink.add_pct_attr(op.sub_attr, val),
        EquipStatKind::AtkFlat => sink.add_flat_atk(val),
        EquipStatKind::AtkPct => sink.add_perm_atk_pct(val),
        EquipStatKind::MaxHpFlat => sink.add_hp_flat(val),
        EquipStatKind::MaxHpPct => sink.add_hp_pct(val),
        EquipStatKind::CritRate => sink.add_crit_rate(val),
        EquipStatKind::UltChargeEff => sink.add_ult_charge_eff(val),
        EquipStatKind::ArtsIntensity => sink.add_arts_intensity(val),
        EquipStatKind::NormalAtkDmg => sink.add_normal_atk_dmg(val),
        EquipStatKind::BattleSkillDmg => sink.add_battle_skill_dmg(val),
        EquipStatKind::ComboSkillDmg => sink.add_combo_skill_dmg(val),
        EquipStatKind::UltSkillDmg => sink.add_ult_skill_dmg(val),
        EquipStatKind::AllSkillDmg => sink.add_all_skill_dmg(val),
        EquipStatKind::SpellDmg => sink.add_spell_dmg(val),
        EquipStatKind::PhysicalDmg => sink.add_elem_dmg(Elem::Physical, val),
        EquipStatKind::FireAndNaturalDmg => {
            sink.add_elem_dmg(Elem::Fire, val);
            sink.add_elem_dmg(Elem::Natural, val);
        }
        EquipStatKind::CrystAndPulseDmg => {
            sink.add_elem_dmg(Elem::Cryst, val);
            sink.add_elem_dmg(Elem::Pulse, val);
        }
        EquipStatKind::BrokenDmg => sink.add_broken_dmg(val),
        EquipStatKind::HealOutput => sink.add_heal_output(val),
        EquipStatKind::DmgTakenScalar => {
            if val > 0.0 && val < 1.0 {
                sink.mul_dmg_taken_scalar(val);
            }
        }
    }
}

pub(super) fn apply_suit_static_bonus(bonus: &SuitStaticBonus, sink: &mut impl StatSink) {
    const ATTRS: [AttrKey; 4] = [AttrKey::Str, AttrKey::Agi, AttrKey::Wisd, AttrKey::Will];
    for ak in ATTRS {
        let v = bonus.raw_attrs[ak.idx()];
        if v != 0.0 {
            sink.add_raw_attr(ak, v);
        }
    }
    if bonus.hp_flat != 0.0 {
        sink.add_hp_flat(bonus.hp_flat);
    }
    if bonus.hp_pct != 0.0 {
        sink.add_hp_pct(bonus.hp_pct);
    }
    if bonus.combo_cd_reduction != 0.0 {
        sink.add_combo_cd_reduction(bonus.combo_cd_reduction);
    }
    if bonus.ult_charge_eff != 0.0 {
        sink.add_ult_charge_eff(bonus.ult_charge_eff);
    }
    if bonus.arts_intensity != 0.0 {
        sink.add_arts_intensity(bonus.arts_intensity);
    }
    if bonus.crit_rate != 0.0 {
        sink.add_crit_rate(bonus.crit_rate);
    }
    if bonus.poise_bonus != 0.0 {
        sink.add_poise_bonus(bonus.poise_bonus);
    }
    if bonus.permanent_atk_pct != 0.0 {
        sink.add_perm_atk_pct(bonus.permanent_atk_pct);
    }
    if bonus.all_skill_dmg_bonus != 0.0 {
        sink.add_all_skill_dmg(bonus.all_skill_dmg_bonus);
    }
    if bonus.all_dmg_bonus != 0.0 {
        sink.add_all_dmg(bonus.all_dmg_bonus);
    }
    if bonus.spell_dmg_bonus != 0.0 {
        sink.add_spell_dmg(bonus.spell_dmg_bonus);
    }
    if bonus.heal_output_bonus != 0.0 {
        sink.add_heal_output(bonus.heal_output_bonus);
    }
    if bonus.dmg_taken_scalar > 0.0 && bonus.dmg_taken_scalar < 1.0 {
        sink.mul_dmg_taken_scalar(bonus.dmg_taken_scalar);
    }
}

pub(super) fn apply_weapon_permanent_stats(
    op: &CatalogOperator,
    wpn: &CatalogWeapon,
    weapon_ranks: &[u8; 3],
    sink: &mut impl StatSink,
) {
    let sk_len = wpn.skills.len();
    for (idx, sk) in wpn.skills.iter().enumerate() {
        if sk.ranks.is_empty() {
            continue;
        }
        let rank_in = weapon_ranks.get(idx).copied().unwrap_or(4).max(1) as usize;
        let rank_idx = (rank_in - 1).min(sk.ranks.len() - 1);
        let bb: &FxHashMap<String, f64> = &sk.ranks[rank_idx];
        let policy = if idx + 1 == sk_len {
            Some(weapon_passive_static_policy(&sk.id))
        } else {
            None
        };
        let get_perm = |key: &str| -> Option<f64> {
            if let Some(pol) = policy
                && !pol.permanent_keys.contains(&key)
            {
                return None;
            }
            bb.get(key).copied().filter(|&v| v != 0.0)
        };

        if let Some(v) = get_perm("str") {
            sink.add_raw_attr(AttrKey::Str, v);
        }
        if let Some(v) = get_perm("agi") {
            sink.add_raw_attr(AttrKey::Agi, v);
        }
        if let Some(v) = get_perm("wisd") {
            sink.add_raw_attr(AttrKey::Wisd, v);
        }
        if let Some(v) = get_perm("will") {
            sink.add_raw_attr(AttrKey::Will, v);
        }
        if let Some(v) = get_perm("mainattr") {
            sink.add_raw_attr(op.main_attr, v);
        }
        if let Some(v) = get_perm("primary_attr_up").or_else(|| get_perm("all_attr_up")) {
            sink.add_pct_attr(op.main_attr, v);
        }
        if let Some(v) = get_perm("second_attr_up") {
            sink.add_pct_attr(op.sub_attr, v);
        }
        for k in ["atk", "atk_up", "atk_up1"] {
            if let Some(v) = get_perm(k) {
                if v < 2.0 {
                    sink.add_perm_atk_pct(v);
                } else {
                    sink.add_flat_atk(v);
                }
            }
        }
        for k in ["crirate", "crit_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_crit_rate(v);
            }
        }
        for k in ["usgs", "usp"] {
            if let Some(v) = get_perm(k) {
                sink.add_ult_charge_eff(v);
            }
        }
        if let Some(v) = get_perm("hp").or_else(|| get_perm("hp_up")) {
            sink.add_hp_pct(v);
        }
        for k in ["heal", "heal_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_heal_output(v);
            }
        }
        if let Some(v) = get_perm("ultimate_gain_up") {
            sink.add_ult_charge_eff(v);
        }
        for k in ["physpell", "phy_spell_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_arts_intensity(v);
            }
        }
        if let Some(v) = get_perm("poise_up") {
            sink.add_poise_bonus(v);
        }
        for k in ["phydam", "phy_dmg_up", "phy_damage_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_elem_dmg(Elem::Physical, v);
            }
        }
        for k in ["firedam", "fire_dmg_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_elem_dmg(Elem::Fire, v);
            }
        }
        for k in ["electrondam", "pulse_dmg_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_elem_dmg(Elem::Pulse, v);
            }
        }
        for k in ["crystdam", "cryst_dmg_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_elem_dmg(Elem::Cryst, v);
            }
        }
        for k in ["naturaldam", "nature_dmg_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_elem_dmg(Elem::Natural, v);
            }
        }
        for k in ["spelldam", "spell_dmg_up"] {
            if let Some(v) = get_perm(k) {
                sink.add_spell_dmg(v);
            }
        }
        if let Some(v) = get_perm("normal_atk_up") {
            sink.add_normal_atk_dmg(v);
        }
        if let Some(v) = get_perm("combo_dmg_up") {
            sink.add_combo_skill_dmg(v);
        }
        if let Some(v) = get_perm("dmg_up") {
            let target = policy
                .map(|p| p.dmg_target)
                .unwrap_or(WeaponDmgTarget::AllSkill);
            match target {
                WeaponDmgTarget::BattleSkill => sink.add_battle_skill_dmg(v),
                WeaponDmgTarget::ComboSkill => sink.add_combo_skill_dmg(v),
                WeaponDmgTarget::UltSkill => sink.add_ult_skill_dmg(v),
                WeaponDmgTarget::BrokenEnemy => sink.add_broken_dmg(v),
                WeaponDmgTarget::AllSkill => sink.add_all_skill_dmg(v),
            }
        }
    }
}

pub(crate) fn resolve_active_suit(equip_ids: &[String; 4]) -> Option<&'static CatalogSuit> {
    let catalog = &*CATALOG;
    let mut suit_counts: [(&str, u8); 4] = [("", 0); 4];
    let mut suit_unique = 0usize;
    for eid in equip_ids {
        let Some(eq) = catalog.equip_by_id(eid) else {
            continue;
        };
        if eq.suit_id.is_empty() {
            continue;
        }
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
    for &(sid, cnt) in suit_counts.iter().take(suit_unique) {
        if let Some(suit) = catalog.raw.suits.get(sid)
            && cnt >= suit.equip_count
        {
            return Some(suit);
        }
    }
    None
}

/// Stage 1: Stack-only pre-gear operator base (operator base curves, attr nodes, potentials,
/// weapon base ATK & permanent skills, team panel auras, and extra stats).
///
/// Contains NO equipment pieces, NO suit bonus, and NO self-panel passives so both full panel
/// calculation and fast 20D tuple evaluation share a single exact foundation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SlotPreGearBase {
    pub(crate) op_idx: OperatorId,
    pub(crate) element: Elem,
    pub(crate) main_attr: AttrKey,
    pub(crate) sub_attr: AttrKey,
    pub(crate) elite: u8,
    pub(crate) potential: u8,
    pub(crate) atk_rate_of_main: f64,
    pub(crate) atk_rate_of_sub: f64,
    pub(crate) base_op_atk: f64,
    pub(crate) base_weapon_atk: f64,
    pub(crate) base_op_hp: f64,
    pub(crate) hp_flat: f64,
    pub(crate) hp_pct: f64,
    pub(crate) base_attrs: [i32; 4],
    pub(crate) raw_attrs: [f64; 4],
    pub(crate) pct_attrs: [f64; 4],
    potion_all_attrs: f64,
    pub(crate) ult_cost_mult: f64,
    pub(crate) potential_combo_cd_delta: f64,
    pub(crate) permanent_atk_pct: f64,
    pub(crate) flat_atk: f64,
    pub(crate) extra_def: f64,
    pub(crate) heal_output_bonus: f64,
    pub(crate) dmg_taken_scalar: f64,
    pub(crate) crit_rate: f64,
    pub(crate) crit_dmg: f64,
    pub(crate) ult_charge_eff: f64,
    pub(crate) arts_intensity: f64,
    pub(crate) combo_cd_reduction: f64,
    combo_cd_mult: f64,
    def_pct: f64,
    pub(crate) poise_bonus: f64,
    pub(crate) broken_dmg_bonus: f64,
    pub(crate) normal_attack_dmg_bonus: f64,
    pub(crate) battle_skill_dmg_bonus: f64,
    pub(crate) combo_skill_dmg_bonus: f64,
    pub(crate) ult_skill_dmg_bonus: f64,
    pub(crate) all_skill_dmg_bonus: f64,
    pub(crate) all_dmg_bonus: f64,
    pub(crate) spell_dmg_bonus: f64,
    pub(crate) elem_dmg: [f64; 5],
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FastTuplePanel {
    pub(crate) final_attrs: [i32; 4],
    pub(crate) ability_atk_scalar: f64,
    pub(crate) perm_atk_pct: f64,
    pub(crate) flat_atk: f64,
    pub(crate) panel_atk: f64,
    pub(crate) crit_rate: f64,
    pub(crate) crit_dmg: f64,
    pub(crate) ult_charge_eff: f64,
    pub(crate) arts_intensity: i32,
    pub(crate) normal_dmg: f64,
    pub(crate) battle_dmg: f64,
    pub(crate) combo_dmg: f64,
    pub(crate) ult_dmg: f64,
    pub(crate) all_skill_dmg: f64,
    pub(crate) all_dmg: f64,
    pub(crate) spell_dmg: f64,
    pub(crate) broken_dmg: f64,
    pub(crate) elem_dmg: [f64; 5],
    pub(crate) stance_id: StanceId,
}

impl StatSink for SlotPreGearBase {
    #[inline]
    fn add_raw_attr(&mut self, attr: AttrKey, val: f64) {
        self.raw_attrs[attr.idx()] += val;
    }
    #[inline]
    fn add_pct_attr(&mut self, attr: AttrKey, val: f64) {
        self.pct_attrs[attr.idx()] += val;
    }
    #[inline]
    fn add_perm_atk_pct(&mut self, val: f64) {
        self.permanent_atk_pct += val;
    }
    #[inline]
    fn add_flat_atk(&mut self, val: f64) {
        self.flat_atk += val;
    }
    #[inline]
    fn add_hp_flat(&mut self, val: f64) {
        self.hp_flat += val;
    }
    #[inline]
    fn add_hp_pct(&mut self, val: f64) {
        self.hp_pct += val;
    }
    #[inline]
    fn add_crit_rate(&mut self, val: f64) {
        self.crit_rate += val;
    }
    #[inline]
    fn add_ult_charge_eff(&mut self, val: f64) {
        self.ult_charge_eff += val;
    }
    #[inline]
    fn add_arts_intensity(&mut self, val: f64) {
        self.arts_intensity += val;
    }
    #[inline]
    fn add_combo_cd_reduction(&mut self, val: f64) {
        self.combo_cd_reduction += val;
    }
    #[inline]
    fn add_poise_bonus(&mut self, val: f64) {
        self.poise_bonus += val;
    }
    #[inline]
    fn add_heal_output(&mut self, val: f64) {
        self.heal_output_bonus += val;
    }
    #[inline]
    fn mul_dmg_taken_scalar(&mut self, scalar: f64) {
        self.dmg_taken_scalar *= scalar;
    }
    #[inline]
    fn add_normal_atk_dmg(&mut self, val: f64) {
        self.normal_attack_dmg_bonus += val;
    }
    #[inline]
    fn add_battle_skill_dmg(&mut self, val: f64) {
        self.battle_skill_dmg_bonus += val;
    }
    #[inline]
    fn add_combo_skill_dmg(&mut self, val: f64) {
        self.combo_skill_dmg_bonus += val;
    }
    #[inline]
    fn add_ult_skill_dmg(&mut self, val: f64) {
        self.ult_skill_dmg_bonus += val;
    }
    #[inline]
    fn add_all_skill_dmg(&mut self, val: f64) {
        self.all_skill_dmg_bonus += val;
    }
    #[inline]
    fn add_all_dmg(&mut self, val: f64) {
        self.all_dmg_bonus += val;
    }
    #[inline]
    fn add_spell_dmg(&mut self, val: f64) {
        self.spell_dmg_bonus += val;
    }
    #[inline]
    fn add_elem_dmg(&mut self, elem: Elem, val: f64) {
        self.elem_dmg[elem.idx()] += val;
    }
    #[inline]
    fn add_broken_dmg(&mut self, val: f64) {
        self.broken_dmg_bonus += val;
    }
}

impl SlotPreGearBase {
    pub(crate) fn from_slot(
        op: &CatalogOperator,
        loadout: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[(usize, TeamPanelAura)],
    ) -> Option<Self> {
        let catalog = &*CATALOG;
        let op_idx = OperatorId::from_id_or_alias(&op.id)?;
        let lv_idx = (loadout.level.clamp(1, 90) - 1) as usize;
        let base_op_atk = op.base_curves.atk.get(lv_idx).copied().unwrap_or(300.0);
        let base_op_hp = op.base_curves.hp.get(lv_idx).copied().unwrap_or(5000.0);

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

        let pot_lv = loadout.potential.min(5);
        let bc = &catalog.raw.battle_const;
        let mut elem_dmg = [0.0_f64; 5];
        elem_dmg[op.element.idx()] += loadout.extra_elem_dmg / 100.0;

        let mut base = Self {
            op_idx,
            element: op.element,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
            elite: loadout.elite,
            potential: pot_lv,
            atk_rate_of_main: bc.atk_rate_of_main,
            atk_rate_of_sub: bc.atk_rate_of_sub,
            base_op_atk,
            base_weapon_atk: 0.0,
            base_op_hp,
            hp_flat: 0.0,
            hp_pct: 0.0,
            base_attrs,
            raw_attrs,
            pct_attrs: [0.0; 4],
            potion_all_attrs: 0.0,
            ult_cost_mult: 1.0,
            potential_combo_cd_delta: 0.0,
            permanent_atk_pct: loadout.extra_atk_pct / 100.0,
            flat_atk: 0.0,
            extra_def: 0.0,
            heal_output_bonus: 0.0,
            dmg_taken_scalar: 1.0,
            crit_rate: 0.05 + loadout.extra_crit_rate / 100.0,
            crit_dmg: 0.5 + loadout.extra_crit_dmg / 100.0,
            ult_charge_eff: 1.0 + loadout.extra_ult_charge / 100.0,
            arts_intensity: loadout.extra_arts_intensity,
            combo_cd_reduction: 0.0,
            combo_cd_mult: 1.0,
            def_pct: 0.0,
            poise_bonus: 0.0,
            broken_dmg_bonus: 0.0,
            normal_attack_dmg_bonus: 0.0,
            battle_skill_dmg_bonus: 0.0,
            combo_skill_dmg_bonus: 0.0,
            ult_skill_dmg_bonus: 0.0,
            all_skill_dmg_bonus: 0.0,
            all_dmg_bonus: 0.0,
            spell_dmg_bonus: 0.0,
            elem_dmg,
        };

        if let Some(potion) = loadout
            .prebattle_potion_id
            .as_deref()
            .and_then(|id| catalog.prebattle_potion_by_id(id))
        {
            base.permanent_atk_pct += potion.atk_pct;
            base.flat_atk += potion.flat_atk;
            base.all_dmg_bonus += potion.all_dmg_bonus;
            base.elem_dmg[Elem::Physical.idx()] += potion.phys_dmg_bonus;
            base.crit_rate += potion.crit_rate;
            base.ult_charge_eff += potion.ult_charge_eff;
            if potion.combo_cd_mult > 0.0 && potion.combo_cd_mult < 1.0 {
                base.combo_cd_mult *= potion.combo_cd_mult;
            }
            if potion.all_attrs != 0.0 {
                base.potion_all_attrs += potion.all_attrs;
                for attr in &mut base.raw_attrs {
                    *attr += potion.all_attrs;
                }
            }
            base.def_pct += potion.def_pct;
        }

        // Cross-operator passive field auras (strictly via OperatorKit::team_panel_aura)
        let mut applied_src_mask = 0u16;
        for (src_slot, aura) in team_auras {
            // Each distinct provider slot applies its matching field aura once.
            let bit = 1u16 << (*src_slot & 15);
            if (aura.professions_mask & (1u16 << op.profession)) != 0
                && (applied_src_mask & bit) == 0
            {
                base.ult_charge_eff += aura.ult_charge_eff_add;
                applied_src_mask |= bit;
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
                    base.ult_cost_mult *= mult;
                }
                if let Some(delta) = p.combo_cd_delta {
                    base.potential_combo_cd_delta += delta;
                }
                for am in &p.attr_mods {
                    match am.attr.as_str() {
                        "Str" => base.raw_attrs[AttrKey::Str.idx()] += am.value,
                        "Agi" => base.raw_attrs[AttrKey::Agi.idx()] += am.value,
                        "Wisd" => base.raw_attrs[AttrKey::Wisd.idx()] += am.value,
                        "Will" => base.raw_attrs[AttrKey::Will.idx()] += am.value,
                        "MaxHp" => {
                            if am.value < 5.0 {
                                base.hp_pct += am.value;
                            } else {
                                base.hp_flat += am.value;
                            }
                        }
                        "CriticalRate" => base.crit_rate += am.value,
                        "Def" => base.extra_def += am.value,
                        "HealOutputIncrease" => base.heal_output_bonus += am.value,
                        "NormalAttackDamageIncrease" => base.normal_attack_dmg_bonus += am.value,
                        "NormalSkillDamageIncrease" => base.battle_skill_dmg_bonus += am.value,
                        "PhysicalDamageIncrease" => base.elem_dmg[Elem::Physical.idx()] += am.value,
                        "FireDamageIncrease" => base.elem_dmg[Elem::Fire.idx()] += am.value,
                        "PulseDamageIncrease" => base.elem_dmg[Elem::Pulse.idx()] += am.value,
                        "CrystDamageIncrease" => base.elem_dmg[Elem::Cryst.idx()] += am.value,
                        "NaturalDamageIncrease" => base.elem_dmg[Elem::Natural.idx()] += am.value,
                        "PhysicalAndSpellInflictionEnhance" => base.arts_intensity += am.value,
                        _ => {}
                    }
                }
            }
        }

        // Weapon base ATK + permanent skills
        let w_lv_idx = (loadout.weapon_level.clamp(1, 90) - 1) as usize;
        if let Some(wpn) = catalog.raw.weapons.get(weapon_id) {
            base.base_weapon_atk = wpn.base_atk.get(w_lv_idx).copied().unwrap_or(400.0);
            apply_weapon_permanent_stats(op, wpn, &loadout.weapon_ranks, &mut base);
        }

        Some(base)
    }
}

#[derive(Clone, Copy, Default)]
struct CoreStatDelta {
    perm_atk_pct: f64,
    flat_atk: f64,
    crit_rate: f64,
    ult_charge_eff: f64,
    arts_intensity: f64,
    broken_dmg_bonus: f64,
}

struct FinalizedCoreStats {
    final_attrs: [i32; 4],
    passives: PanelAccum,
    main_stat_val: i32,
    sub_stat_val: i32,
    ability_atk_scalar: f64,
    perm_atk_pct: f64,
    flat_atk: f64,
    base_atk_total: f64,
    panel_atk: f64,
    crit_rate: f64,
    crit_dmg: f64,
    ult_charge_eff: f64,
    arts_intensity_f64: f64,
    broken_dmg_bonus: f64,
    stance_attrs: (i32, i32),
    active_stance: Option<crate::operators::StanceSpec>,
}

impl SlotPreGearBase {
    #[inline]
    fn finalize_core_stats(
        &self,
        op: &CatalogOperator,
        raw: [f64; 4],
        pct: [f64; 4],
        delta: CoreStatDelta,
        check_stance: bool,
    ) -> FinalizedCoreStats {
        let final_attrs = [
            (raw[0] * (1.0 + pct[0])).floor() as i32,
            (raw[1] * (1.0 + pct[1])).floor() as i32,
            (raw[2] * (1.0 + pct[2])).floor() as i32,
            (raw[3] * (1.0 + pct[3])).floor() as i32,
        ];
        let mut passives = PanelAccum::default();
        apply_self_panel_passives(
            self.op_idx,
            SelfPanelView {
                catalog_op: op,
                elite: self.elite,
                potential: self.potential,
                wisd_val: final_attrs[2],
                will_val: final_attrs[3],
            },
            &mut passives,
        );

        let main_stat_val = final_attrs[self.main_attr.idx()];
        let sub_stat_val = final_attrs[self.sub_attr.idx()];
        let ability_atk_scalar = (main_stat_val as f64) * self.atk_rate_of_main
            + (sub_stat_val as f64) * self.atk_rate_of_sub;
        let perm_atk_pct = self.permanent_atk_pct + delta.perm_atk_pct + passives.permanent_atk_pct;
        let flat_atk = self.flat_atk + delta.flat_atk;
        let base_atk_total = self.base_op_atk + self.base_weapon_atk;
        let panel_atk = ((base_atk_total * (1.0 + perm_atk_pct) + flat_atk)
            * (1.0 + ability_atk_scalar))
            .max(0.0);

        let crit_rate = (self.crit_rate + delta.crit_rate + passives.crit_rate).clamp(0.0, 1.0);
        let crit_dmg = self.crit_dmg.max(0.0);
        let ult_charge_eff = (self.ult_charge_eff + delta.ult_charge_eff).max(0.0);
        let arts_intensity_f64 =
            (self.arts_intensity + delta.arts_intensity + passives.arts_intensity).max(0.0);
        let broken_dmg_bonus =
            self.broken_dmg_bonus + delta.broken_dmg_bonus + passives.broken_dmg_bonus;

        let stance_wisd =
            ((raw[2] - self.potion_all_attrs).max(0.0) * (1.0 + pct[2])).floor() as i32;
        let stance_will =
            ((raw[3] - self.potion_all_attrs).max(0.0) * (1.0 + pct[3])).floor() as i32;
        let active_stance = check_stance
            .then(|| query_active_stance(self.op_idx, stance_wisd, stance_will))
            .flatten();

        FinalizedCoreStats {
            final_attrs,
            passives,
            main_stat_val,
            sub_stat_val,
            ability_atk_scalar,
            perm_atk_pct,
            flat_atk,
            base_atk_total,
            panel_atk,
            crit_rate,
            crit_dmg,
            ult_charge_eff,
            arts_intensity_f64,
            broken_dmg_bonus,
            stance_attrs: (stance_wisd, stance_will),
            active_stance,
        }
    }

    /// Stage 3 (fast path): zero-allocation evaluation of a summed 20D equipment vector +
    /// precompiled `SuitStaticBonus`, running `apply_self_panel_passives` at true final attrs.
    #[inline]
    pub(crate) fn eval_fast_equip_vec(
        &self,
        op: &CatalogOperator,
        has_multi_stance: bool,
        suit: &SuitStaticBonus,
        v: &[f64; EQUIP_VEC_DIMS],
    ) -> FastTuplePanel {
        let raw = [
            (self.raw_attrs[0] + suit.raw_attrs[0] + v[PieceAxis::STR]).max(0.0),
            (self.raw_attrs[1] + suit.raw_attrs[1] + v[PieceAxis::AGI]).max(0.0),
            (self.raw_attrs[2] + suit.raw_attrs[2] + v[PieceAxis::WISD]).max(0.0),
            (self.raw_attrs[3] + suit.raw_attrs[3] + v[PieceAxis::WILL]).max(0.0),
        ];
        let mut pct = self.pct_attrs;
        pct[self.main_attr.idx()] += v[PieceAxis::MAIN_PCT];
        pct[self.sub_attr.idx()] += v[PieceAxis::SUB_PCT];

        let core = self.finalize_core_stats(
            op,
            raw,
            pct,
            CoreStatDelta {
                perm_atk_pct: suit.permanent_atk_pct + v[PieceAxis::ATK_PCT],
                flat_atk: v[PieceAxis::FLAT_ATK],
                crit_rate: suit.crit_rate + v[PieceAxis::CRIT_RATE],
                ult_charge_eff: suit.ult_charge_eff + v[PieceAxis::ULT_CHARGE],
                arts_intensity: suit.arts_intensity + v[PieceAxis::ARTS_INTENSITY],
                broken_dmg_bonus: v[PieceAxis::BROKEN_DMG],
            },
            has_multi_stance,
        );

        // `v[BATTLE_DMG..=ULT_DMG]` already folds equip `AllSkillDamageIncrease`
        let normal_dmg = self.normal_attack_dmg_bonus + v[PieceAxis::NORMAL_DMG];
        let battle_dmg = self.battle_skill_dmg_bonus + v[PieceAxis::BATTLE_DMG];
        let combo_dmg = self.combo_skill_dmg_bonus + v[PieceAxis::COMBO_DMG];
        let ult_dmg = self.ult_skill_dmg_bonus + v[PieceAxis::ULT_DMG];
        let all_skill_dmg = self.all_skill_dmg_bonus + suit.all_skill_dmg_bonus;
        let all_dmg = self.all_dmg_bonus + suit.all_dmg_bonus;
        let spell_dmg = self.spell_dmg_bonus + suit.spell_dmg_bonus + v[PieceAxis::SPELL_DMG];
        let mut elem_dmg = self.elem_dmg;
        elem_dmg[Elem::Physical.idx()] += v[PieceAxis::PHYS_DMG];
        elem_dmg[Elem::Fire.idx()] += v[PieceAxis::FIRE_NAT_DMG];
        elem_dmg[Elem::Natural.idx()] += v[PieceAxis::FIRE_NAT_DMG];
        elem_dmg[Elem::Pulse.idx()] += v[PieceAxis::CRYST_PULSE_DMG];
        elem_dmg[Elem::Cryst.idx()] += v[PieceAxis::CRYST_PULSE_DMG];

        FastTuplePanel {
            final_attrs: core.final_attrs,
            ability_atk_scalar: core.ability_atk_scalar,
            perm_atk_pct: core.perm_atk_pct,
            flat_atk: core.flat_atk,
            panel_atk: core.panel_atk,
            crit_rate: core.crit_rate,
            crit_dmg: core.crit_dmg,
            ult_charge_eff: core.ult_charge_eff,
            arts_intensity: core.arts_intensity_f64.round() as i32,
            normal_dmg,
            battle_dmg,
            combo_dmg,
            ult_dmg,
            all_skill_dmg,
            all_dmg,
            spell_dmg,
            broken_dmg: core.broken_dmg_bonus,
            elem_dmg,
            stance_id: core.active_stance.map_or(StanceId::Default, |s| s.id),
        }
    }
}

pub fn collect_team_panel_auras(squad: &[SlotLoadoutInput]) -> Vec<(usize, TeamPanelAura)> {
    let catalog = &*CATALOG;
    let mut auras = Vec::new();
    for (slot_idx, slot) in squad.iter().enumerate() {
        if slot.is_empty_slot() {
            continue;
        }
        let Some(op) = catalog.resolve_operator(slot.operator_key()) else {
            continue;
        };
        let Some(op_idx) = OperatorId::from_id_or_alias(&op.id) else {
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

pub fn compute_squad_panels(squad: &[SlotLoadoutInput]) -> Vec<Option<CompiledSlotPanel>> {
    let auras = collect_team_panel_auras(squad);
    squad
        .iter()
        .map(|slot| {
            if slot.is_empty_slot() {
                return None;
            }
            compute_single_slot_panel(slot, &auras)
        })
        .collect()
}

pub fn compute_single_slot_panel(
    loadout: &SlotLoadoutInput,
    team_auras: &[(usize, TeamPanelAura)],
) -> Option<CompiledSlotPanel> {
    let catalog = &*CATALOG;
    let op: &CatalogOperator = catalog.resolve_operator(loadout.operator_key())?;

    // Stage 1: Operator base + potentials + weapon permanent stats + team auras + extra stats
    let mut st = SlotPreGearBase::from_slot(op, loadout, &loadout.weapon_id, team_auras)?;

    // Stage 2: 4 T4 Equipment Pieces (+0..+3 forging) + Active 3-Piece Suit via shared StatSink
    let forge_idx = loadout.equip_forge.min(3) as usize;
    let mut equip_def = 0_i32;
    for eid in &loadout.equip_ids {
        let Some(eq) = catalog.equip_by_id(eid) else {
            continue;
        };
        equip_def += eq.base_def;
        for m in &eq.compiled_mods {
            apply_equip_mod(m.kind, m.values[forge_idx], op, &mut st);
        }
    }

    let active_suit = resolve_active_suit(&loadout.equip_ids);
    let suit_passive = match active_suit {
        Some(suit) => {
            apply_suit_static_bonus(&suit.static_bonus, &mut st);
            CompiledSuitPassive::compile(&suit.id, &suit.bb)
        }
        None => CompiledSuitPassive::default(),
    };

    // Stage 3: Final attributes + self-panel passives at true final attrs + derived stats
    let core = st.finalize_core_stats(
        op,
        st.raw_attrs,
        st.pct_attrs,
        CoreStatDelta::default(),
        true,
    );
    let final_attrs = core.final_attrs;
    let passives = core.passives;

    let (weapon_skill_id, weapon_passive) = catalog
        .raw
        .weapons
        .get(&loadout.weapon_id)
        .and_then(|wpn| {
            let idx = wpn.skills.len().checked_sub(1)?;
            let sk = &wpn.skills[idx];
            if sk.ranks.is_empty() {
                return None;
            }
            let rank_in = loadout.weapon_ranks.get(idx).copied().unwrap_or(4).max(1) as usize;
            let rank_idx = (rank_in - 1).min(sk.ranks.len() - 1);
            let bb = &sk.ranks[rank_idx];
            Some((sk.id.clone(), CompiledWeaponPassive::compile(&sk.id, bb)))
        })
        .unwrap_or_default();

    let bc = &catalog.raw.battle_const;
    // Accumulate hp_pct additively (order-independent); see docs/v2-todo.md for Formula A vs B verification.
    let total_hp = st.base_op_hp * (1.0 + st.hp_pct)
        + st.hp_flat
        + (final_attrs[0] as f64) * bc.efficiency_of_str;
    let total_def = if st.def_pct != 0.0 {
        ((f64::from(equip_def) + st.extra_def + passives.defense) * (1.0 + st.def_pct))
            .max(0.0)
            .round() as i32
    } else {
        equip_def + ((st.extra_def + passives.defense).round() as i32)
    };
    let effective_combo_cd_reduction = if st.combo_cd_mult == 1.0 {
        st.combo_cd_reduction
    } else {
        1.0 - (1.0 - st.combo_cd_reduction) * st.combo_cd_mult
    };
    let max_res_frac = (bc.max_resistance / 100.0).clamp(0.0, 0.99);
    let phys_res = ((final_attrs[1] as f64) * bc.efficiency_of_agi).clamp(0.0, max_res_frac);
    let spell_res = ((final_attrs[2] as f64) * bc.efficiency_of_wisd).clamp(0.0, max_res_frac);
    let heal_taken_bonus = (final_attrs[3] as f64) * bc.recover_efficiency_of_will;
    let dmg_taken_reduction = (1.0 - st.dmg_taken_scalar).max(0.0);
    let stance_badge = core.active_stance.map(|s| s.badge);
    let stance_id = core.active_stance.map_or(StanceId::Default, |s| s.id);

    let base_ult_cost = if op.skills.ultimate.ult_cost > 0.0 {
        op.skills.ultimate.ult_cost.max(60.0)
    } else {
        100.0
    };
    let effective_ult_cost = (base_ult_cost * st.ult_cost_mult * 10.0).round() / 10.0;
    let ult_cost_milli = (effective_ult_cost * 1000.0).round() as i64;

    let report = OperatorPanelReport {
        operator_id: op.id.clone(),
        element: op.element,
        main_attr: op.main_attr,
        sub_attr: op.sub_attr,
        base_op_atk: st.base_op_atk.round() as i32,
        base_weapon_atk: st.base_weapon_atk.round() as i32,
        base_atk_total: core.base_atk_total.round() as i32,
        base_hp: st.base_op_hp.round() as i32,
        hp: total_hp.round() as i32,
        equip_def,
        def: total_def,
        base_attrs: st.base_attrs,
        str_val: final_attrs[0],
        agi_val: final_attrs[1],
        wisd_val: final_attrs[2],
        will_val: final_attrs[3],
        main_stat_val: core.main_stat_val,
        sub_stat_val: core.sub_stat_val,
        ability_atk_scalar: core.ability_atk_scalar,
        permanent_atk_pct: core.perm_atk_pct,
        flat_atk: core.flat_atk,
        panel_atk: core.panel_atk,
        crit_rate: core.crit_rate,
        crit_dmg: core.crit_dmg,
        ult_charge_eff: core.ult_charge_eff,
        effective_ult_cost,
        potential_combo_cd_delta: st.potential_combo_cd_delta,
        arts_intensity: core.arts_intensity_f64.round() as i32,
        combo_cd_reduction: effective_combo_cd_reduction,
        poise_bonus: st.poise_bonus,
        broken_dmg_bonus: core.broken_dmg_bonus,
        heal_output_bonus: st.heal_output_bonus,
        heal_taken_bonus,
        dmg_taken_reduction,
        phys_res,
        spell_res,
        normal_attack_dmg_bonus: st.normal_attack_dmg_bonus,
        battle_skill_dmg_bonus: st.battle_skill_dmg_bonus,
        combo_skill_dmg_bonus: st.combo_skill_dmg_bonus,
        ult_skill_dmg_bonus: st.ult_skill_dmg_bonus,
        all_skill_dmg_bonus: st.all_skill_dmg_bonus,
        all_dmg_bonus: st.all_dmg_bonus,
        spell_dmg_bonus: st.spell_dmg_bonus,
        elem_dmg_bonus: ElemResMap::from_array(st.elem_dmg),
        active_suit_id: active_suit.map(|s| s.id.clone()),
        stance_badge,
        stance_id,
        weapon_skill_id,
        slot0_cd_reduce_sec: 0.0,
        gear_stat_contributions: Vec::new(),
    };

    Some(CompiledSlotPanel {
        tactical_item: crate::equipment::tactical_item::CompiledTacticalItem::from_loadout(loadout),
        immunity: passives.immunity,
        damage_taken_pct: passives.damage_taken_pct,
        op_idx: st.op_idx,
        report,
        raw_attrs: st.raw_attrs,
        pct_attrs: st.pct_attrs,
        stance_attrs: core.stance_attrs,
        arts_intensity_f64: core.arts_intensity_f64,
        ult_cost_milli,
        weapon_passive,
        suit_passive,
    })
}
