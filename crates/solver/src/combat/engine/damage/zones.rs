use crate::combat::api::{BuffCategory, BuffCoverageSpan, Elem, ModifierSourceEntry};
use crate::combat::engine::observers::TraceSink;
use crate::combat::engine::world::{BuffEntry, SquadSlotStatic, WorldState};
use crate::combat::equipment::hooks::{
    clear_expired_weapon_state, gear_post_buff_hit_dmg_mods, gear_pre_buff_hit_stats,
};
use crate::combat::equipment::{GearHitCtx, GearPreBuffCtx, TeamWeaponView};
use crate::combat::operators::{
    BuffConsumeOn, BuffRequest, BuffStackMode, BuffStat, BuffTarget, ElemFilter, HitOrder,
    HitSkillKind, SkillMask,
};

#[inline]
fn mod_src(key: &'static str, value: f64) -> ModifierSourceEntry {
    ModifierSourceEntry {
        key: key.to_string(),
        value,
        stacks: None,
        elem: None,
    }
}

pub fn upsert_buff(
    world: &mut WorldState,
    owner_slot: u8,
    req: &BuffRequest,
    trace: Option<&mut TraceSink>,
) {
    let now = world.clock.combat_ms;
    let exp = now + req.dur_combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let collapse_across_owners = matches!(
        req.stack_mode,
        BuffStackMode::SharedAura | BuffStackMode::SharedStack { .. }
    ) && req.target != BuffTarget::OtherAllies;

    let eff_value: f64;
    if let Some(existing) = world
        .buffs
        .iter_mut()
        .find(|b| b.key == req.key && (collapse_across_owners || b.owner_slot == owner_slot))
    {
        let alive = existing.expires_combat_ms > now;
        match req.stack_mode {
            BuffStackMode::OwnerRefresh => {
                existing.stacks = 1;
                existing.value = req.value;
                existing.owner_slot = owner_slot;
            }
            BuffStackMode::OwnerStack { max_stacks }
            | BuffStackMode::SharedStack { max_stacks } => {
                existing.stacks = if alive {
                    (existing.stacks + 1).min(max_stacks.max(1))
                } else {
                    1
                };
                existing.value = req.value * (existing.stacks as f64);
                existing.owner_slot = owner_slot;
            }
            BuffStackMode::SharedAura => {
                if !collapse_across_owners || !alive || req.value >= existing.value {
                    existing.value = req.value;
                    existing.owner_slot = owner_slot;
                }
                existing.stacks = 1;
            }
        }
        existing.elem_filter = req.elem_filter;
        existing.expires_combat_ms = if alive {
            existing.expires_combat_ms.max(exp)
        } else {
            exp
        };
        eff_value = existing.value;
    } else {
        eff_value = req.value;
        world.buffs.push(BuffEntry {
            key: req.key,
            owner_slot,
            target: req.target,
            stat: req.stat,
            elem_filter: req.elem_filter,
            value: req.value,
            stacks: 1,
            stack_mode: req.stack_mode,
            consume_on: req.consume_on,
            expires_combat_ms: exp,
        });
    }

    if let Some(trace) = trace {
        let owner_fslot = world.formation_slot(owner_slot);
        let span_key = if collapse_across_owners {
            req.key.to_string()
        } else {
            format!("{}_{}", req.key, owner_fslot)
        };
        let cat = match req.stat {
            BuffStat::Vuln | BuffStat::ConductOmni => BuffCategory::Vuln,
            BuffStat::Amp => BuffCategory::Amp,
            BuffStat::ResShred => BuffCategory::Shred,
            _ => BuffCategory::Buff,
        };
        if let Some(live_span) = trace
            .buff_spans
            .iter_mut()
            .rev()
            .find(|sp| sp.key == span_key && sp.end_combat_ms >= now)
        {
            if exp > live_span.end_combat_ms {
                live_span.end_combat_ms = exp;
                live_span.end_elapsed_ms = elapsed_now + (exp - now);
            }
            live_span.value = eff_value;
        } else {
            trace.buff_spans.push(BuffCoverageSpan {
                key: span_key,
                buff_key: req.key.to_string(),
                category: cat,
                scope: req.target.scope(),
                stat: req.stat.api_kind(),
                owner_slot: Some(owner_fslot),
                element: match req.elem_filter {
                    ElemFilter::Exact(e) => Some(e),
                    _ => None,
                },
                value: eff_value,
                start_elapsed_ms: elapsed_now,
                end_elapsed_ms: elapsed_now + req.dur_combat_ms,
                start_combat_ms: now,
                end_combat_ms: exp,
            });
        }
    }
}

