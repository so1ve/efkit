use crate::api::SlotLoadoutInput;
use crate::catalog::{CATALOG, TacticalItemEffectKind};

#[derive(Clone, Copy, Debug)]
pub struct CompiledTacticalItem {
    pub id: &'static str,
    pub effect_kind: TacticalItemEffectKind,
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
    #[inline]
    pub const fn is_energy_item(self) -> bool {
        matches!(self.effect_kind, TacticalItemEffectKind::EnergyThreshold)
    }

    pub fn from_loadout(loadout: &SlotLoadoutInput) -> Option<Self> {
        let item = CATALOG.tactical_item_by_id(loadout.tactical_item_id.as_deref()?)?;
        Some(Self {
            id: &item.id,
            effect_kind: item.effect_kind(),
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
