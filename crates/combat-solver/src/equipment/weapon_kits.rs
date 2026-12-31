use super::hooks::GearBuffBuf;
use super::state::{WeaponLocalState, clamp_ms};
use super::weapons::{AtkTriggerCondition, CompiledWeaponPassive};
use crate::api::{BuffTarget, Elem, ElemFilter};
use crate::operators::{
    ArtsAnomalyKind, AttachmentKind, BuffRequest, BuffStat, HitSkillKind, PhysicalControl,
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
    #[allow(dead_code)] // Endfield 2.0 primitive
    SlotHpLost {
        slot: u8,
        hp_ratio: f64,
        from_enemy: bool,
    },
    SkillSp,
    Link,
    Immobilize,
    Weaken,
    Control(PhysicalControl, u8),
    TargetAttached {
        kind: AttachmentKind,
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
            (_, WeaponEvent::SlotHpLost { .. }) => false,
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

/// Declarative specification for single-buff weapon procs.
#[derive(Clone, Copy)]
struct BuffProcSpec {
    key: &'static str,
    target: BuffTarget,
    stat: BuffStat,
    filter: ElemFilter,
    value: f64,
    dur_ms: u64,
    is_shared: bool,
}

impl BuffProcSpec {
    const fn self_atk(key: &'static str, value: f64, dur_ms: u64) -> Self {
        Self {
            key,
            target: BuffTarget::SelfOnly,
            stat: BuffStat::AtkPct,
            filter: ElemFilter::All,
            value,
            dur_ms,
            is_shared: false,
        }
    }

    const fn self_dmg(key: &'static str, filter: ElemFilter, value: f64, dur_ms: u64) -> Self {
        Self {
            key,
            target: BuffTarget::SelfOnly,
            stat: BuffStat::DmgBonus(SkillMask::ALL),
            filter,
            value,
            dur_ms,
            is_shared: false,
        }
    }

    const fn personal(
        key: &'static str,
        stat: BuffStat,
        filter: ElemFilter,
        value: f64,
        dur_ms: u64,
    ) -> Self {
        Self {
            key,
            target: BuffTarget::SelfOnly,
            stat,
            filter,
            value,
            dur_ms,
            is_shared: false,
        }
    }

    const fn team_dmg(key: &'static str, filter: ElemFilter, value: f64, dur_ms: u64) -> Self {
        Self {
            key,
            target: BuffTarget::AllAllies,
            stat: BuffStat::DmgBonus(SkillMask::ALL),
            filter,
            value,
            dur_ms,
            is_shared: true,
        }
    }

    const fn team_atk(key: &'static str, value: f64, dur_ms: u64) -> Self {
        Self {
            key,
            target: BuffTarget::AllAllies,
            stat: BuffStat::AtkPct,
            filter: ElemFilter::All,
            value,
            dur_ms,
            is_shared: true,
        }
    }

    const fn enemy_vuln(key: &'static str, filter: ElemFilter, value: f64, dur_ms: u64) -> Self {
        Self {
            key,
            target: BuffTarget::Enemy,
            stat: BuffStat::Vuln,
            filter,
            value,
            dur_ms,
            is_shared: true,
        }
    }

    const fn to_request(self) -> BuffRequest {
        if self.is_shared {
            BuffRequest::shared_gear(
                self.key,
                self.target,
                self.stat,
                self.filter,
                self.value,
                self.dur_ms,
            )
        } else {
            BuffRequest::new(
                self.key,
                self.target,
                self.stat,
                self.filter,
                self.value,
                self.dur_ms,
            )
        }
    }
}

#[derive(Clone, Copy)]
struct EventFlags {
    now: u64,
    owner: u8,
    cast: Option<HitSkillKind>,
    wisdom_stance: bool,
}

impl EventFlags {
    #[inline]
    fn battle(self) -> bool {
        self.cast == Some(HitSkillKind::Battle)
    }

    #[inline]
    fn combo(self) -> bool {
        self.cast == Some(HitSkillKind::Combo)
    }

    #[inline]
    fn battle_or_ult(self) -> bool {
        matches!(
            self.cast,
            Some(HitSkillKind::Battle | HitSkillKind::Ultimate)
        )
    }
}

#[inline]
fn emit_spec(out: &mut GearBuffBuf, owner: u8, spec: BuffProcSpec) {
    out.push((owner, spec.to_request()));
}

fn on_cast_event(
    weapon: CompiledWeaponPassive,
    kind: HitSkillKind,
    flags: EventFlags,
    owner_element: Elem,
    elements: impl Iterator<Item = Elem>,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use BuffStat::{ArtsIntensity, AtkPct, DmgBonus};
    use CompiledWeaponPassive::*;
    use Elem::Pulse;
    use ElemFilter::{All, AllSpell, Exact};
    use HitSkillKind::{Battle, Combo, Ultimate};

    if let Some(spec) = match (weapon, kind) {
        (
            ConditionalAtk {
                trigger: AtkTriggerCondition::ComboCast,
                attack,
                dur_ms,
            },
            Combo,
        ) => Some(BuffProcSpec::self_atk(
            "wpn_combo_cast_atk",
            attack,
            u64::from(dur_ms),
        )),
        (Jet { battle, .. }, Battle) => Some(BuffProcSpec::self_dmg(
            "wpn_jet_b",
            AllSpell,
            battle,
            15_000,
        )),
        (Jet { combo, .. }, Combo) => {
            Some(BuffProcSpec::self_dmg("wpn_jet_c", AllSpell, combo, 15_000))
        }
        (Oblivion { ultimate, .. }, Ultimate) => Some(BuffProcSpec::self_dmg(
            "wpn_oblivion_u",
            AllSpell,
            ultimate,
            15_000,
        )),
        (Oblivion { combo, .. }, Combo) => Some(BuffProcSpec::self_dmg(
            "wpn_oblivion_c",
            AllSpell,
            combo,
            15_000,
        )),
        (ForgebornScathe { damage }, Ultimate) => Some(BuffProcSpec::personal(
            "wpn_forgeborn_scathe_norm",
            DmgBonus(SkillMask::ATTACK),
            All,
            damage,
            20_000,
        )),
        (LoneBarge { ultimate, .. }, Ultimate) => Some(BuffProcSpec::personal(
            "wpn_lone_barge_ultimate",
            DmgBonus(SkillMask::BATTLE),
            Exact(Pulse),
            ultimate,
            25_000,
        )),
        (Wedge { battle, .. }, Battle) => Some(BuffProcSpec::self_dmg(
            "wpn_wedge_battle",
            AllSpell,
            battle,
            15_000,
        )),
        _ => Option::None,
    } {
        emit_spec(out, flags.owner, spec);
        return;
    }

    match (weapon, kind) {
        (Stanza { attack }, Ultimate) => {
            for (i, element) in elements.enumerate() {
                if element != owner_element {
                    out.push((
                        flags.owner,
                        BuffRequest::shared_gear(
                            "wpn_stanza",
                            BuffTarget::Slot(i as u8),
                            AtkPct,
                            All,
                            attack,
                            20_000,
                        ),
                    ));
                }
            }
        }
        (HomeLonging { .. }, Combo) => state.add(flags.now, 2, 20_000, 0),
        (CohesiveTraction { .. }, Combo) => state.add(flags.now, 3, 30_000, 0),
        (PhantomPain { .. }, Battle | Combo) => state.add(flags.now, 3, 20_000, 100),
        (JadeVessel { .. }, Ultimate) => state.add(flags.now, 1, 20_000, 0),
        (FrigidEventide { arts, .. }, Battle) => {
            let WeaponLocalState::Wind {
                remaining,
                until_ms,
                ..
            } = state
            else {
                unreachable!()
            };
            *remaining = 4;
            *until_ms = clamp_ms(flags.now + 15_000);
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::personal(
                    "wpn_umbra_of_frigid_eventide_arts",
                    ArtsIntensity,
                    All,
                    arts,
                    15_000,
                ),
            );
        }
        _ => {}
    }
}

fn on_hit_event(
    weapon: CompiledWeaponPassive,
    event: WeaponEvent,
    flags: EventFlags,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use CompiledWeaponPassive::*;
    use HitSkillKind::{Battle, Combo, Ultimate};

    let WeaponEvent::Hit {
        kind,
        final_strike,
        controller,
        cold,
    } = event
    else {
        return;
    };

    if matches!(weapon, Exemplar { .. }) && matches!(kind, Battle | Ultimate) {
        state.add(flags.now, 3, 30_000, 100);
        return;
    }
    let spec = match weapon {
        ConditionalAtk {
            trigger: AtkTriggerCondition::BattleHit,
            attack,
            dur_ms,
        } if kind == Battle => Some(BuffProcSpec::self_atk(
            "wpn_battle_hit_atk",
            attack,
            u64::from(dur_ms),
        )),
        ConditionalAtk {
            trigger: AtkTriggerCondition::FinalStrike,
            attack,
            dur_ms,
        } if final_strike => Some(BuffProcSpec::self_atk(
            "wpn_final_strike_atk",
            attack,
            u64::from(dur_ms),
        )),
        SunderedPrince { attack, .. } if final_strike => Some(BuffProcSpec::self_atk(
            "wpn_sundered_prince",
            attack * if controller { 2.0 } else { 1.0 },
            8_000,
        )),
        GoldenAge { healing, .. } if kind == Combo => Some(BuffProcSpec::personal(
            "wpn_golden_age_heal",
            BuffStat::HealOutput,
            ElemFilter::All,
            healing,
            15_000,
        )),
        Khravengger { combo, .. } if kind == Combo && cold => Some(BuffProcSpec::self_dmg(
            "wpn_khravengger_combo",
            ElemFilter::Exact(Elem::Cryst),
            combo,
            15_000,
        )),
        _ => Option::None,
    };
    if let Some(spec) = spec {
        emit_spec(out, flags.owner, spec);
    }
}

fn on_heal_event(
    weapon: CompiledWeaponPassive,
    recipient: u8,
    combo: bool,
    flags: EventFlags,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use CompiledWeaponPassive::*;
    match weapon {
        GoldenAge { spell, .. } if combo && recipient != flags.owner => {
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::team_dmg("wpn_golden_age_team", ElemFilter::AllSpell, spell, 20_000),
            );
        }
        NightDebut { .. } if recipient != flags.owner => {
            let WeaponLocalState::NightDebut { recipients } = state else {
                unreachable!()
            };
            recipients[recipient as usize].add_stack(4, flags.now, flags.now + 20_000);
        }
        DessertMoment { arts, spell } if combo => {
            out.push((
                flags.owner,
                BuffRequest::shared_gear(
                    "wpn_dessert_arts",
                    BuffTarget::Slot(recipient),
                    BuffStat::ArtsIntensity,
                    ElemFilter::All,
                    arts,
                    20_000,
                ),
            ));
            out.push((
                flags.owner,
                BuffRequest::shared_gear(
                    "wpn_dessert_spell",
                    BuffTarget::Slot(recipient),
                    BuffStat::DmgBonus(SkillMask::ALL),
                    ElemFilter::AllSpell,
                    spell,
                    20_000,
                ),
            ));
        }
        ChivalricVirtues { attack } => {
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::team_atk("wpn_chivalric_virtues_team_atk", attack, 15_000),
            );
        }
        _ => {}
    }
}

