mod gear_contrib;
mod stats;

pub use self::gear_contrib::populate_panel_gear_contributions;
pub(crate) use self::stats::SlotPreGearBase;
pub use self::stats::{collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels};

use crate::combat::api::OperatorPanelReport;
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::DiscoveredOpIdx;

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
