use rustc_hash::FxHashMap;

use crate::combat::api::{Elem, ResolvedRole};
use crate::combat::catalog::bb_val;

use super::state::SlotDamageSensitivity;

pub(super) const SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG: &str = "suit_eternal_xiranite_others_dmg";
pub(super) const SUIT_BUFF_FRONTIERS_TEAM_DMG: &str = "suit_frontiers_team_dmg";
pub(super) const SUIT_BUFF_LYNX_DMG_RED: &str = "suit_lynx_dmg_red";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(super) enum SuitProcKind {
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

const STARTER_SUIT_ID: &str = "suit_generaltype";

impl SuitProcKind {
    #[inline]
    fn from_id(suit_id: &str) -> Self {
        match suit_id {
            "suit_atk02" => Self::Type50Yinglung,
            "suit_attri01" => Self::Bonekrusha,
            "suit_burst01" => Self::TideSurge,
            "suit_spellburst" => Self::DeepRampart,
            "suit_fire_natr01" => Self::HotWork,
            "suit_pulse_cryst01" => Self::PulserLabs,
            "suit_usp02" => Self::EternalXiranite,
            "suit_atb01" => Self::Frontiers,
            "suit_combo_cd01" => Self::Qingbo,
            "suit_poise01" => Self::Aethertech,
            "suit_crush_fracture" => Self::GrizzledEdge,
            "suit_phy01" => Self::Swordmancer,
            "suit_criti01" => Self::MiSecurity,
            "suit_expend_spell01" => Self::Xiranflow,
            "suit_heal01" => Self::Lynx,
            STARTER_SUIT_ID => Self::AicFieldwork,
            _ => Self::None,
        }
    }

    #[inline]
    fn matches_candidate_profile(self, elem: Elem, deals_phys: bool, role: ResolvedRole) -> bool {
        match self {
            Self::AicFieldwork => false,
            Self::Lynx => role == ResolvedRole::PureSupport,
            Self::EternalXiranite | Self::Frontiers => role != ResolvedRole::PrimaryCore,
            Self::Swordmancer | Self::Aethertech | Self::GrizzledEdge => deals_phys,
            Self::HotWork => {
                matches!(elem, Elem::Fire | Elem::Natural) || role == ResolvedRole::PureSupport
            }
            Self::PulserLabs => {
                matches!(elem, Elem::Pulse | Elem::Cryst) || role == ResolvedRole::PureSupport
            }
            _ => true,
        }
    }
}

#[inline]
pub fn starter_suit_id() -> &'static str {
    STARTER_SUIT_ID
}

#[inline]
pub fn is_starter_suit_id(suit_id: &str) -> bool {
    SuitProcKind::from_id(suit_id) == SuitProcKind::AicFieldwork
}

