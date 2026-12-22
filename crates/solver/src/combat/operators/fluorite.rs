use crate::combat::api::{DerivedPolicyMeta, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillLabel, SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, CompileView, CompiledSkillLabels, DefaultRoleClass, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit,
    ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
};

const TIMER_BOMB: u8 = 0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub bomb_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStickBomb,
    BombNaturalExplode,
    ComboSnipe,
    UltBarrage,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_replace_label: SkillLabel,
    battle_attach_label: SkillLabel,
    battle_explode_label: SkillLabel,
    attack_chain: AttackChainSpec,
    bomb_mult: f64,
    bomb_dur_ms: u64,
    slow_dmg_bonus: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    boom_bonus: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Fluorite;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let slow_bonus = view.talent_val(0, "dmg_up", 0.0);

        Self {
            skills: view.skill_labels(),
            battle_replace_label: view.battle_sub("替换引爆"),
            battle_attach_label: view.battle_sub("挂载"),
            battle_explode_label: view.battle_sub("起爆"),
            attack_chain: view.standard_attack_chain(Elem::Natural),
            bomb_mult: bb_val(&bbb, "atk_scale", 4.2),
            bomb_dur_ms: ((bb_val(&bbb, "duration", 3.0) + 1.0) * 1000.0).round() as u64,
            slow_dmg_bonus: slow_bonus,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.8),
            combo_atb: bb_val(&cbb, "atb", 10.0),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale1", 2.5)
                + bb_val(&ubb, "atk_scale2", 2.5)
                + bb_val(&ubb, "atk_scale3", 2.5)
                + bb_val(&ubb, "atk_scale4", 2.5),
            boom_bonus: bb_val(&ubb, "boom_up", 0.30),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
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
        hash_remain_bucket(state.bomb_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveDescriptor::battle(
            "battle",
            self.skills.battle,
            100_000,
            260,
            740,
            Cue::BattleStickBomb,
            view.sp_block(100_000),
        );
        battle.cue_hint = "挂减速炸弹";
        out.push(battle);

        let can_combo = matches!(view.target_inflict_elem, Some(Elem::Cryst | Elem::Natural))
            && view.target_inflict_stacks >= 2;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "免费赠礼尚在冷却中",
            })
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                hint: "需目标带有2层以上寒冷或自然附着触发免费赠礼",
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboSnipe,
            combo_block,
        );
        combo.consumes_combo_prompt = false;
        combo.cue_hint = "补1层附着";
        combo.visual_tag = "inflict";
        combo.elem_hint = view.target_inflict_elem;
        out.push(combo);

        let bomb_live = state.bomb_expires_ms > view.combat_ms;
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            880,
            [(300, Cue::UltBarrage)],
            view.ult_block(),
        );
        if bomb_live {
            ult.cue_hint = "提前引爆炸弹";
            ult.derived_policy_key = Some("fluorite_early_bomb");
        } else {
            ult.cue_hint = "四连补附着";
        }
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        let slow_bonus = if view.target_slowed {
            self.slow_dmg_bonus
        } else {
            0.0
        };
        match cue {
            Cue::BattleStickBomb => {
                // Single bomb ownership: close previous bomb if still ticking
                if state.bomb_expires_ms > view.combat_ms {
                    fx.cancel_named_cue(TIMER_BOMB);
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Natural,
                        from_battle: true,
                        scope: TargetScope::Aoe,
                    });
                    let mut hit = HitOrder::new(
                        Elem::Natural,
                        self.bomb_mult,
                        HitSkillKind::Battle,
                        self.battle_replace_label,
                        10.0,
                    );
                    hit.extra_dmg_bonus = slow_bonus;
                    fx.emit(WorldEffect::DealHit(hit));
                }
                state.bomb_expires_ms = view.combat_ms + self.bomb_dur_ms;
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 0,
                    slow_ms: 6_000,
                });
                let mut attach = HitOrder::new(
                    Elem::Natural,
                    0.4,
                    HitSkillKind::Battle,
                    self.battle_attach_label,
                    0.0,
                );
                attach.extra_dmg_bonus = self.slow_dmg_bonus;
                fx.emit(WorldEffect::DealHit(attach));
                fx.schedule_named_cue(TIMER_BOMB, self.bomb_dur_ms, Cue::BombNaturalExplode);
            }
            Cue::BombNaturalExplode => {
                if state.bomb_expires_ms > 0 {
                    state.bomb_expires_ms = 0;
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Natural,
                        from_battle: true,
                        scope: TargetScope::Aoe,
                    });
                    let mut hit = HitOrder::new(
                        Elem::Natural,
                        self.bomb_mult,
                        HitSkillKind::Battle,
                        self.battle_explode_label,
                        10.0,
                    );
                    hit.extra_dmg_bonus = slow_bonus;
                    fx.emit(WorldEffect::DealHit(hit));
                }
            }
            Cue::ComboSnipe => {
                let elem = if view.target_inflict_elem == Some(Elem::Cryst) {
                    Elem::Cryst
                } else {
                    Elem::Natural
                };
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                );
                hit.extra_dmg_bonus = slow_bonus;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltBarrage => {
                let mut mult = self.ult_mult;
                if state.bomb_expires_ms > view.combat_ms {
                    state.bomb_expires_ms = 0;
                    fx.cancel_named_cue(TIMER_BOMB);
                    mult += self.bomb_mult * (1.0 + self.boom_bonus);
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Natural,
                        from_battle: false,
                        scope: TargetScope::Aoe,
                    });
                }
                if let Some(elem @ (Elem::Cryst | Elem::Natural)) = view.target_inflict_elem
                    && view.target_inflict_stacks >= 2
                {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem,
                        from_battle: false,
                        scope: TargetScope::Single,
                    });
                }
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                );
                hit.hit_segments = 4;
                hit.is_anchor_payoff = true;
                hit.extra_dmg_bonus = slow_bonus;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.bomb_expires_ms > view.combat_ms {
            let rem = (state.bomb_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Natural,
                label: "黏弹".to_string(),
                value_text: format!("{rem:.1}s"),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: Some(rem),
                total_sec: Some(self.bomb_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "fluorite_early_bomb".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 大招提前引爆黏附炸弹", Self::OP.zh_name()),
            detail: "小惊喜倒计时结束前施放巅峰闹剧提前引爆，获得 +30% 爆炸伤害并立即施加自然附着。".to_string(),
        });
    }
}
