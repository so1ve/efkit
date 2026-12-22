use crate::combat::api::{ComboTriggerKind, AttrKey, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView,
    DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile,
    LocalMoveBuilder, MoveBlock, MoveDescriptor, MoveTacticalRole, OperatorId, OperatorKit,
    PaletteExtraMove, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect,
    WorldView, hash_remain_bucket,
};

const TIMER_HIGH_SONG: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub singing_expires_ms: u64,
    pub high_song_expires_ms: u64,
    pub toggle_cd_ready_ms: u64,
    pub first_sing_refund_used: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStartSinging,
    BattleCancelStance,
    ComboEncore,
    UltHighSongStart,
    UltHighSongFinale,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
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
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let ally_refund = view.talent_val(1, "atb_return", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Pulse),
            battle_mult: bb_val(&bbb, "display_atk_scale", 2.4),
            battle_atk_up: bb_val(&bbb, "atk_up", 0.10),
            battle_poise: bb_val(&bbb, "display_poise", 3.0),
            first_sing_sp_refund_milli: if view.potential >= 1 {
                (bb_val(&bbb, "potential_atb_return", 25.0) * 1000.0).round() as i64
            } else {
                0
            },
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.6),
            combo_usp: bb_val(&cbb, "usp", 20.0),
            ally_sp_refund: ally_refund,
            ult_cd_ms: view.ult_cd_ms(),
            ult_open_mult: bb_val(&ubb, "display_atk_scale", 3.2),
            ult_finale_mult: bb_val(&ubb, "atk_scale_2", 6.4),
            ult_dur_ms: (bb_val(&ubb, "ultmusic_duration", 15.0) * 1000.0).round() as u64,
            ult_atk_up: bb_val(&ubb, "atk_up", 0.10),
            amp_per_will: bb_val(&ubb, "will_up", 0.0004),
            amp_cap: bb_val(&ubb, "will_max", 0.60)
                * if view.potential >= 5 { 1.2 } else { 1.0 },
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

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::ArtsAnomalyOrConsumeWhileSinging
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        hash_remain_bucket(state.high_song_expires_ms, now_ms, hasher);
        hash_remain_bucket(state.toggle_cd_ready_ms, now_ms, hasher);
        state.first_sing_refund_used.hash(hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let is_singing = state.singing_expires_ms > view.combat_ms
            || state.high_song_expires_ms > view.combat_ms;
        let cd_blocked = view.combat_ms < state.toggle_cd_ready_ms;

        let sing_block = if is_singing {
            Some(MoveBlock::AlreadyInStance {
                key: "liino_sing",
            })
        } else if cd_blocked {
            Some(MoveBlock::StanceSwitchCooldown {
                remain_combat_ms: state.toggle_cd_ready_ms - view.combat_ms,
            })
        } else {
            view.sp_block(25_000)
        };
        let mut sing = MoveDescriptor::battle(
            "battle",
            "battle",
            25_000,
            180,
            420,
            Cue::BattleStartSinging,
            sing_block,
        );
        sing.preserves_controller_chain = true;
        sing.cue_hint_key = "open_sing_atk";
        sing.tactical_role = MoveTacticalRole::OpeningSetup {
            priority: 1,
            active: is_singing,
        };
        out.push(sing);

        let cancel_block = if !is_singing {
            Some(MoveBlock::NeedsPriorState {
                key: "liino_sing",
            })
        } else if cd_blocked {
            Some(MoveBlock::StanceSwitchCooldown {
                remain_combat_ms: state.toggle_cd_ready_ms - view.combat_ms,
            })
        } else {
            None
        };
        let mut cancel = MoveDescriptor::battle(
            "liino_cancel",
            "liino_cancel",
            0,
            120,
            260,
            Cue::BattleCancelStance,
            cancel_block,
        );
        cancel.icon_kind = "battle_sub1";
        cancel.preserves_controller_chain = true;
        cancel.cue_hint_key = "";
        cancel.variant_key = Some("liino_cancel");
        cancel.derived_policy_key = Some("liino_toggle");
        cancel.ergonomics_cost = 24;
        out.push(cancel);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !is_singing {
            Some(MoveBlock::NeedsPriorState {
                key: "liino_sing",
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::ArtsAnomalyOrConsumeWhileSinging,
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            620,
            Cue::ComboEncore,
            combo_block,
        );
        combo.cue_hint_key = "heal_energy";
        out.push(combo);

        let ult_block = if state.high_song_expires_ms > view.combat_ms {
            Some(MoveBlock::AlreadyInStance {
                key: "liino_high_song",
            })
        } else {
            view.ult_block()
        };
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1300,
            740,
            [(240, Cue::UltHighSongStart)],
            ult_block,
        );
        ult.cue_hint_key = "grant_amp";
        out.push(ult);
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
                state.singing_expires_ms = view.combat_ms + 60_000;
                state.high_song_expires_ms = 0;
                state.toggle_cd_ready_ms = view.combat_ms + 2200;
                fx.cancel_named_cue(TIMER_HIGH_SONG);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_atk(
                    "liino_team_atk",
                    self.battle_atk_up,
                    60_000,
                )));
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: false,
                    target_controller_only: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.battle_poise,
                )));
            }
            Cue::BattleCancelStance => {
                // Early 高歌 exit forfeits its natural finale and unlocks energy gain!
                state.singing_expires_ms = 0;
                state.high_song_expires_ms = 0;
                state.toggle_cd_ready_ms = view.combat_ms + 1600;
                fx.cancel_named_cue(TIMER_HIGH_SONG);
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
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: true,
                    target_controller_only: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltHighSongStart => {
                let until = view.combat_ms + self.ult_dur_ms;
                state.high_song_expires_ms = until;
                state.singing_expires_ms = 0;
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
                fx.emit(WorldEffect::TriggerHealProc {
                    is_combo: false,
                    target_controller_only: false,
                });
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: 10_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_open_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    10.0,
                )));
                fx.schedule_named_passive_cue(TIMER_HIGH_SONG, self.ult_dur_ms, Cue::UltHighSongFinale);
            }
            Cue::UltHighSongFinale => {
                if state.high_song_expires_ms > 0 {
                    state.high_song_expires_ms = 0;
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.ult_finale_mult,
                        HitSkillKind::Ultimate,
                        "liino_ult_finale",
                        10.0,
                    )));
                }
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let is_singing = state.singing_expires_ms > view.combat_ms
            || state.high_song_expires_ms > view.combat_ms;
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
            | CombatFact::ArtsInflictionConsumed { .. }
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

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.high_song_expires_ms > view.combat_ms {
            let rem = (state.high_song_expires_ms - view.combat_ms) as f64 / 1000.0;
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
