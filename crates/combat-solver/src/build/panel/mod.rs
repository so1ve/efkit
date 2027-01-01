mod gear_contrib;
mod stats;

pub use self::gear_contrib::populate_panel_gear_contributions;
pub use self::stats::{
    CompiledSlotPanel, FastTuplePanel, SlotPreGearBase, TeamPanelAuraEntry,
    collect_team_panel_auras, compute_single_slot_panel, compute_squad_panels, resolve_active_suit,
};

use crate::api::AttrKey;

impl CompiledSlotPanel {
    #[inline]
    pub fn support_scaling_sum(&self, attrs: &[AttrKey]) -> i32 {
        let r = &self.report;
        attrs
            .iter()
            .map(|&a| match a {
                AttrKey::Str => r.str_val,
                AttrKey::Agi => r.agi_val,
                AttrKey::Wisd => r.wisd_val,
                AttrKey::Will => r.will_val,
            })
            .sum()
    }
}
