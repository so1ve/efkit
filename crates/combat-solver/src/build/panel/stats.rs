use crate::analysis::monotonicity::{EQUIP_AXIS_COUNT, StatAxis};
use crate::api::{AttrKey, Elem, ElemResMap, OperatorPanelReport, SlotLoadoutInput, StanceId};
use crate::catalog::{
    CATALOG, CatalogOperator, CatalogSuit, CatalogWeapon, EquipStatKind, SuitStaticBonus,
};
use crate::engine::world::SlotStaticStats;
use crate::kits::{CompiledTacticalItem, OperatorId, build_operator_ir, compile_weapon_ir};
use crate::rules::*;

pub type CompiledSlotPanel = SlotStaticStats;

#[derive(Clone, Copy, Debug)]
pub struct TeamPanelAuraEntry {
    pub source_slot: usize,
    pub professions_mask: u16,
    pub stat: ModifierStat,
    pub value: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StaticPanelPassives {
    pub immunity: [f64; 2],
    pub damage_taken_pct: [f64; 5],
    pub defense: f64,
    pub permanent_atk_pct: f64,
    pub broken_dmg_bonus: f64,
    pub crit_rate: f64,
    pub arts_intensity: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct MatchedBuildRegion {
    pub stance_id: StanceId,
    pub badge_key: Option<&'static str>,
}

/// Pure static evaluator for panel-time expressions (`ModifierPhase::Panel`, `TeamPanelAura`,
/// and `BuildRegionSpec` predicates) without constructing a `WorldState`.
pub fn eval_static_expr(
    exprs: &ExprArena,
    preds: &PredArena,
    panel_attrs: [i32; 4],
    id: ExprId,
) -> f64 {
    match *exprs.get(id) {
        ScalarExpr::Const(v) => v,
        ScalarExpr::World(WorldValue::PanelAttr(ak) | WorldValue::RuntimeAttr(ak)) => {
            f64::from(panel_attrs[ak.idx()])
        }
        ScalarExpr::Add(a, b) => {
            eval_static_expr(exprs, preds, panel_attrs, a)
                + eval_static_expr(exprs, preds, panel_attrs, b)
        }
        ScalarExpr::Sub(a, b) => {
            eval_static_expr(exprs, preds, panel_attrs, a)
                - eval_static_expr(exprs, preds, panel_attrs, b)
        }
        ScalarExpr::Mul(a, b) => {
            eval_static_expr(exprs, preds, panel_attrs, a)
                * eval_static_expr(exprs, preds, panel_attrs, b)
        }
        ScalarExpr::Div(a, b) => {
            let d = eval_static_expr(exprs, preds, panel_attrs, b);
            if d == 0.0 {
                0.0
            } else {
                eval_static_expr(exprs, preds, panel_attrs, a) / d
            }
        }
        ScalarExpr::Min(a, b) => eval_static_expr(exprs, preds, panel_attrs, a)
            .min(eval_static_expr(exprs, preds, panel_attrs, b)),
        ScalarExpr::Max(a, b) => eval_static_expr(exprs, preds, panel_attrs, a)
            .max(eval_static_expr(exprs, preds, panel_attrs, b)),
        ScalarExpr::Floor(a) => eval_static_expr(exprs, preds, panel_attrs, a).floor(),
        ScalarExpr::Round(a) => eval_static_expr(exprs, preds, panel_attrs, a).round(),
        ScalarExpr::Abs(a) => eval_static_expr(exprs, preds, panel_attrs, a).abs(),
        ScalarExpr::PowInt(a, n) => eval_static_expr(exprs, preds, panel_attrs, a).powi(n),
        ScalarExpr::Clamp { value, min, max } => eval_static_expr(exprs, preds, panel_attrs, value)
            .clamp(
                eval_static_expr(exprs, preds, panel_attrs, min),
                eval_static_expr(exprs, preds, panel_attrs, max),
            ),
        ScalarExpr::Select { cond, yes, no } => {
            if eval_static_pred(exprs, preds, panel_attrs, cond) {
                eval_static_expr(exprs, preds, panel_attrs, yes)
            } else {
                eval_static_expr(exprs, preds, panel_attrs, no)
            }
        }
        ScalarExpr::LookupTable {
            index,
            table_start,
            table_len,
        } => {
            if table_len == 0 {
                return 0.0;
            }
            let idx = (eval_static_expr(exprs, preds, panel_attrs, index).max(0.0) as usize)
                .min(usize::from(table_len - 1));
            exprs.tables[usize::from(table_start) + idx]
        }
        _ => 0.0,
    }
}

pub fn eval_static_pred(
    exprs: &ExprArena,
    preds: &PredArena,
    panel_attrs: [i32; 4],
    id: PredId,
) -> bool {
    match preds.get(id) {
        Predicate::True => true,
        Predicate::False => false,
        Predicate::All { start, len } => preds
            .list(start, len)
            .iter()
            .all(|&p| eval_static_pred(exprs, preds, panel_attrs, p)),
        Predicate::Any { start, len } => preds
            .list(start, len)
            .iter()
            .any(|&p| eval_static_pred(exprs, preds, panel_attrs, p)),
        Predicate::Not(inner) => !eval_static_pred(exprs, preds, panel_attrs, inner),
        Predicate::Compare { lhs, op, rhs } => {
            let l = eval_static_expr(exprs, preds, panel_attrs, lhs);
            let r = eval_static_expr(exprs, preds, panel_attrs, rhs);
            match op {
                CmpOp::Eq => (l - r).abs() <= 1e-9,
                CmpOp::Ne => (l - r).abs() > 1e-9,
                CmpOp::Lt => l < r,
                CmpOp::Le => l <= r,
                CmpOp::Gt => l > r,
                CmpOp::Ge => l >= r,
            }
        }
        _ => false,
    }
}

pub fn eval_operator_panel_passives(op_ir: &KitIr, final_attrs: [i32; 4]) -> StaticPanelPassives {
    let mut out = StaticPanelPassives::default();
    for m in &op_ir.modifiers {
        if m.phase != ModifierPhase::Panel {
            continue;
        }
        if !eval_static_pred(&op_ir.exprs, &op_ir.preds, final_attrs, m.predicate) {
            continue;
        }
        let v = eval_static_expr(&op_ir.exprs, &op_ir.preds, final_attrs, m.value);
        match (m.stat, m.op) {
            (ModifierStat::ImmunitySlot(idx), ModifierOp::Set) => {
                if usize::from(idx) < 2 {
                    out.immunity[usize::from(idx)] = v;
                }
            }
            (ModifierStat::ImmunitySlot(idx), ModifierOp::Add) => {
                if usize::from(idx) < 2 {
                    out.immunity[usize::from(idx)] += v;
                }
            }
            (ModifierStat::DmgTakenElem(elem), ModifierOp::Set) => {
                out.damage_taken_pct[elem.idx()] = v;
            }
            (ModifierStat::DmgTakenElem(elem), ModifierOp::Add) => {
                out.damage_taken_pct[elem.idx()] += v;
            }
            (ModifierStat::Defense, ModifierOp::Add) => out.defense += v,
            (ModifierStat::AtkPct, ModifierOp::Add) => out.permanent_atk_pct += v,
            (ModifierStat::BrokenDmgBonus, ModifierOp::Add) => out.broken_dmg_bonus += v,
            (ModifierStat::CritRate, ModifierOp::Add) => out.crit_rate += v,
            (ModifierStat::ArtsIntensity, ModifierOp::Add) => out.arts_intensity += v,
            _ => {}
        }
    }
    out
}

pub fn match_build_region(op_ir: &KitIr, stance_attrs: [i32; 4]) -> Option<MatchedBuildRegion> {
    for region in &op_ir.build_regions {
        if eval_static_pred(&op_ir.exprs, &op_ir.preds, stance_attrs, region.predicate) {
            return Some(MatchedBuildRegion {
                stance_id: region.stance_id,
                badge_key: region.badge_key,
            });
        }
    }
    None
}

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

pub(super) fn apply_kit_panel_modifiers(
    kit: &KitIr,
    op: &CatalogOperator,
    sink: &mut impl StatSink,
) {
    for m in &kit.modifiers {
        if m.phase != ModifierPhase::Panel {
            continue;
        }
        let ScalarExpr::Const(v) = *kit.exprs.get(m.value) else {
            continue;
        };
        match (m.stat, m.op) {
            (ModifierStat::RawAttr(ak), ModifierOp::Add) => sink.add_raw_attr(ak, v),
            (ModifierStat::PctAttr(ak), ModifierOp::Add) => sink.add_pct_attr(ak, v),
            (ModifierStat::MainFlat, ModifierOp::Add) => sink.add_raw_attr(op.main_attr, v),
            (ModifierStat::MainPct, ModifierOp::Add) => sink.add_pct_attr(op.main_attr, v),
            (ModifierStat::SubFlat, ModifierOp::Add) => sink.add_raw_attr(op.sub_attr, v),
            (ModifierStat::SubPct, ModifierOp::Add) => sink.add_pct_attr(op.sub_attr, v),
            (ModifierStat::AtkPct, ModifierOp::Add) => sink.add_perm_atk_pct(v),
            (ModifierStat::FlatAtk, ModifierOp::Add) => sink.add_flat_atk(v),
            (ModifierStat::HpFlat, ModifierOp::Add) => sink.add_hp_flat(v),
            (ModifierStat::HpPct, ModifierOp::Add) => sink.add_hp_pct(v),
            (ModifierStat::CritRate, ModifierOp::Add) => sink.add_crit_rate(v),
            (ModifierStat::UltChargeEff, ModifierOp::Add) => sink.add_ult_charge_eff(v),
            (ModifierStat::ArtsIntensity, ModifierOp::Add) => sink.add_arts_intensity(v),
            (ModifierStat::ComboCdReduction, ModifierOp::Add) => sink.add_combo_cd_reduction(v),
            (ModifierStat::PoiseBonus, ModifierOp::Add) => sink.add_poise_bonus(v),
            (ModifierStat::HealOutput, ModifierOp::Add) => sink.add_heal_output(v),
            (ModifierStat::DmgTakenScalar, ModifierOp::Mul) if v > 0.0 && v < 1.0 => {
                sink.mul_dmg_taken_scalar(v);
            }
            (ModifierStat::NormalAtkDmg, ModifierOp::Add) => sink.add_normal_atk_dmg(v),
            (ModifierStat::BattleSkillDmg, ModifierOp::Add) => sink.add_battle_skill_dmg(v),
            (ModifierStat::ComboSkillDmg, ModifierOp::Add) => sink.add_combo_skill_dmg(v),
            (ModifierStat::UltSkillDmg, ModifierOp::Add) => sink.add_ult_skill_dmg(v),
            (ModifierStat::AllSkillDmg, ModifierOp::Add) => sink.add_all_skill_dmg(v),
            (ModifierStat::AllDmg, ModifierOp::Add) => sink.add_all_dmg(v),
            (ModifierStat::SpellDmg, ModifierOp::Add) => sink.add_spell_dmg(v),
            (ModifierStat::ElemDmg(elem), ModifierOp::Add) => sink.add_elem_dmg(elem, v),
            (ModifierStat::BrokenDmgBonus, ModifierOp::Add) => sink.add_broken_dmg(v),
            _ => {}
        }
    }
}

pub(super) fn apply_weapon_permanent_stats(
    op: &CatalogOperator,
    wpn: &CatalogWeapon,
    weapon_ranks: &[u8; 3],
    sink: &mut impl StatSink,
) {
    let wpn_ir = compile_weapon_ir(wpn, weapon_ranks);
    apply_kit_panel_modifiers(&wpn_ir, op, sink);
}

pub fn resolve_active_suit(equip_ids: &[String; 4]) -> Option<&'static CatalogSuit> {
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

#[derive(Clone, Debug)]
pub struct SlotPreGearBase {
    pub op_idx: OperatorId,
    pub op_ir: KitIr,
    pub main_attr: AttrKey,
    pub sub_attr: AttrKey,
    pub atk_rate_of_main: f64,
    pub atk_rate_of_sub: f64,
    pub base_op_atk: f64,
    pub base_weapon_atk: f64,
    pub base_op_hp: f64,
    pub hp_flat: f64,
    pub hp_pct: f64,
    pub base_attrs: [i32; 4],
    pub raw_attrs: [f64; 4],
    pub pct_attrs: [f64; 4],
    potion_all_attrs: f64,
    pub ult_cost_mult: f64,
    pub potential_combo_cd_delta: f64,
    pub permanent_atk_pct: f64,
    pub flat_atk: f64,
    pub extra_def: f64,
    pub heal_output_bonus: f64,
    pub dmg_taken_scalar: f64,
    pub crit_rate: f64,
    pub crit_dmg: f64,
    pub ult_charge_eff: f64,
    pub arts_intensity: f64,
    pub combo_cd_reduction: f64,
    combo_cd_mult: f64,
    def_pct: f64,
    pub poise_bonus: f64,
    pub broken_dmg_bonus: f64,
    pub normal_attack_dmg_bonus: f64,
    pub battle_skill_dmg_bonus: f64,
    pub combo_skill_dmg_bonus: f64,
    pub ult_skill_dmg_bonus: f64,
    pub all_skill_dmg_bonus: f64,
    pub all_dmg_bonus: f64,
    pub spell_dmg_bonus: f64,
    pub elem_dmg: [f64; 5],
}

#[derive(Clone, Copy, Debug)]
pub struct FastTuplePanel {
    pub final_attrs: [i32; 4],
    pub ability_atk_scalar: f64,
    pub perm_atk_pct: f64,
    pub flat_atk: f64,
    pub panel_atk: f64,
    pub crit_rate: f64,
    pub crit_dmg: f64,
    pub ult_charge_eff: f64,
    pub arts_intensity: i32,
    pub normal_dmg: f64,
    pub battle_dmg: f64,
    pub combo_dmg: f64,
    pub ult_dmg: f64,
    pub all_skill_dmg: f64,
    pub all_dmg: f64,
    pub spell_dmg: f64,
    pub broken_dmg: f64,
    pub elem_dmg: [f64; 5],
    pub stance_id: StanceId,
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
    pub fn from_slot(
        op: &'static CatalogOperator,
        loadout: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[TeamPanelAuraEntry],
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
        let op_ir = build_operator_ir(
            op_idx,
            &DefinitionContext {
                op,
                elite: loadout.elite,
                potential: pot_lv,
                skill_levels: loadout.skill_levels,
                wisd: base_attrs[2],
                will: base_attrs[3],
            },
        );
        let bc = &catalog.raw.battle_const;
        let mut elem_dmg = [0.0_f64; 5];
        elem_dmg[op.element.idx()] += loadout.extra_elem_dmg / 100.0;

        let mut base = Self {
            op_idx,
            op_ir,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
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

        // Apply ALL matching team panel auras across distinct providers (proper multi-aura stacking).
        let prof_bit = 1u16 << op.profession;
        for aura in team_auras {
            if (aura.professions_mask & prof_bit) != 0 {
                match aura.stat {
                    ModifierStat::UltChargeEff => base.ult_charge_eff += aura.value,
                    ModifierStat::AtkPct => base.permanent_atk_pct += aura.value,
                    ModifierStat::CritRate => base.crit_rate += aura.value,
                    ModifierStat::ArtsIntensity => base.arts_intensity += aura.value,
                    ModifierStat::AllDmg => base.all_dmg_bonus += aura.value,
                    ModifierStat::SpellDmg => base.spell_dmg_bonus += aura.value,
                    ModifierStat::ElemDmg(e) => base.elem_dmg[e.idx()] += aura.value,
                    _ => {}
                }
            }
        }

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
    passives: StaticPanelPassives,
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
    active_region: Option<MatchedBuildRegion>,
}

impl SlotPreGearBase {
    #[inline]
    fn finalize_core_stats(
        &self,
        raw: [f64; 4],
        pct: [f64; 4],
        delta: CoreStatDelta,
        check_region: bool,
    ) -> FinalizedCoreStats {
        let final_attrs = [
            (raw[0] * (1.0 + pct[0])).floor() as i32,
            (raw[1] * (1.0 + pct[1])).floor() as i32,
            (raw[2] * (1.0 + pct[2])).floor() as i32,
            (raw[3] * (1.0 + pct[3])).floor() as i32,
        ];
        let passives = eval_operator_panel_passives(&self.op_ir, final_attrs);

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
        let stance_full_attrs = [final_attrs[0], final_attrs[1], stance_wisd, stance_will];
        let active_region = if check_region && !self.op_ir.build_regions.is_empty() {
            match_build_region(&self.op_ir, stance_full_attrs)
        } else {
            None
        };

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
            active_region,
        }
    }

    #[inline]
    pub fn eval_fast_equip_vec(
        &self,
        has_multi_region: bool,
        suit: &SuitStaticBonus,
        v: &[f64; EQUIP_AXIS_COUNT],
    ) -> FastTuplePanel {
        let raw = [
            (self.raw_attrs[0] + suit.raw_attrs[0] + v[StatAxis::STR]).max(0.0),
            (self.raw_attrs[1] + suit.raw_attrs[1] + v[StatAxis::AGI]).max(0.0),
            (self.raw_attrs[2] + suit.raw_attrs[2] + v[StatAxis::WISD]).max(0.0),
            (self.raw_attrs[3] + suit.raw_attrs[3] + v[StatAxis::WILL]).max(0.0),
        ];
        let mut pct = self.pct_attrs;
        pct[self.main_attr.idx()] += v[StatAxis::MAIN_PCT];
        pct[self.sub_attr.idx()] += v[StatAxis::SUB_PCT];

        let core = self.finalize_core_stats(
            raw,
            pct,
            CoreStatDelta {
                perm_atk_pct: suit.permanent_atk_pct + v[StatAxis::ATK_PCT],
                flat_atk: v[StatAxis::FLAT_ATK],
                crit_rate: suit.crit_rate + v[StatAxis::CRIT_RATE],
                ult_charge_eff: suit.ult_charge_eff + v[StatAxis::ULT_CHARGE],
                arts_intensity: suit.arts_intensity + v[StatAxis::ARTS_INTENSITY],
                broken_dmg_bonus: v[StatAxis::BROKEN_DMG],
            },
            has_multi_region,
        );

        let normal_dmg = self.normal_attack_dmg_bonus + v[StatAxis::NORMAL_DMG];
        let battle_dmg = self.battle_skill_dmg_bonus + v[StatAxis::BATTLE_DMG];
        let combo_dmg = self.combo_skill_dmg_bonus + v[StatAxis::COMBO_DMG];
        let ult_dmg = self.ult_skill_dmg_bonus + v[StatAxis::ULT_DMG];
        let all_skill_dmg = self.all_skill_dmg_bonus + suit.all_skill_dmg_bonus;
        let all_dmg = self.all_dmg_bonus + suit.all_dmg_bonus;
        let spell_dmg = self.spell_dmg_bonus + suit.spell_dmg_bonus + v[StatAxis::SPELL_DMG];
        let mut elem_dmg = self.elem_dmg;
        elem_dmg[Elem::Physical.idx()] += v[StatAxis::PHYS_DMG];
        elem_dmg[Elem::Fire.idx()] += v[StatAxis::FIRE_NAT_DMG];
        elem_dmg[Elem::Natural.idx()] += v[StatAxis::FIRE_NAT_DMG];
        elem_dmg[Elem::Pulse.idx()] += v[StatAxis::CRYST_PULSE_DMG];
        elem_dmg[Elem::Cryst.idx()] += v[StatAxis::CRYST_PULSE_DMG];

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
            stance_id: core
                .active_region
                .map_or(StanceId::Default, |r| r.stance_id),
        }
    }
}

pub fn collect_team_panel_auras(squad: &[SlotLoadoutInput]) -> Vec<TeamPanelAuraEntry> {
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
        let ir = build_operator_ir(
            op_idx,
            &DefinitionContext {
                op,
                elite: slot.elite,
                potential: slot.potential.min(5),
                skill_levels: slot.skill_levels,
                wisd: 0,
                will: 0,
            },
        );
        for m in &ir.modifiers {
            if let ModifierPhase::TeamPanelAura { professions_mask } = m.phase {
                let v = eval_static_expr(&ir.exprs, &ir.preds, [0; 4], m.value);
                if v != 0.0 {
                    auras.push(TeamPanelAuraEntry {
                        source_slot: slot_idx,
                        professions_mask,
                        stat: m.stat,
                        value: v,
                    });
                }
            }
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
    team_auras: &[TeamPanelAuraEntry],
) -> Option<CompiledSlotPanel> {
    let catalog = &*CATALOG;
    let op: &'static CatalogOperator = catalog.resolve_operator(loadout.operator_key())?;

    let mut st = SlotPreGearBase::from_slot(op, loadout, &loadout.weapon_id, team_auras)?;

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
    if let Some(suit) = active_suit {
        apply_suit_static_bonus(&suit.static_bonus, &mut st);
    }

    let core = st.finalize_core_stats(st.raw_attrs, st.pct_attrs, CoreStatDelta::default(), true);
    let final_attrs = core.final_attrs;
    let passives = core.passives;

    let weapon_skill_id = catalog
        .raw
        .weapons
        .get(&loadout.weapon_id)
        .and_then(|wpn| wpn.skills.last())
        .map(|sk| sk.id.clone())
        .unwrap_or_default();

    let bc = &catalog.raw.battle_const;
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
    let stance_badge = core
        .active_region
        .and_then(|r| r.badge_key)
        .map(str::to_string);
    let stance_id = core
        .active_region
        .map_or(StanceId::Default, |r| r.stance_id);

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
        tactical_item: CompiledTacticalItem::from_loadout(loadout),
        immunity: passives.immunity,
        damage_taken_pct: passives.damage_taken_pct,
        op_idx: st.op_idx,
        report,
        raw_attrs: st.raw_attrs,
        pct_attrs: st.pct_attrs,
        stance_attrs: core.stance_attrs,
        arts_intensity_f64: core.arts_intensity_f64,
        ult_cost_milli,
    })
}
