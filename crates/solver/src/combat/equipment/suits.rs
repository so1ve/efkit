use rustc_hash::FxHashMap;

use crate::combat::catalog::bb_val;

pub(crate) const SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG: &str = "suit_eternal_xiranite_others_dmg";
pub(crate) const SUIT_BUFF_FRONTIERS_TEAM_DMG: &str = "suit_frontiers_team_dmg";
pub(crate) const SUIT_BUFF_LYNX_DMG_RED: &str = "suit_lynx_dmg_red";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SuitProcKind {
    #[default]
    None,
    Type50Yinglung,  // suit_atk02
    Bonekrusha,      // suit_attri01
    TideSurge,       // suit_burst01
    DeepRampart,     // suit_spellburst
    HotWork,         // suit_fire_natr01
    PulserLabs,      // suit_pulse_cryst01
    EternalXiranite, // suit_usp02
    Frontiers,       // suit_atb01
    Qingbo,          // suit_combo_cd01
    Aethertech,      // suit_poise01
    GrizzledEdge,    // suit_crush_fracture
    Swordmancer,     // suit_phy01
    MiSecurity,      // suit_criti01
    Xiranflow,       // suit_expend_spell01
    Lynx,            // suit_heal01
    AicFieldwork,    // suit_generaltype
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CompiledSuitPassive {
    pub kind: SuitProcKind,
    pub val1: f64,
    pub val2: f64,
    pub dur_ms: u64,
}

impl CompiledSuitPassive {
    pub fn compile(suit_id: &str, bb: &FxHashMap<String, f64>) -> Self {
        let dur_ms = (bb_val(bb, "duration", 15.0) * 1000.0).round() as u64;
        let (kind, val1, val2) = match suit_id {
            "suit_atk02" => (
                SuitProcKind::Type50Yinglung,
                bb_val(bb, "combo_dmg_up", 0.2),
                0.0,
            ),
            "suit_attri01" => (
                SuitProcKind::Bonekrusha,
                bb_val(bb, "skill_dmg_up", 0.3),
                0.0,
            ),
            "suit_burst01" => (
                SuitProcKind::TideSurge,
                bb_val(bb, "skill_dmg_up", 0.16),
                bb_val(bb, "spell_dmg_up", 0.35),
            ),
            "suit_spellburst" => (
                SuitProcKind::DeepRampart,
                bb_val(bb, "phy_spell_up", 16.0),
                bb_val(bb, "spell_dmg_up", 0.16),
            ),
            "suit_fire_natr01" => (
                SuitProcKind::HotWork,
                bb_val(bb, "fire_dmg_up", 0.5),
                bb_val(bb, "nature_dmg_up", 0.5),
            ),
            "suit_pulse_cryst01" => (
                SuitProcKind::PulserLabs,
                bb_val(bb, "pulse_dmg_up", 0.5),
                bb_val(bb, "cryst_dmg_up", 0.5),
            ),
            "suit_usp02" => (
                SuitProcKind::EternalXiranite,
                bb_val(bb, "dmg_up", 0.16),
                0.0,
            ),
            "suit_atb01" => (SuitProcKind::Frontiers, bb_val(bb, "dmg_up", 0.16), 0.0),
            "suit_combo_cd01" => (SuitProcKind::Qingbo, bb_val(bb, "skill_dmg_up", 0.2), 0.0),
            "suit_poise01" => (
                SuitProcKind::Aethertech,
                bb_val(bb, "phy_dmg_up", 0.08),
                bb_val(bb, "phy_dmg_up2", 0.16),
            ),
            "suit_crush_fracture" => (
                SuitProcKind::GrizzledEdge,
                bb_val(bb, "phy_dmg_up_perstack", 0.06),
                bb_val(bb, "special_multi", 1.5),
            ),
            "suit_phy01" => (
                SuitProcKind::Swordmancer,
                bb_val(bb, "atk_scale", 2.5),
                bb_val(bb, "poise", 10.0),
            ),
            "suit_criti01" => (
                SuitProcKind::MiSecurity,
                bb_val(bb, "atk_up", 0.05),
                bb_val(bb, "crit_up2", 0.05),
            ),
            "suit_expend_spell01" => (
                SuitProcKind::Xiranflow,
                bb_val(bb, "spell_dmg_up", 0.15),
                0.0,
            ),
            "suit_heal01" => (
                SuitProcKind::Lynx,
                (1.0 - bb_val(bb, "dmg_taken_down", 0.85)).max(0.0),
                (1.0 - bb_val(bb, "dmg_taken_down2", 0.70)).max(0.0),
            ),
            "suit_generaltype" => (
                SuitProcKind::AicFieldwork,
                bb_val(bb, "dmg_up", 0.2),
                bb_val(bb, "ultimate_gain_up", 0.1),
            ),
            _ => (SuitProcKind::None, 0.0, 0.0),
        };
        Self {
            kind,
            val1,
            val2,
            dur_ms: dur_ms.max(1000),
        }
    }
}

/// Fixed-size deterministic integer-tick stack tracker (supports fractional expected crit weights in milli-units).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct StackTimersMs {
    pub expiries_ms: [u64; 10],
    pub weights_milli: [u16; 10],
    pub icd_until_ms: u64,
    pub extra_until_ms: u64,
}

