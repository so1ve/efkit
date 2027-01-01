use crate::api::{BuffTarget, Elem, ElemFilter, ModifierSourceEntry};
use crate::engine::interpreter::{eval_post_buff_modifiers, eval_pre_buff_modifiers};
use crate::engine::observers::{SimSink, StatusChangeKind};
use crate::engine::types::{BuffRequest, HitOrder};
use crate::engine::world::{BuffEntry, SlotStaticStats, SquadSlotStatic, WorldState};
use crate::rules::{BuffConsumeOn, BuffStackMode, BuffStat, HitSkillKind, SkillMask};

#[inline]
fn mod_src(key: &'static str, value: f64) -> ModifierSourceEntry {
    ModifierSourceEntry {
        key: key.to_string(),
        value,
        stacks: None,
        elem: None,
    }
}

#[inline]
fn buff_mod_src(b: &BuffEntry, value: f64) -> ModifierSourceEntry {
    ModifierSourceEntry {
        key: b.key.to_string(),
        value,
        stacks: (b.stacks > 1).then_some(b.stacks),
        elem: match b.elem_filter {
            ElemFilter::Exact(e) => Some(e),
            _ => None,
        },
    }
}

pub enum BuffOrigin {
    Operator,
    Gear,
}

pub fn upsert_buff<S: SimSink>(
    world: &mut WorldState,
    owner_slot: u8,
    origin: BuffOrigin,
    req: &BuffRequest,
    trace: &mut S,
) {
    let now = world.clock.combat_ms;
    let exp = now + req.dur_combat_ms;

    let independent = if let BuffStackMode::Independent { max_stacks } = req.stack_mode {
        let mut count = 0;
        let oldest = world
            .buffs
            .iter()
            .enumerate()
            .filter(|(_, b)| {
                b.key == req.key && b.owner_slot == owner_slot && b.expires_combat_ms > now
            })
            .inspect(|_| count += 1)
            .min_by_key(|(_, b)| b.expires_combat_ms)
            .map(|(i, _)| i);
        if count >= max_stacks {
            world.buffs.remove(oldest.unwrap());
        }
        Some(count.min(max_stacks - 1))
    } else {
        None
    };
    let norm_target = |t: BuffTarget| match t {
        BuffTarget::SelfOnly => BuffTarget::Slot(owner_slot),
        other => other,
    };
    let req_norm_target = norm_target(req.target);
    let eff_value: f64;
    if let Some(existing) = world.buffs.iter_mut().find(|b| {
        independent.is_none()
            && b.key == req.key
            && b.owner_slot == owner_slot
            && norm_target(b.target) == req_norm_target
            && (req.stack_mode != BuffStackMode::SharedAura || b.elem_filter == req.elem_filter)
    }) {
        let alive = existing.expires_combat_ms > now;
        match req.stack_mode {
            BuffStackMode::Independent { .. } => unreachable!(),
            BuffStackMode::Recalculate => {
                existing.value = req.value;
                existing.expires_combat_ms = exp;
                trace.status(
                    world.clock,
                    world.formation_slot(owner_slot),
                    StatusChangeKind::BuffRecalculated {
                        key: req.key,
                        value: req.value,
                        until: exp,
                    },
                );
                return;
            }
            BuffStackMode::OwnerRefresh | BuffStackMode::SharedAura => {
                existing.stacks = 1;
                existing.value = req.value;
                existing.owner_slot = owner_slot;
            }
            BuffStackMode::OwnerStack { max_stacks } => {
                existing.stacks = if alive {
                    (existing.stacks + 1).min(max_stacks.max(1))
                } else {
                    1
                };
                existing.value = req.value * (existing.stacks as f64);
                existing.owner_slot = owner_slot;
            }
        }
        existing.stat = req.stat;
        existing.target = req.target;
        existing.stack_mode = req.stack_mode;
        existing.consume_on = req.consume_on;
        existing.elem_filter = req.elem_filter;
        existing.duration_combat_ms = req.dur_combat_ms.min(u32::MAX as u64) as u32;
        existing.expires_combat_ms = if alive {
            existing.expires_combat_ms.max(exp)
        } else {
            exp
        };
        eff_value = existing.value;
    } else {
        assert_ne!(req.stack_mode, BuffStackMode::Recalculate);
        eff_value = req.value;
        if req.stack_mode == BuffStackMode::SharedAura
            && !world.has_competing_shared_aura
            && world
                .buffs
                .iter()
                .any(|other| other.owner_slot != owner_slot && other.key == req.key)
        {
            world.has_competing_shared_aura = true;
        }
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
            duration_combat_ms: req.dur_combat_ms.min(u32::MAX as u64) as u32,
            expires_combat_ms: exp,
        });
    }

    if S::ENABLED {
        let mut request = *req;
        if let BuffTarget::Slot(i) = req.target {
            request.target = BuffTarget::Slot(world.formation_slot(i));
        }
        trace.status(
            world.clock,
            world.formation_slot(owner_slot),
            StatusChangeKind::BuffUpserted {
                request,
                operator: matches!(origin, BuffOrigin::Operator),
                independent,
                value: eff_value,
            },
        );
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
    pub(super) all_attr_pct: f64,
    pub(super) arts_intensity_bonus: f64,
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
    world: &WorldState,
    slot_idx: usize,
    squad: &[SquadSlotStatic],
    hit: &HitOrder,
    is_reaction: bool,
    collect_coverage: bool,
    details: bool,
) -> (HitZoneTotals, HitZoneTrace) {
    let now = world.clock.combat_ms;
    let panel = &squad[slot_idx].panel;
    let hit_elem = hit.elem;
    let is_staggered = world.target.stagger_until_ms > now;
    let mut trace = HitZoneTrace::default();

    let mut runtime_atk_pct = panel.report.permanent_atk_pct;
    let h = world.health(slot_idx);
    if h.shield_until_ms > now && h.shield > 0.0 {
        runtime_atk_pct += h.shield_atk;
    }
    let pre = eval_pre_buff_modifiers(world, squad, slot_idx, hit, is_reaction);
    runtime_atk_pct += pre.atk_pct;
    let mut extra_crit_rate = hit.extra_crit_rate + pre.crit_rate;
    let mut extra_crit_dmg = hit.extra_crit_dmg;

    let mut dmg_bonus =
        accumulate_panel_dmg_bonus(panel, hit, is_reaction, is_staggered, details, &mut trace);

    let post = eval_post_buff_modifiers(world, squad, slot_idx, hit, is_reaction);
    extra_crit_rate += post.crit_rate;
    extra_crit_dmg += post.crit_dmg;
    dmg_bonus += post.dmg_bonus + pre.dmg_bonus;
    if details {
        for &(key, add) in post.trace_dmg.iter().chain(pre.trace_dmg.iter()) {
            trace.dmg_sources.push(mod_src(key, add));
        }
    }

    let mut totals = HitZoneTotals {
        runtime_atk_pct,
        all_attr_pct: 0.0,
        arts_intensity_bonus: 0.0,
        extra_crit_rate,
        extra_crit_dmg,
        dmg_bonus,
        amp: 0.0,
        vuln: 0.0,
        status_taken: 0.0,
        shred: hit.ignore_res,
        is_staggered,
    };
    if details && hit.ignore_res > 1e-4 {
        trace
            .res_sources
            .push(mod_src("ignore_res", -hit.ignore_res));
    }
    if let Some((key, value)) = hit.cast_bonus {
        totals.dmg_bonus += value;
        if details {
            trace.dmg_sources.push(mod_src(key, value));
        }
        if collect_coverage {
            trace.active_coverages.push(key.to_string());
        }
    }

    let (elem_specific_vuln, has_conduct_omni) = accumulate_buff_zones(
        world,
        slot_idx as u8,
        hit,
        is_reaction,
        collect_coverage,
        details,
        &mut totals,
        &mut trace,
    );

    if let Some((amp_elem, rate)) = hit.elem_vuln_amp
        && rate > 1.0
    {
        let e_vuln = elem_specific_vuln[amp_elem.idx()];
        if e_vuln > 0.0 {
            let extra_v = e_vuln * (rate - 1.0);
            totals.vuln += extra_v;
            if details {
                trace.vuln_sources.push(ModifierSourceEntry {
                    key: "elem_vuln_amp".to_string(),
                    value: extra_v,
                    stacks: None,
                    elem: Some(amp_elem),
                });
            }
        }
    }

    accumulate_status_zones(
        world,
        now,
        hit_elem,
        has_conduct_omni,
        collect_coverage,
        details,
        &mut totals,
        &mut trace,
    );

    (totals, trace)
}

