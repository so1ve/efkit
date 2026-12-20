use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CompileView, CompiledSkillLabels, ContractList,
    DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder,
    LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView,
    WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleFire,
    ComboCheer,
    UltPulse(u8),
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_base_atb: f64,
    combo_usp: f64,
    wisd_per10: f64,
    wisd_cap: f64,
    ult_cd_ms: u64,
    ult_pulses: [f64; 3],
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Akekuri;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let per10 = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("sub_ratio"))
            .copied()
            .unwrap_or(0.0);
        let cap = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("max_ratio"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 3.2),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.8),
            combo_base_atb: bb_val(&cbb, "atb", 7.5),
            combo_usp: bb_val(&cbb, "usp", 5.0),
            wisd_per10: per10,
            wisd_cap: cap,
            ult_cd_ms: view.ult_cd_ms(),
            ult_pulses: [
                bb_val(&ubb, "atb_1", 26.0),
                bb_val(&ubb, "atb_2", 27.0),
                bb_val(&ubb, "atb_3", 27.0),
            ],
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            260,
            740,
            Cue::BattleFire,
            view.sp_block_reason(100_000),
        );
        battle.cue_hint = "满1格挂火";
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("快闪冲击尚在冷却中")
        } else if !view.target_staggered {
            Some("需目标处于失衡状态触发快闪冲击")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            false,
            240,
            640,
            Cue::ComboCheer,
            combo_block,
        );
        combo.cue_hint = "失衡亮起回技";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1150,
            900,
            [
                (160, Cue::UltPulse(0)),
                (480, Cue::UltPulse(1)),
                (800, Cue::UltPulse(2)),
            ],
            view.ult_block_reason(),
        );
        ult.cue_hint = "三段回技力";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleFire => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboCheer => {
                let ratio = if self.wisd_per10 > 0.0 {
                    (((view.runtime_wisd / 10) as f64) * self.wisd_per10).min(self.wisd_cap)
                } else {
                    0.0
                };
                let sp_gain = (self.combo_base_atb * (1.0 + ratio) * 10.0).round() / 10.0;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    5.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (sp_gain * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPulse(idx) => {
                if idx == 0 && self.potential >= 3 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                        key: "akekuri_ult_team_atk",
                        label: "秋栗潜能全队攻刃",
                        kind: BuffKind::TeamAtk,
                        elem_filter: ElemFilter::All,
                        value: 0.10,
                        dur_combat_ms: 8_000,
                        triggers_changxi: false,
                        triggers_spell_vuln_wpn: false,
                        triggers_phys_vuln_wpn_from_battle: None,
                    }));
                }
                let pulse = self.ult_pulses[idx as usize];
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (pulse * 1000.0).round() as i64,
                });
            }
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Fire,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Ultimate,
            net_sp_gain_milli: 80_000,
        });
    }
}
