use super::stepper::SchedulerCtx;
use crate::combat::api::DefenseSupportKind;
use crate::combat::engine::observers::SimSink;
use crate::combat::engine::reactions::on_heal_proc_gear_hooks;
use crate::combat::engine::world::WorldState;
use crate::combat::equipment::hooks::{SupportEffect, SupportEvent};
use crate::combat::operators::{BuffStat, CombatFact, HitSkillKind};

pub(super) struct Heal {
    pub healer: usize,
    pub recipient: usize,
    pub amount: f64,
    pub source: Option<HitSkillKind>,
}

impl SchedulerCtx<'_> {
    pub(super) fn heal<S: SimSink>(
        &self,
        world: &mut WorldState,
        heal: Heal,
        facts: &mut crate::combat::operators::FactList,
        sink: &mut S,
    ) {
        let Heal {
            healer,
            recipient,
            amount,
            source,
        } = heal;
        if amount <= 0.0 {
            return;
        }
        let missing = world.health(recipient).missing_hp;
        let was_full = missing == 0.0;
        if !was_full {
            let panel = &self.squad[healer].panel;
            let output = panel.report.heal_output_bonus
                + world.stat_bonus(healer, BuffStat::HealOutput)
                + panel.weapon_passive.heal_output_bonus(source);
            let received = world
                .incoming_modifiers(self.squad, recipient)
                .healing_received
                + self.squad[recipient].panel.report.heal_taken_bonus;
            let health = world.health_mut(recipient);
            health.missing_hp =
                (health.missing_hp - amount * (1.0 + output) * (1.0 + received)).max(0.0);
        }
        sink.defense(
            world.clock,
            self.squad[healer].slot,
            DefenseSupportKind::Healed {
                target_slot: self.squad[recipient].slot,
                amount: missing - world.health(recipient).missing_hp,
                was_full,
            },
        );
        facts.push(CombatFact::Healed {
            source_slot: healer as u8,
            slot: recipient as u8,
            was_full,
        });
        on_heal_proc_gear_hooks(world, healer, self.squad, source, recipient as u8, sink);
    }

    pub(super) fn apply_weapon_support<S: SimSink>(
        &self,
        world: &mut WorldState,
        healer: usize,
        event: SupportEvent,
        facts: &mut crate::combat::operators::FactList,
        sink: &mut S,
    ) {
        let recipient = world.current_controller_slot() as usize;
        let panel = &self.squad[healer].panel;
        let now = world.clock.combat_ms;
        let effect = panel.weapon_passive.on_support_event(
            event,
            now,
            panel.report.hp,
            &mut world.active_slots_mut()[healer].weapon_rt,
        );
        match effect {
            Some(SupportEffect::Shield {
                amount,
                duration_ms,
            }) => {
                let health = world.health_mut(recipient);
                health.shield = amount;
                health.shield_until_ms = now + duration_ms;
                health.shield_atk = 0.0;
                sink.defense(
                    world.clock,
                    self.squad[healer].slot,
                    DefenseSupportKind::ShieldApplied {
                        target_slot: self.squad[recipient].slot,
                        amount,
                        dur_ms: duration_ms,
                    },
                );
            }
            Some(SupportEffect::Heal { base, will_scale }) => {
                let amount =
                    base + will_scale * f64::from(world.runtime_wisd_will(healer, self.squad).1);
                self.heal(
                    world,
                    Heal {
                        healer,
                        recipient,
                        amount,
                        source: None,
                    },
                    facts,
                    sink,
                );
            }
            None => {}
        }
    }

    pub(super) fn after_enemy_damage<S: SimSink>(
        &self,
        world: &mut WorldState,
        facts: &mut crate::combat::operators::FactList,
        sink: &mut S,
    ) {
        let recipient = world.current_controller_slot();
        if !world
            .effective_buffs(recipient)
            .any(|b| b.stat == BuffStat::Shelter)
        {
            return;
        }
        for healer in 0..self.squad.len() {
            self.apply_weapon_support(world, healer, SupportEvent::ShelteredDamage, facts, sink);
        }
    }
}