fn accumulate_panel_dmg_bonus(
    panel: &SlotStaticStats,
    hit: &HitOrder,
    is_reaction: bool,
    is_staggered: bool,
    details: bool,
    trace: &mut HitZoneTrace,
) -> f64 {
    let r = &panel.report;
    let hit_elem = hit.elem;
    let is_spell = hit_elem.is_spell();
    let elem_arr = r.elem_dmg_bonus.to_array();
    let mut dmg_bonus = elem_arr[hit_elem.idx()] + r.all_dmg_bonus + hit.extra_dmg_bonus;
    if is_spell {
        dmg_bonus += r.spell_dmg_bonus;
    }

    if is_staggered && r.broken_dmg_bonus > 0.0 {
        dmg_bonus += r.broken_dmg_bonus;
        if details {
            trace
                .dmg_sources
                .push(mod_src("panel_broken_dmg", r.broken_dmg_bonus));
        }
    }

    if details {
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
        let skill_entry = match hit.kind {
            HitSkillKind::Attack => Some(("panel_attack_dmg", r.normal_attack_dmg_bonus)),
            HitSkillKind::Battle => Some((
                "panel_battle_dmg",
                r.all_skill_dmg_bonus + r.battle_skill_dmg_bonus,
            )),
            HitSkillKind::Combo => Some((
                "panel_combo_dmg",
                r.all_skill_dmg_bonus + r.combo_skill_dmg_bonus,
            )),
            HitSkillKind::Ultimate => Some((
                "panel_ult_dmg",
                r.all_skill_dmg_bonus + r.ult_skill_dmg_bonus,
            )),
            HitSkillKind::Other => None,
        };
        if let Some((key, add)) = skill_entry {
            dmg_bonus += add;
            if details && add > 1e-4 {
                trace.dmg_sources.push(mod_src(key, add));
            }
        }
    }

    dmg_bonus
}

