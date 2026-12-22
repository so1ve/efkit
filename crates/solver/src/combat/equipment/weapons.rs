use rustc_hash::FxHashMap;

use crate::combat::api::RoleBadgeKey;
use crate::combat::catalog::bb_val;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WeaponDmgTarget {
    #[default]
    AllSkill,
    BattleSkill,
    ComboSkill,
    UltSkill,
    BrokenEnemy,
}

#[derive(Clone, Copy, Debug)]
pub struct WeaponPassiveStaticPolicy {
    pub permanent_keys: &'static [&'static str],
    pub dmg_target: WeaponDmgTarget,
    pub battle_and_ult_phys_only: bool,
}

pub fn weapon_passive_static_policy_exact(skill_id: &str) -> Option<WeaponPassiveStaticPolicy> {
    let mk = |permanent_keys: &'static [&'static str]| WeaponPassiveStaticPolicy {
        permanent_keys,
        dmg_target: WeaponDmgTarget::AllSkill,
        battle_and_ult_phys_only: false,
    };
    Some(match skill_id {
        "sk_wpn_claym_0003" => mk(&[]),
        "sk_wpn_claym_0004" => mk(&["phy_damage_up"]),
        "sk_wpn_claym_0006" => mk(&["heal_up"]),
        "sk_wpn_claym_0007" => mk(&["shield_up"]),
        "sk_wpn_claym_0008" | "sk_wpn_claym_0009" => mk(&[]),
        "sk_wpn_claym_0010" => mk(&["atk_up"]),
        "sk_wpn_claym_0011" => mk(&["primary_attr_up"]),
        "sk_wpn_claym_0012" => mk(&["second_attr_up", "heal_up"]),
        "sk_wpn_claym_0013" => mk(&["dmg_up"]),
        "sk_wpn_claym_0014" => mk(&["phy_spell_up"]),
        "sk_wpn_claym_0015" => mk(&["second_attr_up"]),
        "sk_wpn_claym_0016" | "sk_wpn_claym_0017" => mk(&["phy_dmg_up"]),
        "sk_wpn_claym_0018" => mk(&["atk_up"]),
        "sk_wpn_claym_0019" => mk(&["primary_attr_up"]),

        "sk_wpn_funnel_0001" | "sk_wpn_funnel_0003" => mk(&[]),
        "sk_wpn_funnel_0002" => mk(&["atk_up"]),
        "sk_wpn_funnel_0004" => mk(&["phy_spell_up"]),
        "sk_wpn_funnel_0005" => mk(&["hp_up"]),
        "sk_wpn_funnel_0006" => mk(&["atk_up"]),
        "sk_wpn_funnel_0007" => mk(&["primary_attr_up", "phy_spell_up"]),
        "sk_wpn_funnel_0008" => mk(&["second_attr_up"]),
        "sk_wpn_funnel_0009" => mk(&["crit_up"]),
        "sk_wpn_funnel_0010" => mk(&["heal_up"]),
        "sk_wpn_funnel_0011" => mk(&["nature_dmg_up"]),
        "sk_wpn_funnel_0012" => mk(&["all_attr_up"]),
        "sk_wpn_funnel_0013" => mk(&["second_attr_up"]),
        "sk_wpn_funnel_0014" => mk(&["hp_up"]),
        "sk_wpn_funnel_0015" => mk(&["pulse_dmg_up"]),
        "sk_wpn_funnel_0016" | "sk_wpn_funnel_0017" => mk(&["atk_up"]),
        "sk_wpn_funnel_0018" => mk(&["nature_dmg_up"]),
        "sk_wpn_funnel_0019" => mk(&["spell_dmg_up"]),
        "sk_wpn_funnel_0020" => mk(&["phy_spell_up"]),

        "sk_wpn_lance_0003" | "sk_wpn_lance_0008" | "sk_wpn_lance_0012" | "sk_wpn_lance_0013" => {
            mk(&[])
        }
        "sk_wpn_lance_0004" => mk(&["crit_up"]),
        "sk_wpn_lance_0006" => WeaponPassiveStaticPolicy {
            permanent_keys: &["dmg_up"],
            dmg_target: WeaponDmgTarget::ComboSkill,
            battle_and_ult_phys_only: false,
        },
        "sk_wpn_lance_0007" => mk(&["fire_dmg_up"]),
        "sk_wpn_lance_0009" | "sk_wpn_lance_0010" => mk(&["atk_up"]),
        "sk_wpn_lance_0011" => mk(&["spell_dmg_up"]),
        "sk_wpn_lance_0014" => mk(&["primary_attr_up"]),
        "sk_wpn_lance_0015" | "sk_wpn_lance_0017" => mk(&["ultimate_gain_up"]),
        "sk_wpn_lance_0016" => mk(&["pulse_dmg_up"]),
        "sk_wpn_lance_0018" => mk(&["nature_dmg_up"]),

        "sk_wpn_pistol_0001" => mk(&["atk_up"]),
        "sk_wpn_pistol_0002" | "sk_wpn_pistol_0003" => mk(&[]),
        "sk_wpn_pistol_0004" => WeaponPassiveStaticPolicy {
            permanent_keys: &["dmg_up"],
            dmg_target: WeaponDmgTarget::BattleSkill,
            battle_and_ult_phys_only: false,
        },
        "sk_wpn_pistol_0005" | "sk_wpn_pistol_0006" => mk(&["crit_up"]),
        "sk_wpn_pistol_0007" => mk(&["atk_up"]),
        "sk_wpn_pistol_0008" | "sk_wpn_pistol_0009" => mk(&["spell_dmg_up"]),
        "sk_wpn_pistol_0010" | "sk_wpn_pistol_0011" => mk(&["cryst_dmg_up"]),
        "sk_wpn_pistol_0012" => mk(&["atk_up"]),
        "sk_wpn_pistol_0013" => mk(&["second_attr_up"]),

        "sk_wpn_sword_0003" => mk(&["atk_up"]),
        "sk_wpn_sword_0005" => mk(&["atk_up1"]),
        "sk_wpn_sword_0006" => mk(&["fire_dmg_up"]),
        "sk_wpn_sword_0007" => mk(&["atk_up", "phy_spell_up"]),
        "sk_wpn_sword_0008" | "sk_wpn_sword_0009" => mk(&[]),
        "sk_wpn_sword_0010" => mk(&["atk_up"]),
        "sk_wpn_sword_0011" => WeaponPassiveStaticPolicy {
            permanent_keys: &["phy_dmg_up", "dmg_up"],
            dmg_target: WeaponDmgTarget::BrokenEnemy,
            battle_and_ult_phys_only: true,
        },
        "sk_wpn_sword_0012" | "sk_wpn_sword_0013" => mk(&["atk_up"]),
        "sk_wpn_sword_0014" => mk(&["spell_dmg_up"]),
        "sk_wpn_sword_0015" => WeaponPassiveStaticPolicy {
            permanent_keys: &["dmg_up"],
            dmg_target: WeaponDmgTarget::UltSkill,
            battle_and_ult_phys_only: false,
        },
        "sk_wpn_sword_0016" => mk(&["phy_dmg_up"]),
        "sk_wpn_sword_0017" => mk(&["atk_up"]),
        "sk_wpn_sword_0018" | "sk_wpn_sword_0019" => mk(&["second_attr_up"]),
        "sk_wpn_sword_0020" => mk(&["atk_up"]),
        "sk_wpn_sword_0021" => mk(&["phy_spell_up"]),
        "sk_wpn_sword_0022" => mk(&["atk_up"]),
        "sk_wpn_sword_0023" => mk(&["hp_up"]),
        "sk_wpn_sword_0024" => mk(&["atk_up"]),
        "sk_wpn_sword_0025" => mk(&["phy_spell_up"]),
        "sk_wpn_sword_0026" => mk(&[]),
        _ => return None,
    })
}

