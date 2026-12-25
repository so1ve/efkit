use super::hooks::GearBuffBuf;
use super::state::{WeaponLocalState, clamp_ms};
use super::weapons::{AtkTriggerCondition, CompiledWeaponPassive};
use crate::combat::api::Elem;
use crate::combat::operators::{
    ArtsAnomalyKind, BuffRequest, BuffStat, BuffTarget, ElemFilter, HitSkillKind, PhysicalControl,
    SkillMask,
};

#[derive(Clone, Copy)]
pub enum WeaponEvent {
    Cast(HitSkillKind),
    Hit {
        kind: HitSkillKind,
        final_strike: bool,
        controller: bool,
        cold: bool,
    },
    Healed {
        recipient: u8,
        combo: bool,
    },
    SkillSp,
    Link,
    Immobilize,
    Weaken,
    Control(PhysicalControl, u8),
    TargetAttached {
        key: &'static str,
    },
    SpellAmpToAlly,
    AmpReceived(ElemFilter),
    Vulnerability(ElemFilter),
    Infliction(Elem, u8, bool),
    Burst(Elem),
    Anomaly(ArtsAnomalyKind, bool),
    FieldAnomaly(ArtsAnomalyKind, bool),
    ConsumeAnomaly(ArtsAnomalyKind),
    ConsumeInfliction(u8),
    PhysicalAnomaly,
    Break {
        first: bool,
        from_battle: bool,
    },
    ConsumeBreak(u8),
    Crush(u8),
}

pub struct DelayedTeamHeal {
    pub healer: usize,
    pub amount: f64,
    pub delay_ms: u64,
}

pub fn on_enter_combat(
    weapons: impl Iterator<Item = CompiledWeaponPassive>,
    mut apply: impl FnMut(u8, BuffRequest),
) -> Option<DelayedTeamHeal> {
    let mut expiry_heal: Option<DelayedTeamHeal> = None;
    for (owner, weapon) in weapons.enumerate() {
        if let CompiledWeaponPassive::Farsight {
            damage,
            arts,
            defense,
            heal,
        } = weapon
        {
            let duration = 20_000;
            for (key, stat, value) in [
                (
                    "wpn_farsight_team_dmg",
                    BuffStat::DmgBonus(SkillMask::ALL),
                    damage,
                ),
                ("wpn_farsight_arts", BuffStat::ArtsIntensity, arts),
                ("wpn_farsight_defense", BuffStat::DefensePct, defense),
            ] {
                apply(
                    owner as u8,
                    BuffRequest::shared_gear(
                        key,
                        BuffTarget::AllAllies,
                        stat,
                        ElemFilter::All,
                        value,
                        duration,
                    ),
                );
            }
            if expiry_heal
                .as_ref()
                .is_none_or(|current| heal > current.amount)
            {
                expiry_heal = Some(DelayedTeamHeal {
                    healer: owner,
                    amount: heal,
                    delay_ms: duration,
                });
            }
        }
    }
    expiry_heal
}

pub enum SupportEvent {
    SkillHeal(HitSkillKind),
    ShelteredDamage,
}

pub enum SupportEffect {
    Shield { amount: f64, duration_ms: u64 },
    Heal { base: f64, will_scale: f64 },
}

impl CompiledWeaponPassive {
    pub fn heal_output_bonus(self, source: Option<HitSkillKind>) -> f64 {
        match (self, source) {
            (Self::FinishingCall { healing }, Some(HitSkillKind::Combo)) => healing,
            _ => 0.0,
        }
    }

    pub fn on_support_event(
        self,
        event: SupportEvent,
        now: u64,
        max_hp: i32,
        state: &mut WeaponLocalState,
    ) -> Option<SupportEffect> {
        let effect = match (self, event) {
            (
                Self::Thunderberge { ratio, shield },
                SupportEvent::SkillHeal(HitSkillKind::Combo),
            ) => SupportEffect::Shield {
                amount: f64::from(max_hp) * ratio * (1.0 + shield),
                duration_ms: 15_000,
            },
            (Self::Proselytize { base, scale }, SupportEvent::SkillHeal(HitSkillKind::Battle))
            | (Self::FormerFinery { base, scale }, SupportEvent::ShelteredDamage) => {
                SupportEffect::Heal {
                    base,
                    will_scale: scale,
                }
            }
            _ => return None,
        };
        state.try_support_proc(now).then_some(effect)
    }