#[allow(clippy::too_many_arguments)]
fn accumulate_buff_zones(
    world: &WorldState,
    slot_u8: u8,
    hit: &HitOrder,
    is_reaction: bool,
    collect_coverage: bool,
    details: bool,
    totals: &mut HitZoneTotals,
    trace: &mut HitZoneTrace,
) -> ([f64; 5], bool) {
    let hit_elem = hit.elem;
    let mut elem_specific_vuln = [0.0_f64; 5];
    let mut has_conduct_omni = false;

    for b in world.effective_buffs(slot_u8) {
        if matches!(b.consume_on, BuffConsumeOn::NextCast(_)) {
            continue;
        }
        let elem_ok = b.elem_filter.matches(hit_elem);
        if collect_coverage
            && matches!(
                b.stat,
                BuffStat::AtkPct | BuffStat::CritRate | BuffStat::CritDmg
            )
        {
            trace.active_coverages.push(b.key.to_string());
        }
        match b.stat {
            BuffStat::AtkPct => totals.runtime_atk_pct += b.value,
            BuffStat::CritRate => totals.extra_crit_rate += b.value,
            BuffStat::CritDmg => totals.extra_crit_dmg += b.value,
            BuffStat::DmgBonus(mask) => {
                let skill_ok = mask == SkillMask::ALL || (!is_reaction && mask.matches(hit.kind));
                if elem_ok && skill_ok {
                    totals.dmg_bonus += b.value;
                    if details {
                        trace.dmg_sources.push(buff_mod_src(b, b.value));
                    }
                    if collect_coverage {
                        trace.active_coverages.push(b.key.to_string());
                    }
                }
            }
            BuffStat::Amp if elem_ok => {
                totals.amp += b.value;
                if details {
                    trace.amp_sources.push(buff_mod_src(b, b.value));
                }
                if collect_coverage {
                    trace.active_coverages.push(b.key.to_string());
                }
            }
            BuffStat::Vuln if elem_ok => {
                totals.vuln += b.value;
                if let ElemFilter::Exact(e) = b.elem_filter {
                    elem_specific_vuln[e.idx()] += b.value;
                }
                if details {
                    trace.vuln_sources.push(buff_mod_src(b, b.value));
                }
                if collect_coverage {
                    trace.active_coverages.push(b.key.to_string());
                }
            }
            BuffStat::ConductOmni => {
                has_conduct_omni = true;
            }
            BuffStat::IgnoreRes | BuffStat::ResShred if elem_ok => {
                totals.shred += b.value;
                if details {
                    trace.res_sources.push(mod_src(b.key, -b.value));
                }
                if collect_coverage {
                    trace.active_coverages.push(b.key.to_string());
                }
            }
            BuffStat::AllAttrPct => {
                totals.all_attr_pct += b.value;
            }
            BuffStat::ArtsIntensity => {
                totals.arts_intensity_bonus += b.value;
            }
            BuffStat::Amp
            | BuffStat::Vuln
            | BuffStat::IgnoreRes
            | BuffStat::ResShred
            | BuffStat::FinalStrike { .. }
            | BuffStat::BurstTaken
            | BuffStat::DefensePct
            | BuffStat::HealOutput
            | BuffStat::Shelter
            | BuffStat::DmgReduction
            | BuffStat::CrushScale => {}
        }
    }

    (elem_specific_vuln, has_conduct_omni)
}

