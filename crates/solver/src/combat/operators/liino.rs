use crate::combat::api::{
    AttrKey, ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder,
    MoveBlock, MoveEntry, MovePresentation, OperatorId, OperatorKit,
    PaletteExtraMove, ScenarioRequirements, ScopedEffectEmitter, StartView, StateTags, TargetScope,
    TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

const TIMER_MUSIC: u8 = 0;
const TIMER_ATTACK: u8 = 1;

const FORM_CANCEL: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub singing_expires_ms: u64,
    high_song: bool,
    pub toggle_cd_ready_ms: u64,
    pub first_sing_refund_used: bool,
    protection_end: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStartSinging,
    BattleCancelStance,
    ComboEncore,
    UltHighSongStart,
    Music,
    SongAttack,
    FireworksEnd,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    attack_mult: f64,
    song_ms: u64,
    attack_interval: u64,
    music_interval: u64,
    high_interval: u64,
    high_tick: f64,
    heals: [(f64, f64); 4],
    shelter: f64,
    healing_received: f64,
    linger: u64,
    battle_atk_up: f64,
    battle_poise: f64,
    first_sing_sp_refund_milli: i64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ally_sp_refund: f64,
    ult_cd_ms: u64,
    ult_open_mult: f64,
    ult_finale_mult: f64,
    ult_dur_ms: u64,
    ult_atk_up: f64,
    amp_per_will: f64,
    amp_cap: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Liino;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FORM_CANCEL,
        super::DerivedPolicyFormMeta::start("liino_toggle"),
    )];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[(FORM_CANCEL, "liino_cancel")];
    const FORM_ALIASES: &'static [(FormId, &'static [&'static str])] =
        &[(FORM_CANCEL, &["toggle", "cancel", "detonate"])];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let ally_refund = view.talent_val(1, "atb_return", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Pulse),
            battle_mult: 6.0 * bbb["atk_scale"],
            attack_mult: 6.0 * bbb["atk_scale_2"],
            song_ms: (bbb["music_duration"] * 1000.0) as u64,
            attack_interval: (bbb["atk_trigger"] * 1000.0) as u64,
            music_interval: (bbb["music_trigger"] * 1000.0) as u64,
            high_interval: (ubb["ultmusic_trigger"] * 1000.0) as u64,
            high_tick: ubb["atk_scale_3"],
            heals: [
                (bbb["heal_rate"], bbb["heal_value"]),
                (cbb["heal_rate"], cbb["heal_value"]),
                (ubb["ultheal03_rate"], ubb["ultheal03_value"]),
                (ubb["ultheal_rate"], ubb["ultheal_value"]),
            ],
            shelter: -view.talent_val(0, "shelter", 0.0),
            healing_received: view.talent_val(0, "healtaken_rate", 0.0),
            linger: (view.talent_val(0, "shelter_duration", 0.0) * 1000.0) as u64,
            battle_atk_up: bb_val(&bbb, "atk_up", 0.10),
            battle_poise: bb_val(&bbb, "display_poise", 3.0),
            first_sing_sp_refund_milli: if view.potential >= 1 {
                (bb_val(&bbb, "potential_atb_return", 25.0) * 1000.0).round() as i64
            } else {
                0
            },
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: cbb["atk_scale"] + cbb["atk_scale_2"],
            combo_usp: bb_val(&cbb, "usp", 20.0),
            ally_sp_refund: ally_refund,
            ult_cd_ms: view.ult_cd_ms(),
            ult_open_mult: ubb["atk_scale"] * 20.0,
            ult_finale_mult: bb_val(&ubb, "atk_scale_2", 6.4),
            ult_dur_ms: (bb_val(&ubb, "ultmusic_duration", 15.0) * 1000.0).round() as u64,
            ult_atk_up: bb_val(&ubb, "atk_up", 0.10),
            amp_per_will: bb_val(&ubb, "will_up", 0.0004),
            amp_cap: ubb["will_max"],
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Will],
            ..Default::default()
        }
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsAnomalyOrConsumeWhileSinging
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        hash_remain_bucket(state.singing_expires_ms, now_ms, hasher);
        state.high_song.hash(hasher);
        hash_remain_bucket(state.toggle_cd_ready_ms, now_ms, hasher);
        hash_remain_bucket(state.protection_end, now_ms, hasher);
        state.first_sing_refund_used.hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let is_singing = state.singing_expires_ms > view.combat_ms;
        let cd_blocked = view.combat_ms < state.toggle_cd_ready_ms;

        let sing_block = if is_singing {
            Some(MoveBlock::AlreadyInStance { key: "liino_sing" })
        } else if cd_blocked {
            Some(MoveBlock::StanceSwitchCooldown {
                remain_combat_ms: state.toggle_cd_ready_ms - view.combat_ms,
            })
        } else {
            view.sp_block(25_000)
        };
        let mut sing = MoveEntry::battle(25_000, 180, 420, Cue::BattleStartSinging, sing_block);
        sing.mv.tags.insert(StateTags::PRESERVE_CHAIN);

        out.push(sing);

        let cancel_block = if !is_singing {
            Some(MoveBlock::NeedsPriorState { key: "liino_sing" })
        } else if cd_blocked {
            Some(MoveBlock::StanceSwitchCooldown {
                remain_combat_ms: state.toggle_cd_ready_ms - view.combat_ms,
            })
        } else {
            None
        };
        let mut cancel = MoveEntry::battle(0, 0, 260, Cue::BattleCancelStance, cancel_block)
            .with_form(FORM_CANCEL);
        cancel.mv.tags.insert(StateTags::PRESERVE_CHAIN);


        out.push(cancel);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !is_singing {
            Some(MoveBlock::NeedsPriorState { key: "liino_sing" })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::ArtsAnomalyOrConsumeWhileSinging,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            620,
            Cue::ComboEncore,
            combo_block,
        ));

        let ult_block = if state.high_song && state.singing_expires_ms > view.combat_ms {
            Some(MoveBlock::AlreadyInStance {
                key: "liino_high_song",
            })
        } else {
            view.ult_block()
        };
        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            740,
            [(240, Cue::UltHighSongStart)],
            ult_block,
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation::battle("open_sing_atk"),
            FORM_CANCEL => MovePresentation {
                variant_key: Some("liino_cancel"),
                ..MovePresentation::new("liino_cancel", "battle_sub1", "")
            },
            FormId::COMBO => MovePresentation::combo("heal_energy"),
            FormId::ULTIMATE => MovePresentation::ultimate("grant_amp"),
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleStartSinging => {
                if !state.first_sing_refund_used {
                    state.first_sing_refund_used = true;
                    if self.first_sing_sp_refund_milli > 0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: self.first_sing_sp_refund_milli,
                        });
                    }
                }
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.battle_poise,
                );
                hit.hit_segments = 6;
                fx.emit(WorldEffect::DealHit(hit));
                state.singing_expires_ms = view.combat_ms + self.song_ms;
                state.high_song = false;
                state.toggle_cd_ready_ms = view.combat_ms + 2200;
                self.protect(state, view, self.song_ms, fx);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk(
                    "liino_team_atk",
                    self.battle_atk_up,
                    self.song_ms,
                )));
                fx.schedule_named_passive_cue(TIMER_MUSIC, self.music_interval, Cue::Music);
                fx.schedule_named_passive_cue(TIMER_ATTACK, self.attack_interval, Cue::SongAttack);
            }
            Cue::SongAttack => {
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.attack_mult,
                    HitSkillKind::Battle,
                    "liino_song_attack",
                    0.0,
                );
                hit.hit_segments = 6;
                fx.emit(WorldEffect::DealHit(hit));
                if view.combat_ms + self.attack_interval <= state.singing_expires_ms {
                    fx.schedule_named_passive_cue(
                        TIMER_ATTACK,
                        self.attack_interval,
                        Cue::SongAttack,
                    );
                }
            }
            Cue::Music => {
                let high = state.high_song;
                let end = state.singing_expires_ms;
                let interval = if high {
                    self.high_interval
                } else {
                    self.music_interval
                };
                if high {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.high_tick,
                        HitSkillKind::Ultimate,
                        "liino_high_note",
                        0.0,
                    )));
                }
                self.heal(if high { 3 } else { 0 }, 1.0, view, fx);
                if view.combat_ms + interval <= end {
                    fx.schedule_named_passive_cue(TIMER_MUSIC, interval, Cue::Music);
                } else if high {
                    state.high_song = false;
                    let mut hit = HitOrder::new(
                        Elem::Pulse,
                        self.high_tick * 3.0,
                        HitSkillKind::Ultimate,
                        "liino_ult_finale",
                        0.0,
                    );
                    hit.finishes_ultimate = true;
                    fx.emit(WorldEffect::DealHit(hit));
                    self.heal(3, 3.0, view, fx);
                }
            }
            Cue::BattleCancelStance => {
                state.singing_expires_ms = 0;
                state.high_song = false;
                state.toggle_cd_ready_ms = view.combat_ms + 1600;
                fx.cancel_named_cue(TIMER_ATTACK);
                fx.cancel_named_cue(TIMER_MUSIC);
                for key in ["liino_team_atk", "liino_ult_nat_amp", "liino_ult_pulse_amp"] {
                    fx.emit(WorldEffect::RemoveBuff { key });
                }
                self.protect(state, view, 0, fx);
                fx.emit(WorldEffect::CloseComboOpportunity);
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: view.combat_ms,
                });
            }
            Cue::ComboEncore => {
                if self.ally_sp_refund > 0.0 {
                    let mask = (1u8 << (Elem::Pulse as u8)) | (1u8 << (Elem::Natural as u8));
                    fx.emit(WorldEffect::ArmOneShotAllySpRefund {
                        elem_mask: mask,
                        min_cost_milli: 25_000,
                        refund_milli: (self.ally_sp_refund * 1000.0).round() as i64,
                        dur_combat_ms: 30_000,
                    });
                }
                self.heal(1, 1.0, view, fx);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHighSongStart => {
                fx.cancel_named_cue(TIMER_ATTACK);
                fx.emit(WorldEffect::RemoveBuff {
                    key: "liino_team_atk",
                });
                self.heal(2, 1.0, view, fx);
                self.protect(state, view, self.ult_dur_ms, fx);
                let until = view.combat_ms + self.ult_dur_ms;
                state.high_song = true;
                state.singing_expires_ms = until;
                fx.emit(WorldEffect::LockSelfEnergyGain {
                    until_combat_ms: until,
                });
                let amp_v = ((view.runtime_will as f64) * self.amp_per_will).min(self.amp_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk(
                    "liino_team_atk",
                    self.ult_atk_up,
                    self.ult_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "liino_ult_pulse_amp",
                    ElemFilter::Exact(Elem::Pulse),
                    amp_v,
                    self.ult_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "liino_ult_nat_amp",
                    ElemFilter::Exact(Elem::Natural),
                    amp_v,
                    self.ult_dur_ms,
                )));
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_open_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    0.0,
                );
                hit.hit_segments = 20;
                fx.emit(WorldEffect::DealHit(hit));
                fx.schedule_cue(420, Cue::FireworksEnd);
                fx.schedule_named_passive_cue(TIMER_MUSIC, self.high_interval, Cue::Music);
            }
            Cue::FireworksEnd => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_finale_mult,
                    HitSkillKind::Ultimate,
                    "liino_fireworks",
                    20.0,
                )));
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    duration: None,
                    enh_rate: 1.0,
                    level: 1,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
            }
        }
    }
    fn incoming_modifiers(
        &self,
        state: &State,
        now: u64,
        _recipient: bool,
        m: &mut super::IncomingModifiers,
    ) {
        if state.protection_end > now {
            m.healing_received += self.healing_received;
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let is_singing = state.singing_expires_ms > view.combat_ms;
        if !is_singing {
            return;
        }
        match *fact {
            CombatFact::ArtsAnomalyApplied {
                kind:
                    ArtsAnomalyKind::Burning
                    | ArtsAnomalyKind::Conduct
                    | ArtsAnomalyKind::Frozen
                    | ArtsAnomalyKind::Corrupt,
                ..
            }
            | CombatFact::ArtsAnomalyConsumed { .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::ArtsAnomalyOrConsumeWhileSinging,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Pulse),
                });
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.high_song && state.singing_expires_ms > view.combat_ms {
            let rem = (state.singing_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "liino_high_song".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.ult_dur_ms as f64 / 1000.0),
                value: None,
            });
        } else if state.singing_expires_ms > view.combat_ms {
            let rem = (state.singing_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "liino_sing".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(60.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "liino_toggle".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "liino_cancel",
            variant_key: "liino_cancel",
            cue_hint_key: "free_followup",
        });
    }
}

impl Kit {
    fn protect(
        &self,
        state: &mut State,
        view: WorldView<'_>,
        duration: u64,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        if self.shelter > 0.0 {
            state.protection_end = view.combat_ms + duration + self.linger;
            fx.emit(WorldEffect::RemoveBuff {
                key: "liino_shelter",
            });
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                "liino_shelter",
                super::BuffTarget::AllAllies,
                super::BuffStat::DmgReduction,
                ElemFilter::All,
                self.shelter,
                duration + self.linger,
            )));
        }
    }
    fn heal(
        &self,
        idx: usize,
        mult: f64,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let (base, scale) = self.heals[idx];
        fx.emit(WorldEffect::Heal {
            target: if idx == 1 {
                super::HealTarget::Controller
            } else {
                super::HealTarget::Team
            },
            amount: mult * (base + scale * f64::from(view.runtime_agi)),
            extra_ratio: 0.0,
            source: match idx {
                0 => super::HitSkillKind::Battle,
                1 => super::HitSkillKind::Combo,
                _ => super::HitSkillKind::Ultimate,
            },
        });
    }
}