    pub fn listens_to_hit(self) -> bool {
        matches!(
            self,
            Self::ConditionalAtk {
                trigger: AtkTriggerCondition::BattleHit | AtkTriggerCondition::FinalStrike,
                ..
            } | Self::Exemplar { .. }
                | Self::SunderedPrince { .. }
                | Self::GoldenAge { .. }
                | Self::Khravengger { .. }
        )
    }

    pub fn accepts_event<'a>(
        self,
        event: WeaponEvent,
        now: u64,
        mut team: impl Iterator<Item = &'a WeaponLocalState>,
    ) -> bool {
        match (self, event) {
            (Self::None, _) => false,
            (Self::NightDebut { .. }, WeaponEvent::Healed { recipient, .. }) => {
                !team.any(|state| {
                    matches!(state, WeaponLocalState::NightDebut { recipients }
                    if u64::from(recipients[recipient as usize].latest_expiry()) > now + 19_900)
                })
            }
            (_, WeaponEvent::FieldAnomaly(..)) => {
                matches!(self, Self::Navigator { .. } | Self::UmbralTorch { .. })
            }
            (_, WeaponEvent::AmpReceived(_)) => matches!(self, Self::Flickers { .. }),
            _ => true,
        }
    }
}

pub struct WeaponContext<I> {
    pub now: u64,
    pub owner: u8,
    pub cast: Option<HitSkillKind>,
    pub wisdom_stance: bool,
    pub element: Elem,
    pub elements: I,
    pub weapon: CompiledWeaponPassive,
}

