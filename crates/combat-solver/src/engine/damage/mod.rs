mod breakdown;
mod hit_pipeline;
mod zones;

pub use self::hit_pipeline::{
    DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
};
pub use self::zones::{BuffOrigin, upsert_buff};

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotDamageSensitivity {
    pub d_flat_atk: f64,
    pub d_atk_pct: f64,
    pub d_ability_scalar: f64,
    pub d_elem_dmg: [f64; 5],
    pub d_spell_dmg: f64,
    pub d_normal_dmg: f64,
    pub d_battle_dmg: f64,
    pub d_combo_dmg: f64,
    pub d_ult_dmg: f64,
    pub d_broken_dmg: f64,
    pub d_crit_rate: f64,
    pub d_crit_dmg: f64,
    pub d_arts_intensity: f64,
}
