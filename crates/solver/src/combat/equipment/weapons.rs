use rustc_hash::FxHashMap;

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

pub fn weapon_passive_static_policy(skill_id: &str) -> WeaponPassiveStaticPolicy {
    let mk = |permanent_keys: &'static [&'static str]| WeaponPassiveStaticPolicy {
        permanent_keys,
        dmg_target: WeaponDmgTarget::AllSkill,
        battle_and_ult_phys_only: false,
    };
    match skill_id {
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
        _ => mk(&[]),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WeaponProcKind {
    #[default]
    None,
    Jet,          // sk_wpn_lance_0011
    Yaoye,        // sk_wpn_lance_0014
    GoldenAge,    // sk_wpn_lance_0016
    Hanye,        // sk_wpn_funnel_0019
    Suzhen,       // sk_wpn_funnel_0016
    Lianjiedian,  // sk_wpn_funnel_0018
    Yiwang,       // sk_wpn_funnel_0009
    Yuzhong,      // sk_wpn_claym_0018
    Helafenge,    // sk_wpn_claym_0013
    Luocao,       // sk_wpn_pistol_0011
    Guzhou,       // sk_wpn_funnel_0015
    Rongzhu,      // sk_wpn_sword_0006
    Hongyuan,     // sk_wpn_sword_0021
    Shiming,      // sk_wpn_funnel_0011
    Cangming,     // sk_wpn_funnel_0013
    Mingri,       // sk_wpn_pistol_0013
    Sweetdeal,    // sk_wpn_lance_0017
    Meteor,       // sk_wpn_lance_0018
    Duhong,       // sk_wpn_lance_0015
    Buzhigui,     // sk_wpn_sword_0016
    Kunan,        // sk_wpn_funnel_0020
    Baopo,        // sk_wpn_funnel_0008
    Huanxiang,    // sk_wpn_claym_0016
    Mishihuangye, // sk_wpn_funnel_0004
    Yaowang,      // sk_wpn_sword_0026
    Rerong,       // sk_wpn_sword_0012
    Zhulin,       // sk_wpn_sword_0020
    Gangtieyuyin, // sk_wpn_sword_0005
    Wolfblood,    // sk_wpn_sword_0022
    ArtTyrant,    // sk_wpn_pistol_0010
    Knight,       // sk_wpn_funnel_0010
    Chiying,      // sk_wpn_claym_0017
    Xiaoyong,     // sk_wpn_lance_0010
    Fushan,       // sk_wpn_lance_0012
    Baiyexinxing, // sk_wpn_sword_0014
    Huanyue,      // sk_wpn_sword_0025
    Xianhe,       // sk_wpn_sword_0013
    ObjShushi,    // sk_wpn_funnel_0014
    Tonglei,      // sk_wpn_pistol_0009
}

#[derive(Clone, Debug)]
pub struct CompiledWeaponPassive {
    pub weapon_id: String,
    pub weapon_name: String,
    pub skill_id: String,
    pub kind: WeaponProcKind,
    pub vals: [f64; 6],
}

impl Default for CompiledWeaponPassive {
    fn default() -> Self {
        Self {
            weapon_id: String::new(),
            weapon_name: String::new(),
            skill_id: String::new(),
            kind: WeaponProcKind::None,
            vals: [0.0; 6],
        }
    }
}

impl CompiledWeaponPassive {
    pub fn compile(
        weapon_id: &str,
        weapon_name: &str,
        skill_id: &str,
        b: &FxHashMap<String, f64>,
    ) -> Self {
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
                WeaponProcKind::Yaoye
            }
            "sk_wpn_lance_0016" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "duration2", 20.0);
                WeaponProcKind::GoldenAge
            }
            "sk_wpn_funnel_0019" => {
                vals[0] = bb_val(b, "phy_spell_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.08);
                WeaponProcKind::Hanye
            }
            "sk_wpn_funnel_0016" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "atk_up2", 0.0);
                vals[2] = bb_val(b, "spell_dmg_taken_up", 0.1);
                vals[3] = bb_val(b, "spell_dmg_taken_up2", 0.0);
                WeaponProcKind::Suzhen
            }
            "sk_wpn_funnel_0018" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "atk_up2", 0.0);
                WeaponProcKind::Lianjiedian
            }
            "sk_wpn_funnel_0009" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.0);
                WeaponProcKind::Yiwang
            }
            "sk_wpn_claym_0018" => {
                vals[0] = bb_val(b, "dmg_taken_up", 0.0);
                vals[1] = bb_val(b, "combo_dmg_up", 0.0);
                WeaponProcKind::Yuzhong
            }
            "sk_wpn_claym_0013" => {
                vals[0] = bb_val(b, "cryst_dmg_up", 0.0);
                vals[1] = bb_val(b, "cryst_dmg_up2", 0.0);
                WeaponProcKind::Helafenge
            }
            "sk_wpn_pistol_0011" => {
                vals[0] = bb_val(b, "cryst_dmg_up2", 0.0);
                vals[1] = bb_val(b, "spell_damage_taken_up", 0.0);
                WeaponProcKind::Luocao
            }
            "sk_wpn_funnel_0015" => {
                vals[0] = bb_val(b, "pulse_dmg_up2", 0.0);
                vals[1] = bb_val(b, "pulse_dmg_up3", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                vals[3] = bb_val(b, "duration2", 25.0);
                WeaponProcKind::Guzhou
            }
            "sk_wpn_sword_0006" => {
                vals[0] = bb_val(b, "normal_atk_up", 0.0);
                WeaponProcKind::Rongzhu
            }
            "sk_wpn_sword_0021" => {
                vals[0] = bb_val(b, "phy_dmg_up", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                WeaponProcKind::Hongyuan
            }
            "sk_wpn_funnel_0011" => {
                vals[0] = bb_val(b, "spell_dmg_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up2", 0.0);
                WeaponProcKind::Shiming
            }
            "sk_wpn_funnel_0013" => {
                vals[0] = bb_val(b, "spell_dmg_taken_up", 0.0);
                WeaponProcKind::Cangming
            }
            "sk_wpn_pistol_0013" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                WeaponProcKind::Mingri
            }
            "sk_wpn_lance_0017" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "spell_dmg_up", 0.0);
                vals[2] = bb_val(b, "duration", 30.0);
                vals[3] = bb_val(b, "max_stack", 3.0);
                vals[4] = bb_val(b, "duration_spell", 15.0);
                WeaponProcKind::Sweetdeal
            }
            "sk_wpn_lance_0018" => {
                vals[1] = bb_val(b, "spell_dmg_up", 0.0);
                vals[2] = bb_val(b, "nature_dmg_up2", 0.0);
                WeaponProcKind::Meteor
            }
            "sk_wpn_lance_0015" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "fire_dmg_up", 0.0);
                WeaponProcKind::Duhong
            }
            "sk_wpn_sword_0016" => {
                vals[0] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[1] = bb_val(b, "phy_dmg_up3", 0.0);
                WeaponProcKind::Buzhigui
            }
            "sk_wpn_funnel_0020" => {
                vals[0] = bb_val(b, "nature_dmg_up", 0.0);
                vals[1] = bb_val(b, "nature_dmg_up2", 0.12);
                WeaponProcKind::Kunan
            }
            "sk_wpn_funnel_0008" => {
                vals[0] = bb_val(b, "spell_damage_taken_up", 0.0);
                WeaponProcKind::Baopo
            }
            "sk_wpn_claym_0016" => {
                vals[0] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "max_stack", 3.0);
                WeaponProcKind::Huanxiang
            }
            "sk_wpn_funnel_0004" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                WeaponProcKind::Mishihuangye
            }
            "sk_wpn_sword_0026" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "phy_spell_up", 0.0);
                WeaponProcKind::Yaowang
            }
            "sk_wpn_sword_0012" => {
                vals[0] = bb_val(b, "atk_up2", 0.0);
                WeaponProcKind::Rerong
            }
            "sk_wpn_sword_0020" => {
                vals[0] = bb_val(b, "cryst_dmg_up", 0.0);
                WeaponProcKind::Zhulin
            }
            "sk_wpn_sword_0005" => {
                vals[0] = bb_val(b, "atk_up2", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "max_stack", 2.0);
                vals[3] = bb_val(b, "cd", 0.1);
                WeaponProcKind::Gangtieyuyin
            }
            "sk_wpn_sword_0022" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "dmg_up2", 0.0);
                vals[2] = bb_val(b, "max_stack", 16.0);
                vals[3] = bb_val(b, "duration", 20.0);
                WeaponProcKind::Wolfblood
            }
            "sk_wpn_pistol_0010" => {
                vals[0] = bb_val(b, "cryst_dmg_up2", 0.0);
                WeaponProcKind::ArtTyrant
            }
            "sk_wpn_funnel_0010" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                WeaponProcKind::Knight
            }
            "sk_wpn_claym_0017" => {
                vals[0] = bb_val(b, "phy_spell_up", 0.0);
                vals[1] = bb_val(b, "duration", 20.0);
                vals[2] = bb_val(b, "phy_dmg_up2", 0.0);
                vals[3] = bb_val(b, "atk_up_mult", 0.0);
                vals[4] = bb_val(b, "duration2", 30.0);
                WeaponProcKind::Chiying
            }
            "sk_wpn_lance_0010" => {
                vals[0] = bb_val(b, "atk_scale", 0.0);
                WeaponProcKind::Xiaoyong
            }
            "sk_wpn_lance_0012" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "all_attr_up", 0.0);
                vals[2] = bb_val(b, "all_attr_up2", 0.0);
                vals[3] = bb_val(b, "duration", 15.0);
                WeaponProcKind::Fushan
            }
            "sk_wpn_sword_0014" => {
                vals[0] = bb_val(b, "spell_dmg_up2", 0.0);
                vals[1] = bb_val(b, "phy_spell_up", 0.0);
                vals[2] = bb_val(b, "duration", 15.0);
                WeaponProcKind::Baiyexinxing
            }
            "sk_wpn_sword_0025" => {
                vals[0] = bb_val(b, "atk_up", 0.0);
                vals[1] = bb_val(b, "pulse_dmg_up", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                vals[3] = bb_val(b, "duration2", 20.0);
                WeaponProcKind::Huanyue
            }
            "sk_wpn_sword_0013" => {
                vals[0] = bb_val(b, "atk_up_add", 0.0);
                vals[1] = bb_val(b, "atk_up_mult", 0.0);
                vals[2] = bb_val(b, "duration", 20.0);
                WeaponProcKind::Xianhe
            }
            "sk_wpn_funnel_0014" => {
                vals[0] = bb_val(b, "dmg_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                WeaponProcKind::ObjShushi
            }
            "sk_wpn_pistol_0009" => {
                vals[0] = bb_val(b, "dmg_taken_up", 0.0);
                vals[1] = bb_val(b, "duration", 15.0);
                vals[2] = bb_val(b, "cd", 25.0);
                WeaponProcKind::Tonglei
            }
            _ => WeaponProcKind::None,
        };
        Self {
            weapon_id: weapon_id.to_string(),
            weapon_name: weapon_name.to_string(),
            skill_id: skill_id.to_string(),
            kind,
            vals,
        }
    }

    pub fn is_team_aura(&self) -> bool {
        matches!(
            self.kind,
            WeaponProcKind::Yaoye
                | WeaponProcKind::GoldenAge
                | WeaponProcKind::Suzhen
                | WeaponProcKind::Lianjiedian
                | WeaponProcKind::Yuzhong
                | WeaponProcKind::Luocao
                | WeaponProcKind::Shiming
                | WeaponProcKind::Cangming
                | WeaponProcKind::Mingri
                | WeaponProcKind::Sweetdeal
                | WeaponProcKind::Meteor
                | WeaponProcKind::ObjShushi
                | WeaponProcKind::Tonglei
                | WeaponProcKind::Duhong
                | WeaponProcKind::Buzhigui
                | WeaponProcKind::Baopo
                | WeaponProcKind::Mishihuangye
                | WeaponProcKind::Yaowang
                | WeaponProcKind::Rerong
                | WeaponProcKind::Zhulin
                | WeaponProcKind::Knight
                | WeaponProcKind::Huanyue
                | WeaponProcKind::Xianhe
        )
    }
}
