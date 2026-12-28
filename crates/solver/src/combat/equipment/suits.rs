use rustc_hash::FxHashMap;

use crate::combat::api::{Elem, ResolvedRole};
use crate::combat::catalog::bb_val;

pub(super) const SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG: &str = "suit_eternal_xiranite_others_dmg";
pub(super) const SUIT_BUFF_FRONTIERS_TEAM_DMG: &str = "suit_frontiers_team_dmg";
pub(super) const SUIT_BUFF_LYNX_DMG_RED: &str = "suit_lynx_dmg_red";

const STARTER_SUIT_ID: &str = "suit_generaltype";
const ULT_CHARGE_SUIT_ID: &str = "suit_usp02";

/// First-order effective bonus weights for sensitivity-guided pre-sim suit scoring.
#[derive(Clone, Copy, Debug, Default)]
pub struct SuitExpectedBonuses {
    pub elem_dmg: [f64; 5],
    pub pulse_natural_dmg: f64,
    pub spell_dmg: f64,
    pub battle_dmg: f64,
    pub combo_dmg: f64,
    pub all_skill_dmg: f64,
    pub atk_pct: f64,
    pub crit_rate: f64,
    pub arts_intensity: f64,
    pub team_dmg_factor: f64,
}

#[inline]
pub fn starter_suit_id() -> &'static str {
    STARTER_SUIT_ID
}

#[inline]
pub fn ult_charge_suit_id() -> &'static str {
    ULT_CHARGE_SUIT_ID
}

#[inline]
pub fn is_starter_suit_id(suit_id: &str) -> bool {
    suit_id == STARTER_SUIT_ID
}

