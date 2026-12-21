use crate::combat::api::{DamageBreakdownReport, Elem, HitTickReport};
use crate::combat::engine::world::{BuffEntry, SquadSlotStatic, WorldState};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;
use crate::combat::operators::{
    BuffKind, BuffRequest, BuffStackMode, CombatFact, ElemFilter, HitOrder, HitSkillKind,
    TargetEntityKind,
};

const MAX_RESISTANCE: f64 = 90.0;

pub fn upsert_buff(world: &mut WorldState, owner_slot: u8, req: &BuffRequest) {
    let now = world.clock.combat_ms;
    let exp = now + req.dur_combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let owner_fslot = world.formation_slot(owner_slot);
    let is_shared = matches!(
        req.stack_mode,
        BuffStackMode::SharedAura | BuffStackMode::SharedStack { .. }
    );
    let span_key = if is_shared {
        req.key.to_string()
    } else {
        format!("{}_{}", req.key, owner_fslot)
    };

    let eff_value: f64;
    if let Some(existing) = world
        .buffs
        .iter_mut()
        .find(|b| b.key == req.key && (is_shared || b.owner_slot == owner_slot))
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
                if !alive || req.value >= existing.value {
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
            kind: req.kind,
            elem_filter: req.elem_filter,
            value: req.value,
            stacks: 1,
            start_combat_ms: now,
            expires_combat_ms: exp,
            start_elapsed_ms: elapsed_now,
        });
    }

    // Extend live trace buff span on refresh, or open a new span if expired/new
    if world.trace.enabled {
        let cat = match req.kind {
            BuffKind::EnemyVuln | BuffKind::TargetConductOmni => "vuln",
            BuffKind::TeamAmp | BuffKind::SelfAmp => "amp",
            BuffKind::EnemyResShred => "shred",
            _ => "buff",
        };
        let val_lbl = match req.kind {
            BuffKind::EnemyResShred => format!("-{:.0}%抗", eff_value),
            BuffKind::TeamDmgReduction => format!("减伤+{:.0}%", eff_value * 100.0),
            BuffKind::TargetConductOmni => "全属性导电".to_string(),
            BuffKind::NextCrushScale => format!("猛击x{:.2}", eff_value),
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

pub fn apply_poise_and_check_stagger(
    world: &mut WorldState,
    source_slot: u8,
    squad: &[SquadSlotStatic],
    raw_poise: f64,
    pending_facts: &mut Vec<CombatFact>,
) {
    if raw_poise <= 0.0 {
        return;
    }
    let now = world.clock.combat_ms;
    if world.target.stagger_until_ms > now {
        return;
    }
    let poise_bonus = squad
        .get(source_slot as usize)
        .map(|s| s.panel.report.poise_bonus)
        .unwrap_or(0.0);
    let added = raw_poise * (1.0 + poise_bonus);
    world.target.poise_current += added;
    if world.target.poise_current + 1e-6 >= world.target.poise_max {
        world.target.poise_current = world.target.poise_max;
        world.target.stagger_until_ms = now + 8_000;
        // 轻超域 (suit_poise01) extra phys dmg on stagger!
        if let Some(s) = squad.get(source_slot as usize)
            && s.panel.suit_passive.kind == SuitProcKind::Qingchaoyu
        {
            let rt = &mut world.slots[source_slot as usize].suit_rt;
            rt.stacks.add_stack(4, now, now + 15_000);
            rt.stacks.extra_until_ms = rt.stacks.extra_until_ms.max(now + 10_000);
        }
        pending_facts.push(CombatFact::TargetStaggered { source_slot });
    }
}

pub fn deal_hit_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    if hit.mult <= 0.0 {
        if hit.poise > 0.0 {
            apply_poise_and_check_stagger(world, slot_idx as u8, squad, hit.poise, pending_facts);
        }
        return 0.0;
    }

    let now = world.clock.combat_ms;
    let elapsed_now = world.clock.elapsed_ms;
    let slot_u8 = slot_idx as u8;
    let slot_static = &squad[slot_idx];
    let panel = &slot_static.panel;
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();

    // Clear expired Wolfblood & one-shot weapon states
    {
        let wrt = &mut world.slots[slot_idx].weapon_rt;
        if wrt.wolfblood_fury_until_ms > 0 && now >= wrt.wolfblood_fury_until_ms {
            wrt.wolfblood_stacks = 0;
            wrt.wolfblood_crit_milli = 0;
            wrt.wolfblood_fury_until_ms = 0;
        }
        if wrt.hongyuan_until_ms > 0 && now >= wrt.hongyuan_until_ms {
            wrt.hongyuan_bonus = 0.0;
            wrt.hongyuan_until_ms = 0;
            wrt.hongyuan_armed_at_ms = 0;
        }
        if wrt.yuzhong_until_ms > 0 && now >= wrt.yuzhong_until_ms {
            wrt.yuzhong_next_combo = 0.0;
            wrt.yuzhong_until_ms = 0;
        }
    }

    let mut runtime_atk_pct = r.permanent_atk_pct;
    let mut extra_crit_rate = hit.extra_crit_rate;
    let mut extra_crit_dmg = hit.extra_crit_dmg;

    // Weapon / Suit stackable ATK%
    if panel.weapon_passive.kind == WeaponProcKind::Gangtieyuyin
        && panel.weapon_passive.vals[0] > 0.0
    {
        let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
        runtime_atk_pct += panel.weapon_passive.vals[0] * st;
    }
    for (other_idx, other_s) in squad.iter().enumerate() {
        if other_s.panel.weapon_passive.kind == WeaponProcKind::Lianjiedian {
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
        if wrt.yaoye_step_val > 0.0 {
            let st = wrt.yaoye_stacks.count(now) as f64;
            runtime_atk_pct += wrt.yaoye_step_val * st;
        }
    }
    if panel.suit_passive.kind == SuitProcKind::MiPolice {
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
    let mut dmg_sources: Vec<String> = Vec::new();
    let mut amp_sources: Vec<String> = Vec::new();
    let mut vuln_sources: Vec<String> = Vec::new();
    let mut res_sources: Vec<String> = Vec::new();

    if is_staggered && r.broken_dmg_bonus > 0.0 {
        dmg_bonus += r.broken_dmg_bonus;
        if world.trace.enabled {
            dmg_sources.push(format!("对失衡增伤 +{:.1}%", r.broken_dmg_bonus * 100.0));
        }
    }

    if world.trace.enabled {
        if elem_arr[hit_elem.idx()] > 1e-4 {
            dmg_sources.push(format!(
                "面板{}增伤 +{:.1}%",
                hit_elem.zh_label(),
                elem_arr[hit_elem.idx()] * 100.0
            ));
        }
        if is_spell && r.spell_dmg_bonus > 1e-4 {
            dmg_sources.push(format!("面板法术增伤 +{:.1}%", r.spell_dmg_bonus * 100.0));
        }
        if r.all_dmg_bonus > 1e-4 {
            dmg_sources.push(format!("面板全伤 +{:.1}%", r.all_dmg_bonus * 100.0));
        }
        if hit.extra_dmg_bonus > 1e-4 {
            dmg_sources.push(format!("招式独立增伤 +{:.1}%", hit.extra_dmg_bonus * 100.0));
        }
    }

    if !is_reaction {
        match hit.kind {
            HitSkillKind::Attack => {
                dmg_bonus += r.normal_attack_dmg_bonus;
                if world.trace.enabled && r.normal_attack_dmg_bonus > 1e-4 {
                    dmg_sources.push(format!(
                        "普攻增伤 +{:.1}%",
                        r.normal_attack_dmg_bonus * 100.0
                    ));
                }
            }
            HitSkillKind::Battle => {
                let add = r.all_skill_dmg_bonus + r.battle_skill_dmg_bonus;
                dmg_bonus += add;
                if world.trace.enabled && add > 1e-4 {
                    dmg_sources.push(format!("战技增伤 +{:.1}%", add * 100.0));
                }
            }
            HitSkillKind::Combo => {
                let add = r.all_skill_dmg_bonus + r.combo_skill_dmg_bonus;
                dmg_bonus += add;
                if world.trace.enabled && add > 1e-4 {
                    dmg_sources.push(format!("连携增伤 +{:.1}%", add * 100.0));
                }
            }
            HitSkillKind::Ultimate => {
                let add = r.all_skill_dmg_bonus + r.ult_skill_dmg_bonus;
                dmg_bonus += add;
                if world.trace.enabled && add > 1e-4 {
                    dmg_sources.push(format!("终结技增伤 +{:.1}%", add * 100.0));
                }
            }
            HitSkillKind::Other => {}
        }
    }

    let mut amp = 0.0;
    let mut vuln = 0.0;
    let mut elem_specific_vuln = [0.0_f64; 5];
    let mut shred = hit.ignore_res;
    if world.trace.enabled && hit.ignore_res > 1e-4 {
        res_sources.push(format!("无视抗性 -{:.0}%", hit.ignore_res));
    }
    let mut gear_team_others_atk = 0.0_f64;
    let mut team_others_dmg = 0.0_f64;
    let mut team_others_label: Option<&'static str> = None;
    let mut active_coverages: Vec<String> = Vec::new();
    let mut consume_next_combo_key: Option<&'static str> = None;
    let mut has_conduct_omni = false;

    for b in &world.buffs {
        if b.expires_combat_ms <= now {
            continue;
        }
        let elem_ok = b.elem_filter.matches(hit_elem);
        match b.kind {
            BuffKind::SelfAtk => {
                if b.owner_slot == slot_u8 {
                    runtime_atk_pct += b.value;
                }
            }
            BuffKind::TeamAtk | BuffKind::TeamAtkStack => {
                runtime_atk_pct += b.value;
            }
            BuffKind::TeamOthersAtk => {
                if b.owner_slot != slot_u8 {
                    if b.key.starts_with("wpn_") || b.key.starts_with("suit_") {
                        gear_team_others_atk = gear_team_others_atk.max(b.value);
                    } else {
                        runtime_atk_pct += b.value;
                    }
                }
            }
            BuffKind::SelfCrit => {
                if b.owner_slot == slot_u8 {
                    extra_crit_rate += b.value;
                }
            }
            BuffKind::SelfCritDmg => {
                if b.owner_slot == slot_u8 {
                    extra_crit_dmg += b.value;
                }
            }
            BuffKind::SelfDmg => {
                if b.owner_slot == slot_u8 && elem_ok {
                    dmg_bonus += b.value;
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                    }
                }
            }
            BuffKind::SelfBattleDmg => {
                if b.owner_slot == slot_u8
                    && !is_reaction
                    && hit.kind == HitSkillKind::Battle
                    && elem_ok
                {
                    dmg_bonus += b.value;
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                    }
                }
            }
            BuffKind::SelfNormalAtk => {
                if b.owner_slot == slot_u8
                    && !is_reaction
                    && hit.kind == HitSkillKind::Attack
                    && elem_ok
                {
                    dmg_bonus += b.value;
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                    }
                }
            }
            BuffKind::SelfAmp => {
                if b.owner_slot == slot_u8 && elem_ok {
                    amp += b.value;
                    if world.trace.enabled {
                        amp_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffKind::TeamDmg => {
                if elem_ok {
                    dmg_bonus += b.value;
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffKind::TeamOthersDmg => {
                if b.owner_slot != slot_u8 && elem_ok && b.value > team_others_dmg {
                    team_others_dmg = b.value;
                    team_others_label = Some(b.label);
                }
            }
            BuffKind::TeamOthersDmgStack => {
                if b.owner_slot != slot_u8 && elem_ok {
                    dmg_bonus += b.value;
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                    }
                }
            }
            BuffKind::NextComboBonus => {
                if b.owner_slot == slot_u8 && !is_reaction && hit.kind == HitSkillKind::Combo {
                    dmg_bonus += b.value;
                    consume_next_combo_key = Some(b.key);
                    if world.trace.enabled {
                        dmg_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                    }
                }
            }
            BuffKind::TeamAmp => {
                if elem_ok {
                    amp += b.value;
                    if world.trace.enabled {
                        amp_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffKind::EnemyVuln => {
                if elem_ok {
                    vuln += b.value;
                    if let ElemFilter::Exact(e) = b.elem_filter {
                        elem_specific_vuln[e.idx()] += b.value;
                    }
                    if world.trace.enabled {
                        vuln_sources.push(format!("{} +{:.1}%", b.label, b.value * 100.0));
                        active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffKind::EnemyResShred => {
                if elem_ok {
                    shred += b.value;
                    if world.trace.enabled {
                        res_sources.push(format!("{} -{:.0}%", b.label, b.value));
                        active_coverages.push(b.label.to_string());
                    }
                }
            }
            BuffKind::TargetConductOmni => {
                has_conduct_omni = true;
            }
            BuffKind::SelfArts
            | BuffKind::SelfAllAttrPct
            | BuffKind::TeamDmgReduction
            | BuffKind::NextCrushScale => {}
        }
    }

    runtime_atk_pct += gear_team_others_atk;
    if team_others_dmg > 0.0 {
        dmg_bonus += team_others_dmg;
        if world.trace.enabled
            && let Some(lbl) = team_others_label
        {
            dmg_sources.push(format!("{lbl} +{:.1}%", team_others_dmg * 100.0));
            active_coverages.push(lbl.to_string());
        }
    }
    if let Some(ckey) = consume_next_combo_key {
        world
            .buffs
            .retain(|b| !(b.owner_slot == slot_u8 && b.key == ckey));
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
                if world.trace.enabled {
                    dmg_sources.push(format!("轻波叠层 +{:.1}%", add * 100.0));
                }
            }
        }
        SuitProcKind::Qingchaoyu if hit_elem == Elem::Physical => {
            let srt = &world.slots[slot_idx].suit_rt;
            let st = srt.stacks.count(now) as f64;
            let mut add = panel.suit_passive.val1 * st;
            if srt.stacks.extra_until_ms > now {
                add += panel.suit_passive.val2;
            }
            if add > 0.0 {
                dmg_bonus += add;
                if world.trace.enabled {
                    dmg_sources.push(format!("轻超域 +{:.1}%", add * 100.0));
                }
            }
        }
        SuitProcKind::Rangliu if matches!(hit_elem, Elem::Pulse | Elem::Natural) => {
            let st = world.slots[slot_idx].suit_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.suit_passive.val1 * st;
                dmg_bonus += add;
                if world.trace.enabled {
                    dmg_sources.push(format!("壤流叠层 +{:.1}%", add * 100.0));
                }
            }
        }
        _ => {}
    }

    match panel.weapon_passive.kind {
        WeaponProcKind::ArtTyrant
            if hit_elem == Elem::Cryst && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let w = world.slots[slot_idx]
                .weapon_rt
                .stacks
                .weighted_stacks(now, 3);
            if w > 0.0 {
                let add = panel.weapon_passive.vals[0] * w;
                dmg_bonus += add;
                if world.trace.enabled {
                    dmg_sources.push(format!("艺术暴君 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::Huanxiang
            if hit_elem == Elem::Physical && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.weapon_passive.vals[0] * st;
                dmg_bonus += add;
                if world.trace.enabled {
                    dmg_sources.push(format!("幻想 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::Guzhou
            if !is_reaction
                && hit.kind == HitSkillKind::Battle
                && hit_elem == Elem::Pulse
                && panel.weapon_passive.vals[0] > 0.0 =>
        {
            let st = world.slots[slot_idx].weapon_rt.stacks.count(now) as f64;
            if st > 0.0 {
                let add = panel.weapon_passive.vals[0] * st;
                dmg_bonus += add;
                if world.trace.enabled {
                    dmg_sources.push(format!("孤舟 +{:.1}%", add * 100.0));
                }
            }
        }
        WeaponProcKind::Fushan
            if world.target.break_stacks > 0 && panel.weapon_passive.vals[0] > 0.0 =>
        {
            dmg_bonus += panel.weapon_passive.vals[0];
            if world.trace.enabled {
                dmg_sources.push(format!(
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
            } else if wrt.yuzhong_next_combo > 0.0 && wrt.yuzhong_until_ms > now {
                dmg_bonus += wrt.yuzhong_next_combo;
                wrt.yuzhong_next_combo = 0.0;
                wrt.yuzhong_until_ms = 0;
            }
        }
        if matches!(hit.kind, HitSkillKind::Battle | HitSkillKind::Ultimate)
            && hit_elem == Elem::Physical
        {
            if wrt.active_cast_hongyuan_bonus > 0.0 {
                dmg_bonus += wrt.active_cast_hongyuan_bonus;
            } else if wrt.hongyuan_bonus > 0.0
                && wrt.hongyuan_until_ms > now
                && now > wrt.hongyuan_armed_at_ms
            {
                dmg_bonus += wrt.hongyuan_bonus;
                wrt.hongyuan_bonus = 0.0;
                wrt.hongyuan_until_ms = 0;
                wrt.hongyuan_armed_at_ms = 0;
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
            if world.trace.enabled {
                vuln_sources.push(format!(
                    "{}脆弱倍率放大 +{:.1}%",
                    amp_elem.zh_label(),
                    extra_v * 100.0
                ));
            }
        }
    }

    let mut status_taken = 0.0;
    let has_crystal = (world.target.entities_mask & TargetEntityKind::OriginiumCrystal.bit()) != 0;
    if hit_elem == Elem::Physical && has_crystal {
        vuln += 0.20;
        if world.trace.enabled {
            vuln_sources.push("源石结晶易伤 +20.0%".to_string());
            active_coverages.push("源石结晶".to_string());
        }
    }
    if hit_elem == Elem::Physical && world.target.fracture_until_ms > now {
        status_taken += world.target.fracture_vuln;
        if world.trace.enabled {
            vuln_sources.push(format!(
                "碎甲易伤 +{:.1}%",
                world.target.fracture_vuln * 100.0
            ));
            active_coverages.push("碎甲".to_string());
        }
    }
    if (is_spell || has_conduct_omni) && world.target.conduct_until_ms > now {
        status_taken += world.target.conduct_vuln;
        if world.trace.enabled {
            vuln_sources.push(format!(
                "导电{}阶易伤 +{:.1}%",
                world.target.conduct_level,
                world.target.conduct_vuln * 100.0
            ));
            active_coverages.push("导电".to_string());
        }
    }
    if hit_elem == Elem::Fire && world.target.burning_until_ms > now {
        status_taken += world.target.burning_vuln;
        if world.trace.enabled {
            vuln_sources.push(format!(
                "燃烧易伤 +{:.1}%",
                world.target.burning_vuln * 100.0
            ));
            active_coverages.push("燃烧".to_string());
        }
    }
    if world.target.corrupt_until_ms > now && world.target.corrupt_shred > 0.0 {
        shred += world.target.corrupt_shred;
        if world.trace.enabled {
            res_sources.push(format!("腐蚀减抗 -{:.0}%", world.target.corrupt_shred));
            active_coverages.push("腐蚀".to_string());
        }
    }

    let attr_pct = world.runtime_all_attr_pct(slot_idx);
    let ability_scalar = r.ability_atk_scalar + panel.raw_ability_atk_scalar * attr_pct;
    let runtime_atk =
        ((r.base_atk_total as f64) * (1.0 + runtime_atk_pct) + r.flat_atk) * (1.0 + ability_scalar);
    let level_coeff = if is_reaction {
        if is_spell {
            1.0 + ((slot_static.level as f64) - 1.0) / 196.0
        } else {
            1.0 + ((slot_static.level as f64) - 1.0) / 392.0
        }
    } else {
        1.0
    };
    let arts_mult = if is_reaction {
        1.0 + world.runtime_arts_intensity(slot_idx, squad) / 100.0
    } else {
        1.0
    };
    let c_rate = (r.crit_rate + extra_crit_rate).clamp(0.0, 1.0);
    let crit_mult = 1.0 + c_rate * (r.crit_dmg + extra_crit_dmg);
    let amp_mult = 1.0 + amp;
    let vuln_mult = (1.0 + vuln) * (1.0 + status_taken);
    let stagger_mult = if is_staggered { 1.3 } else { 1.0 };
    let def_mult = 100.0 / (100.0 + world.target.def);
    let base_res = world.target.base_res[hit_elem.idx()];
    let eff_res = (base_res - shred).min(MAX_RESISTANCE);
    let res_mult = (1.0 - eff_res / 100.0).max(0.1);

    let hits = hit.hit_segments.max(1) as usize;
    let per_hit_mult = hit.mult / (hits as f64);
    let base_expected = runtime_atk
        * per_hit_mult
        * level_coeff
        * arts_mult
        * crit_mult
        * amp_mult
        * vuln_mult
        * stagger_mult
        * def_mult
        * res_mult;

    let mut total_expected = 0.0;
    let mut wb_sum = 0.0;
    let is_wolfblood = panel.weapon_passive.kind == WeaponProcKind::Wolfblood;
    let wb_vals = panel.weapon_passive.vals;

    for _ in 0..hits {
        let wb_bonus = if is_wolfblood && hit_elem == Elem::Physical {
            let wrt = &world.slots[slot_idx].weapon_rt;
            let max_st = (wb_vals[2].round() as u8).max(1);
            let mut b = wb_vals[0] * (wrt.wolfblood_stacks.min(max_st) as f64);
            if wrt.wolfblood_fury_until_ms > now {
                b += wb_vals[1];
            }
            b
        } else {
            0.0
        };
        wb_sum += wb_bonus;
        let seg_dmg = base_expected * (1.0 + dmg_bonus + wb_bonus);
        total_expected += seg_dmg;

        // Non-recursive DamageRecordingPool accumulation (e.g. 祀 笔意真伤池)
        for pool in &mut world.target.damage_pools {
            if pool.expires_combat_ms > now && pool.rate > 0.0 {
                pool.accumulated += seg_dmg * pool.rate;
            }
        }
        if world.trace.enabled {
            for pool in &world.target.damage_pools {
                if pool.expires_combat_ms > now && !active_coverages.iter().any(|x| x == pool.label)
                {
                    active_coverages.push(pool.label.to_string());
                }
            }
        }

        if is_wolfblood {
            let wrt = &mut world.slots[slot_idx].weapon_rt;
            let max_st = (wb_vals[2].round() as u8).max(1);
            let dur_ms = (wb_vals[3].max(5.0) * 1000.0).round() as u64;
            wrt.wolfblood_crit_milli += (c_rate * 1000.0).round() as u32;
            while wrt.wolfblood_crit_milli >= 1000 {
                wrt.wolfblood_crit_milli -= 1000;
                if wrt.wolfblood_stacks < max_st {
                    wrt.wolfblood_stacks += 1;
                }
                if wrt.wolfblood_stacks >= max_st && wrt.wolfblood_fury_until_ms <= now {
                    wrt.wolfblood_fury_until_ms = now + dur_ms;
                }
            }
        }
    }

    // Apply poise AFTER damage calculation (matching official hit resolution order)
    if hit.poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_u8, squad, hit.poise, pending_facts);
    }

    // Post-hit crit stack procs: M.I.警用 & 艺术暴君
    if !is_reaction && c_rate > 0.0 {
        if panel.suit_passive.kind == SuitProcKind::MiPolice {
            let mut rem = (hits as f64) * c_rate;
            while rem > 1e-6 {
                let w = rem.min(1.0);
                world.slots[slot_idx]
                    .suit_rt
                    .stacks
                    .add_weighted_stack(5, now, now + 5_000, w);
                rem -= w;
            }
        }
        if panel.weapon_passive.kind == WeaponProcKind::ArtTyrant
            && matches!(hit.kind, HitSkillKind::Battle | HitSkillKind::Combo)
            && panel.weapon_passive.vals[0] > 0.0
        {
            let wrt = &mut world.slots[slot_idx].weapon_rt;
            if now >= wrt.stacks.icd_until_ms {
                wrt.stacks.icd_until_ms = now + 100;
                let proc_prob = 1.0 - (1.0 - c_rate).powi(hits as i32);
                wrt.stacks
                    .add_weighted_stack(3, now, now + 30_000, proc_prob);
            }
        }
    }

    // Bookkeeping totals & exact first-order partial derivatives for gear adaptation
    let active_pool_rate: f64 = world
        .target
        .damage_pools
        .iter()
        .filter(|p| p.expires_combat_ms > now && p.rate > 0.0)
        .map(|p| p.rate)
        .sum();
    let pool_amp = 1.0 + active_pool_rate;
    let team_total_expected = total_expected * pool_amp;
    let dmg_base_sum = (hits as f64) * base_expected * pool_amp;

    {
        let sens = &mut world.slots[slot_idx].stats.sensitivity;
        if runtime_atk > 1e-6 {
            let atk_ratio = team_total_expected / runtime_atk;
            sens.d_flat_atk += (1.0 + ability_scalar) * atk_ratio;
            sens.d_atk_pct += (r.base_atk_total as f64) * (1.0 + ability_scalar) * atk_ratio;
            sens.d_ability_scalar +=
                ((r.base_atk_total as f64) * (1.0 + runtime_atk_pct) + r.flat_atk) * atk_ratio;
        }
        sens.d_elem_dmg[hit_elem.idx()] += dmg_base_sum;
        if is_spell {
            sens.d_spell_dmg += dmg_base_sum;
        }
        if is_staggered {
            sens.d_broken_dmg += dmg_base_sum;
        }
        if !is_reaction {
            match hit.kind {
                HitSkillKind::Attack => sens.d_normal_dmg += dmg_base_sum,
                HitSkillKind::Battle => sens.d_battle_dmg += dmg_base_sum,
                HitSkillKind::Combo => sens.d_combo_dmg += dmg_base_sum,
                HitSkillKind::Ultimate => sens.d_ult_dmg += dmg_base_sum,
                HitSkillKind::Other => {}
            }
        }
        if crit_mult > 1e-6 {
            let pre_crit = team_total_expected / crit_mult;
            if r.crit_rate + extra_crit_rate < 1.0 {
                sens.d_crit_rate += pre_crit * (r.crit_dmg + extra_crit_dmg);
            }
            sens.d_crit_dmg += pre_crit * c_rate;
        }
        if is_reaction && arts_mult > 1e-6 {
            sens.d_arts_intensity += (team_total_expected / arts_mult) * 0.01;
        }
    }

    world.total_damage += total_expected;
    if world.in_burst_section {
        world.burst_damage += total_expected;
    }
    if is_reaction {
        world.slots[slot_idx].stats.reaction_damage += total_expected;
    } else {
        world.slots[slot_idx].stats.direct_damage += total_expected;
    }

    // Trace recording
    if world.trace.enabled {
        let avg_wb = wb_sum / (hits as f64);
        let dmg_bonus_mult = 1.0 + dmg_bonus + avg_wb;
        let prog_idx = world.trace.active_program_index;
        let press_slot = world.trace.active_press_slot;

        world.trace.hits.push(HitTickReport {
            elapsed_ms: elapsed_now,
            combat_ms: now,
            slot: slot_static.slot,
            operator_name: slot_static.operator_name.clone(),
            program_index: prog_idx,
            label: hit.label.to_string(),
            element: hit_elem,
            damage: total_expected,
            is_anchor_hit: hit.is_anchor_payoff,
            is_reaction,
            is_fixed_true_dmg: false,
            active_coverages,
            missed_coverages: Vec::new(),
        });

        if let Some(pidx) = prog_idx
            && let Some(bucket) = world.trace.step_buckets.get_mut(pidx)
        {
            if is_reaction {
                bucket.reaction += total_expected;
            } else if press_slot == Some(slot_u8) {
                bucket.direct += total_expected;
            } else {
                bucket.follow_up += total_expected;
                if bucket.follow_up_operator.is_none() {
                    bucket.follow_up_operator = Some(slot_static.operator_name.clone());
                }
            }

            let want_bd = if is_reaction {
                total_expected > bucket.reaction_max_hit
            } else {
                press_slot == Some(slot_u8) && total_expected > bucket.primary_max_hit
            };
            if want_bd {
                let bd = DamageBreakdownReport {
                    hit_label: hit.label.to_string(),
                    element: hit_elem,
                    is_reaction,
                    is_fixed_true_dmg: false,
                    panel_atk: r.panel_atk,
                    runtime_atk,
                    atk_formula_note: format!(
                        "基础{} x (1 + {:.1}%) x (1 + {:.1}%能力值)",
                        r.base_atk_total,
                        runtime_atk_pct * 100.0,
                        ability_scalar * 100.0
                    ),
                    skill_multiplier: hit.mult,
                    level_coeff,
                    arts_intensity_mult: arts_mult,
                    crit_mult,
                    dmg_bonus_mult,
                    dmg_bonus_sources: dmg_sources,
                    amp_mult,
                    amp_sources,
                    vuln_mult,
                    vuln_sources,
                    stagger_mult,
                    def_mult,
                    res_mult,
                    base_res,
                    effective_res: eff_res,
                    res_sources,
                    expected_damage: total_expected,
                };
                if is_reaction {
                    bucket.reaction_max_hit = total_expected;
                    bucket.reaction_breakdown = Some(bd);
                } else {
                    bucket.primary_max_hit = total_expected;
                    bucket.primary_breakdown = Some(bd);
                }
            }
        }
    }

    total_expected
}

pub fn settle_fixed_true_damage(
    world: &mut WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    amount: f64,
    poise: f64,
    label: &'static str,
    pending_facts: &mut Vec<CombatFact>,
) -> f64 {
    if poise > 0.0 {
        apply_poise_and_check_stagger(world, slot_idx as u8, squad, poise, pending_facts);
    }
    if amount <= 0.0 {
        return 0.0;
    }
    // IMPORTANT: True damage pool settlement does NOT recursively re-record into any DamageRecordingPool!
    world.total_damage += amount;
    if world.in_burst_section {
        world.burst_damage += amount;
    }
    world.slots[slot_idx].stats.true_damage += amount;

    if world.trace.enabled {
        let now = world.clock.combat_ms;
        let elapsed_now = world.clock.elapsed_ms;
        let slot_static = &squad[slot_idx];
        let prog_idx = world.trace.active_program_index;
        let press_slot = world.trace.active_press_slot;

        world.trace.hits.push(HitTickReport {
            elapsed_ms: elapsed_now,
            combat_ms: now,
            slot: slot_static.slot,
            operator_name: slot_static.operator_name.clone(),
            program_index: prog_idx,
            label: label.to_string(),
            element: slot_static.panel.report.element,
            damage: amount,
            is_anchor_hit: false,
            is_reaction: false,
            is_fixed_true_dmg: true,
            active_coverages: Vec::new(),
            missed_coverages: Vec::new(),
        });

        if let Some(pidx) = prog_idx
            && let Some(bucket) = world.trace.step_buckets.get_mut(pidx)
        {
            if press_slot == Some(slot_idx as u8) {
                bucket.direct += amount;
            } else {
                bucket.follow_up += amount;
                if bucket.follow_up_operator.is_none() {
                    bucket.follow_up_operator = Some(slot_static.operator_name.clone());
                }
            }
        }
    }

    amount
}
