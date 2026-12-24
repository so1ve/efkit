use crate::combat::api::SlotLoadoutInput;
use crate::combat::catalog::CATALOG;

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
    pub fn from_loadout(loadout: &SlotLoadoutInput) -> Option<Self> {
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
