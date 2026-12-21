use std::sync::OnceLock;

use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use crate::combat::api::{AttrKey, Elem, ElemResMap};
use crate::combat::operators::OperatorId;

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
#[serde(rename_all = "camelCase")]
pub struct BattleConst {
    pub atk_rate_of_main: f64,
    pub atk_rate_of_sub: f64,
    #[serde(rename = "efficiencyOfDEF", default = "default_def_eff")]
    pub efficiency_of_def: f64,
    #[serde(rename = "efficiencyOfSTR", default = "default_str_eff")]
    pub efficiency_of_str: f64,
    #[serde(rename = "efficiencyOfAGI", default = "default_milli_eff")]
    pub efficiency_of_agi: f64,
    #[serde(rename = "efficiencyOfWISD", default = "default_milli_eff")]
    pub efficiency_of_wisd: f64,
    #[serde(rename = "recoverEfficiencyOfWILL", default = "default_milli_eff")]
    pub recover_efficiency_of_will: f64,
    pub max_resistance: f64,
    pub equip_enhance_ratios: Vec<f64>,
}

fn default_def_eff() -> f64 {
    0.01
}

fn default_str_eff() -> f64 {
    5.0
}

fn default_milli_eff() -> f64 {
    0.001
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
        let is_phys = self.skills.attack.desc.contains("物理伤害");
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
        let normalized = if raw_json.contains('\u{00b7}') {
            std::borrow::Cow::Owned(raw_json.replace('\u{00b7}', " "))
        } else {
            std::borrow::Cow::Borrowed(raw_json)
        };
        let mut raw: RawCombatCatalog = serde_json::from_str(&normalized)
            .map_err(|e| format!("combat-catalog.json 解析失败: {e}"))?;

        for op in raw.operators.values_mut() {
            op.battle_deals_phys =
                op.element == Elem::Physical || op.skills.battle.desc.contains("物理伤害");
            op.ult_deals_phys =
                op.element == Elem::Physical || op.skills.ultimate.desc.contains("物理伤害");
        }

        let mut op_id_by_name = FxHashMap::default();
        for (key, op) in &raw.operators {
            op_id_by_name.insert(op.name.clone(), key.clone());
            op_id_by_name.insert(op.id.clone(), key.clone());
            if !op.slug.is_empty() {
                op_id_by_name.insert(op.slug.clone(), key.clone());
            }
        }

        let mut equip_idx_by_id = FxHashMap::default();
        let mut equips_by_part: [Vec<usize>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut suit_piece_counts: FxHashMap<String, usize> = FxHashMap::default();

        for (idx, eq) in raw.t4_equips.iter().enumerate() {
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
        if let Some(op_id) = OperatorId::from_id_or_alias(trimmed) {
            if let Some(op) = self.raw.operators.get(op_id.as_char_id()) {
                return Some(op);
            }
            if let Some(mapped) = self.op_id_by_name.get(op_id.zh_name()) {
                return self.raw.operators.get(mapped);
            }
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

static GLOBAL_CATALOG: OnceLock<CombatCatalogIndex> = OnceLock::new();

pub fn init_global_catalog(raw_json: &str) -> Result<(), String> {
    if GLOBAL_CATALOG.get().is_some() {
        return Ok(());
    }
    let parsed = CombatCatalogIndex::from_raw_json(raw_json)?;
    let _ = GLOBAL_CATALOG.set(parsed);
    Ok(())
}

pub fn global_catalog() -> Result<&'static CombatCatalogIndex, String> {
    if let Some(cat) = GLOBAL_CATALOG.get() {
        return Ok(cat);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let embedded = include_str!("../../../../src/data/combat-catalog.json");
        let parsed = CombatCatalogIndex::from_raw_json(embedded)?;
        let _ = GLOBAL_CATALOG.set(parsed);
        return GLOBAL_CATALOG
            .get()
            .ok_or_else(|| "战斗图鉴初始化竞争失败".to_string());
    }
    #[cfg(target_arch = "wasm32")]
    {
        Err("战斗图鉴尚未初始化，请先调用 init_combat_catalog_json".to_string())
    }
}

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

pub fn intern_label(s: &str) -> &'static str {
    use std::sync::Mutex;
    static INTERNER: OnceLock<Mutex<rustc_hash::FxHashSet<&'static str>>> = OnceLock::new();
    let pool = INTERNER.get_or_init(|| Mutex::new(rustc_hash::FxHashSet::default()));
    let cleaned = if s.contains('\u{00b7}') {
        std::borrow::Cow::Owned(s.replace('\u{00b7}', " "))
    } else {
        std::borrow::Cow::Borrowed(s)
    };
    let mut guard = pool.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&existing) = guard.get(cleaned.as_ref()) {
        return existing;
    }
    let leaked: &'static str = Box::leak(cleaned.into_owned().into_boxed_str());
    guard.insert(leaked);
    leaked
}

pub fn intern_sub_label(base: &str, suffix: &str) -> &'static str {
    intern_label(&format!("{base} {suffix}"))
}