pub fn trigger(
    ctx: WeaponContext<impl Iterator<Item = Elem>>,
    event: WeaponEvent,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use ArtsAnomalyKind::{Burning, Conduct, Corrupt, Frozen};
    use BuffStat::{
        AllAttrPct, ArtsIntensity, AtkPct, CritRate, DefensePct, DmgBonus, HealOutput, Vuln,
    };
    use BuffTarget::{AllAllies, Enemy, OtherAllies, SelfOnly, Slot};
    use CompiledWeaponPassive::*;
    use Elem::{Cryst, Fire, Natural, Physical, Pulse};
    use ElemFilter::{All, AllSpell, Exact, Pair};
    use HitSkillKind::{Battle, Combo, Ultimate};
    use WeaponEvent::*;

    let WeaponContext {
        now,
        owner,
        cast,
        wisdom_stance,
        element: owner_element,
        elements,
        weapon,
    } = ctx;
    let cast = match event {
        Anomaly(_, true)
        | Infliction(_, _, true)
        | Break {
            from_battle: true, ..
        } => Some(Battle),
        _ => cast,
    };
    let battle = cast == Some(Battle);
    let combo = cast == Some(Combo);
    let battle_or_ult = matches!(cast, Some(Battle | Ultimate));
    let mut push = |req| out.push(owner, req);
    let shared = BuffRequest::shared_gear;
    let personal =
        |key, stat, value, duration| BuffRequest::new(key, SelfOnly, stat, All, value, duration);
    let damage = BuffRequest::self_dmg;
    let team = |key, filter, value, duration| {
        shared(
            key,
            AllAllies,
            DmgBonus(SkillMask::ALL),
            filter,
            value,
            duration,
        )
    };
    let taken = |key, filter, value, duration| shared(key, Enemy, Vuln, filter, value, duration);
    let attack = BuffRequest::self_atk;
    match (weapon, event) {
        (
            ConditionalAtk {
                trigger: AtkTriggerCondition::BattleHit,
                attack: value,
                dur_ms,
            },
            Hit { kind: Battle, .. },
        ) => push(attack("wpn_battle_hit_atk", value, u64::from(dur_ms))),
        (
            ConditionalAtk {
                trigger: AtkTriggerCondition::ComboCast,
                attack: value,
                dur_ms,
            },
            Cast(Combo),
        ) => push(attack("wpn_combo_cast_atk", value, u64::from(dur_ms))),
        (
            ConditionalAtk {
                trigger: AtkTriggerCondition::FinalStrike,
                attack: value,
                dur_ms,
            },
            Hit {
                final_strike: true, ..
            },
        ) => push(attack("wpn_final_strike_atk", value, u64::from(dur_ms))),
        (Stanza { attack }, Cast(Ultimate)) => {
            for (i, element) in elements.enumerate() {
                if element != owner_element {
                    push(shared(
                        "wpn_stanza",
                        Slot(i as u8),
                        AtkPct,
                        All,
                        attack,
                        20_000,
                    ));
                }
            }
        }
        (Jet { battle, .. }, Cast(Battle)) => push(damage("wpn_jet_b", AllSpell, battle, 15_000)),
        (Jet { combo, .. }, Cast(Combo)) => push(damage("wpn_jet_c", AllSpell, combo, 15_000)),
        (Oblivion { ultimate, .. }, Cast(Ultimate)) => {
            push(damage("wpn_oblivion_u", AllSpell, ultimate, 15_000))
        }
        (Oblivion { combo, .. }, Cast(Combo)) => {
            push(damage("wpn_oblivion_c", AllSpell, combo, 15_000))
        }
        (ForgebornScathe { damage }, Cast(Ultimate)) => push(personal(
            "wpn_forgeborn_scathe_norm",
            DmgBonus(SkillMask::ATTACK),
            damage,
            20_000,
        )),
        (LoneBarge { ultimate, .. }, Cast(Ultimate)) => push(BuffRequest::new(
            "wpn_lone_barge_ultimate",
            SelfOnly,
            DmgBonus(SkillMask::BATTLE),
            Exact(Pulse),
            ultimate,
            25_000,
        )),
        (Wedge { battle, .. }, Cast(Battle)) => {
            push(damage("wpn_wedge_battle", AllSpell, battle, 15_000))
        }
        (HomeLonging { .. }, Cast(Combo)) => state.add(now, 2, 20_000, 0),
        (CohesiveTraction { .. }, Cast(Combo)) => state.add(now, 3, 30_000, 0),
        (PhantomPain { .. }, Cast(Battle | Combo)) => state.add(now, 3, 20_000, 100),
        (FrigidEventide { arts, .. }, Cast(Battle)) => {
            let WeaponLocalState::Wind {
                remaining,
                until_ms,
                ..
            } = state
            else {
                unreachable!()
            };
            *remaining = 4;
            *until_ms = clamp_ms(now + 15_000);
            push(personal(
                "wpn_umbra_of_frigid_eventide_arts",
                ArtsIntensity,
                arts,
                15_000,
            ));
        }
        (JadeVessel { taken: value, .. }, Immobilize | Cast(Ultimate)) => {
            if matches!(event, Immobilize) {
                push(taken("wpn_jade_vessel_vuln", All, value, 30_000));
            }
            state.add(now, 1, 20_000, 0);
        }
        (
            Exemplar { .. },
            Hit {
                kind: Battle | Ultimate,
                ..
            },
        ) => state.add(now, 3, 30_000, 100),
        (
            SunderedPrince { attack: value, .. },
            Hit {
                final_strike: true,
                controller,
                ..
            },
        ) => push(attack(
            "wpn_sundered_prince",
            value * if controller { 2.0 } else { 1.0 },
            8_000,
        )),
        (GoldenAge { healing, .. }, Hit { kind: Combo, .. }) => {
            push(personal("wpn_golden_age_heal", HealOutput, healing, 15_000))
        }
        (
            Khravengger { combo, .. },
            Hit {
                kind: Combo,
                cold: true,
                ..
            },
        ) => push(damage("wpn_khravengger_combo", Exact(Cryst), combo, 15_000)),
        (
            GoldenAge { spell, .. },
            Healed {
                recipient,
                combo: true,
            },
        ) if recipient != owner => push(team("wpn_golden_age_team", AllSpell, spell, 20_000)),
        (NightDebut { .. }, Healed { recipient, .. }) if recipient != owner => {
            let WeaponLocalState::NightDebut { recipients } = state else {
                unreachable!()
            };
            recipients[recipient as usize].add_stack(4, now, now + 20_000);
        }
        (
            DessertMoment { arts, spell },
            Healed {
                recipient,
                combo: true,
            },
        ) => {
            push(shared(
                "wpn_dessert_arts",
                Slot(recipient),
                ArtsIntensity,
                All,
                arts,
                20_000,
            ));
            push(shared(
                "wpn_dessert_spell",
                Slot(recipient),
                DmgBonus(SkillMask::ALL),
                AllSpell,
                spell,
                20_000,
            ));
        }
        (ChivalricVirtues { attack }, Healed { .. }) => push(shared(
            "wpn_chivalric_virtues_team_atk",
            AllAllies,
            AtkPct,
            All,
            attack,
            15_000,
        )),
        (Carmine { attack, .. }, SkillSp) => push(shared(
            "wpn_blessing_of_lustrous_carmine_atk",
            AllAllies,
            AtkPct,
            All,
            attack,
            20_000,
        )),
        (RaidComet { spell, .. }, SkillSp) => {
            push(team("wpn_raid_comet_spell", AllSpell, spell, 20_000))
        }
        (NeverRest { .. }, SkillSp) => state.add(now, 5, 30_000, 100),
        (SweetDeal { .. }, SkillSp) => state.add(now, 3, 30_000, 100),
        (ThermiteCutter { .. }, SkillSp | Link) => state.add(now, 2, 20_000, 0),
        (EdgeOfLightness { .. }, SkillSp) => state.add(now, 3, 20_000, 0),
        (LongHeritage { spell, .. }, SpellAmpToAlly) => {
            push(team("wpn_long_heritage_team", AllSpell, spell, 20_000))
        }
        (Flickers { .. }, AmpReceived(Exact(Pulse))) => state.add(now, 3, 30_000, 100),
        (SolemnPhalanx { spell, .. }, Infliction(..)) if wisdom_stance => push(damage(
            "wpn_type42_solemn_phalanx_self_spell",
            AllSpell,
            spell,
            20_000,
        )),
        (SolemnPhalanx { attack: value, .. }, Vulnerability(filter))
            if wisdom_stance && filter.matches_any_spell() =>
        {
            push(attack("wpn_type42_self_atk", value, 20_000))
        }
        (SolemnPhalanx { burst, .. }, Burst(_)) if !wisdom_stance => {
            push(taken("wpn_type42_burst", AllSpell, burst, 25_000))
        }
        (SolemnPhalanx { vulnerable, .. }, Vulnerability(filter)) if filter.matches_any_spell() => {
            push(taken(
                "wpn_type42_vulnerability",
                AllSpell,
                vulnerable,
                25_000,
            ))
        }
        (MountainBearer { vulnerable, .. }, Vulnerability(Exact(Physical))) if battle => {
            push(personal(
                "wpn_mountain_bearer_vuln_attr",
                AllAttrPct,
                vulnerable,
                15_000,
            ))
        }
        (AmaranthineTassel { arts, .. }, Vulnerability(Exact(Physical))) => push(personal(
            "wpn_amaranthine_arts",
            ArtsIntensity,
            arts,
            20_000,
        )),
        (BeaconOfDuty { team: value, .. }, Vulnerability(Exact(Fire))) => {
            push(team("wpn_beacon_team", Pair(Physical, Fire), value, 30_000))
        }
        (BrigandsCalling { taken: value, .. }, Vulnerability(filter))
            if battle_or_ult && filter.matches_any_spell() =>
        {
            push(taken("wpn_brigands_calling_vuln", AllSpell, value, 20_000))
        }
        (BrigandsCalling { frost, .. }, Infliction(Cryst, _, _)) if battle_or_ult => push(damage(
            "wpn_brigands_calling_cryst",
            Exact(Cryst),
            frost,
            20_000,
        )),
        (JunctionPoint { .. }, Vulnerability(filter)) if combo && filter.matches_any_spell() => {
            state.add(now, 2, 20_000, 0)
        }
        (JunctionPoint { .. }, Infliction(..)) if combo => state.add(now, 2, 20_000, 0),
        (StarOfTomorrow { damage }, Break { .. } | Infliction(..)) => {
            push(team("wpn_star_of_tomorrow_team", All, damage, 20_000))
        }
        (Khravengger { battle: value, .. }, Infliction(Cryst, _, _)) if battle => {
            push(damage("wpn_khravengger_cryst", Exact(Cryst), value, 15_000))
        }
        (Carmine { fire, .. }, Infliction(Fire, _, _)) => push(team(
            "wpn_blessing_of_lustrous_carmine_fire",
            Exact(Fire),
            fire,
            20_000,
        )),
        (LongHeritage { frost, .. }, Infliction(Cryst | Fire, _, _)) if battle => push(damage(
            "wpn_long_heritage_frost",
            Exact(Cryst),
            frost,
            20_000,
        )),
        (EtchFigure { base, per_target }, Infliction(Natural, count, _)) if battle => push(shared(
            "wpn_etch_figure",
            OtherAllies,
            DmgBonus(SkillMask::ALL),
            AllSpell,
            base + per_target * f64::from(count.min(3)),
            15_000,
        )),
        (BeaconOfDuty { damage: value, .. }, Infliction(Fire, _, _)) => push(damage(
            "wpn_beacon_self",
            Pair(Physical, Fire),
            value,
            20_000,
        )),
        (ComplexedIndustry { arts, pulse }, Infliction(Pulse, _, _)) if combo => {
            push(personal("wpn_industry_arts", ArtsIntensity, arts, 15_000));
            push(damage("wpn_industry_pulse", Exact(Pulse), pulse, 15_000));
        }
        (FrigidEventide { .. }, Burst(_)) => {
            let WeaponLocalState::Wind {
                remaining,
                until_ms,
                stacks,
                ready_ms,
            } = state
            else {
                unreachable!()
            };
            if *remaining > 0 && *until_ms > clamp_ms(now) && *ready_ms <= clamp_ms(now) {
                *remaining -= 1;
                *ready_ms = clamp_ms(now + 100);
                stacks.add_stack(4, now, now + 30_000);
            }
        }
        (RaidComet { nature, .. }, Burst(Natural)) => {
            push(damage("wpn_raid_comet_nat", Exact(Natural), nature, 20_000))
        }
        (SweetDeal { spell, .. }, Burst(_)) => {
            push(team("wpn_sweet_deal_spell", AllSpell, spell, 15_000))
        }
        (SufferingsEnd { .. }, Burst(_)) => state.add(now, 4, 25_000, 100),
        (Seeker { .. }, Burst(_)) => state.add(now, 3, 30_000, 100),
        (DetonationUnit { taken: value }, Burst(_)) => {
            push(taken("wpn_detonation_unit", AllSpell, value, 15_000))
        }
        (ArtsIdentifier { damage }, Burst(_) | PhysicalAnomaly) if combo => push(team(
            "wpn_obj_arts_identifier_team",
            Pair(Fire, Pulse),
            damage,
            15_000,
        )),
        (RationalFarewell { attack: value }, Burst(_) | Anomaly(Burning, _)) if combo => {
            push(attack("wpn_rational_farewell", value, 15_000))
        }
        (Wedge { anomaly, .. }, Anomaly(_, _)) if battle => {
            push(damage("wpn_wedge_anomaly", AllSpell, anomaly, 15_000))
        }
        (Living { .. }, Anomaly(_, _)) => state.add(now, 2, 20_000, 100),
        (
            Navigator {
                damage: value,
                crit,
            },
            FieldAnomaly(Frozen | Corrupt, own),
        ) => {
            let factor = if own { 2.0 } else { 1.0 };
            push(damage(
                "wpn_navigator",
                Pair(Cryst, Natural),
                value * factor,
                15_000,
            ));
            push(personal(
                "wpn_navigator_crit",
                CritRate,
                crit * factor,
                15_000,
            ));
        }
        (UmbralTorch { .. }, FieldAnomaly(Burning | Corrupt, _)) => state.add(now, 2, 20_000, 100),
        (
            GrandVision { .. },
            Anomaly(Frozen, _)
            | TargetAttached {
                key: "originium_crystal",
            },
        ) => state.add(now, 1, 20_000, 0),
        (WhiteNightNova { spell, arts }, Anomaly(Burning | Conduct, _)) => {
            push(damage(
                "wpn_white_night_nova_spell",
                AllSpell,
                spell,
                15_000,
            ));
            push(personal(
                "wpn_white_night_nova_arts",
                ArtsIntensity,
                arts,
                15_000,
            ));
        }
        (WildWanderer { damage }, Anomaly(Conduct, _)) => push(team(
            "wpn_wild_wanderer",
            Pair(Physical, Pulse),
            damage,
            15_000,
        )),
        (LunarCalling { attack, .. }, Anomaly(Conduct, _)) => push(shared(
            "wpn_lunar_calling_atk",
            AllAllies,
            AtkPct,
            All,
            attack,
            20_000,
        )),
        (Finchaser { taken: value }, Anomaly(Frozen, _)) if battle => {
            push(taken("wpn_finchaser_30_vuln", Exact(Cryst), value, 15_000))
        }
        (LunarCalling { pulse, .. }, ConsumeInfliction(_)) => push(damage(
            "wpn_lunar_calling_pulse",
            Exact(Pulse),
            pulse,
            20_000,
        )),
        (Velocitous { damage: value }, ConsumeInfliction(n)) => push(damage(
            "wpn_velocitous",
            Exact(Natural),
            value * f64::from(n),
            20_000,
        )),
        (TwelveQuestions { .. }, ConsumeAnomaly(_)) => state.add(now, 2, 20_000, 0),
        (LoneBarge { .. }, ConsumeAnomaly(_)) if battle => state.add(now, 2, 20_000, 100),
        (Razorhorn { attack: value, .. }, ConsumeAnomaly(Frozen)) => {
            push(attack("wpn_razorhorn_atk", value, 15_000))
        }
        (StarryBeach { taken: value }, ConsumeAnomaly(Corrupt)) => {
            push(taken("wpn_starry_beach", AllSpell, value, 25_000))
        }
        (Clannibal { taken: value }, ConsumeAnomaly(kind)) => {
            let element = match kind {
                Frozen => Cryst,
                Burning => Fire,
                Conduct => Pulse,
                Corrupt => Natural,
                ArtsAnomalyKind::NaturalBurst => unreachable!(),
            };
            let WeaponLocalState::Clannibal { ready_ms } = state else {
                unreachable!()
            };
            if ready_ms[element.idx()] <= clamp_ms(now) {
                ready_ms[element.idx()] = clamp_ms(now + 25_000);
                push(taken("wpn_clannibal_vuln", Exact(element), value, 15_000));
            }
        }
        (HeavyBurden { defense }, Control(PhysicalControl::Knockdown, _) | Weaken) => {
            push(personal("wpn_heavy_burden", DefensePct, defense, 15_000))
        }
        (DeliveryGuaranteed { base, per_target }, Control(PhysicalControl::Launch, count))
            if combo =>
        {
            push(team(
                "wpn_delivery_guaranteed_team",
                AllSpell,
                base + per_target * f64::from(count.min(3)),
                15_000,
            ))
        }
        (Aspirant { .. }, Control(PhysicalControl::Launch, _)) => state.add(now, 3, 30_000, 500),
        (SunderingSteel { .. }, PhysicalAnomaly) => state.add(now, 2, 20_000, 100),
        (ChimericJustice { attack: value }, Break { first: true, .. }) => {
            push(attack("wpn_chimeric_justice", value, 15_000))
        }
        (GloriousMemory { .. }, Break { .. })
            if matches!(cast, Some(Battle | Combo | Ultimate)) =>
        {
            state.add(now, 3, 30_000, 500)
        }
        (MountainBearer { on_break, .. }, Break { .. }) if battle => push(personal(
            "wpn_mountain_bearer_break_attr",
            AllAttrPct,
            on_break,
            15_000,
        )),
        (AncientCanal { damage: value }, ConsumeBreak(n)) => push(damage(
            "wpn_ancient_canal",
            Exact(Physical),
            value * f64::from(n),
            20_000,
        )),
        (EminentRepute { base, per_stack }, ConsumeBreak(n)) => {
            let value = base + per_stack * f64::from(n);
            push(shared(
                "wpn_eminent_repute_atk",
                SelfOnly,
                AtkPct,
                All,
                value,
                20_000,
            ));
            push(shared(
                "wpn_eminent_repute_atk",
                OtherAllies,
                AtkPct,
                All,
                value * 0.5,
                20_000,
            ));
        }
        (
            AmaranthineTassel {
                base, per_stack, ..
            },
            Crush(n),
        ) => push(damage(
            "wpn_amaranthine_tassel_phys",
            Exact(Physical),
            base + per_stack * f64::from(n),
            30_000,
        )),
        _ => {}
    }
}
