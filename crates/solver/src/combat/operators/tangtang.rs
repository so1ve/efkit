use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveDescriptor,
    MoveTacticalRole, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope,
    TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub vortices: u8,
    pub vortex_expires_ms: u64,
    pub graphic_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleTornado,
    ComboVortex,
    UltOpenField,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    water_mult: f64,
    tornado_mult: f64,
    sp_return_1: f64,
    sp_return_2: f64,
    vuln_1: f64,
    vuln_2: f64,
    vuln_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    vortex_dur_ms: u64,
    ult_cd_ms: u64,
    ult_field_mult: f64,
    natural_wave_mult: f64,
    plunge_wave_mult: f64,
    plunge_poise: f64,
    graphic_dur_ms: u64,
    plunge_tornado_scale: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Tangtang;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let talent_wave_up = view.talent_val(1, "dmg_up_water_ult", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            water_mult: bb_val(&bbb, "display_atk_scale1", 1.8),
            tornado_mult: bb_val(&bbb, "display_atk_scale2", 3.0),
            sp_return_1: bb_val(&bbb, "atb_return", 20.0),
            sp_return_2: bb_val(&bbb, "atb_return_02", 40.0)
                + if view.potential >= 1 { 10.0 } else { 0.0 },
            vuln_1: bb_val(&bbb, "rate_spellvulnerable", 0.05),
            vuln_2: bb_val(&bbb, "rate_spellvulnerable_02", 0.10),
            vuln_dur_ms: (bb_val(&bbb, "duration_spellvulnerable", 15.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 2.4),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            vortex_dur_ms: (bb_val(&cbb, "duration_water", 30.0) * 1000.0).round() as u64,
            ult_cd_ms: view.ult_cd_ms(),
            ult_field_mult: bb_val(&ubb, "display_atk_scale", 3.2),
            natural_wave_mult: bb_val(&ubb, "atk_scale_2", 4.0),
            plunge_wave_mult: bb_val(&ubb, "atk_scale_3", 7.0),
            plunge_poise: bb_val(&ubb, "poise3", 20.0),
            graphic_dur_ms: (bb_val(&ubb, "display_duration", 4.0) * 1000.0).round() as u64,
            plunge_tornado_scale: if view.potential >= 5 {
                2.4
            } else {
                1.0 + talent_wave_up
            },
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::CrystInflictOrSpellBurst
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
        let live_vortices = if state.vortex_expires_ms > now_ms {
            state.vortices
        } else {
            0
        };
        live_vortices.hash(hasher);
        hash_remain_bucket(state.vortex_expires_ms, now_ms, hasher);
        hash_remain_bucket(state.graphic_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let live_vortex = if state.vortex_expires_ms > view.combat_ms {
            state.vortices
        } else {
            0
        };
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            340,
            920,
            Cue::BattleTornado,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = if live_vortex >= 2 {
            "two_vortex_sp"
        } else if live_vortex == 1 {
            "one_vortex_sp"
        } else {
            "inflict_cryst"
        };
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Cryst);
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::CrystInflictOrSpellBurst, 0);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            280,
            780,
            Cue::ComboVortex,
            combo_block,
        );
        combo.cue_hint_key = "spawn_vortex";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1250,
            820,
            [(240, Cue::UltOpenField)],
            view.ult_block(),
        );
        ult.cue_hint_key = "";
        ult.tactical_role = MoveTacticalRole::PlungeEnabler;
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
            Cue::BattleTornado => {
                let v_cnt = if state.vortex_expires_ms > view.combat_ms {
                    state.vortices
                } else {
                    0
                };
                state.vortices = 0;
                state.vortex_expires_ms = 0;

                let p3 = if self.potential >= 3 { 1.1 } else { 1.0 };
                let mult = (self.water_mult + (1.0 + v_cnt as f64) * self.tornado_mult) * p3;
                if v_cnt > 0 {
                    let refund = if v_cnt >= 2 {
                        self.sp_return_2
                    } else {
                        self.sp_return_1
                    };
                    fx.emit(WorldEffect::RefundCastSp {
                        sp_milli: (refund * 1000.0).round() as i64,
                    });
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "tangtang_spell_vuln",
                        ElemFilter::AllSpell,
                        if v_cnt >= 2 { self.vuln_2 } else { self.vuln_1 },
                        self.vuln_dur_ms,
                    )));
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::Aoe,
                });
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                );
                hit.hit_segments = 1 + v_cnt;
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboVortex => {
                let cur = if state.vortex_expires_ms > view.combat_ms {
                    state.vortices
                } else {
                    0
                };
                state.vortices = (cur + 1).min(2);
                state.vortex_expires_ms = view.combat_ms + self.vortex_dur_ms;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltOpenField => {
                state.graphic_expires_ms = view.combat_ms + self.graphic_dur_ms;

                fx.emit(WorldEffect::OpenField {
                    key: "water_field",
                    visual_tag: "water_field",
                    dur_combat_ms: self.graphic_dur_ms,
                    consume_on_plunge: true,
                });
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 3000,
                    slow_ms: 0,
                });
                let mut field_hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_field_mult,
                    HitSkillKind::Ultimate,
                    "tangtang_ult_field",
                    0.0,
                );
                field_hit.hit_segments = 4;
                fx.emit(WorldEffect::DealHit(field_hit));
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
        match *fact {
            CombatFact::ArtsInflictionApplied {
                elem: Elem::Cryst, ..
            }
            | CombatFact::SpellBurstTriggered { .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::CrystInflictOrSpellBurst,
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(Elem::Cryst),
                });
            }
            CombatFact::PlungeImpact {
                consumed_field_key, ..
            } => {
                if (consumed_field_key == Some("water_field") || view.has_field("water_field"))
                    && state.graphic_expires_ms > 0
                {
                    state.graphic_expires_ms = 0;
                    fx.emit(WorldEffect::CloseField { key: "water_field" });
                    let v_cnt = if state.vortex_expires_ms > view.combat_ms {
                        state.vortices
                    } else {
                        0
                    };
                    state.vortices = 0;
                    state.vortex_expires_ms = 0;

                    let p3 = if self.potential >= 3 { 1.1 } else { 1.0 };
                    let tornado_m = (1.0 + v_cnt as f64)
                        * self.tornado_mult
                        * p3
                        * self.plunge_tornado_scale;
                    if v_cnt >= 1 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                            "tangtang_spell_vuln",
                            ElemFilter::AllSpell,
                            if v_cnt >= 2 { self.vuln_2 } else { self.vuln_1 },
                            self.vuln_dur_ms,
                        )));
                    }
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Cryst,
                        from_battle: false,
                        scope: TargetScope::Single,
                    });
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Cryst,
                        self.plunge_wave_mult,
                        HitSkillKind::Ultimate,
                        "tangtang_ult_plunge_wave",
                        self.plunge_poise,
                    )));
                    // Per official talent 呼风唤浪 & 踏潮卷浪！: water tornadoes deal Battle skill damage.
                    let mut tornado_hit = HitOrder::new(
                        Elem::Cryst,
                        tornado_m,
                        HitSkillKind::Battle,
                        "tangtang_plunge_tornado",
                        0.0,
                    );
                    tornado_hit.hit_segments = 1 + v_cnt;
                    fx.emit(WorldEffect::DealHit(tornado_hit));
                }
            }
            CombatFact::FieldExpired {
                owner_slot,
                key: "water_field",
            } if owner_slot == view.my_slot && state.graphic_expires_ms > 0 => {
                state.graphic_expires_ms = 0;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.natural_wave_mult,
                    HitSkillKind::Ultimate,
                    "tangtang_ult_wave",
                    15.0,
                )));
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
        if state.vortices > 0 && state.vortex_expires_ms > view.combat_ms {
            let rem = (state.vortex_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "tangtang_vortex".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(state.vortices),
                max_stacks: Some(2),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.vortex_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
        if view.has_field("water_field") && state.graphic_expires_ms > view.combat_ms {
            let rem = (state.graphic_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "water_field".to_string(),
                icon_slot: "ultimate".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.graphic_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "tangtang_plunge".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }
}