#[allow(clippy::too_many_arguments)]
fn accumulate_status_zones(
    world: &WorldState,
    now: u64,
    hit_elem: Elem,
    has_conduct_omni: bool,
    collect_coverage: bool,
    details: bool,
    totals: &mut HitZoneTotals,
    trace: &mut HitZoneTrace,
) {
    let is_spell = hit_elem.is_spell();
    for att in &world.target.attachments {
        if let Some((filter, value)) = att.status_taken
            && filter.matches(hit_elem)
        {
            totals.status_taken += value;
            if details && value > 0.0 {
                trace.vuln_sources.push(mod_src(att.key, value));
            }
            if collect_coverage && value > 0.0 {
                trace.active_coverages.push(att.key.to_string());
            }
        }
    }
    if hit_elem == Elem::Physical && world.target.fracture_until_ms > now {
        totals.status_taken += world.target.fracture_vuln;
        if details {
            trace
                .vuln_sources
                .push(mod_src("status_fracture", world.target.fracture_vuln));
        }
        if collect_coverage {
            trace.active_coverages.push("status_fracture".to_string());
        }
    }
    if (is_spell || has_conduct_omni) && world.target.primary.is_conduct(now) {
        totals.status_taken += world.target.conduct_vuln;
        if details {
            trace.vuln_sources.push(ModifierSourceEntry {
                key: "status_conduct".to_string(),
                value: world.target.conduct_vuln,
                stacks: Some(world.target.primary.conduct_level),
                elem: None,
            });
        }
        if collect_coverage {
            trace.active_coverages.push("status_conduct".to_string());
        }
    }
    let corrupt_shred = world.target.corrupt_shred(now);
    if corrupt_shred > 0.0 {
        totals.shred += corrupt_shred;
        if details {
            trace
                .res_sources
                .push(mod_src("status_corrupt", -corrupt_shred));
        }
        if collect_coverage {
            trace.active_coverages.push("status_corrupt".to_string());
        }
    }
}
