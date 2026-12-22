use std::sync::LazyLock;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::combat::api::{AttrKey, Elem, ElemResMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SkillSlotKey {
    Attack,
    Battle,
    Combo,
    Ultimate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BbModOp {
    Add,
    Mul,
    Set,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BattleConst {
    pub atk_rate_of_main: f64,
    pub atk_rate_of_sub: f64,
    #[serde(rename = "efficiencyOfDEF")]
    pub efficiency_of_def: f64,
    #[serde(rename = "efficiencyOfSTR")]
    pub efficiency_of_str: f64,
    #[serde(rename = "efficiencyOfAGI")]
    pub efficiency_of_agi: f64,
    #[serde(rename = "efficiencyOfWISD")]
    pub efficiency_of_wisd: f64,
    #[serde(rename = "recoverEfficiencyOfWILL")]
    pub recover_efficiency_of_will: f64,
    pub max_resistance: f64,
    pub equip_enhance_ratios: Vec<f64>,
}

impl Default for BattleConst {
    fn default() -> Self {
        Self {
            atk_rate_of_main: 0.0,
            atk_rate_of_sub: 0.0,
            efficiency_of_def: 0.01,
            efficiency_of_str: 5.0,
            efficiency_of_agi: 0.001,
            efficiency_of_wisd: 0.001,
            recover_efficiency_of_will: 0.001,
            max_resistance: 0.0,
            equip_enhance_ratios: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSubSkill {
    pub id: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub cost_type: i32,
    #[serde(default)]
    pub cost_value: f64,
    #[serde(default)]
    pub cds: Vec<f64>,
    #[serde(default)]
    pub levels: Vec<FxHashMap<String, f64>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogDualForm {
    pub name: String,
    pub desc: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSkillEntry {
    pub name: String,
    pub icon: String,
    pub desc: String,
    #[serde(default)]
    pub trigger_hint: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub deals_phys: bool,
    #[serde(default)]
    pub sp_cost: f64,
    #[serde(default)]
    pub ult_cost: f64,
    #[serde(default)]
    pub cd: f64,
    #[serde(default)]
    pub sub_skills: Vec<CatalogSubSkill>,
    #[serde(default)]
    pub dual_forms: Vec<CatalogDualForm>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogTalentTier {
    pub name: String,
    #[serde(default)]
    pub level: u8,
    pub break_stage: u8,
    pub desc: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub bb: FxHashMap<String, f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogAttrMod {
    pub attr: String,
    pub value: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPotentialBbMod {
    pub slot: SkillSlotKey,
    pub key: String,
    pub op: BbModOp,
    pub value: f64,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPotentialTier {
    pub level: u8,
    pub name: String,
    pub desc: String,
    #[serde(default)]
    pub attr_mods: Vec<CatalogAttrMod>,
    #[serde(default)]
    pub ult_cost_mult: Option<f64>,
    #[serde(default)]
    pub combo_cd_delta: Option<f64>,
    #[serde(default)]
    pub bb_mods: Vec<CatalogPotentialBbMod>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogBaseCurves {
    pub atk: Vec<f64>,
    pub hp: Vec<f64>,
    pub str: Vec<f64>,
    pub agi: Vec<f64>,
    pub wisd: Vec<f64>,
    pub will: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogOperatorSkills {
    pub attack: CatalogSkillEntry,
    pub battle: CatalogSkillEntry,
    pub combo: CatalogSkillEntry,
    pub ultimate: CatalogSkillEntry,
}

impl CatalogOperatorSkills {
    pub fn get(&self, key: SkillSlotKey) -> &CatalogSkillEntry {
        match key {
            SkillSlotKey::Attack => &self.attack,
            SkillSlotKey::Battle => &self.battle,
            SkillSlotKey::Combo => &self.combo,
            SkillSlotKey::Ultimate => &self.ultimate,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogOperator {
    pub id: String,
    #[serde(default)]
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub en_name: String,
    #[serde(default)]
    pub portrait: String,
    pub rarity: u8,
    pub element: Elem,
    pub profession: u8,
    pub weapon_type: u8,
    pub main_attr: AttrKey,
    pub sub_attr: AttrKey,
    #[serde(default)]
    pub recommended_weapons: Vec<String>,
    pub default_weapon_id: String,
    pub attr_node_bonuses: [f64; 4],
    pub base_curves: CatalogBaseCurves,
    pub skills: CatalogOperatorSkills,
    #[serde(default)]
    pub talents: Vec<Vec<CatalogTalentTier>>,
    #[serde(default)]
    pub potentials: Vec<CatalogPotentialTier>,
    #[serde(skip)]
    pub battle_deals_phys: bool,
    #[serde(skip)]
    pub ult_deals_phys: bool,
}

impl CatalogOperator {
    pub fn skill_bb(
        &self,
        slot: SkillSlotKey,
        sub_idx: usize,
        level: u8,
        potential: u8,
    ) -> FxHashMap<String, f64> {
        let entry = self.skills.get(slot);
        let Some(sub) = entry.sub_skills.get(sub_idx) else {
            return FxHashMap::default();
        };
        if sub.levels.is_empty() {
            return FxHashMap::default();
        }
        let idx = (level.saturating_sub(1) as usize).min(sub.levels.len() - 1);
        let mut out = sub.levels[idx].clone();
        if potential > 0 {
            for p in &self.potentials {
                if p.level > potential {
                    continue;
                }
                for m in &p.bb_mods {
                    if m.slot != slot {
                        continue;
                    }
                    match m.op {
                        BbModOp::Add => {
                            let cur = out.get(&m.key).copied().unwrap_or(0.0);
                            out.insert(m.key.clone(), cur + m.value);
                        }
                        BbModOp::Mul => {
                            if let Some(val) = out.get_mut(&m.key) {
                                *val *= m.value;
                            }
                        }
                        BbModOp::Set => {
                            out.insert(m.key.clone(), m.value);
                        }
                    }
                }
            }
        }
        out
    }

    pub fn skill_cd(&self, slot: SkillSlotKey, level: u8) -> f64 {
        let entry = self.skills.get(slot);
        let Some(sub) = entry.sub_skills.first() else {
            return entry.cd;
        };
        if sub.cds.is_empty() {
            return entry.cd;
        }
        if sub.cds.len() == 1 {
            return sub.cds[0];
        }
        let idx = (level.saturating_sub(1) as usize).min(sub.cds.len() - 1);
        sub.cds[idx]
    }

    pub fn talent_bb(&self, group_idx: usize, break_stage: u8) -> Option<&FxHashMap<String, f64>> {
        let group = self.talents.get(group_idx)?;
        let mut chosen: Option<&CatalogTalentTier> = None;
        for tier in group {
            if tier.break_stage <= break_stage {
                match chosen {
                    Some(prev)
                        if (prev.break_stage, prev.level) > (tier.break_stage, tier.level) => {}
                    _ => chosen = Some(tier),
                }
            }
        }
        chosen.map(|t| &t.bb)
    }

    pub fn standard_attack_compile(&self, level: u8) -> (f64, f64, f64, u8, f64, bool) {
        let lv_idx = (level.saturating_sub(1) as usize).min(11);
        let mut mult = 0.0;
        let mut poise = 17.0;
        let mut atb = 19.0;
        let mut segments = 0u8;
        let mut plunge_mult = 1.8;
        for sub in &self.skills.attack.sub_skills {
            let sbb = sub.levels.get(lv_idx);
            let get = |k: &str| sbb.and_then(|m| m.get(k)).copied();
            if sub.id.contains("plunging") {
                plunge_mult = get("display_atk_scale")
                    .or_else(|| get("atk_scale"))
                    .unwrap_or(1.8);
                continue;
            }
            if sub.id.contains("power") {
                continue;
            }
            if sub.id.starts_with("attack") {
                segments = segments.saturating_add(1);
            }
            mult += get("display_atk_scale")
                .or_else(|| get("atk_scale"))
                .unwrap_or(0.0);
            if let Some(p) = get("poise").or_else(|| get("attack_poise"))
                && p > 0.0
            {
                poise = p;
            }
            if let Some(a) = get("atb")
                && a > 0.0
            {
                atb = a;
            }
        }
        if segments == 0 {
            segments = 4;
        }
        if mult <= 0.0 {
            mult = 3.2;
        }
        let is_phys = self.skills.attack.deals_phys;
        (mult, poise, atb, segments, plunge_mult, is_phys)
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogWeaponSkill {
    pub id: String,
    pub name: String,
    pub desc: String,
    #[serde(default)]
    pub raw_desc: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub ranks: Vec<FxHashMap<String, f64>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogWeapon {
    pub id: String,
    pub name: String,
    pub rarity: u8,
    pub weapon_type: u8,
    pub icon: String,
    pub base_atk: Vec<f64>,
    pub skills: Vec<CatalogWeaponSkill>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipStatKind {
    Str,
    Agi,
    Wisd,
    Will,
    MainFlat,
    MainPct,
    SubFlat,
    SubPct,
    AtkFlat,
    AtkPct,
    MaxHpFlat,
    MaxHpPct,
    CritRate,
    UltChargeEff,
    ArtsIntensity,
    NormalAtkDmg,
    BattleSkillDmg,
    ComboSkillDmg,
    UltSkillDmg,
    AllSkillDmg,
    SpellDmg,
    PhysicalDmg,
    FireAndNaturalDmg,
    CrystAndPulseDmg,
    BrokenDmg,
    HealOutput,
    DmgTakenScalar,
}

#[derive(Clone, Copy, Debug)]
pub struct CompiledEquipMod {
    pub kind: EquipStatKind,
    pub values: [f64; 4],
}

impl CompiledEquipMod {
    fn from_raw(m: &CatalogEquipMod) -> Option<Self> {
        let v0 = m.values[0];
        let kind = match m.attr.as_str() {
            "Str" => EquipStatKind::Str,
            "Agi" => EquipStatKind::Agi,
            "Wisd" => EquipStatKind::Wisd,
            "Will" => EquipStatKind::Will,
            "Main" => {
                if v0 < 2.0 {
                    EquipStatKind::MainPct
                } else {
                    EquipStatKind::MainFlat
                }
            }
            "Sub" => {
                if v0 < 2.0 {
                    EquipStatKind::SubPct
                } else {
                    EquipStatKind::SubFlat
                }
            }
            "Atk" => {
                if v0 < 2.0 {
                    EquipStatKind::AtkPct
                } else {
                    EquipStatKind::AtkFlat
                }
            }
            "MaxHp" => {
                if v0 < 5.0 {
                    EquipStatKind::MaxHpPct
                } else {
                    EquipStatKind::MaxHpFlat
                }
            }
            "CriticalRate" => EquipStatKind::CritRate,
            "UltimateSpGainScalar" => EquipStatKind::UltChargeEff,
            "PhysicalAndSpellInflictionEnhance" => EquipStatKind::ArtsIntensity,
            "NormalAttackDamageIncrease" => EquipStatKind::NormalAtkDmg,
            "NormalSkillDamageIncrease" => EquipStatKind::BattleSkillDmg,
            "ComboSkillDamageIncrease" => EquipStatKind::ComboSkillDmg,
            "UltimateSkillDamageIncrease" => EquipStatKind::UltSkillDmg,
            "AllSkillDamageIncrease" => EquipStatKind::AllSkillDmg,
            "SpellDamageIncrease" => EquipStatKind::SpellDmg,
            "PhysicalDamageIncrease" => EquipStatKind::PhysicalDmg,
            "FireAndNaturalDamageIncrease" => EquipStatKind::FireAndNaturalDmg,
            "CrystAndPulseDamageIncrease" => EquipStatKind::CrystAndPulseDmg,
            "DamageToBrokenUnitIncrease" => EquipStatKind::BrokenDmg,
            "HealOutputIncrease" => EquipStatKind::HealOutput,
            "AllDamageTakenScalar" => EquipStatKind::DmgTakenScalar,
            _ => return None,
        };
        Some(Self {
            kind,
            values: m.values,
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SuitStaticBonus {
    pub raw_attrs: [f64; 4],
    pub hp: f64,
    pub combo_cd_reduction: f64,
    pub ult_charge_eff: f64,
    pub arts_intensity: f64,
    pub crit_rate: f64,
    pub poise_bonus: f64,
    pub permanent_atk_pct: f64,
    pub all_skill_dmg_bonus: f64,
    pub all_dmg_bonus: f64,
    pub spell_dmg_bonus: f64,
    pub heal_output_bonus: f64,
    pub dmg_taken_scalar: f64,
}

impl SuitStaticBonus {
    fn from_suit(suit: &CatalogSuit) -> Self {
        let bb = &suit.bb;
        let mut out = Self {
            dmg_taken_scalar: 1.0,
            ..Self::default()
        };
        if let Some(&v) = bb.get("str_up") {
            out.raw_attrs[AttrKey::Str.idx()] += v;
        }
        if let Some(&v) = bb.get("agi_up") {
            out.raw_attrs[AttrKey::Agi.idx()] += v;
        }
        if let Some(&v) = bb.get("wisd_up") {
            out.raw_attrs[AttrKey::Wisd.idx()] += v;
        }
        if let Some(&v) = bb.get("will_up") {
            out.raw_attrs[AttrKey::Will.idx()] += v;
        }
        if let Some(&v) = bb.get("hp_up") {
            out.hp += v;
        }
        if let Some(&v) = bb.get("comboskill_cooldown") {
            out.combo_cd_reduction += (1.0 - v).max(0.0);
        }
        if let Some(&v) = bb.get("ultimate_gain_up") {
            out.ult_charge_eff += v;
        }
        if let Some(&v) = bb.get("phy_spell_up")
            && suit.id != "suit_spellburst"
        {
            out.arts_intensity += v;
        }
        if let Some(&v) = bb.get("crit_up") {
            out.crit_rate += v;
        }
        if let Some(&v) = bb.get("poise_up") {
            out.poise_bonus += v;
        }

        match suit.id.as_str() {
            "suit_atk02"
            | "suit_attri01"
            | "suit_crush_fracture"
            | "suit_expend_spell01"
            | "suit_poise01" => {
                if let Some(&v) = bb.get("atk_up") {
                    out.permanent_atk_pct += v;
                }
            }
            "suit_burst01" => {
                if let Some(&v) = bb.get("skill_dmg_up") {
                    out.all_skill_dmg_bonus += v;
                }
            }
            "suit_generaltype" => {
                if let Some(&v) = bb.get("dmg_up") {
                    out.all_dmg_bonus += v;
                }
                if let Some(&v) = bb.get("dmg_taken_down")
                    && v > 0.0
                    && v < 1.0
                {
                    out.dmg_taken_scalar *= v;
                }
            }
            "suit_heal01" => {
                if let Some(&v) = bb.get("heal_up") {
                    out.heal_output_bonus += v;
                }
            }
            "suit_spellburst" => {
                if let Some(&v) = bb.get("spell_dmg_up") {
                    out.spell_dmg_bonus += v;
                }
            }
            _ => {}
        }
        out
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSuit {
    pub id: String,
    pub name: String,
    pub equip_count: u8,
    pub skill_id: String,
    pub desc: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub bb: FxHashMap<String, f64>,
    #[serde(skip)]
    pub static_bonus: SuitStaticBonus,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEquipMod {
    pub attr: String,
    pub values: [f64; 4],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEquip {
    pub id: String,
    pub name: String,
    pub part: u8,
    pub suit_id: String,
    #[serde(default)]
    pub min_wear_lv: u8,
    #[serde(default)]
    pub base_def: i32,
    pub mods: Vec<CatalogEquipMod>,
    #[serde(skip)]
    pub compiled_mods: Vec<CompiledEquipMod>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEnemy {
    pub id: String,
    pub name: String,
    pub tier: String,
    pub def: f64,
    pub poise: f64,
    pub break_atb: f64,
    pub res: ElemResMap,
    pub hp_by_level: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawCombatCatalog {
    pub version: String,
    pub battle_const: BattleConst,
    pub operators: FxHashMap<String, CatalogOperator>,
    pub weapons: FxHashMap<String, CatalogWeapon>,
    pub suits: FxHashMap<String, CatalogSuit>,
    pub t4_equips: Vec<CatalogEquip>,
    pub enemies: Vec<CatalogEnemy>,
}

pub struct CombatCatalogIndex {
    pub raw: RawCombatCatalog,
    pub op_id_by_name: FxHashMap<String, String>,
    pub equip_idx_by_id: FxHashMap<String, usize>,
    pub equips_by_part: [Vec<usize>; 3],
    pub active_suit_ids: Vec<String>,
}

impl CombatCatalogIndex {
    pub fn from_raw_json(raw_json: &str) -> Result<Self, String> {
        let mut raw: RawCombatCatalog = serde_json::from_str(raw_json)
            .map_err(|e| format!("combat-catalog.json 解析失败: {e}"))?;

        for op in raw.operators.values_mut() {
            op.battle_deals_phys = op.element == Elem::Physical || op.skills.battle.deals_phys;
            op.ult_deals_phys = op.element == Elem::Physical || op.skills.ultimate.deals_phys;
        }

        let mut op_id_by_name = FxHashMap::default();
        for (key, op) in &raw.operators {
            op_id_by_name.insert(op.name.clone(), key.clone());
            op_id_by_name.insert(op.id.clone(), key.clone());
            op_id_by_name.insert(op.id.to_ascii_lowercase(), key.clone());
            if !op.slug.is_empty() {
                op_id_by_name.insert(op.slug.clone(), key.clone());
                op_id_by_name.insert(op.slug.to_ascii_lowercase(), key.clone());
            }
            if !op.en_name.is_empty() {
                op_id_by_name.insert(op.en_name.clone(), key.clone());
                op_id_by_name.insert(op.en_name.to_ascii_lowercase(), key.clone());
            }
        }
        if raw.operators.contains_key("chr_9000_endmin") {
            op_id_by_name.insert(
                "chr_0002_endminm".to_string(),
                "chr_9000_endmin".to_string(),
            );
            op_id_by_name.insert(
                "chr_0003_endminf".to_string(),
                "chr_9000_endmin".to_string(),
            );
        }

        let mut equip_idx_by_id = FxHashMap::default();
        let mut equips_by_part: [Vec<usize>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut suit_piece_counts: FxHashMap<String, usize> = FxHashMap::default();

        for suit in raw.suits.values_mut() {
            suit.static_bonus = SuitStaticBonus::from_suit(suit);
        }

        for (idx, eq) in raw.t4_equips.iter_mut().enumerate() {
            eq.compiled_mods = eq
                .mods
                .iter()
                .filter_map(CompiledEquipMod::from_raw)
                .collect();
            equip_idx_by_id.insert(eq.id.clone(), idx);
            if (eq.part as usize) < 3 {
                equips_by_part[eq.part as usize].push(idx);
            }
            if !eq.suit_id.is_empty() {
                *suit_piece_counts.entry(eq.suit_id.clone()).or_insert(0) += 1;
            }
        }

        let mut active_suit_ids: Vec<String> = raw
            .suits
            .values()
            .filter(|s| {
                suit_piece_counts.get(&s.id).copied().unwrap_or(0) >= s.equip_count as usize
            })
            .map(|s| s.id.clone())
            .collect();
        active_suit_ids.sort();

        Ok(Self {
            raw,
            op_id_by_name,
            equip_idx_by_id,
            equips_by_part,
            active_suit_ids,
        })
    }

    #[inline]
    pub fn resolve_operator(&self, key: &str) -> Option<&CatalogOperator> {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(op) = self.raw.operators.get(trimmed) {
            return Some(op);
        }
        if let Some(mapped) = self.op_id_by_name.get(trimmed)
            && let Some(op) = self.raw.operators.get(mapped)
        {
            return Some(op);
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(mapped) = self.op_id_by_name.get(&lower)
            && let Some(op) = self.raw.operators.get(mapped)
        {
            return Some(op);
        }
        None
    }

    #[inline]
    pub fn operator_by_name(&self, name: &str) -> Option<&CatalogOperator> {
        self.resolve_operator(name)
    }

    #[inline]
    pub fn operator_by_id(&self, id: &str) -> Option<&CatalogOperator> {
        self.resolve_operator(id)
    }

    #[inline]
    pub fn equip_by_id(&self, id: &str) -> Option<&CatalogEquip> {
        let &idx = self.equip_idx_by_id.get(id)?;
        self.raw.t4_equips.get(idx)
    }

    #[inline]
    pub fn enemy_by_id(&self, id: &str) -> Option<&CatalogEnemy> {
        self.raw.enemies.iter().find(|e| e.id == id)
    }

    pub fn enemy_hp(&self, enemy_id: &str, level: u8) -> f64 {
        let enemy = self
            .enemy_by_id(enemy_id)
            .or_else(|| self.raw.enemies.first());
        let Some(enemy) = enemy else {
            return 2_292_909.0;
        };
        if enemy.hp_by_level.is_empty() {
            return 2_292_909.0;
        }
        let idx = (level.saturating_sub(1) as usize).min(enemy.hp_by_level.len() - 1);
        enemy.hp_by_level[idx]
    }
}

pub static CATALOG: LazyLock<CombatCatalogIndex> = LazyLock::new(|| {
    CombatCatalogIndex::from_raw_json(include_str!("../../../../src/lib/data/combat-catalog.json"))
        .unwrap()
});

pub fn bb_val(bb: &FxHashMap<String, f64>, key: &str, default: f64) -> f64 {
    bb.get(key).copied().unwrap_or(default)
}

pub fn bb_first_pos(bb: &FxHashMap<String, f64>, keys: &[&str], default: f64) -> f64 {
    for &k in keys {
        if let Some(&v) = bb.get(k)
            && v > 0.0
        {
            return v;
        }
    }
    default
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkillLabel {
    pub base: &'static str,
    pub suffix: &'static str,
}

impl SkillLabel {
    #[inline]
    pub const fn plain(s: &'static str) -> Self {
        Self {
            base: s,
            suffix: "",
        }
    }

    #[inline]
    pub const fn sub(base: &'static str, suffix: &'static str) -> Self {
        Self { base, suffix }
    }

    #[inline]
    pub fn to_owned_string(self) -> String {
        if self.suffix.is_empty() {
            self.base.to_string()
        } else {
            format!("{} {}", self.base, self.suffix)
        }
    }
}

impl std::fmt::Display for SkillLabel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.suffix.is_empty() {
            f.write_str(self.base)
        } else {
            write!(f, "{} {}", self.base, self.suffix)
        }
    }
}

impl From<&'static str> for SkillLabel {
    #[inline]
    fn from(s: &'static str) -> Self {
        Self::plain(s)
    }
}
