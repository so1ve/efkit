use rustc_hash::FxHashMap;

use crate::api::{AttrKey, Elem, ResolvedRole};
use crate::catalog::bb_val;

#[derive(Clone, Copy, Debug, Default)]
pub struct SuitStaticBonus {
    pub raw_attrs: [f64; 4],
    pub hp_flat: f64,
    pub hp_pct: f64,
    pub combo_cd_reduction: f64,
    pub ult_charge_eff: f64,
    pub arts_intensity: f64,
    pub crit_rate: f64,
    pub poise_bonus: f64,
    pub permanent_atk_pct: f64,
    pub all_skill_dmg_bonus: f64,
    pub all_dmg_bonus: f64,
    pub spell_dmg_bonus: f64,
    pub heal_output_bonus: f64,
    pub dmg_taken_scalar: f64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SuitSpec {
    pub static_bonus: SuitStaticBonus,
    pub passive: CompiledSuitPassive,
}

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

/// Single declarative registry for every equipment suit: maps `(suit_id, bb)` into
/// both explicit static bonuses (`hp_flat` vs `hp_pct` without heuristic guessing) and
/// the compiled runtime passive.
pub fn compile_suit_spec(suit_id: &str, bb: &FxHashMap<String, f64>) -> SuitSpec {
    let mut static_bonus = SuitStaticBonus {
        dmg_taken_scalar: 1.0,
        ..SuitStaticBonus::default()
    };
    let dur_ms = ((bb_val(bb, "duration", 15.0) * 1000.0).round() as u64).max(1000);
    let passive = match suit_id {
        "suit_agi01" => {
            static_bonus.raw_attrs[AttrKey::Agi.idx()] += bb_val(bb, "agi_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_str01" => {
            static_bonus.raw_attrs[AttrKey::Str.idx()] += bb_val(bb, "str_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_will01" => {
            static_bonus.raw_attrs[AttrKey::Will.idx()] += bb_val(bb, "will_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_wisd01" => {
            static_bonus.raw_attrs[AttrKey::Wisd.idx()] += bb_val(bb, "wisd_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_stragi01" | "suit_wisdwill01" => {
            static_bonus.hp_flat += bb_val(bb, "hp_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_usp01" => {
            static_bonus.ult_charge_eff += bb_val(bb, "ultimate_gain_up", 0.0);
            CompiledSuitPassive::None
        }
        "suit_atk02" => {
            static_bonus.permanent_atk_pct += bb_val(bb, "atk_up", 0.0);
            CompiledSuitPassive::Type50Yinglung {
                combo_dmg: bb_val(bb, "dmg_up", 0.2),
            }
        }
        "suit_attri01" => {
            static_bonus.permanent_atk_pct += bb_val(bb, "atk_up", 0.0);
            CompiledSuitPassive::Bonekrusha {
                battle_dmg: bb_val(bb, "dmg_up", 0.3),
            }
        }
        "suit_burst01" => {
            static_bonus.all_skill_dmg_bonus += bb_val(bb, "skill_dmg_up", 0.0);
            CompiledSuitPassive::TideSurge {
                spell_dmg: bb_val(bb, "spell_dmg_up", 0.35),
            }
        }
        "suit_spellburst" => {
            static_bonus.spell_dmg_bonus += bb_val(bb, "spell_dmg_up", 0.0);
            CompiledSuitPassive::DeepRampart {
                arts_per_stack: bb_val(bb, "phy_spell_up", 16.0),
            }
        }
        "suit_fire_natr01" => {
            static_bonus.arts_intensity += bb_val(bb, "phy_spell_up", 0.0);
            CompiledSuitPassive::HotWork {
                fire_dmg: bb_val(bb, "fire_dmg_up", 0.5),
                nature_dmg: bb_val(bb, "nature_dmg_up", 0.5),
            }
        }
        "suit_pulse_cryst01" => {
            static_bonus.arts_intensity += bb_val(bb, "phy_spell_up", 0.0);
            CompiledSuitPassive::PulserLabs {
                pulse_dmg: bb_val(bb, "pulse_dmg_up", 0.5),
                cryst_dmg: bb_val(bb, "cryst_dmg_up", 0.5),
            }
        }
        ULT_CHARGE_SUIT_ID => {
            static_bonus.hp_flat += bb_val(bb, "hp_up", 0.0);
            CompiledSuitPassive::EternalXiranite {
                others_dmg: bb_val(bb, "dmg_up", 0.16),
                dur_ms,
            }
        }
        "suit_atb01" => {
            if let Some(&v) = bb.get("comboskill_cooldown") {
                static_bonus.combo_cd_reduction += (1.0 - v).max(0.0);
            }
            CompiledSuitPassive::Frontiers {
                team_dmg: bb_val(bb, "dmg_up", 0.16),
                dur_ms,
            }
        }
        "suit_combo_cd01" => {
            if let Some(&v) = bb.get("comboskill_cooldown") {
                static_bonus.combo_cd_reduction += (1.0 - v).max(0.0);
            }
            CompiledSuitPassive::Qingbo {
                skill_dmg: bb_val(bb, "spell_up", 0.2),
            }
        }
        "suit_poise01" => {
            static_bonus.permanent_atk_pct += bb_val(bb, "atk_up", 0.0);
            CompiledSuitPassive::Aethertech {
                phys_dmg_per_stack: bb_val(bb, "phy_dmg_up", 0.08),
                max_stack_phys_dmg: bb_val(bb, "phy_dmg_up2", 0.16),
                dur_ms,
            }
        }
        "suit_crush_fracture" => {
            static_bonus.permanent_atk_pct += bb_val(bb, "atk_up", 0.0);
            CompiledSuitPassive::GrizzledEdge {
                phys_dmg_per_stack: bb_val(bb, "phy_dmg_up_perstack", 0.06),
                enhanced_mult: bb_val(bb, "special_multi", 1.5),
            }
        }
        "suit_phy01" => {
            static_bonus.poise_bonus += bb_val(bb, "poise_up", 0.0);
            CompiledSuitPassive::Swordmancer {
                atk_scale: bb_val(bb, "atk_scale", 2.5),
                poise: bb_val(bb, "poise", 10.0),
                cd_ms: dur_ms,
            }
        }
        "suit_criti01" => {
            static_bonus.crit_rate += bb_val(bb, "crit_up", 0.0);
            CompiledSuitPassive::MiSecurity {
                atk_per_stack: bb_val(bb, "atk_up", 0.05),
                full_crit_rate: bb_val(bb, "crit_up2", 0.05),
                dur_ms,
            }
        }
        "suit_expend_spell01" => {
            static_bonus.permanent_atk_pct += bb_val(bb, "atk_up", 0.0);
            CompiledSuitPassive::Xiranflow {
                spell_dmg_per_stack: bb_val(bb, "spell_dmg_up", 0.15),
            }
        }
        "suit_heal01" => {
            static_bonus.heal_output_bonus += bb_val(bb, "heal_up", 0.0);
            CompiledSuitPassive::Lynx {
                dmg_red: (1.0 - bb_val(bb, "dmg_taken_down", 0.85)).max(0.0),
                overheal_dmg_red: (1.0 - bb_val(bb, "dmg_taken_down2", 0.70)).max(0.0),
                dur_ms,
            }
        }
        STARTER_SUIT_ID => {
            static_bonus.ult_charge_eff += bb_val(bb, "ultimate_gain_up", 0.0);
            static_bonus.all_dmg_bonus += bb_val(bb, "dmg_up", 0.0);
            let dmg_taken = bb_val(bb, "dmg_taken_down", 1.0);
            if dmg_taken > 0.0 && dmg_taken < 1.0 {
                static_bonus.dmg_taken_scalar *= dmg_taken;
            }
            CompiledSuitPassive::AicFieldwork
        }
        _ => CompiledSuitPassive::None,
    };
    SuitSpec {
        static_bonus,
        passive,
    }
}

impl CompiledSuitPassive {
    pub fn compile(suit_id: &str, bb: &FxHashMap<String, f64>) -> Self {
        compile_suit_spec(suit_id, bb).passive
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