#[derive(Default)]
pub(super) struct HitZoneTrace {
    pub(super) dmg_sources: Vec<ModifierSourceEntry>,
    pub(super) amp_sources: Vec<ModifierSourceEntry>,
    pub(super) vuln_sources: Vec<ModifierSourceEntry>,
    pub(super) res_sources: Vec<ModifierSourceEntry>,
    pub(super) active_coverages: Vec<String>,
}

pub(super) struct HitZoneTotals {
    pub(super) runtime_atk_pct: f64,
    pub(super) extra_crit_rate: f64,
    pub(super) extra_crit_dmg: f64,
    pub(super) dmg_bonus: f64,
    pub(super) amp: f64,
    pub(super) vuln: f64,
    pub(super) status_taken: f64,
    pub(super) shred: f64,
    pub(super) is_staggered: bool,
}

pub(super) fn accumulate_hit_zones(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
    trace_enabled: bool,
) -> (HitZoneTotals, HitZoneTrace) {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let slot_static = &squad[slot_idx];
    let panel = &slot_static.panel;
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();

    clear_expired_weapon_state(&mut world.active_slots_mut()[slot_idx].weapon_rt, now);

    let mut runtime_atk_pct = r.permanent_atk_pct;
    let mut extra_crit_rate = hit.extra_crit_rate;
    let mut extra_crit_dmg = hit.extra_crit_dmg;

    let mut team_slots = [None; 4];
    let team_len = squad.len().min(4);
    for (i, (member, sw)) in squad
        .iter()
        .zip(world.active_slots().iter())
        .take(team_len)
        .enumerate()
    {
        team_slots[i] = Some((&member.panel.weapon_passive, &sw.weapon_rt));
    }
    let team_view = TeamWeaponView {
        len: team_len,
        slots: team_slots,
    };
    let pre_gear = gear_pre_buff_hit_stats(&GearPreBuffCtx {
        attacker_slot: slot_idx,
        now_ms: now,
        weapon_passive: &panel.weapon_passive,
        weapon_state: &world.active_slots()[slot_idx].weapon_rt,
        suit_passive: &panel.suit_passive,
        suit_state: &world.active_slots()[slot_idx].suit_rt,
        team_weapons: &team_view,
    });
    runtime_atk_pct += pre_gear.atk_pct;
    extra_crit_rate += pre_gear.crit_rate;

    let elem_arr = r.elem_dmg_bonus.to_array();
    let mut dmg_bonus = elem_arr[hit_elem.idx()] + r.all_dmg_bonus + hit.extra_dmg_bonus;
    if is_spell {
        dmg_bonus += r.spell_dmg_bonus;
    }

    let is_staggered = world.target.stagger_until_ms > now;
    let mut trace = HitZoneTrace::default();

    if is_staggered && r.broken_dmg_bonus > 0.0 {
        dmg_bonus += r.broken_dmg_bonus;
        if trace_enabled {
            trace
                .dmg_sources
                .push(mod_src("panel_broken_dmg", r.broken_dmg_bonus));
        }
    }

    if trace_enabled {
        if elem_arr[hit_elem.idx()] > 1e-4 {
            trace.dmg_sources.push(ModifierSourceEntry {
                key: "panel_elem_dmg".to_string(),
                value: elem_arr[hit_elem.idx()],
                stacks: None,
                elem: Some(hit_elem),
            });
        }
        if is_spell && r.spell_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(mod_src("panel_spell_dmg", r.spell_dmg_bonus));
        }
        if r.all_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(mod_src("panel_all_dmg", r.all_dmg_bonus));
        }
        if hit.extra_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(mod_src("move_extra_dmg", hit.extra_dmg_bonus));
        }
    }

    if !is_reaction {
        match hit.kind {
            HitSkillKind::Attack => {
                dmg_bonus += r.normal_attack_dmg_bonus;
                if trace_enabled && r.normal_attack_dmg_bonus > 1e-4 {
                    trace
                        .dmg_sources
                        .push(mod_src("panel_attack_dmg", r.normal_attack_dmg_bonus));
                }
            }
            HitSkillKind::Battle => {
                let add = r.all_skill_dmg_bonus + r.battle_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace.dmg_sources.push(mod_src("panel_battle_dmg", add));
                }
            }
            HitSkillKind::Combo => {
                let add = r.all_skill_dmg_bonus + r.combo_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace.dmg_sources.push(mod_src("panel_combo_dmg", add));
                }
            }
            HitSkillKind::Ultimate => {
                let add = r.all_skill_dmg_bonus + r.ult_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace.dmg_sources.push(mod_src("panel_ult_dmg", add));
                }
            }
            HitSkillKind::Other => {}
        }
    }

    let mut amp = 0.0;
    let mut vuln = 0.0;
    let mut elem_specific_vuln = [0.0_f64; 5];
    let mut shred = hit.ignore_res;
    if trace_enabled && hit.ignore_res > 1e-4 {
        trace
            .res_sources
            .push(mod_src("ignore_res", -hit.ignore_res));
    }
    let mut gear_team_others_atk = 0.0_f64;
    let mut team_others_dmg = 0.0_f64;
    let mut team_others_key: Option<&'static str> = None;
    let mut consumed_next_combo = false;
    let mut has_conduct_omni = false;

    for b in &world.buffs {
        if b.expires_combat_ms <= now || !b.target.applies_to_slot(b.owner_slot, slot_u8) {
            continue;
        }
        let elem_ok = b.elem_filter.matches(hit_elem);
        match b.stat {
            BuffStat::AtkPct => {
                if b.target == BuffTarget::OtherAllies && b.stack_mode == BuffStackMode::SharedAura
                {
                    gear_team_others_atk = gear_team_others_atk.max(b.value);
                } else {
                    runtime_atk_pct += b.value;
                }
            }
            BuffStat::CritRate => {
                extra_crit_rate += b.value;
            }
            BuffStat::CritDmg => {
                extra_crit_dmg += b.value;
            }
            BuffStat::DmgBonus(mask) => {
                let skill_ok = mask == SkillMask::ALL || (!is_reaction && mask.matches(hit.kind));
                if elem_ok && skill_ok {
                    if b.target == BuffTarget::OtherAllies
                        && b.stack_mode == BuffStackMode::SharedAura
                    {
                        if b.value > team_others_dmg {
                            team_others_dmg = b.value;
                            team_others_key = Some(b.key);
                        }
                    } else {
                        dmg_bonus += b.value;
                        if b.consume_on == BuffConsumeOn::NextComboHit {
                            consumed_next_combo = true;
                        }
                        if trace_enabled {
                            trace.dmg_sources.push(ModifierSourceEntry {
                                key: b.key.to_string(),
                                value: b.value,
                                stacks: (b.stacks > 1).then_some(b.stacks),
                                elem: match b.elem_filter {
                                    ElemFilter::Exact(e) => Some(e),
                                    _ => None,
                                },
                            });
                            if b.target == BuffTarget::AllAllies {
                                trace.active_coverages.push(b.key.to_string());
                            }
                        }
                    }
                }
            }
            BuffStat::Amp => {
                if elem_ok {
                    amp += b.value;
                    if trace_enabled {
                        trace.amp_sources.push(ModifierSourceEntry {
                            key: b.key.to_string(),
                            value: b.value,
                            stacks: (b.stacks > 1).then_some(b.stacks),
                            elem: match b.elem_filter {
                                ElemFilter::Exact(e) => Some(e),
                                _ => None,
                            },
                        });
                        trace.active_coverages.push(b.key.to_string());
                    }
                }
            }
            BuffStat::Vuln => {
                if elem_ok {
                    vuln += b.value;
                    if let ElemFilter::Exact(e) = b.elem_filter {
                        elem_specific_vuln[e.idx()] += b.value;
                    }
                    if trace_enabled {
                        trace.vuln_sources.push(ModifierSourceEntry {
                            key: b.key.to_string(),
                            value: b.value,
                            stacks: (b.stacks > 1).then_some(b.stacks),
                            elem: match b.elem_filter {
                                ElemFilter::Exact(e) => Some(e),
                                _ => None,
                            },
                        });
                        trace.active_coverages.push(b.key.to_string());
                    }
                }
            }
            BuffStat::ResShred => {
                if elem_ok {
                    shred += b.value;
                    if trace_enabled {
                        trace.res_sources.push(ModifierSourceEntry {
                            key: b.key.to_string(),
                            value: -b.value,
                            stacks: (b.stacks > 1).then_some(b.stacks),
                            elem: match b.elem_filter {
                                ElemFilter::Exact(e) => Some(e),
                                _ => None,
                            },
                        });
                        trace.active_coverages.push(b.key.to_string());
                    }
                }
            }
            BuffStat::ConductOmni => {
                has_conduct_omni = true;
            }
            BuffStat::ArtsIntensity
            | BuffStat::AllAttrPct
            | BuffStat::DmgReduction
            | BuffStat::CrushScale => {}
        }
    }

    runtime_atk_pct += gear_team_others_atk;
    if team_others_dmg > 0.0 {
        dmg_bonus += team_others_dmg;
        if trace_enabled && let Some(key) = team_others_key {
            trace.dmg_sources.push(mod_src(key, team_others_dmg));
            trace.active_coverages.push(key.to_string());
        }
    }
    if consumed_next_combo {
        world
            .buffs
            .retain(|b| !(b.owner_slot == slot_u8 && b.consume_on == BuffConsumeOn::NextComboHit));
    }

    let target_break_stacks = world.target.break_stacks;
    let sw = &mut world.active_slots_mut()[slot_idx];
    let hit_gear = gear_post_buff_hit_dmg_mods(
        &GearHitCtx {
            now_ms: now,
            hit_elem,
            hit_kind: hit.kind,
            is_reaction,
            target_break_stacks,
            weapon_passive: &panel.weapon_passive,
            suit_passive: &panel.suit_passive,
        },
        &mut sw.weapon_rt,
        &sw.suit_rt,
    );
    dmg_bonus += hit_gear.dmg_bonus;
    if trace_enabled {
        for &(key, add) in hit_gear.trace_entries() {
            trace.dmg_sources.push(mod_src(key, add));
        }
    }

    if let Some((amp_elem, rate)) = hit.elem_vuln_amp
        && rate > 1.0
    {
        let e_vuln = elem_specific_vuln[amp_elem.idx()];
        if e_vuln > 0.0 {
            let extra_v = e_vuln * (rate - 1.0);
            vuln += extra_v;
            if trace_enabled {
                trace.vuln_sources.push(ModifierSourceEntry {
                    key: "elem_vuln_amp".to_string(),
                    value: extra_v,
                    stacks: None,
                    elem: Some(amp_elem),
                });
            }
        }
    }

    let mut status_taken = 0.0;
    if hit_elem == Elem::Physical && world.target.fracture_until_ms > now {
        status_taken += world.target.fracture_vuln;
        if trace_enabled {
            trace
                .vuln_sources
                .push(mod_src("status_fracture", world.target.fracture_vuln));
            trace.active_coverages.push("status_fracture".to_string());
        }
    }
    if (is_spell || has_conduct_omni) && world.target.primary.is_conduct(now) {
        status_taken += world.target.conduct_vuln;
        if trace_enabled {
            trace.vuln_sources.push(ModifierSourceEntry {
                key: "status_conduct".to_string(),
                value: world.target.conduct_vuln,
                stacks: Some(world.target.conduct_level),
                elem: None,
            });
            trace.active_coverages.push("status_conduct".to_string());
        }
    }
    if hit_elem == Elem::Fire && world.target.primary.is_burning(now) {
        status_taken += world.target.burning_vuln;
        if trace_enabled {
            trace
                .vuln_sources
                .push(mod_src("status_burning", world.target.burning_vuln));
            trace.active_coverages.push("status_burning".to_string());
        }
    }
    if world.target.primary.is_corrupt(now) && world.target.corrupt_shred > 0.0 {
        shred += world.target.corrupt_shred;
        if trace_enabled {
            trace
                .res_sources
                .push(mod_src("status_corrupt", -world.target.corrupt_shred));
            trace.active_coverages.push("status_corrupt".to_string());
        }
    }

    (
        HitZoneTotals {
            runtime_atk_pct,
            extra_crit_rate,
            extra_crit_dmg,
            dmg_bonus,
            amp,
            vuln,
            status_taken,
            shred,
            is_staggered,
        },
        trace,
    )
}