pub fn weapon_passive_static_policy(skill_id: &str) -> WeaponPassiveStaticPolicy {
    weapon_passive_static_policy_exact(skill_id).unwrap_or(WeaponPassiveStaticPolicy {
        permanent_keys: &[],
        dmg_target: WeaponDmgTarget::AllSkill,
        battle_and_ult_phys_only: false,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub(super) enum WeaponProcKind {
    #[default]
    None,
    Jet,                       // sk_wpn_lance_0011
    BedazzlingNightDebut,      // sk_wpn_lance_0014
    GoldenAge,                 // sk_wpn_lance_0016
    UmbraOfFrigidEventide,     // sk_wpn_funnel_0019
    Type42SolemnPhalanx,       // sk_wpn_funnel_0016
    JunctionPoint,             // sk_wpn_funnel_0018
    Oblivion,                  // sk_wpn_funnel_0009
    JadeVessel,                // sk_wpn_claym_0018
    Khravengger,               // sk_wpn_claym_0013
    BrigandsCalling,           // sk_wpn_pistol_0011
    LoneBarge,                 // sk_wpn_funnel_0015
    ForgebornScathe,           // sk_wpn_sword_0006
    GrandVision,               // sk_wpn_sword_0021
    DeliveryGuaranteed,        // sk_wpn_funnel_0011
    DreamsOfTheStarryBeach,    // sk_wpn_funnel_0013
    StarOfTomorrow,            // sk_wpn_pistol_0013
    SweetDeal,                 // sk_wpn_lance_0017
    RaidComet,                 // sk_wpn_lance_0018
    BlessingOfLustrousCarmine, // sk_wpn_lance_0015
    NeverRest,                 // sk_wpn_sword_0016
    SufferingsEnd,             // sk_wpn_funnel_0020
    DetonationUnit,            // sk_wpn_funnel_0008
    PhantomPain,               // sk_wpn_claym_0016
    WildWanderer,              // sk_wpn_funnel_0004
    Farsight,                  // sk_wpn_sword_0026
    ThermiteCutter,            // sk_wpn_sword_0012
    Finchaser30,               // sk_wpn_sword_0020
    SunderingSteel,            // sk_wpn_sword_0005
    LupineScarlet,             // sk_wpn_sword_0022
    ArtzyTyrannical,           // sk_wpn_pistol_0010
    ChivalricVirtues,          // sk_wpn_funnel_0010
    AmaranthineTassel,         // sk_wpn_claym_0017
    Valiant,                   // sk_wpn_lance_0010
    MountainBearer,            // sk_wpn_lance_0012
    WhiteNightNova,            // sk_wpn_sword_0014
    LunarCalling,              // sk_wpn_sword_0025
    EminentRepute,             // sk_wpn_sword_0013
    ObjArtsIdentifier,         // sk_wpn_funnel_0014
    Clannibal,                 // sk_wpn_pistol_0009
}

#[derive(Clone, Copy, Debug)]
pub struct CompiledWeaponPassive {
    pub(super) kind: WeaponProcKind,
    pub vals: [f64; 6],
}

impl Default for CompiledWeaponPassive {
    fn default() -> Self {
        Self {
            kind: WeaponProcKind::None,
            vals: [0.0; 6],
        }
    }
}

impl CompiledWeaponPassive {
    pub fn compile(skill_id: &str, b: &FxHashMap<String, f64>) -> Self {
        let mut vals = [0.0; 6];
        let kind = match skill_id {
            "sk_wpn_lance_0011" => {
                vals[0] = bb_val(b, "spell_dmg_up2", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up3", 0.0);
                WeaponProcKind::Jet
            }
            "sk_wpn_lance_0014" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "max_stack", 4.0);
                WeaponProcKind::BedazzlingNightDebut
            }
            "sk_wpn_lance_0016" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "duration2", 20.0);
                WeaponProcKind::GoldenAge
            }
            "sk_wpn_funnel_0019" => {
                vals[0] = bb_val(b, "phy_spell_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.08);
                WeaponProcKind::UmbraOfFrigidEventide
            }
            "sk_wpn_funnel_0016" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "atk_up2", 0.0);
                vals[2] = bb_val(b, "spell_dmg_taken_up", 0.1);
                vals[3] = bb_val(b, "spell_dmg_taken_up2", 0.0);
                WeaponProcKind::Type42SolemnPhalanx
            }
            "sk_wpn_funnel_0018" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "atk_up2", 0.0);
                WeaponProcKind::JunctionPoint
            }
            "sk_wpn_funnel_0009" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.0);
                WeaponProcKind::Oblivion
            }
            "sk_wpn_claym_0018" => {
                vals[0] = bb_val(b, "dmg_taken_up", 0.0);
                vals[1] = bb_val(b, "combo_dmg_up", 0.0);
                WeaponProcKind::JadeVessel
            }
            "sk_wpn_claym_0013" => {
                vals[0] = bb_val(b, "cryst_dmg_up", 0.0);
                vals[1] = bb_val(b, "cryst_dmg_up2", 0.0);
                WeaponProcKind::Khravengger
            }
            "sk_wpn_pistol_0011" => {
                vals[0] = bb_val(b, "cryst_dmg_up2", 0.0);
                vals[1] = bb_val(b, "spell_damage_taken_up", 0.0);
                WeaponProcKind::BrigandsCalling
            }
            "sk_wpn_funnel_0015" => {
                vals[0] = bb_val(b, "pulse_dmg_up2", 0.0);
                vals[1] = bb_val(b, "pulse_dmg_up3", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                vals[3] = bb_val(b, "duration2", 25.0);
                WeaponProcKind::LoneBarge
            }
            "sk_wpn_sword_0006" => {
                vals[0] = bb_val(b, "normal_atk_up", 0.0);
                WeaponProcKind::ForgebornScathe
            }
            "sk_wpn_sword_0021" => {
                vals[0] = bb_val(b, "phy_dmg_up", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                WeaponProcKind::GrandVision
            }
            "sk_wpn_funnel_0011" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.0);
                WeaponProcKind::DeliveryGuaranteed
            }
            "sk_wpn_funnel_0013" => {
                vals[0] = bb_val(b, "spell_dmg_taken_up", 0.0);
                WeaponProcKind::DreamsOfTheStarryBeach
            }
            "sk_wpn_pistol_0013" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                WeaponProcKind::StarOfTomorrow
            }
            "sk_wpn_lance_0017" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up", 0.0);
                vals[2] = bb_val(b, "duration", 30.0);
                vals[3] = bb_val(b, "max_stack", 3.0);
                vals[4] = bb_val(b, "duration_spell", 15.0);
                WeaponProcKind::SweetDeal
            }
            "sk_wpn_lance_0018" => {
                vals[1] = bb_val(b, "spell_dmg_up", 0.0);
                vals[2] = bb_val(b, "nature_dmg_up2", 0.0);
                WeaponProcKind::RaidComet
            }
            "sk_wpn_lance_0015" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "fire_dmg_up", 0.0);
                WeaponProcKind::BlessingOfLustrousCarmine
            }
            "sk_wpn_sword_0016" => {
                vals[0] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[1] = bb_val(b, "phy_dmg_up3", 0.0);
                WeaponProcKind::NeverRest
            }
            "sk_wpn_funnel_0020" => {
                vals[0] = bb_val(b, "nature_dmg_up", 0.0);
                vals[1] = bb_val(b, "nature_dmg_up2", 0.12);
                WeaponProcKind::SufferingsEnd
            }
            "sk_wpn_funnel_0008" => {
                vals[0] = bb_val(b, "spell_damage_taken_up", 0.0);
                WeaponProcKind::DetonationUnit
            }
            "sk_wpn_claym_0016" => {
                vals[0] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "max_stack", 3.0);
                WeaponProcKind::PhantomPain
            }
            "sk_wpn_funnel_0004" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                WeaponProcKind::WildWanderer
            }
            "sk_wpn_sword_0026" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "phy_spell_up", 0.0);
                WeaponProcKind::Farsight
            }
            "sk_wpn_sword_0012" => {
                vals[0] = bb_val(b, "atk_up2", 0.0);
                WeaponProcKind::ThermiteCutter
            }
            "sk_wpn_sword_0020" => {
                vals[0] = bb_val(b, "cryst_dmg_up", 0.0);
                WeaponProcKind::Finchaser30
            }
            "sk_wpn_sword_0005" => {
                vals[0] = bb_val(b, "atk_up2", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "max_stack", 2.0);
                vals[3] = bb_val(b, "cd", 0.1);
                WeaponProcKind::SunderingSteel
            }
            "sk_wpn_sword_0022" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "dmg_up2", 0.0);
                vals[2] = bb_val(b, "max_stack", 16.0);
                vals[3] = bb_val(b, "duration", 20.0);
                WeaponProcKind::LupineScarlet
            }
            "sk_wpn_pistol_0010" => {
                vals[0] = bb_val(b, "cryst_dmg_up2", 0.0);
                WeaponProcKind::ArtzyTyrannical
            }
            "sk_wpn_funnel_0010" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                WeaponProcKind::ChivalricVirtues
            }
            "sk_wpn_claym_0017" => {
                vals[0] = bb_val(b, "phy_spell_up", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[3] = bb_val(b, "atk_up_mult", 0.0);
                vals[4] = bb_val(b, "duration2", 30.0);
                WeaponProcKind::AmaranthineTassel
            }
            "sk_wpn_lance_0010" => {
                vals[0] = bb_val(b, "atk_scale", 0.0);
                WeaponProcKind::Valiant
            }
            "sk_wpn_lance_0012" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "all_attr_up", 0.0);
                vals[2] = bb_val(b, "all_attr_up2", 0.0);
                vals[3] = bb_val(b, "duration", 15.0);
                WeaponProcKind::MountainBearer
            }
            "sk_wpn_sword_0014" => {
                vals[0] = bb_val(b, "spell_dmg_up2", 0.0);
                vals[1] = bb_val(b, "phy_spell_up", 0.0);
                vals[2] = bb_val(b, "duration", 15.0);
                WeaponProcKind::WhiteNightNova
            }
            "sk_wpn_sword_0025" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "pulse_dmg_up", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                vals[3] = bb_val(b, "duration2", 20.0);
                WeaponProcKind::LunarCalling
            }
            "sk_wpn_sword_0013" => {
                vals[0] = bb_val(b, "atk_up_add", 0.0);
                vals[1] = bb_val(b, "atk_up_mult", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                WeaponProcKind::EminentRepute
            }
            "sk_wpn_funnel_0014" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                WeaponProcKind::ObjArtsIdentifier
            }
            "sk_wpn_pistol_0009" => {
                vals[0] = bb_val(b, "dmg_taken_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                vals[2] = bb_val(b, "cd", 25.0);
                WeaponProcKind::Clannibal
            }
            _ => WeaponProcKind::None,
        };
        Self { kind, vals }
    }

    #[inline]
    pub fn promotes_flex_support_to_sub_core(&self) -> bool {
        self.kind == WeaponProcKind::Jet
    }

    #[inline]
    pub fn flex_role_badge(&self) -> Option<RoleBadgeKey> {
        match self.kind {
            WeaponProcKind::Jet => Some(RoleBadgeKey::JetSubCore),
            _ => None,
        }
    }

    pub fn is_team_aura(&self) -> bool {
        matches!(
            self.kind,
            WeaponProcKind::BedazzlingNightDebut
                | WeaponProcKind::GoldenAge
                | WeaponProcKind::Type42SolemnPhalanx
                | WeaponProcKind::JunctionPoint
                | WeaponProcKind::JadeVessel
                | WeaponProcKind::BrigandsCalling
                | WeaponProcKind::DeliveryGuaranteed
                | WeaponProcKind::DreamsOfTheStarryBeach
                | WeaponProcKind::StarOfTomorrow
                | WeaponProcKind::SweetDeal
                | WeaponProcKind::RaidComet
                | WeaponProcKind::ObjArtsIdentifier
                | WeaponProcKind::Clannibal
                | WeaponProcKind::BlessingOfLustrousCarmine
                | WeaponProcKind::NeverRest
                | WeaponProcKind::DetonationUnit
                | WeaponProcKind::WildWanderer
                | WeaponProcKind::Farsight
                | WeaponProcKind::ThermiteCutter
                | WeaponProcKind::Finchaser30
                | WeaponProcKind::ChivalricVirtues
                | WeaponProcKind::LunarCalling
                | WeaponProcKind::EminentRepute
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::catalog::CATALOG;

    #[test]
    fn all_catalog_weapons_have_explicit_passive_static_policy() {
        let cat = &*CATALOG;
        assert!(
            !cat.raw.weapons.is_empty(),
            "combat-solver.json must contain weapons"
        );
        for (wid, wpn) in &cat.raw.weapons {
            let passive = wpn
                .skills
                .last()
                .unwrap_or_else(|| panic!("weapon {wid} ({}) has no skills", wpn.name));
            assert!(
                weapon_passive_static_policy_exact(&passive.id).is_some(),
                "weapon {wid} ({}) passive skill {} is missing from weapon_passive_static_policy_exact",
                wpn.name,
                passive.id
            );
        }
    }
}
