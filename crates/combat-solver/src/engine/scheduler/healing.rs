use super::stepper::SchedulerCtx;
use crate::api::DefenseSupportKind;
use crate::engine::interpreter::eval_heal_output_bonus;
use crate::engine::observers::SimSink;
use crate::engine::reactions::{EventList, SyncEventDispatcher, make_header};
use crate::engine::world::WorldState;
use crate::rules::{BattleEvent, BuffStat, EventKind, EventPhase, HitSkillKind};

pub(super) struct Heal {
    pub healer: usize,
    pub recipient: usize,
    pub amount: f64,
    pub source: Option<HitSkillKind>,
}

impl SchedulerCtx<'_> {
    pub(super) fn heal<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        heal: Heal,
        events: &mut EventList,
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
        let panel = &self.squad[healer].panel;
        let output = panel.report.heal_output_bonus
            + world.stat_bonus(healer, BuffStat::HealOutput)
            + eval_heal_output_bonus(world, self.squad, healer, source);
        let received = world
            .incoming_modifiers(self.squad, recipient)
            .healing_received
            + self.squad[recipient].panel.report.heal_taken_bonus;
        let effective_heal = (amount * (1.0 + output) * (1.0 + received)).max(0.0);
        let healed_hp = missing.min(effective_heal);
        let raw_overflow_hp = (effective_heal - healed_hp).max(0.0);
        let tracked_hp = world.has_health_state() || world.target.conditions.enemy_attacks;
        let overhealed =
            world.target.conditions.assume_overheal || (tracked_hp && raw_overflow_hp > 1e-6);
        let overflow_hp = if overhealed { raw_overflow_hp } else { 0.0 };
        if healed_hp > 0.0 {
            let health = world.health_mut(recipient);
            health.missing_hp = (health.missing_hp - healed_hp).max(0.0);
        }
        sink.defense(
            world.clock,
            self.squad[healer].slot,
            DefenseSupportKind::Healed {
                target_slot: self.squad[recipient].slot,
                amount: healed_hp,
                overheal_amount: overflow_hp,
                was_full,
            },
        );
        let program_index = sink.source().program_index;
        let mut ev = BattleEvent::simple(
            make_header(
                world,
                Some(healer as u8),
                EventPhase::ImmediateReaction,
                program_index,
            ),
            EventKind::Healed,
        );
        ev.recipient_slot = Some(recipient as u8);
        ev.skill_kind = source;
        ev.flag_a = was_full;
        ev.flag_b = overhealed;
        ev.scalar_a = overflow_hp;
        self.dispatch_sync(world, EventPhase::ImmediateReaction, ev, events, sink);

        ev.header.phase = EventPhase::DeferredReaction;
        events.push(ev);
    }

    pub(super) fn after_enemy_damage<S: SimSink>(
        &mut self,
        world: &mut WorldState,
        events: &mut EventList,
        sink: &mut S,
    ) {
        let recipient = world.current_controller_slot();
        if !world
            .effective_buffs(recipient)
            .any(|b| b.stat == BuffStat::Shelter)
        {
            return;
        }
        let mut ev = BattleEvent::simple(
            make_header(
                world,
                Some(recipient),
                EventPhase::ImmediateReaction,
                sink.source().program_index,
            ),
            EventKind::ShelteredDamageTaken,
        );
        ev.recipient_slot = Some(recipient);
        self.dispatch_sync(world, EventPhase::ImmediateReaction, ev, events, sink);
    }
}