impl StackTimersMs {
    #[inline]
    pub fn count(&self, now_ms: u64) -> u8 {
        self.expiries_ms.iter().filter(|&&exp| exp > now_ms).count() as u8
    }

    #[inline]
    pub fn weighted_stacks(&self, now_ms: u64, max_stacks: u8) -> f64 {
        let mut sum_milli: u32 = 0;
        for i in 0..self.expiries_ms.len() {
            if self.expiries_ms[i] > now_ms {
                sum_milli += self.weights_milli[i] as u32;
            }
        }
        let cap_milli = (max_stacks as u32) * 1000;
        (sum_milli.min(cap_milli) as f64) / 1000.0
    }

    pub fn add_stack(&mut self, max_stacks: usize, now_ms: u64, expires_ms: u64) {
        let cap = max_stacks.clamp(1, self.expiries_ms.len());
        let mut active = 0usize;
        for i in 0..self.expiries_ms.len() {
            if self.expiries_ms[i] > now_ms {
                self.expiries_ms[active] = self.expiries_ms[i];
                self.weights_milli[active] = 1000;
                active += 1;
            }
        }
        if active < cap {
            self.expiries_ms[active] = expires_ms;
            self.weights_milli[active] = 1000;
            active += 1;
        } else {
            for i in 1..cap {
                self.expiries_ms[i - 1] = self.expiries_ms[i];
                self.weights_milli[i - 1] = 1000;
            }
            self.expiries_ms[cap - 1] = expires_ms;
            self.weights_milli[cap - 1] = 1000;
            active = cap;
        }
        for i in active..self.expiries_ms.len() {
            self.expiries_ms[i] = 0;
            self.weights_milli[i] = 0;
        }
    }

    pub fn add_weighted_stack(
        &mut self,
        max_stacks: usize,
        now_ms: u64,
        expires_ms: u64,
        weight: f64,
    ) {
        let w_milli = (weight * 1000.0).round() as i32;
        if w_milli <= 0 {
            return;
        }
        if w_milli >= 1000 {
            self.add_stack(max_stacks, now_ms, expires_ms);
            return;
        }
        let buf_cap = self.expiries_ms.len();
        let mut active = 0usize;
        for i in 0..buf_cap {
            if self.expiries_ms[i] > now_ms {
                self.expiries_ms[active] = self.expiries_ms[i];
                self.weights_milli[active] = self.weights_milli[i];
                active += 1;
            }
        }
        if active < buf_cap {
            self.expiries_ms[active] = expires_ms;
            self.weights_milli[active] = w_milli as u16;
            active += 1;
        } else {
            for i in 1..buf_cap {
                self.expiries_ms[i - 1] = self.expiries_ms[i];
                self.weights_milli[i - 1] = self.weights_milli[i];
            }
            self.expiries_ms[buf_cap - 1] = expires_ms;
            self.weights_milli[buf_cap - 1] = w_milli as u16;
        }
        for i in active..buf_cap {
            self.expiries_ms[i] = 0;
            self.weights_milli[i] = 0;
        }
    }
}