fn on_resource_and_status_event(
    weapon: CompiledWeaponPassive,
    event: WeaponEvent,
    flags: EventFlags,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use CompiledWeaponPassive::*;
    use WeaponEvent::*;

    match (weapon, event) {
        (Carmine { attack, .. }, SkillSp) => emit_spec(
            out,
            flags.owner,
            BuffProcSpec::team_atk("wpn_blessing_of_lustrous_carmine_atk", attack, 20_000),
        ),
        (RaidComet { spell, .. }, SkillSp) => emit_spec(
            out,
            flags.owner,
            BuffProcSpec::team_dmg("wpn_raid_comet_spell", ElemFilter::AllSpell, spell, 20_000),
        ),
        (NeverRest { .. }, SkillSp) => state.add(flags.now, 5, 30_000, 100),
        (SweetDeal { .. }, SkillSp) => state.add(flags.now, 3, 30_000, 100),
        (ThermiteCutter { .. }, SkillSp | Link) => state.add(flags.now, 2, 20_000, 0),
        (EdgeOfLightness { .. }, SkillSp) => state.add(flags.now, 3, 20_000, 0),
        (LongHeritage { spell, .. }, SpellAmpToAlly) => emit_spec(
            out,
            flags.owner,
            BuffProcSpec::team_dmg(
                "wpn_long_heritage_team",
                ElemFilter::AllSpell,
                spell,
                20_000,
            ),
        ),
        (Flickers { .. }, AmpReceived(ElemFilter::Exact(Elem::Pulse))) => {
            state.add(flags.now, 3, 30_000, 100);
        }
        (JadeVessel { taken, .. }, Immobilize) => {
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::enemy_vuln("wpn_jade_vessel_vuln", ElemFilter::All, taken, 30_000),
            );
            state.add(flags.now, 1, 20_000, 0);
        }
        (HeavyBurden { defense }, Weaken) => emit_spec(
            out,
            flags.owner,
            BuffProcSpec::personal(
                "wpn_heavy_burden",
                BuffStat::DefensePct,
                ElemFilter::All,
                defense,
                15_000,
            ),
        ),
        (
            GrandVision { .. },
            TargetAttached {
                kind: AttachmentKind::OriginiumCrystal,
            },
        ) => state.add(flags.now, 1, 20_000, 0),
        _ => {}
    }
}