#[inline]
pub fn suit_id_matches_candidate_profile(
    suit_id: &str,
    elem: Elem,
    deals_phys: bool,
    role: ResolvedRole,
) -> bool {
    SuitProcKind::from_id(suit_id).matches_candidate_profile(elem, deals_phys, role)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CompiledSuitPassive {
    pub(super) kind: SuitProcKind,
    pub val1: f64,
    pub val2: f64,
    pub dur_ms: u64,
}

impl CompiledSuitPassive {
    pub fn compile(suit_id: &str, bb: &FxHashMap<String, f64>) -> Self {
        let dur_ms = (bb_val(bb, "duration", 15.0) * 1000.0).round() as u64;
        let kind = SuitProcKind::from_id(suit_id);
        let (val1, val2) = match kind {
            SuitProcKind::Type50Yinglung => (bb_val(bb, "dmg_up", 0.2), 0.0),
            SuitProcKind::Bonekrusha => (bb_val(bb, "dmg_up", 0.3), 0.0),
            SuitProcKind::TideSurge => (
                bb_val(bb, "skill_dmg_up", 0.16),
                bb_val(bb, "spell_dmg_up", 0.35),
            ),
            SuitProcKind::DeepRampart => (
                bb_val(bb, "phy_spell_up", 16.0),
                bb_val(bb, "spell_dmg_up", 0.16),
            ),
            SuitProcKind::HotWork => (
                bb_val(bb, "fire_dmg_up", 0.5),
                bb_val(bb, "nature_dmg_up", 0.5),
            ),
            SuitProcKind::PulserLabs => (
                bb_val(bb, "pulse_dmg_up", 0.5),
                bb_val(bb, "cryst_dmg_up", 0.5),
            ),
            SuitProcKind::EternalXiranite => (bb_val(bb, "dmg_up", 0.16), 0.0),
            SuitProcKind::Frontiers => (bb_val(bb, "dmg_up", 0.16), 0.0),
            SuitProcKind::Qingbo => (bb_val(bb, "spell_up", 0.2), 0.0),
            SuitProcKind::Aethertech => (
                bb_val(bb, "phy_dmg_up", 0.08),
                bb_val(bb, "phy_dmg_up2", 0.16),
            ),
            SuitProcKind::GrizzledEdge => (
                bb_val(bb, "phy_dmg_up_perstack", 0.06),
                bb_val(bb, "special_multi", 1.5),
            ),
            SuitProcKind::Swordmancer => (bb_val(bb, "atk_scale", 2.5), bb_val(bb, "poise", 10.0)),
            SuitProcKind::MiSecurity => (bb_val(bb, "atk_up", 0.05), bb_val(bb, "crit_up2", 0.05)),
            SuitProcKind::Xiranflow => (bb_val(bb, "spell_dmg_up", 0.15), 0.0),
            SuitProcKind::Lynx => (
                (1.0 - bb_val(bb, "dmg_taken_down", 0.85)).max(0.0),
                (1.0 - bb_val(bb, "dmg_taken_down2", 0.70)).max(0.0),
            ),
            SuitProcKind::AicFieldwork => (
                bb_val(bb, "dmg_up", 0.2),
                bb_val(bb, "ultimate_gain_up", 0.1),
            ),
            SuitProcKind::None => (0.0, 0.0),
        };
        Self {
            kind,
            val1,
            val2,
            dur_ms: dur_ms.max(1000),
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.kind != SuitProcKind::None
    }

    #[inline]
    pub fn is_starter_suit(&self) -> bool {
        self.kind == SuitProcKind::AicFieldwork
    }

    #[inline]
    pub fn is_team_aura_suit(&self) -> bool {
        matches!(
            self.kind,
            SuitProcKind::EternalXiranite | SuitProcKind::Frontiers | SuitProcKind::Lynx
        )
    }

    #[inline]
    pub fn is_dmg_support_suit(&self) -> bool {
        matches!(
            self.kind,
            SuitProcKind::EternalXiranite | SuitProcKind::Frontiers
        )
    }

    #[inline]
    pub fn team_aura_buff_key(&self) -> Option<&'static str> {
        match self.kind {
            SuitProcKind::EternalXiranite => Some(SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG),
            SuitProcKind::Frontiers => Some(SUIT_BUFF_FRONTIERS_TEAM_DMG),
            SuitProcKind::Lynx => Some(SUIT_BUFF_LYNX_DMG_RED),
            _ => None,
        }
    }

    #[inline]
    pub fn same_suit_as(&self, other: &Self) -> bool {
        self.kind == other.kind
    }

    #[inline]
    pub fn estimate_sensitivity_bonus(
        &self,
        sens: &SlotDamageSensitivity,
        role: ResolvedRole,
        team_total_damage: f64,
    ) -> f64 {
        match self.kind {
            SuitProcKind::HotWork => {
                sens.d_elem_dmg[Elem::Fire.idx()] * self.val1 * 0.70
                    + sens.d_elem_dmg[Elem::Natural.idx()] * self.val2 * 0.70
            }
            SuitProcKind::PulserLabs => {
                sens.d_elem_dmg[Elem::Pulse.idx()] * self.val1 * 0.70
                    + sens.d_elem_dmg[Elem::Cryst.idx()] * self.val2 * 0.70
            }
            SuitProcKind::TideSurge => sens.d_spell_dmg * self.val2 * 0.65,
            SuitProcKind::Bonekrusha => sens.d_battle_dmg * self.val1 * 0.65,
            SuitProcKind::Type50Yinglung => sens.d_combo_dmg * self.val1 * 1.35,
            SuitProcKind::Qingbo => {
                (sens.d_battle_dmg + sens.d_combo_dmg + sens.d_ult_dmg) * self.val1 * 1.10
            }
            SuitProcKind::MiSecurity => {
                sens.d_atk_pct * (self.val1 * 3.8) + sens.d_crit_rate * (self.val2 * 0.65)
            }
            SuitProcKind::GrizzledEdge => sens.d_elem_dmg[Elem::Physical.idx()] * self.val1 * 2.6,
            SuitProcKind::Aethertech => sens.d_elem_dmg[Elem::Physical.idx()] * self.val1 * 2.4,
            SuitProcKind::Xiranflow => {
                (sens.d_elem_dmg[Elem::Pulse.idx()] + sens.d_elem_dmg[Elem::Natural.idx()])
                    * self.val1
                    * 1.8
            }
            SuitProcKind::DeepRampart => sens.d_arts_intensity * (self.val1 * 2.2),
            SuitProcKind::EternalXiranite | SuitProcKind::Frontiers => {
                let other_share = if role == ResolvedRole::PrimaryCore {
                    0.25
                } else {
                    0.78
                };
                team_total_damage * other_share * (self.val1 * 0.55)
            }
            _ => 0.0,
        }
    }
}