#[inline]
pub fn suit_id_matches_candidate_profile(
    suit_id: &str,
    elem: Elem,
    deals_phys: bool,
    role: ResolvedRole,
) -> bool {
    match suit_id {
        STARTER_SUIT_ID => false,
        "suit_heal01" => role == ResolvedRole::PureSupport,
        ULT_CHARGE_SUIT_ID | "suit_atb01" => role != ResolvedRole::PrimaryCore,
        "suit_phy01" | "suit_poise01" | "suit_crush_fracture" => deals_phys,
        "suit_fire_natr01" => {
            matches!(elem, Elem::Fire | Elem::Natural) || role == ResolvedRole::PureSupport
        }
        "suit_pulse_cryst01" => {
            matches!(elem, Elem::Pulse | Elem::Cryst) || role == ResolvedRole::PureSupport
        }
        _ => true,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum CompiledSuitPassive {
    #[default]
    None,
    Type50Yinglung {
        combo_dmg: f64,
    },
    Bonekrusha {
        battle_dmg: f64,
    },
    TideSurge {
        spell_dmg: f64,
    },
    DeepRampart {
        arts_per_stack: f64,
    },
    HotWork {
        fire_dmg: f64,
        nature_dmg: f64,
    },
    PulserLabs {
        pulse_dmg: f64,
        cryst_dmg: f64,
    },
    EternalXiranite {
        others_dmg: f64,
        dur_ms: u64,
    },
    Frontiers {
        team_dmg: f64,
        dur_ms: u64,
    },
    Qingbo {
        skill_dmg: f64,
    },
    Aethertech {
        phys_dmg_per_stack: f64,
        max_stack_phys_dmg: f64,
        dur_ms: u64,
    },
    GrizzledEdge {
        phys_dmg_per_stack: f64,
        enhanced_mult: f64,
    },
    Swordmancer {
        atk_scale: f64,
        poise: f64,
        cd_ms: u64,
    },
    MiSecurity {
        atk_per_stack: f64,
        full_crit_rate: f64,
        dur_ms: u64,
    },
    Xiranflow {
        spell_dmg_per_stack: f64,
    },
    Lynx {
        dmg_red: f64,
        overheal_dmg_red: f64,
        dur_ms: u64,
    },
    AicFieldwork,
}

impl CompiledSuitPassive {
    pub fn compile(suit_id: &str, bb: &FxHashMap<String, f64>) -> Self {
        let dur_ms = ((bb_val(bb, "duration", 15.0) * 1000.0).round() as u64).max(1000);
        match suit_id {
            "suit_atk02" => Self::Type50Yinglung {
                combo_dmg: bb_val(bb, "dmg_up", 0.2),
            },
            "suit_attri01" => Self::Bonekrusha {
                battle_dmg: bb_val(bb, "dmg_up", 0.3),
            },
            "suit_burst01" => Self::TideSurge {
                spell_dmg: bb_val(bb, "spell_dmg_up", 0.35),
            },
            "suit_spellburst" => Self::DeepRampart {
                arts_per_stack: bb_val(bb, "phy_spell_up", 16.0),
            },
            "suit_fire_natr01" => Self::HotWork {
                fire_dmg: bb_val(bb, "fire_dmg_up", 0.5),
                nature_dmg: bb_val(bb, "nature_dmg_up", 0.5),
            },
            "suit_pulse_cryst01" => Self::PulserLabs {
                pulse_dmg: bb_val(bb, "pulse_dmg_up", 0.5),
                cryst_dmg: bb_val(bb, "cryst_dmg_up", 0.5),
            },
            ULT_CHARGE_SUIT_ID => Self::EternalXiranite {
                others_dmg: bb_val(bb, "dmg_up", 0.16),
                dur_ms,
            },
            "suit_atb01" => Self::Frontiers {
                team_dmg: bb_val(bb, "dmg_up", 0.16),
                dur_ms,
            },
            "suit_combo_cd01" => Self::Qingbo {
                skill_dmg: bb_val(bb, "spell_up", 0.2),
            },
            "suit_poise01" => Self::Aethertech {
                phys_dmg_per_stack: bb_val(bb, "phy_dmg_up", 0.08),
                max_stack_phys_dmg: bb_val(bb, "phy_dmg_up2", 0.16),
                dur_ms,
            },
            "suit_crush_fracture" => Self::GrizzledEdge {
                phys_dmg_per_stack: bb_val(bb, "phy_dmg_up_perstack", 0.06),
                enhanced_mult: bb_val(bb, "special_multi", 1.5),
            },
            "suit_phy01" => Self::Swordmancer {
                atk_scale: bb_val(bb, "atk_scale", 2.5),
                poise: bb_val(bb, "poise", 10.0),
                cd_ms: dur_ms,
            },
            "suit_criti01" => Self::MiSecurity {
                atk_per_stack: bb_val(bb, "atk_up", 0.05),
                full_crit_rate: bb_val(bb, "crit_up2", 0.05),
                dur_ms,
            },
            "suit_expend_spell01" => Self::Xiranflow {
                spell_dmg_per_stack: bb_val(bb, "spell_dmg_up", 0.15),
            },
            "suit_heal01" => Self::Lynx {
                dmg_red: (1.0 - bb_val(bb, "dmg_taken_down", 0.85)).max(0.0),
                overheal_dmg_red: (1.0 - bb_val(bb, "dmg_taken_down2", 0.70)).max(0.0),
                dur_ms,
            },
            STARTER_SUIT_ID => Self::AicFieldwork,
            _ => Self::None,
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        !matches!(self, Self::None)
    }

    #[inline]
    pub fn is_starter_suit(&self) -> bool {
        matches!(self, Self::AicFieldwork)
    }

    #[inline]
    pub fn is_team_aura_suit(&self) -> bool {
        matches!(
            self,
            Self::EternalXiranite { .. } | Self::Frontiers { .. } | Self::Lynx { .. }
        )
    }

    #[inline]
    pub fn is_dmg_support_suit(&self) -> bool {
        matches!(self, Self::EternalXiranite { .. } | Self::Frontiers { .. })
    }

    #[inline]
    pub fn team_aura_buff_key(&self) -> Option<&'static str> {
        match self {
            Self::EternalXiranite { .. } => Some(SUIT_BUFF_ETERNAL_XIRANITE_OTHERS_DMG),
            Self::Frontiers { .. } => Some(SUIT_BUFF_FRONTIERS_TEAM_DMG),
            Self::Lynx { .. } => Some(SUIT_BUFF_LYNX_DMG_RED),
            _ => None,
        }
    }

    #[inline]
    pub fn same_suit_as(&self, other: &Self) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }

    #[inline]
    pub fn expected_bonuses(&self) -> SuitExpectedBonuses {
        let mut out = SuitExpectedBonuses::default();
        match *self {
            Self::HotWork {
                fire_dmg,
                nature_dmg,
            } => {
                out.elem_dmg[Elem::Fire.idx()] = fire_dmg * 0.70;
                out.elem_dmg[Elem::Natural.idx()] = nature_dmg * 0.70;
            }
            Self::PulserLabs {
                pulse_dmg,
                cryst_dmg,
            } => {
                out.elem_dmg[Elem::Pulse.idx()] = pulse_dmg * 0.70;
                out.elem_dmg[Elem::Cryst.idx()] = cryst_dmg * 0.70;
            }
            Self::TideSurge { spell_dmg } => out.spell_dmg = spell_dmg * 0.65,
            Self::Bonekrusha { battle_dmg } => out.battle_dmg = battle_dmg * 0.65,
            Self::Type50Yinglung { combo_dmg } => out.combo_dmg = combo_dmg * 1.35,
            Self::Qingbo { skill_dmg } => out.all_skill_dmg = skill_dmg * 1.10,
            Self::MiSecurity {
                atk_per_stack,
                full_crit_rate,
                ..
            } => {
                out.atk_pct = atk_per_stack * 3.8;
                out.crit_rate = full_crit_rate * 0.65;
            }
            Self::GrizzledEdge {
                phys_dmg_per_stack, ..
            } => {
                out.elem_dmg[Elem::Physical.idx()] = phys_dmg_per_stack * 2.6;
            }
            Self::Aethertech {
                phys_dmg_per_stack, ..
            } => {
                out.elem_dmg[Elem::Physical.idx()] = phys_dmg_per_stack * 2.4;
            }
            Self::Xiranflow {
                spell_dmg_per_stack,
            } => out.pulse_natural_dmg = spell_dmg_per_stack * 1.8,
            Self::DeepRampart { arts_per_stack } => out.arts_intensity = arts_per_stack * 2.2,
            Self::EternalXiranite { others_dmg, .. } => {
                out.team_dmg_factor = others_dmg * 0.55;
            }
            Self::Frontiers { team_dmg, .. } => {
                out.team_dmg_factor = team_dmg * 0.55;
            }
            _ => {}
        }
        out
    }
}