fn on_elemental_event(
    weapon: CompiledWeaponPassive,
    event: WeaponEvent,
    flags: EventFlags,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use ArtsAnomalyKind::{Burning, Conduct, Corrupt, Frozen};
    use BuffStat::{AllAttrPct, ArtsIntensity, CritRate, DmgBonus};
    use CompiledWeaponPassive::*;
    use Elem::{Cryst, Fire, Natural, Physical, Pulse};
    use ElemFilter::{All, AllSpell, Exact, Pair};
    use WeaponEvent::*;

    if let Some(spec) = match (weapon, event) {
        (SolemnPhalanx { spell, .. }, Infliction(..)) if flags.wisdom_stance => {
            Some(BuffProcSpec::self_dmg(
                "wpn_type42_solemn_phalanx_self_spell",
                AllSpell,
                spell,
                20_000,
            ))
        }
        (SolemnPhalanx { attack, .. }, Vulnerability(filter))
            if flags.wisdom_stance && filter.matches_any_spell() =>
        {
            Some(BuffProcSpec::self_atk(
                "wpn_type42_self_atk",
                attack,
                20_000,
            ))
        }
        (SolemnPhalanx { burst, .. }, Burst(_)) if !flags.wisdom_stance => Some(
            BuffProcSpec::enemy_vuln("wpn_type42_burst", AllSpell, burst, 25_000),
        ),
        (SolemnPhalanx { vulnerable, .. }, Vulnerability(filter)) if filter.matches_any_spell() => {
            Some(BuffProcSpec::enemy_vuln(
                "wpn_type42_vulnerability",
                AllSpell,
                vulnerable,
                25_000,
            ))
        }
        (MountainBearer { vulnerable, .. }, Vulnerability(Exact(Physical))) if flags.battle() => {
            Some(BuffProcSpec::personal(
                "wpn_mountain_bearer_vuln_attr",
                AllAttrPct,
                All,
                vulnerable,
                15_000,
            ))
        }
        (AmaranthineTassel { arts, .. }, Vulnerability(Exact(Physical))) => Some(
            BuffProcSpec::personal("wpn_amaranthine_arts", ArtsIntensity, All, arts, 20_000),
        ),
        (BeaconOfDuty { team, .. }, Vulnerability(Exact(Fire))) => Some(BuffProcSpec::team_dmg(
            "wpn_beacon_team",
            Pair(Physical, Fire),
            team,
            30_000,
        )),
        (BrigandsCalling { taken, .. }, Vulnerability(filter))
            if flags.battle_or_ult() && filter.matches_any_spell() =>
        {
            Some(BuffProcSpec::enemy_vuln(
                "wpn_brigands_calling_vuln",
                AllSpell,
                taken,
                20_000,
            ))
        }
        (BrigandsCalling { frost, .. }, Infliction(Cryst, _, _)) if flags.battle_or_ult() => Some(
            BuffProcSpec::self_dmg("wpn_brigands_calling_cryst", Exact(Cryst), frost, 20_000),
        ),
        (StarOfTomorrow { damage }, Infliction(..)) => Some(BuffProcSpec::team_dmg(
            "wpn_star_of_tomorrow_team",
            All,
            damage,
            20_000,
        )),
        (Khravengger { battle, .. }, Infliction(Cryst, _, _)) if flags.battle() => Some(
            BuffProcSpec::self_dmg("wpn_khravengger_cryst", Exact(Cryst), battle, 15_000),
        ),
        (Carmine { fire, .. }, Infliction(Fire, _, _)) => Some(BuffProcSpec::team_dmg(
            "wpn_blessing_of_lustrous_carmine_fire",
            Exact(Fire),
            fire,
            20_000,
        )),
        (LongHeritage { frost, .. }, Infliction(Cryst | Fire, _, _)) if flags.battle() => Some(
            BuffProcSpec::self_dmg("wpn_long_heritage_frost", Exact(Cryst), frost, 20_000),
        ),
        (BeaconOfDuty { damage, .. }, Infliction(Fire, _, _)) => Some(BuffProcSpec::self_dmg(
            "wpn_beacon_self",
            Pair(Physical, Fire),
            damage,
            20_000,
        )),
        (RaidComet { nature, .. }, Burst(Natural)) => Some(BuffProcSpec::self_dmg(
            "wpn_raid_comet_nat",
            Exact(Natural),
            nature,
            20_000,
        )),
        (SweetDeal { spell, .. }, Burst(_)) => Some(BuffProcSpec::team_dmg(
            "wpn_sweet_deal_spell",
            AllSpell,
            spell,
            15_000,
        )),
        (DetonationUnit { taken }, Burst(_)) => Some(BuffProcSpec::enemy_vuln(
            "wpn_detonation_unit",
            AllSpell,
            taken,
            15_000,
        )),
        (ArtsIdentifier { damage }, Burst(_)) if flags.combo() => Some(BuffProcSpec::team_dmg(
            "wpn_obj_arts_identifier_team",
            Pair(Fire, Pulse),
            damage,
            15_000,
        )),
        (RationalFarewell { attack }, Burst(_) | Anomaly(Burning, _)) if flags.combo() => Some(
            BuffProcSpec::self_atk("wpn_rational_farewell", attack, 15_000),
        ),
        (Wedge { anomaly, .. }, Anomaly(_, _)) if flags.battle() => Some(BuffProcSpec::self_dmg(
            "wpn_wedge_anomaly",
            AllSpell,
            anomaly,
            15_000,
        )),
        (WildWanderer { damage }, Anomaly(Conduct, _)) => Some(BuffProcSpec::team_dmg(
            "wpn_wild_wanderer",
            Pair(Physical, Pulse),
            damage,
            15_000,
        )),
        (LunarCalling { attack, .. }, Anomaly(Conduct, _)) => Some(BuffProcSpec::team_atk(
            "wpn_lunar_calling_atk",
            attack,
            20_000,
        )),
        (Finchaser { taken }, Anomaly(Frozen, _)) if flags.battle() => Some(
            BuffProcSpec::enemy_vuln("wpn_finchaser_30_vuln", Exact(Cryst), taken, 15_000),
        ),
        (LunarCalling { pulse, .. }, ConsumeInfliction(_)) => Some(BuffProcSpec::self_dmg(
            "wpn_lunar_calling_pulse",
            Exact(Pulse),
            pulse,
            20_000,
        )),
        (Velocitous { damage }, ConsumeInfliction(n)) => Some(BuffProcSpec::self_dmg(
            "wpn_velocitous",
            Exact(Natural),
            damage * f64::from(n),
            20_000,
        )),
        (Razorhorn { attack, .. }, ConsumeAnomaly(Frozen)) => {
            Some(BuffProcSpec::self_atk("wpn_razorhorn_atk", attack, 15_000))
        }
        (StarryBeach { taken }, ConsumeAnomaly(Corrupt)) => Some(BuffProcSpec::enemy_vuln(
            "wpn_starry_beach",
            AllSpell,
            taken,
            25_000,
        )),
        _ => Option::None,
    } {
        emit_spec(out, flags.owner, spec);
        return;
    }

    match (weapon, event) {
        (JunctionPoint { .. }, Vulnerability(filter))
            if flags.combo() && filter.matches_any_spell() =>
        {
            state.add(flags.now, 2, 20_000, 0);
        }
        (JunctionPoint { .. }, Infliction(..)) if flags.combo() => {
            state.add(flags.now, 2, 20_000, 0);
        }
        (EtchFigure { base, per_target }, Infliction(Natural, count, _)) if flags.battle() => {
            out.push((
                flags.owner,
                BuffRequest::shared_gear(
                    "wpn_etch_figure",
                    BuffTarget::OtherAllies,
                    DmgBonus(SkillMask::ALL),
                    AllSpell,
                    base + per_target * f64::from(count.min(3)),
                    15_000,
                ),
            ));
        }
        (ComplexedIndustry { arts, pulse }, Infliction(Pulse, _, _)) if flags.combo() => {
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::personal("wpn_industry_arts", ArtsIntensity, All, arts, 15_000),
            );
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::self_dmg("wpn_industry_pulse", Exact(Pulse), pulse, 15_000),
            );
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
            if *remaining > 0 && *until_ms > clamp_ms(flags.now) && *ready_ms <= clamp_ms(flags.now)
            {
                *remaining -= 1;
                *ready_ms = clamp_ms(flags.now + 100);
                stacks.add_stack(4, flags.now, flags.now + 30_000);
            }
        }
        (SufferingsEnd { .. }, Burst(_)) => state.add(flags.now, 4, 25_000, 100),
        (Seeker { .. }, Burst(_)) => state.add(flags.now, 3, 30_000, 100),
        (Living { .. }, Anomaly(_, _)) => state.add(flags.now, 2, 20_000, 100),
        (Navigator { damage, crit }, FieldAnomaly(Frozen | Corrupt, own)) => {
            let factor = if own { 2.0 } else { 1.0 };
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::self_dmg(
                    "wpn_navigator",
                    Pair(Cryst, Natural),
                    damage * factor,
                    15_000,
                ),
            );
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::personal("wpn_navigator_crit", CritRate, All, crit * factor, 15_000),
            );
        }
        (UmbralTorch { .. }, FieldAnomaly(Burning | Corrupt, _)) => {
            state.add(flags.now, 2, 20_000, 100);
        }
        (GrandVision { .. }, Anomaly(Frozen, _)) => state.add(flags.now, 1, 20_000, 0),
        (WhiteNightNova { spell, arts }, Anomaly(Burning | Conduct, _)) => {
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::self_dmg("wpn_white_night_nova_spell", AllSpell, spell, 15_000),
            );
            emit_spec(
                out,
                flags.owner,
                BuffProcSpec::personal(
                    "wpn_white_night_nova_arts",
                    ArtsIntensity,
                    All,
                    arts,
                    15_000,
                ),
            );
        }
        (TwelveQuestions { .. }, ConsumeAnomaly(_)) => state.add(flags.now, 2, 20_000, 0),
        (LoneBarge { .. }, ConsumeAnomaly(_)) if flags.battle() => {
            state.add(flags.now, 2, 20_000, 100);
        }
        (Clannibal { taken }, ConsumeAnomaly(kind)) => {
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
            if ready_ms[element.idx()] <= clamp_ms(flags.now) {
                ready_ms[element.idx()] = clamp_ms(flags.now + 25_000);
                emit_spec(
                    out,
                    flags.owner,
                    BuffProcSpec::enemy_vuln("wpn_clannibal_vuln", Exact(element), taken, 15_000),
                );
            }
        }
        _ => {}
    }
}

