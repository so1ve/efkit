use crate::combat::api::Elem;
use crate::combat::engine::world::{BuffEntry, SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    BuffConsumeOn, BuffRequest, BuffStackMode, BuffStat, BuffTarget, ElemFilter, HitOrder,
    HitSkillKind, SkillMask,
};

pub fn upsert_buff(world: &mut WorldState, owner_slot: u8, req: &BuffRequest) {
    upsert_buff_inner(world, owner_slot, req, true);
}

pub(crate) fn upsert_buff_no_trace(world: &mut WorldState, owner_slot: u8, req: &BuffRequest) {
    upsert_buff_inner(world, owner_slot, req, false);
}

fn upsert_buff_inner(
    world: &mut WorldState,
    owner_slot: u8,
    req: &BuffRequest,
    record_trace_span: bool,
) {
    let now = world.clock.combat_ms;
    let exp = now + req.dur_combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    // `OtherAllies` auras stay per-owner in `world.buffs` so two wearers still buff each other
    // while `deal_hit_damage` deduplicates `SharedAura` entries via max.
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
        existing.label = req.label;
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
            label: req.label,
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

    // Extend live trace buff span on refresh, or open a new span if expired/new
    if record_trace_span && world.trace.enabled {
        let owner_fslot = world.formation_slot(owner_slot);
        let span_key = if collapse_across_owners {
            req.key.to_string()
        } else {
            format!("{}_{}", req.key, owner_fslot)
        };
        let cat = match req.stat {
            BuffStat::Vuln | BuffStat::ConductOmni => "vuln",
            BuffStat::Amp => "amp",
            BuffStat::ResShred => "shred",
            _ => "buff",
        };
        let val_lbl = match req.stat {
            BuffStat::ResShred => format!("-{:.0}%抗", eff_value),
            BuffStat::DmgReduction => format!("减伤+{:.0}%", eff_value * 100.0),
            BuffStat::ConductOmni => "全属性导电".to_string(),
            BuffStat::CrushScale => format!("猛击x{:.2}", eff_value),
            BuffStat::ArtsIntensity => format!("+{:.0}技艺", eff_value),
            _ => format!("+{:.0}%", eff_value * 100.0),
        };
        if let Some(live_span) = world
            .trace
            .buff_spans
            .iter_mut()
            .rev()
            .find(|sp| sp.key == span_key && sp.end_combat_ms >= now)
        {
            if exp > live_span.end_combat_ms {
                live_span.end_combat_ms = exp;
                live_span.end_elapsed_ms = elapsed_now + (exp - now);
            }
            live_span.value_label = val_lbl;
        } else {
            world
                .trace
                .buff_spans
                .push(crate::combat::api::BuffCoverageSpan {
                    key: span_key,
                    label: req.label.to_string(),
                    category: cat.to_string(),
                    scope: req.target.scope(),
                    owner_slot: Some(owner_fslot),
                    element: match req.elem_filter {
                        ElemFilter::Exact(e) => Some(e),
                        _ => None,
                    },
                    value_label: val_lbl,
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
    pub(super) dmg_sources: Vec<String>,
    pub(super) amp_sources: Vec<String>,
    pub(super) vuln_sources: Vec<String>,
    pub(super) res_sources: Vec<String>,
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

#[inline]
fn clear_expired_weapon_states(world: &mut WorldState, slot_idx: usize, now: u64) {
    let wrt = &mut world.slots[slot_idx].weapon_rt;
    if wrt.lupine_scarlet_fury_until_ms > 0 && now >= wrt.lupine_scarlet_fury_until_ms {
        wrt.lupine_scarlet_stacks = 0;
        wrt.lupine_scarlet_crit_milli = 0;
        wrt.lupine_scarlet_fury_until_ms = 0;
    }
    if wrt.grand_vision_until_ms > 0 && now >= wrt.grand_vision_until_ms {
        wrt.grand_vision_bonus = 0.0;
        wrt.grand_vision_until_ms = 0;
        wrt.grand_vision_armed_at_ms = 0;
    }
    if wrt.jade_vessel_until_ms > 0 && now >= wrt.jade_vessel_until_ms {
        wrt.jade_vessel_next_combo = 0.0;
        wrt.jade_vessel_until_ms = 0;
    }
}

pub(super) fn accumulate_hit_zones(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
) -> (HitZoneTotals, HitZoneTrace) {
    let now = world.clock.combat_ms;
    let slot_u8 = slot_idx as u8;
    let slot_static = &squad[slot_idx];
    let panel = &slot_static.panel;
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();
    let trace_enabled = world.trace.enabled;

    clear_expired_weapon_states(world, slot_idx, now);

    let mut runtime_atk_pct = r.permanent_atk_pct;
    let mut extra_crit_rate = hit.extra_crit_rate;
    let mut extra_crit_dmg = hit.extra_crit_dmg;

    // Weapon / Suit stackable ATK%
    if panel.weapon_passive.kind == WeaponProcKind::SunderingSteel
        && panel.weapon_passive.vals[0] > 0.0
    {
        let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
        runtime_atk_pct += panel.weapon_passive.vals[0] * st;
    }
    for (other_idx, other_s) in squad.iter().enumerate() {
        if other_s.panel.weapon_passive.kind == WeaponProcKind::JunctionPoint {
            let st = world.slots[other_idx].weapon_rt.stacks.count(now) as f64;
            if st > 0.0 {
                runtime_atk_pct += if other_idx == slot_idx {
                    other_s.panel.weapon_passive.vals[0] * st
                } else {
                    other_s.panel.weapon_passive.vals[1] * st
                };
            }
        }
    }
    {
        let wrt = &world.slots[slot_idx].weapon_rt;
        if wrt.bedazzling_night_debut_step_val > 0.0 {
            let st = wrt.bedazzling_night_debut_stacks.count(now) as f64;
            runtime_atk_pct += wrt.bedazzling_night_debut_step_val * st;
        }
    }
    if panel.suit_passive.kind == SuitProcKind::MiSecurity {
        let w = world.slots[slot_idx].suit_rt.stacks.weighted_stacks(now, 5);
        runtime_atk_pct += panel.suit_passive.val1 * w;
        if w > 4.0 {
            extra_crit_rate += panel.suit_passive.val2 * (w - 4.0).clamp(0.0, 1.0);
        }
    }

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
                .push(format!("对失衡增伤 +{:.1}%", r.broken_dmg_bonus * 100.0));
        }
    }

    if trace_enabled {
        if elem_arr[hit_elem.idx()] > 1e-4 {
            trace.dmg_sources.push(format!(
                "面板{}增伤 +{:.1}%",
                hit_elem.zh_label(),
                elem_arr[hit_elem.idx()] * 100.0
            ));
        }
        if is_spell && r.spell_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(format!("面板法术增伤 +{:.1}%", r.spell_dmg_bonus * 100.0));
        }
        if r.all_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(format!("面板全伤 +{:.1}%", r.all_dmg_bonus * 100.0));
        }
        if hit.extra_dmg_bonus > 1e-4 {
            trace
                .dmg_sources
                .push(format!("招式独立增伤 +{:.1}%", hit.extra_dmg_bonus * 100.0));
        }
    }

    if !is_reaction {
        match hit.kind {
            HitSkillKind::Attack => {
                dmg_bonus += r.normal_attack_dmg_bonus;
                if trace_enabled && r.normal_attack_dmg_bonus > 1e-4 {
                    trace.dmg_sources.push(format!(
                        "普攻增伤 +{:.1}%",
                        r.normal_attack_dmg_bonus * 100.0
                    ));
                }
            }
            HitSkillKind::Battle => {
                let add = r.all_skill_dmg_bonus + r.battle_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace
                        .dmg_sources
                        .push(format!("战技增伤 +{:.1}%", add * 100.0));
                }
            }
            HitSkillKind::Combo => {
                let add = r.all_skill_dmg_bonus + r.combo_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace
                        .dmg_sources
                        .push(format!("连携增伤 +{:.1}%", add * 100.0));
                }
            }
            HitSkillKind::Ultimate => {
                let add = r.all_skill_dmg_bonus + r.ult_skill_dmg_bonus;
                dmg_bonus += add;
                if trace_enabled && add > 1e-4 {
                    trace
                        .dmg_sources
                        .push(format!("终结技增伤 +{:.1}%", add * 100.0));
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
            .push(format!("无视抗性 -{:.0}%", hit.ignore_res));
    }
    let mut gear_team_others_atk = 0.0_f64;
    let mut team_others_dmg = 0.0_f64;
    let mut team_others_label: Option<&'static str> = None;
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
                            team_others_label = Some(b.label);
                        }
                    } else {
                        dmg_bonus += b.value;
                        if b.consume_on == BuffConsumeOn::NextComboHit {
                            consumed_next_combo = true;
                        }
                        if trace_enabled {
                            trace
                                .dmg_sources
                                .push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                            if b.target == BuffTarget::AllAllies {
                                trace.active_coverages.push(b.label.to_string());
                            }
                        }
                    }
                }
            }
            BuffStat::Amp => {
                if elem_ok {
                    amp += b.value;
                    if trace_enabled {
                        trace
                            .amp_sources
                            .push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        trace.active_coverages.push(b.label.to_string());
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
                        trace
                            .vuln_sources
                            .push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        trace.active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffStat::ResShred => {
                if elem_ok {
                    shred += b.value;
                    if trace_enabled {
                        trace
                            .res_sources
                            .push(format!("{} -{:.0}%", b.label, b.value));
                        trace.active_coverages.push(b.label.to_string());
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
        if trace_enabled && let Some(lbl) = team_others_label {
            trace
                .dmg_sources
                .push(format!("{lbl} +{:.1}%", team_others_dmg * 100.0));
            trace.active_coverages.push(lbl.to_string());
        }
    }
    if consumed_next_combo {
        world
            .buffs
            .retain(|b| !(b.owner_slot == slot_u8 && b.consume_on == BuffConsumeOn::NextComboHit));
    }

    // Active Suit & Weapon runtime stack bonuses
    match panel.suit_passive.kind {
        SuitProcKind::Qingbo
            if !is_reaction
                && matches!(
                    hit.kind,
                    HitSkillKind::Battle | HitSkillKind::Combo | HitSkillKind::Ultimate
                ) =>
        {
            let st = world.slots[slot_idx].suit_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.suit_passive.val1 * st;
                dmg_bonus += add;
                if trace_enabled {
                    trace
                        .dmg_sources
                        .push(format!("轻波叠层 +{:.1}%", add * 100.0));
                }
            }
        }
        SuitProcKind::Aethertech if hit_elem == Elem::Physical => {
            let srt = &world.slots[slot_idx].suit_rt;
            let st = srt.stacks.count(now) as f64;
            let mut add = panel.suit_passive.val1 * st;
            if srt.stacks.extra_until_ms > now {
                add += panel.suit_passive.val2;
            }
            if add > 0.0 {
                dmg_bonus += add;
                if trace_enabled {
                    trace
                        .dmg_sources
                        .push(format!("轻超域 +{:.1}%", add * 100.0));
                }
            }
        }
        SuitProcKind::Xiranflow if matches!(hit_elem, Elem::Pulse | Elem::Natural) => {
            let st = world.slots[slot_idx].suit_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.suit_passive.val1 * st;
                dmg_bonus += add;
                if trace_enabled {
                    trace
                        .dmg_sources
                        .push(format!("壤流叠层 +{:.1}%", add * 100.0));
                }
            }
        }
        _ => {}
    }

    match panel.weapon_passive.kind {
        WeaponProcKind::ArtzyTyrannical
            if hit_elem == Elem::Cryst && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let w = world.slots[slot_idx]
                .weapon_rt
                .stacks
                .weighted_stacks(now, 3);
            if w > 0.0 {
                let add = panel.weapon_passive.vals[0] * w;
                dmg_bonus += add;
                if trace_enabled {
                    trace
                        .dmg_sources
                        .push(format!("艺术暴君 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::PhantomPain
            if hit_elem == Elem::Physical && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.weapon_passive.vals[0] * st;
                dmg_bonus += add;
                if trace_enabled {
                    trace.dmg_sources.push(format!("幻想 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::LoneBarge
            if !is_reaction
                && hit.kind == HitSkillKind::Battle
                && hit_elem == Elem::Pulse
                && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.weapon_passive.vals[0] * st;
                dmg_bonus += add;
                if trace_enabled {
                    trace.dmg_sources.push(format!("孤舟 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::MountainBearer
            if world.target.break_stacks > 0 && panel.weapon_passive.vals[0] > 0.0 =>
        {
            dmg_bonus += panel.weapon_passive.vals[0];
            if trace_enabled {
                trace.dmg_sources.push(format!(
                    "扶山破防增伤 +{:.1}%",
                    panel.weapon_passive.vals[0] * 100.0
                ));
            }
        }
        _ => {}
    }

    if !is_reaction {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        if hit.kind == HitSkillKind::Combo {
            if wrt.active_cast_combo_bonus > 0.0 {
                dmg_bonus += wrt.active_cast_combo_bonus;
            } else if wrt.jade_vessel_next_combo > 0.0 && wrt.jade_vessel_until_ms > now {
                dmg_bonus += wrt.jade_vessel_next_combo;
                wrt.jade_vessel_next_combo = 0.0;
                wrt.jade_vessel_until_ms = 0;
            }
        }
        if matches!(hit.kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
            && hit_elem == Elem::Physical
        {
            if wrt.active_cast_grand_vision_bonus > 0.0 {
                dmg_bonus += wrt.active_cast_grand_vision_bonus;
            } else if wrt.grand_vision_bonus > 0.0
                && wrt.grand_vision_until_ms > now
                && now > wrt.grand_vision_armed_at_ms
            {
                dmg_bonus += wrt.grand_vision_bonus;
                wrt.grand_vision_bonus = 0.0;
                wrt.grand_vision_until_ms = 0;
                wrt.grand_vision_armed_at_ms = 0;
            }
        }
    }

    // HitOrder-declared element vulnerability amplification (e.g. 别礼 Ult 1.5x Cryo Vuln)
    if let Some((amp_elem, rate)) = hit.elem_vuln_amp
        && rate > 1.0
    {
        let e_vuln = elem_specific_vuln[amp_elem.idx()];
        if e_vuln > 0.0 {
            let extra_v = e_vuln * (rate - 1.0);
            vuln += extra_v;
            if trace_enabled {
                trace.vuln_sources.push(format!(
                    "{}脆弱倍率放大 +{:.1}%",
                    amp_elem.zh_label(),
                    extra_v * 100.0
                ));
            }
        }
    }

    let mut status_taken = 0.0;
    if hit_elem == Elem::Physical && world.target.fracture_until_ms > now {
        status_taken += world.target.fracture_vuln;
        if trace_enabled {
            trace.vuln_sources.push(format!(
                "碎甲易伤 +{:.1}%",
                world.target.fracture_vuln * 100.0
            ));
            trace.active_coverages.push("碎甲".to_string());
        }
    }
    if (is_spell || has_conduct_omni) && world.target.conduct_until_ms > now {
        status_taken += world.target.conduct_vuln;
        if trace_enabled {
            trace.vuln_sources.push(format!(
                "导电{}阶易伤 +{:.1}%",
                world.target.conduct_level,
                world.target.conduct_vuln * 100.0
            ));
            trace.active_coverages.push("导电".to_string());
        }
    }
    if hit_elem == Elem::Fire && world.target.burning_until_ms > now {
        status_taken += world.target.burning_vuln;
        if trace_enabled {
            trace.vuln_sources.push(format!(
                "燃烧易伤 +{:.1}%",
                world.target.burning_vuln * 100.0
            ));
            trace.active_coverages.push("燃烧".to_string());
        }
    }
    if world.target.corrupt_until_ms > now && world.target.corrupt_shred > 0.0 {
        shred += world.target.corrupt_shred;
        if trace_enabled {
            trace
                .res_sources
                .push(format!("腐蚀减抗 -{:.0}%", world.target.corrupt_shred));
            trace.active_coverages.push("腐蚀".to_string());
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
