/// Dual-clock integer-millisecond combat timepiece.
/// - `elapsed_ms`: Real player wall-clock time including ultimate cutscenes & post-cutscene hit frames.
///                 Primary ranking metric (`elapsed_dps = total_damage / (elapsed_ms / 1000)`).
/// - `combat_ms`:  In-game combat clock (frozen during ultimate cutscene time-stops).
///                 Drives SP natural regen (8 milli-SP / combat_ms), cooldowns, and buff durations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DualClock {
    pub elapsed_ms: u64,
    pub combat_ms: u64,
}

impl DualClock {
    #[inline]
    pub fn advance_combat(&mut self, delta_combat_ms: u64) {
        self.combat_ms = self.combat_ms.saturating_add(delta_combat_ms);
        self.elapsed_ms = self.elapsed_ms.saturating_add(delta_combat_ms);
    }

    #[inline]
    pub fn apply_cinematic_stop(&mut self, stop_ms: u32) -> Option<(u64, u64)> {
        if stop_ms == 0 {
            return None;
        }
        let start = self.elapsed_ms;
        self.elapsed_ms = self.elapsed_ms.saturating_add(stop_ms as u64);
        Some((start, self.elapsed_ms))
    }
}