fn on_physical_event(
    weapon: CompiledWeaponPassive,
    event: WeaponEvent,
    flags: EventFlags,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    use BuffStat::{AllAttrPct, AtkPct, DefensePct};
    use CompiledWeaponPassive::*;
    use Elem::{Fire, Physical, Pulse};
    use ElemFilter::{All, AllSpell, Exact, Pair};
    use HitSkillKind::{Battle, Combo, Ultimate};
    use WeaponEvent::*;

    if let Some(spec) =
        match (weapon, event) {
            (HeavyBurden { defense }, Control(PhysicalControl::Knockdown, _)) => Some(
                BuffProcSpec::personal("wpn_heavy_burden", DefensePct, All, defense, 15_000),
            ),
            (DeliveryGuaranteed { base, per_target }, Control(PhysicalControl::Launch, count))
                if flags.combo() =>
            {
                Some(BuffProcSpec::team_dmg(
                    "wpn_delivery_guaranteed_team",
                    AllSpell,
                    base + per_target * f64::from(count.min(3)),
                    15_000,
                ))
            }
            (ArtsIdentifier { damage }, PhysicalAnomaly) if flags.combo() => {
                Some(BuffProcSpec::team_dmg(
                    "wpn_obj_arts_identifier_team",
                    Pair(Fire, Pulse),
                    damage,
                    15_000,
                ))
            }
            (StarOfTomorrow { damage }, Break { .. }) => Some(BuffProcSpec::team_dmg(
                "wpn_star_of_tomorrow_team",
                All,
                damage,
                20_000,
            )),
            (ChimericJustice { attack }, Break { first: true, .. }) => Some(
                BuffProcSpec::self_atk("wpn_chimeric_justice", attack, 15_000),
            ),
            (MountainBearer { on_break, .. }, Break { .. }) if flags.battle() => {
                Some(BuffProcSpec::personal(
                    "wpn_mountain_bearer_break_attr",
                    AllAttrPct,
                    All,
                    on_break,
                    15_000,
                ))
            }
            (AncientCanal { damage }, ConsumeBreak(n)) => Some(BuffProcSpec::self_dmg(
                "wpn_ancient_canal",
                Exact(Physical),
                damage * f64::from(n),
                20_000,
            )),
            (
                AmaranthineTassel {
                    base, per_stack, ..
                },
                Crush(n),
            ) => Some(BuffProcSpec::self_dmg(
                "wpn_amaranthine_tassel_phys",
                Exact(Physical),
                base + per_stack * f64::from(n),
                30_000,
            )),
            _ => Option::None,
        }
    {
        emit_spec(out, flags.owner, spec);
        return;
    }

    match (weapon, event) {
        (Aspirant { .. }, Control(PhysicalControl::Launch, _)) => {
            state.add(flags.now, 3, 30_000, 500);
        }
        (SunderingSteel { .. }, PhysicalAnomaly) => state.add(flags.now, 2, 20_000, 100),
        (GloriousMemory { .. }, Break { .. })
            if matches!(flags.cast, Some(Battle | Combo | Ultimate)) =>
        {
            state.add(flags.now, 3, 30_000, 500);
        }
        (EminentRepute { base, per_stack }, ConsumeBreak(n)) => {
            let value = base + per_stack * f64::from(n);
            out.push((
                flags.owner,
                BuffRequest::shared_gear(
                    "wpn_eminent_repute_atk",
                    BuffTarget::SelfOnly,
                    AtkPct,
                    All,
                    value,
                    20_000,
                ),
            ));
            out.push((
                flags.owner,
                BuffRequest::shared_gear(
                    "wpn_eminent_repute_atk",
                    BuffTarget::OtherAllies,
                    AtkPct,
                    All,
                    value * 0.5,
                    20_000,
                ),
            ));
        }
        _ => {}
    }
}

