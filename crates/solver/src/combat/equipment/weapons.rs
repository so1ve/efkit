use rustc_hash::FxHashMap;

use crate::combat::api::RoleBadgeKey;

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
}

pub fn weapon_passive_static_policy_exact(skill_id: &str) -> Option<WeaponPassiveStaticPolicy> {
    let mk = |permanent_keys: &'static [&'static str]| WeaponPassiveStaticPolicy {
        permanent_keys,
        dmg_target: WeaponDmgTarget::AllSkill,
    };
    Some(match skill_id {
        "sk_wpn_claym_0003" => mk(&[]),
        "sk_wpn_claym_0004" => mk(&["phy_damage_up"]),
        "sk_wpn_claym_0006" => mk(&["heal_up"]),
        "sk_wpn_claym_0007" => mk(&[]),
        "sk_wpn_claym_0008" | "sk_wpn_claym_0009" => mk(&[]),
        "sk_wpn_claym_0010" => mk(&["atk_up"]),
        "sk_wpn_claym_0011" => mk(&["primary_attr_up"]),
        "sk_wpn_claym_0012" => mk(&["second_attr_up"]),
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
            permanent_keys: &["dmg_up"],
            dmg_target: WeaponDmgTarget::BrokenEnemy,
        },
        "sk_wpn_sword_0012" | "sk_wpn_sword_0013" => mk(&["atk_up"]),
        "sk_wpn_sword_0014" => mk(&["spell_dmg_up"]),
        "sk_wpn_sword_0015" => WeaponPassiveStaticPolicy {
            permanent_keys: &["dmg_up"],
            dmg_target: WeaponDmgTarget::UltSkill,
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
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtkTriggerCondition {
    BattleHit,
    ComboCast,
    FinalStrike,
}

/// Rank-dependent effects. Trigger windows and stack limits are fixed across ranks.
#[derive(Clone, Copy, Debug, Default)]
pub enum CompiledWeaponPassive {
    #[default]
    None,
    ConditionalAtk {
        trigger: AtkTriggerCondition,
        attack: f64,
        dur_ms: u32,
    },
    HighHpAtk {
        attack: f64,
        threshold: f64,
    },
    Exemplar {
        damage: f64,
    },
    FormerFinery {
        base: f64,
        scale: f64,
    },
    Thunderberge {
        shield: f64,
        ratio: f64,
    },
    SunderedPrince {
        attack: f64,
        poise: f64,
    },
    Seeker {
        attack: f64,
    },
    FinishingCall {
        healing: f64,
    },
    Khravengger {
        battle: f64,
        combo: f64,
    },
    AncientCanal {
        damage: f64,
    },
    HeavyBurden {
        defense: f64,
    },
    PhantomPain {
        damage: f64,
    },
    AmaranthineTassel {
        arts: f64,
        base: f64,
        per_stack: f64,
    },
    JadeVessel {
        taken: f64,
        damage: f64,
    },
    LongHeritage {
        frost: f64,
        spell: f64,
    },
    WildWanderer {
        damage: f64,
    },
    Stanza {
        attack: f64,
    },
    EtchFigure {
        base: f64,
        per_target: f64,
    },
    DetonationUnit {
        taken: f64,
    },
    Oblivion {
        ultimate: f64,
        combo: f64,
    },
    ChivalricVirtues {
        attack: f64,
    },
    DeliveryGuaranteed {
        base: f64,
        per_target: f64,
    },
    Proselytize {
        base: f64,
        scale: f64,
    },
    StarryBeach {
        taken: f64,
    },
    ArtsIdentifier {
        damage: f64,
    },
    LoneBarge {
        damage: f64,
        ultimate: f64,
    },
    SolemnPhalanx {
        spell: f64,
        attack: f64,
        burst: f64,
        vulnerable: f64,
    },
    Flickers {
        damage: f64,
    },
    JunctionPoint {
        attack: f64,
        other: f64,
    },
    FrigidEventide {
        arts: f64,
        damage: f64,
    },
    SufferingsEnd {
        damage: f64,
        full: f64,
    },
    ChimericJustice {
        attack: f64,
    },
    CohesiveTraction {
        damage: f64,
    },
    BeaconOfDuty {
        damage: f64,
        team: f64,
    },
    Valiant {
        scale: f64,
    },
    Jet {
        battle: f64,
        combo: f64,
    },
    MountainBearer {
        damage: f64,
        on_break: f64,
        vulnerable: f64,
    },
    Razorhorn {
        damage: f64,
        attack: f64,
    },
    NightDebut {
        attack: f64,
    },
    Carmine {
        attack: f64,
        fire: f64,
    },
    GoldenAge {
        healing: f64,
        spell: f64,
    },
    SweetDeal {
        attack: f64,
        spell: f64,
    },
    RaidComet {
        spell: f64,
        nature: f64,
    },
    RationalFarewell {
        attack: f64,
    },
    Navigator {
        damage: f64,
        crit: f64,
    },
    Living {
        attack: f64,
    },
    HomeLonging {
        damage: f64,
    },
    Wedge {
        battle: f64,
        anomaly: f64,
    },
    Clannibal {
        taken: f64,
    },
    ArtzyTyrannical {
        damage: f64,
    },
    BrigandsCalling {
        frost: f64,
        taken: f64,
    },
    Velocitous {
        damage: f64,
    },
    StarOfTomorrow {
        damage: f64,
    },
    SunderingSteel {
        attack: f64,
    },
    ForgebornScathe {
        damage: f64,
    },
    UmbralTorch {
        damage: f64,
    },
    RapidAscent {
        damage: f64,
    },
    ThermiteCutter {
        attack: f64,
    },
    EminentRepute {
        base: f64,
        per_stack: f64,
    },
    WhiteNightNova {
        spell: f64,
        arts: f64,
    },
    Aspirant {
        damage: f64,
    },
    NeverRest {
        damage: f64,
        other: f64,
    },
    GloriousMemory {
        damage: f64,
    },
    TwelveQuestions {
        attack: f64,
    },
    EdgeOfLightness {
        damage: f64,
    },
    Finchaser {
        taken: f64,
    },
    GrandVision {
        damage: f64,
    },
    LupineScarlet {
        damage: f64,
        full: f64,
    },
    DessertMoment {
        arts: f64,
        spell: f64,
    },
    ComplexedIndustry {
        arts: f64,
        pulse: f64,
    },
    LunarCalling {
        attack: f64,
        pulse: f64,
    },
    Farsight {
        damage: f64,
        arts: f64,
        defense: f64,
        heal: f64,
    },
}

impl CompiledWeaponPassive {
    pub fn compile(skill_id: &str, b: &FxHashMap<String, f64>) -> Self {
        match skill_id {
            "sk_wpn_claym_0003" | "sk_wpn_funnel_0003" | "sk_wpn_lance_0008"
            | "sk_wpn_pistol_0002" | "sk_wpn_sword_0008" => Self::ConditionalAtk {
                trigger: AtkTriggerCondition::BattleHit,
                attack: b["atk_up"],
                dur_ms: (b.get("duration").copied().unwrap_or(20.0) * 1000.0).round() as u32,
            },
            "sk_wpn_pistol_0003" | "sk_wpn_sword_0009" => Self::ConditionalAtk {
                trigger: AtkTriggerCondition::ComboCast,
                attack: b["atk_up"],
                dur_ms: (b.get("duration").copied().unwrap_or(20.0) * 1000.0).round() as u32,
            },
            "sk_wpn_claym_0009" => Self::ConditionalAtk {
                trigger: AtkTriggerCondition::FinalStrike,
                attack: b["atk_up"],
                dur_ms: (b.get("duration").copied().unwrap_or(10.0) * 1000.0).round() as u32,
            },
            "sk_wpn_funnel_0001" | "sk_wpn_lance_0003" => Self::HighHpAtk {
                attack: b["atk_up"],
                threshold: b.get("hp_ratio_c").copied().unwrap_or(0.8),
            },
            "sk_wpn_claym_0004" => Self::Exemplar {
                damage: b["phy_damage_up2"],
            },
            "sk_wpn_claym_0006" => Self::FormerFinery {
                base: b["heal_will_add"],
                scale: b["heal_will_mult"],
            },
            "sk_wpn_claym_0007" => Self::Thunderberge {
                shield: b["shield_up"],
                ratio: b["hp_ratio"],
            },
            "sk_wpn_claym_0008" => Self::SunderedPrince {
                attack: b["atk_up"],
                poise: b["poise_up"],
            },
            "sk_wpn_claym_0011" => Self::Seeker {
                attack: b["atk_up"],
            },
            "sk_wpn_claym_0012" => Self::FinishingCall {
                healing: b["heal_up"],
            },
            "sk_wpn_claym_0013" => Self::Khravengger {
                battle: b["cryst_dmg_up"],
                combo: b["cryst_dmg_up2"],
            },
            "sk_wpn_claym_0014" => Self::AncientCanal {
                damage: b["phy_dmg_up_mult"],
            },
            "sk_wpn_claym_0015" => Self::HeavyBurden {
                defense: b["def_up"],
            },
            "sk_wpn_claym_0016" => Self::PhantomPain {
                damage: b["phy_dmg_up2"],
            },
            "sk_wpn_claym_0017" => Self::AmaranthineTassel {
                arts: b["phy_spell_up"],
                base: b["phy_dmg_up2"],
                per_stack: b["atk_up_mult"],
            },
            "sk_wpn_claym_0018" => Self::JadeVessel {
                taken: b["dmg_taken_up"],
                damage: b["combo_dmg_up"],
            },
            "sk_wpn_claym_0019" => Self::LongHeritage {
                frost: b["cryst_dmg_up"],
                spell: b["spell_dmg_up"],
            },
            "sk_wpn_funnel_0004" => Self::WildWanderer {
                damage: b["dmg_up"],
            },
            "sk_wpn_funnel_0005" => Self::Stanza {
                attack: b["atk_up"],
            },
            "sk_wpn_funnel_0006" => Self::EtchFigure {
                base: b["spell_dmg_up"],
                per_target: b["spell_dmg_up2"],
            },
            "sk_wpn_funnel_0008" => Self::DetonationUnit {
                taken: b["spell_damage_taken_up"],
            },
            "sk_wpn_funnel_0009" => Self::Oblivion {
                ultimate: b["spell_dmg_up"],
                combo: b["spell_dmg_up2"],
            },
            "sk_wpn_funnel_0010" => Self::ChivalricVirtues {
                attack: b["atk_up"],
            },
            "sk_wpn_funnel_0011" => Self::DeliveryGuaranteed {
                base: b["spell_dmg_up"],
                per_target: b["spell_dmg_up2"],
            },
            "sk_wpn_funnel_0012" => Self::Proselytize {
                base: b["hp_will_add"],
                scale: b["hp_will_mult"],
            },
            "sk_wpn_funnel_0013" => Self::StarryBeach {
                taken: b["spell_dmg_taken_up"],
            },
            "sk_wpn_funnel_0014" => Self::ArtsIdentifier {
                damage: b["dmg_up"],
            },
            "sk_wpn_funnel_0015" => Self::LoneBarge {
                damage: b["pulse_dmg_up2"],
                ultimate: b["pulse_dmg_up3"],
            },
            "sk_wpn_funnel_0016" => Self::SolemnPhalanx {
                spell: b["spell_dmg_up"],
                attack: b["atk_up2"],
                burst: b["spell_dmg_taken_up"],
                vulnerable: b["spell_dmg_taken_up2"],
            },
            "sk_wpn_funnel_0017" => Self::Flickers {
                damage: b["pulse_dmg_up2"],
            },
            "sk_wpn_funnel_0018" => Self::JunctionPoint {
                attack: b["atk_up"],
                other: b["atk_up2"],
            },
            "sk_wpn_funnel_0019" => Self::FrigidEventide {
                arts: b["phy_spell_up"],
                damage: b["spell_dmg_up2"],
            },
            "sk_wpn_funnel_0020" => Self::SufferingsEnd {
                damage: b["nature_dmg_up"],
                full: b["nature_dmg_up2"],
            },
            "sk_wpn_lance_0004" => Self::ChimericJustice {
                attack: b["atk_up"],
            },
            "sk_wpn_lance_0006" => Self::CohesiveTraction {
                damage: b["pulse_dmg_up"],
            },
            "sk_wpn_lance_0007" => Self::BeaconOfDuty {
                damage: b["dmg_up"],
                team: b["dmg_up2"],
            },
            "sk_wpn_lance_0010" => Self::Valiant {
                scale: b["atk_scale"],
            },
            "sk_wpn_lance_0011" => Self::Jet {
                battle: b["spell_dmg_up2"],
                combo: b["spell_dmg_up3"],
            },
            "sk_wpn_lance_0012" => Self::MountainBearer {
                damage: b["dmg_up"],
                on_break: b["all_attr_up"],
                vulnerable: b["all_attr_up2"],
            },
            "sk_wpn_lance_0013" => Self::Razorhorn {
                damage: b["dmg_up"],
                attack: b["atk_up"],
            },
            "sk_wpn_lance_0014" => Self::NightDebut {
                attack: b["atk_up"],
            },
            "sk_wpn_lance_0015" => Self::Carmine {
                attack: b["atk_up"],
                fire: b["fire_dmg_up"],
            },
            "sk_wpn_lance_0016" => Self::GoldenAge {
                healing: b["heal_up"],
                spell: b["spell_dmg_up"],
            },
            "sk_wpn_lance_0017" => Self::SweetDeal {
                attack: b["atk_up"],
                spell: b["spell_dmg_up"],
            },
            "sk_wpn_lance_0018" => Self::RaidComet {
                spell: b["spell_dmg_up"],
                nature: b["nature_dmg_up2"],
            },
            "sk_wpn_pistol_0004" => Self::RationalFarewell {
                attack: b["atk_up"],
            },
            "sk_wpn_pistol_0005" => Self::Navigator {
                damage: b["dmg_up"],
                crit: b["crit_up2"],
            },
            "sk_wpn_pistol_0006" => Self::Living {
                attack: b["atk_up"],
            },
            "sk_wpn_pistol_0007" => Self::HomeLonging {
                damage: b["dmg_up"],
            },
            "sk_wpn_pistol_0008" => Self::Wedge {
                battle: b["spell_dmg_up2"],
                anomaly: b["spell_dmg_up3"],
            },
            "sk_wpn_pistol_0009" => Self::Clannibal {
                taken: b["dmg_taken_up"],
            },
            "sk_wpn_pistol_0010" => Self::ArtzyTyrannical {
                damage: b["cryst_dmg_up2"],
            },
            "sk_wpn_pistol_0011" => Self::BrigandsCalling {
                frost: b["cryst_dmg_up2"],
                taken: b["spell_damage_taken_up"],
            },
            "sk_wpn_pistol_0012" => Self::Velocitous {
                damage: b["nature_dmg_up_mult"],
            },
            "sk_wpn_pistol_0013" => Self::StarOfTomorrow {
                damage: b["dmg_up"],
            },
            "sk_wpn_sword_0005" => Self::SunderingSteel {
                attack: b["atk_up2"],
            },
            "sk_wpn_sword_0006" => Self::ForgebornScathe {
                damage: b["normal_atk_up"],
            },
            "sk_wpn_sword_0010" => Self::UmbralTorch {
                damage: b["dmg_up"],
            },
            "sk_wpn_sword_0011" => Self::RapidAscent {
                damage: b["phy_dmg_up"],
            },
            "sk_wpn_sword_0012" => Self::ThermiteCutter {
                attack: b["atk_up2"],
            },
            "sk_wpn_sword_0013" => Self::EminentRepute {
                base: b["atk_up_add"],
                per_stack: b["atk_up_mult"],
            },
            "sk_wpn_sword_0014" => Self::WhiteNightNova {
                spell: b["spell_dmg_up2"],
                arts: b["phy_spell_up"],
            },
            "sk_wpn_sword_0015" => Self::Aspirant {
                damage: b["phy_dmg_up"],
            },
            "sk_wpn_sword_0016" => Self::NeverRest {
                damage: b["phy_dmg_up2"],
                other: b["phy_dmg_up3"],
            },
            "sk_wpn_sword_0017" => Self::GloriousMemory {
                damage: b["dmg_up"],
            },
            "sk_wpn_sword_0018" => Self::TwelveQuestions {
                attack: b["atk_up"],
            },
            "sk_wpn_sword_0019" => Self::EdgeOfLightness {
                damage: b["dmg_up"],
            },
            "sk_wpn_sword_0020" => Self::Finchaser {
                taken: b["cryst_dmg_up"],
            },
            "sk_wpn_sword_0021" => Self::GrandVision {
                damage: b["phy_dmg_up"],
            },
            "sk_wpn_sword_0022" => Self::LupineScarlet {
                damage: b["dmg_up"],
                full: b["dmg_up2"],
            },
            "sk_wpn_sword_0023" => Self::DessertMoment {
                arts: b["phy_spell_up"],
                spell: b["spell_dmg_up"],
            },
            "sk_wpn_sword_0024" => Self::ComplexedIndustry {
                arts: b["phy_spell_up"],
                pulse: b["pulse_dmg_up"],
            },
            "sk_wpn_sword_0025" => Self::LunarCalling {
                attack: b["atk_up"],
                pulse: b["pulse_dmg_up"],
            },
            "sk_wpn_sword_0026" => Self::Farsight {
                damage: b["dmg_up"],
                arts: b["phy_spell_up"],
                defense: b["def_up"],
                heal: b["hp_up_c"],
            },
            _ => Self::None,
        }
    }

    pub fn shield_bonus(self) -> f64 {
        match self {
            Self::Thunderberge { shield, .. } => shield,
            _ => 0.0,
        }
    }

    pub fn promotes_flex_support_to_sub_core(&self) -> bool {
        matches!(self, Self::Jet { .. })
    }

    pub fn flex_role_badge(&self) -> Option<RoleBadgeKey> {
        self.promotes_flex_support_to_sub_core()
            .then_some(RoleBadgeKey::JetSubCore)
    }

    pub fn has_wisd_will_threshold(&self) -> bool {
        matches!(self, Self::SolemnPhalanx { .. })
    }

    pub fn is_team_aura(&self) -> bool {
        matches!(
            self,
            Self::FormerFinery { .. }
                | Self::Thunderberge { .. }
                | Self::JadeVessel { .. }
                | Self::LongHeritage { .. }
                | Self::WildWanderer { .. }
                | Self::Stanza { .. }
                | Self::EtchFigure { .. }
                | Self::DetonationUnit { .. }
                | Self::ChivalricVirtues { .. }
                | Self::DeliveryGuaranteed { .. }
                | Self::Proselytize { .. }
                | Self::StarryBeach { .. }
                | Self::ArtsIdentifier { .. }
                | Self::SolemnPhalanx { .. }
                | Self::JunctionPoint { .. }
                | Self::BeaconOfDuty { .. }
                | Self::NightDebut { .. }
                | Self::Carmine { .. }
                | Self::GoldenAge { .. }
                | Self::SweetDeal { .. }
                | Self::RaidComet { .. }
                | Self::Clannibal { .. }
                | Self::BrigandsCalling { .. }
                | Self::StarOfTomorrow { .. }
                | Self::ThermiteCutter { .. }
                | Self::EminentRepute { .. }
                | Self::NeverRest { .. }
                | Self::EdgeOfLightness { .. }
                | Self::Finchaser { .. }
                | Self::DessertMoment { .. }
                | Self::LunarCalling { .. }
                | Self::Farsight { .. }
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