pub fn on_weapon_event(
    ctx: WeaponContext<impl Iterator<Item = Elem>>,
    event: WeaponEvent,
    state: &mut WeaponLocalState,
    out: &mut GearBuffBuf,
) {
    let cast = match event {
        WeaponEvent::Anomaly(_, true)
        | WeaponEvent::Infliction(_, _, true)
        | WeaponEvent::Break {
            from_battle: true, ..
        } => Some(HitSkillKind::Battle),
        _ => ctx.cast,
    };
    let flags = EventFlags {
        now: ctx.now,
        owner: ctx.owner,
        cast,
        wisdom_stance: ctx.wisdom_stance,
    };
    match event {
        WeaponEvent::Cast(kind) => on_cast_event(
            ctx.weapon,
            kind,
            flags,
            ctx.element,
            ctx.elements,
            state,
            out,
        ),
        WeaponEvent::Hit { .. } => on_hit_event(ctx.weapon, event, flags, state, out),
        WeaponEvent::Healed { recipient, combo } => {
            on_heal_event(ctx.weapon, recipient, combo, flags, state, out)
        }
        WeaponEvent::SkillSp
        | WeaponEvent::Link
        | WeaponEvent::Immobilize
        | WeaponEvent::Weaken
        | WeaponEvent::TargetAttached { .. }
        | WeaponEvent::SpellAmpToAlly
        | WeaponEvent::AmpReceived(_) => {
            on_resource_and_status_event(ctx.weapon, event, flags, state, out)
        }
        WeaponEvent::Vulnerability(_)
        | WeaponEvent::Infliction(..)
        | WeaponEvent::Burst(_)
        | WeaponEvent::Anomaly(..)
        | WeaponEvent::FieldAnomaly(..)
        | WeaponEvent::ConsumeAnomaly(_)
        | WeaponEvent::ConsumeInfliction(_) => {
            on_elemental_event(ctx.weapon, event, flags, state, out)
        }
        WeaponEvent::Control(..)
        | WeaponEvent::PhysicalAnomaly
        | WeaponEvent::Break { .. }
        | WeaponEvent::ConsumeBreak(_)
        | WeaponEvent::Crush(_) => on_physical_event(ctx.weapon, event, flags, state, out),
        WeaponEvent::SlotHpLost { .. } => {}
    }
}
