use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{AttrKey, Elem, GearScope, ResolvedRole, SlotLoadoutInput};
use crate::combat::build::panel::{CompiledSlotPanel, compute_single_slot_panel};
use crate::combat::catalog::{CatalogEquip, CatalogOperator, CombatCatalogIndex};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::{CompiledWeaponPassive, WeaponProcKind};
use crate::combat::operators::{
    DiscoveredOpIdx, TeamPanelAura, find_op_idx_by_char_id, query_stance_label,
};

#[derive(Clone, Debug)]
pub struct SlotGearCandidate {
    pub loadout: SlotLoadoutInput,
    pub panel: CompiledSlotPanel,
    pub is_incumbent: bool,
    pub charge_pieces: u8,
    pub damage_proxy: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct RegimeKey {
    weapon_kind: WeaponProcKind,
    suit_kind: SuitProcKind,
    stance_code: u8,
    combo_cdr_centi: u8,
    charge_bucket_2pct: u16,
}

#[derive(Clone, Copy, Debug)]
struct PieceScore {
    equip_idx: usize,
    is_charge: bool,
    is_arts: bool,
    wisd_minus_will: f64,
    dps_value: f64,
    charge_value: f64,
    arts_value: f64,
}

pub fn count_charge_pieces(catalog: &CombatCatalogIndex, equip_ids: &[String; 4]) -> u8 {
    let mut cnt = 0u8;
    for eid in equip_ids {
        if let Some(eq) = catalog.equip_by_id(eid)
            && eq
                .mods
                .iter()
                .any(|m| m.attr == "UltimateSpGainScalar" && m.values[0] > 0.0)
        {
            cnt += 1;
        }
    }
    cnt
}

pub fn score_panel_damage_proxy(panel: &CompiledSlotPanel, role: ResolvedRole) -> f64 {
    let r = &panel.report;
    let crit_mult = 1.0 + r.crit_rate.clamp(0.0, 1.0) * r.crit_dmg;
    let elem_arr = r.elem_dmg_bonus.to_array();
    let my_elem_bonus = elem_arr[r.element.idx()];
    let spell_bonus = if r.element.is_spell() {
        r.spell_dmg_bonus
    } else {
        0.0
    };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * r.normal_attack_dmg_bonus
                + 0.25 * r.battle_skill_dmg_bonus
                + 0.20 * r.combo_skill_dmg_bonus
                + 0.40 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::SubCore => {
            0.35 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.30 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::PureSupport => {
            0.30 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.35 * r.ult_skill_dmg_bonus
        }
    };
    // Approximate active suit & weapon dynamic bonus so dynamic DPS sets aren't underscored vs pure flat stats;
    // for PureSupport, prioritize team-aura suits (`长息` / `拓荒`) over selfish personal-only DPS suits!
    let selfish_scale = if role == ResolvedRole::PureSupport {
        0.25
    } else {
        1.0
    };
    let suit_dyn = match panel.suit_passive.kind {
        SuitProcKind::Donghuoyong if matches!(r.element, Elem::Fire | Elem::Natural) => {
            let v = if r.element == Elem::Fire {
                panel.suit_passive.val1
            } else {
                panel.suit_passive.val2
            };
            v * 0.72 * selfish_scale
        }
        SuitProcKind::Maichongshi if matches!(r.element, Elem::Pulse | Elem::Cryst) => {
            let v = if r.element == Elem::Pulse {
                panel.suit_passive.val1
            } else {
                panel.suit_passive.val2
            };
            v * 0.72 * selfish_scale
        }
        SuitProcKind::Chaoyong if r.element.is_spell() => {
            panel.suit_passive.val2 * 0.55 * selfish_scale
        }
        SuitProcKind::Niangu => panel.suit_passive.val1 * 0.55 * selfish_scale,
        SuitProcKind::Yinglong => {
            panel.suit_passive.val1
                * 0.65
                * if role == ResolvedRole::PureSupport {
                    0.65
                } else {
                    1.0
                }
        }
        SuitProcKind::Jiufeng if r.element == Elem::Physical => {
            panel.suit_passive.val1 * 3.0 * selfish_scale
        }
        SuitProcKind::Qingchaoyu if r.element == Elem::Physical => {
            panel.suit_passive.val1 * 2.5 * selfish_scale
        }
        SuitProcKind::MiPolice => panel.suit_passive.val1 * 3.5 * selfish_scale,
        SuitProcKind::Rangliu if r.element.is_spell() => {
            panel.suit_passive.val1 * 1.5 * selfish_scale
        }
        SuitProcKind::Qingbo => panel.suit_passive.val1 * 0.45 * selfish_scale,
        SuitProcKind::Changxi if role == ResolvedRole::PureSupport => 0.42,
        SuitProcKind::Tuohuang if role == ResolvedRole::PureSupport => 0.36,
        SuitProcKind::Changxi if role == ResolvedRole::SubCore => 0.14,
        SuitProcKind::Tuohuang if role == ResolvedRole::SubCore => 0.14,
        _ => 0.0,
    };
    let beginner_penalty = if r.active_suit_id.as_deref() == Some("suit_generaltype") {
        0.78
    } else {
        1.0
    };
    let arts_factor = if role == ResolvedRole::PureSupport {
        1.0 + (r.arts_intensity.max(0) as f64) * 0.0015
    } else {
        1.0 + (r.arts_intensity.max(0) as f64) * 0.0008
    };
    let weapon_dyn = match panel.weapon_passive.kind {
        WeaponProcKind::Jet if role != ResolvedRole::PureSupport => 0.28,
        _ => 0.0,
    };
    let bonus_mult = 1.0
        + r.all_dmg_bonus
        + r.all_skill_dmg_bonus
        + my_elem_bonus
        + spell_bonus
        + skill_avg
        + suit_dyn
        + weapon_dyn;
    r.panel_atk * crit_mult * bonus_mult * arts_factor * beginner_penalty
}

fn score_single_piece(op: &CatalogOperator, eq: &CatalogEquip, forge_idx: usize) -> PieceScore {
    let mut main_v = 0.0;
    let mut sub_v = 0.0;
    let mut atk_pct = 0.0;
    let mut crit = 0.0;
    let mut charge = 0.0;
    let mut arts = 0.0;
    let mut dmg = 0.0;
    let mut wisd = 0.0;
    let mut will = 0.0;

    for m in &eq.mods {
        let v = m.values[forge_idx.min(3)];
        match m.attr.as_str() {
            "Str" => {
                if op.main_attr == AttrKey::Str {
                    main_v += v;
                } else if op.sub_attr == AttrKey::Str {
                    sub_v += v;
                }
            }
            "Agi" => {
                if op.main_attr == AttrKey::Agi {
                    main_v += v;
                } else if op.sub_attr == AttrKey::Agi {
                    sub_v += v;
                }
            }
            "Wisd" => {
                wisd += v;
                if op.main_attr == AttrKey::Wisd {
                    main_v += v;
                } else if op.sub_attr == AttrKey::Wisd {
                    sub_v += v;
                }
            }
            "Will" => {
                will += v;
                if op.main_attr == AttrKey::Will {
                    main_v += v;
                } else if op.sub_attr == AttrKey::Will {
                    sub_v += v;
                }
            }
            "Main" => {
                if v < 2.0 {
                    main_v += v * 280.0;
                } else {
                    main_v += v;
                }
            }
            "Sub" => {
                if v < 2.0 {
                    sub_v += v * 220.0;
                } else {
                    sub_v += v;
                }
            }
            "Atk" => {
                if v < 2.0 {
                    atk_pct += v;
                } else {
                    atk_pct += v / 800.0;
                }
            }
            "CriticalRate" => crit += v,
            "UltimateSpGainScalar" => charge += v,
            "PhysicalAndSpellInflictionEnhance" => arts += v,
            "NormalAttackDamageIncrease" => dmg += v * 0.35,
            "NormalSkillDamageIncrease" => dmg += v * 0.65,
            "ComboSkillDamageIncrease" => dmg += v * 0.60,
            "UltimateSkillDamageIncrease" => dmg += v * 0.75,
            "AllSkillDamageIncrease" => dmg += v * 0.90,
            "SpellDamageIncrease" if op.element.is_spell() => dmg += v * 0.95,
            "PhysicalDamageIncrease" if op.element == Elem::Physical => dmg += v * 0.95,
            "FireAndNaturalDamageIncrease" if matches!(op.element, Elem::Fire | Elem::Natural) => {
                dmg += v * 0.95;
            }
            "CrystAndPulseDamageIncrease" if matches!(op.element, Elem::Cryst | Elem::Pulse) => {
                dmg += v * 0.95;
            }
            "DamageToBrokenUnitIncrease" => dmg += v * 0.25,
            _ => {}
        }
    }

    let dps_value =
        main_v * 0.005 + sub_v * 0.002 + atk_pct * 0.85 + crit * 0.75 + dmg * 0.80 + arts * 0.0012;

    PieceScore {
        equip_idx: 0,
        is_charge: charge > 0.0,
        is_arts: arts > 0.0,
        wisd_minus_will: wisd - will,
        dps_value,
        charge_value: charge,
        arts_value: arts,
    }
}

fn select_shortlist_for_part(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    has_stance: bool,
    part: usize,
    forge_idx: usize,
    locked_id: Option<&str>,
    suit_filter: Option<&str>,
) -> Vec<usize> {
    if let Some(lid) = locked_id
        && let Some(&idx) = catalog.equip_idx_by_id.get(lid)
    {
        if let Some(sf) = suit_filter {
            if catalog.raw.t4_equips[idx].suit_id == sf {
                return vec![idx];
            } else {
                return Vec::new();
            }
        }
        return vec![idx];
    }

    let has_non_general_off = suit_filter.is_none()
        && catalog.equips_by_part[part].iter().any(|&idx| {
            let sid = catalog.raw.t4_equips[idx].suit_id.as_str();
            sid != "suit_generaltype" && sid != "suit_heal01"
        });

    let mut scored: Vec<PieceScore> = catalog.equips_by_part[part]
        .iter()
        .copied()
        .filter(|&idx| {
            let eq = &catalog.raw.t4_equips[idx];
            match suit_filter {
                Some(sf) => eq.suit_id == sf,
                None => {
                    !has_non_general_off
                        || (eq.suit_id != "suit_generaltype" && eq.suit_id != "suit_heal01")
                }
            }
        })
        .map(|idx| {
            let mut ps = score_single_piece(op, &catalog.raw.t4_equips[idx], forge_idx);
            ps.equip_idx = idx;
            ps
        })
        .collect();

    if scored.is_empty() {
        return Vec::new();
    }

    // Within a single suit keep top non-charge DPS pieces, top charge pieces, and (for dual-stance kits) Will/Wisd non-charge pieces
    if suit_filter.is_some() {
        let cap = if has_stance { 7 } else { 6 };
        if scored.len() <= cap {
            scored.sort_by(|a, b| b.dps_value.total_cmp(&a.dps_value));
            return scored.into_iter().map(|s| s.equip_idx).collect();
        }
        let mut s_keep = Vec::with_capacity(cap);
        scored.sort_by(|a, b| b.dps_value.total_cmp(&a.dps_value));
        for s in scored.iter().filter(|s| !s.is_charge).take(3) {
            if !s_keep.contains(&s.equip_idx) {
                s_keep.push(s.equip_idx);
            }
        }
        if has_stance {
            if let Some(best_will_nc) = scored
                .iter()
                .filter(|s| !s.is_charge)
                .min_by(|a, b| a.wisd_minus_will.total_cmp(&b.wisd_minus_will))
                && !s_keep.contains(&best_will_nc.equip_idx)
            {
                s_keep.push(best_will_nc.equip_idx);
            }
            if let Some(best_wisd_nc) = scored
                .iter()
                .filter(|s| !s.is_charge)
                .max_by(|a, b| a.wisd_minus_will.total_cmp(&b.wisd_minus_will))
                && !s_keep.contains(&best_wisd_nc.equip_idx)
            {
                s_keep.push(best_wisd_nc.equip_idx);
            }
        }
        for s in scored.iter().filter(|s| s.is_charge).take(2) {
            if !s_keep.contains(&s.equip_idx) {
                s_keep.push(s.equip_idx);
            }
        }
        for s in scored.iter().take(4) {
            if s_keep.len() >= cap {
                break;
            }
            if !s_keep.contains(&s.equip_idx) {
                s_keep.push(s.equip_idx);
            }
        }
        return s_keep;
    }

    let mut keep = Vec::with_capacity(8);
    let mut push_unique = |idx: usize| {
        if !keep.contains(&idx) {
            keep.push(idx);
        }
    };

    // Top 2 raw DPS off-pieces
    scored.sort_by(|a, b| b.dps_value.total_cmp(&a.dps_value));
    for s in scored.iter().take(2) {
        push_unique(s.equip_idx);
    }
    // Top 2 charge pieces (max charge, tie-break by dps)
    let mut charge_pieces: Vec<PieceScore> =
        scored.iter().copied().filter(|s| s.is_charge).collect();
    charge_pieces.sort_by(|a, b| {
        b.charge_value
            .total_cmp(&a.charge_value)
            .then_with(|| b.dps_value.total_cmp(&a.dps_value))
    });
    for s in charge_pieces.iter().take(2) {
        push_unique(s.equip_idx);
    }
    // Top arts piece
    if let Some(best_arts) = scored.iter().filter(|s| s.is_arts).max_by(|a, b| {
        a.arts_value
            .total_cmp(&b.arts_value)
            .then_with(|| a.dps_value.total_cmp(&b.dps_value))
    }) {
        push_unique(best_arts.equip_idx);
    }
    // If operator has Wisd/Will stance (e.g. 诀), include extreme Wisd & extreme Will pieces!
    if has_stance {
        if let Some(best_wisd) = scored
            .iter()
            .max_by(|a, b| a.wisd_minus_will.total_cmp(&b.wisd_minus_will))
        {
            push_unique(best_wisd.equip_idx);
        }
        if let Some(best_will) = scored
            .iter()
            .min_by(|a, b| a.wisd_minus_will.total_cmp(&b.wisd_minus_will))
        {
            push_unique(best_will.equip_idx);
        }
    }

    keep
}

pub fn enumerate_equip_tuples_for_suit(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    op_idx: DiscoveredOpIdx,
    forge_idx: usize,
    equip_locked: [bool; 4],
    incumbent_equips: &[String; 4],
    target_suit_id: Option<&str>,
) -> Vec<[String; 4]> {
    let has_stance = query_stance_label(op_idx, 300, 100) != query_stance_label(op_idx, 100, 300);

    let locked_opt = |pos: usize| -> Option<&str> {
        if equip_locked[pos] && !incumbent_equips[pos].is_empty() {
            Some(incumbent_equips[pos].as_str())
        } else {
            None
        }
    };

    let off_b =
        select_shortlist_for_part(catalog, op, has_stance, 0, forge_idx, locked_opt(0), None);
    let off_h =
        select_shortlist_for_part(catalog, op, has_stance, 1, forge_idx, locked_opt(1), None);
    let off_a1 =
        select_shortlist_for_part(catalog, op, has_stance, 2, forge_idx, locked_opt(2), None);
    let off_a2 =
        select_shortlist_for_part(catalog, op, has_stance, 2, forge_idx, locked_opt(3), None);

    let mut seen: FxHashSet<[usize; 4]> = FxHashSet::default();
    let mut push_tuple = |b: usize, h: usize, mut a1: usize, mut a2: usize| {
        // Canonicalize unordered accessory pair when neither accessory slot is locked
        if !equip_locked[2] && !equip_locked[3] && a1 > a2 {
            std::mem::swap(&mut a1, &mut a2);
        }
        seen.insert([b, h, a1, a2]);
    };

    match target_suit_id {
        None => {
            for &b in &off_b {
                for &h in &off_h {
                    for &a1 in &off_a1 {
                        for &a2 in &off_a2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
        }
        Some(sid) => {
            let sb = select_shortlist_for_part(
                catalog,
                op,
                has_stance,
                0,
                forge_idx,
                locked_opt(0),
                Some(sid),
            );
            let sh = select_shortlist_for_part(
                catalog,
                op,
                has_stance,
                1,
                forge_idx,
                locked_opt(1),
                Some(sid),
            );
            let sa1 = select_shortlist_for_part(
                catalog,
                op,
                has_stance,
                2,
                forge_idx,
                locked_opt(2),
                Some(sid),
            );
            let sa2 = select_shortlist_for_part(
                catalog,
                op,
                has_stance,
                2,
                forge_idx,
                locked_opt(3),
                Some(sid),
            );

            // Pattern 0: off-piece on body (suit on hand, acc1, acc2)
            for &b in &off_b {
                for &h in &sh {
                    for &a1 in &sa1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 1: off-piece on hand (suit on body, acc1, acc2)
            for &b in &sb {
                for &h in &off_h {
                    for &a1 in &sa1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 2: off-piece on acc1 (suit on body, hand, acc2)
            for &b in &sb {
                for &h in &sh {
                    for &a1 in &off_a1 {
                        for &a2 in &sa2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
            // Pattern 3: off-piece on acc2 (suit on body, hand, acc1)
            for &b in &sb {
                for &h in &sh {
                    for &a1 in &sa1 {
                        for &a2 in &off_a2 {
                            push_tuple(b, h, a1, a2);
                        }
                    }
                }
            }
        }
    }

    seen.into_iter()
        .map(|arr| {
            [
                catalog.raw.t4_equips[arr[0]].id.clone(),
                catalog.raw.t4_equips[arr[1]].id.clone(),
                catalog.raw.t4_equips[arr[2]].id.clone(),
                catalog.raw.t4_equips[arr[3]].id.clone(),
            ]
        })
        .collect()
}

pub fn enumerate_weapon_candidates(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    slot: &SlotLoadoutInput,
    gear_scope: GearScope,
    role: ResolvedRole,
) -> Vec<String> {
    let mut ids = Vec::new();
    if !slot.weapon_id.is_empty() && catalog.raw.weapons.contains_key(&slot.weapon_id) {
        ids.push(slot.weapon_id.clone());
    }
    if gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked {
        if ids.is_empty() && !op.default_weapon_id.is_empty() {
            ids.push(op.default_weapon_id.clone());
        }
        return ids;
    }

    let mut push_wpn = |wid: &str| {
        if let Some(w) = catalog.raw.weapons.get(wid)
            && w.weapon_type == op.weapon_type
            && !ids.iter().any(|x| x == wid)
        {
            ids.push(wid.to_string());
        }
    };

    if !op.default_weapon_id.is_empty() {
        push_wpn(&op.default_weapon_id);
    }
    for rec in &op.recommended_weapons {
        push_wpn(rec);
    }

    let mut pool: Vec<&str> = catalog
        .raw
        .weapons
        .values()
        .filter(|w| {
            if w.weapon_type != op.weapon_type {
                return false;
            }
            if w.rarity >= 6 {
                return true;
            }
            if w.rarity == 5 {
                if let Some(last_sk) = w.skills.last()
                    && let Some(r0) = last_sk.ranks.first()
                {
                    let passive = CompiledWeaponPassive::compile(&w.id, &w.name, &last_sk.id, r0);
                    if passive.is_team_aura() || role == ResolvedRole::PureSupport {
                        return true;
                    }
                }
                return w.skills.iter().any(|sk| {
                    sk.ranks.first().is_some_and(|b| {
                        b.contains_key("usgs")
                            || b.contains_key("usp")
                            || b.contains_key("ultimate_gain_up")
                    })
                });
            }
            false
        })
        .map(|w| w.id.as_str())
        .collect();
    pool.sort();
    for wid in pool {
        push_wpn(wid);
    }
    ids
}

fn candidate_relevant_suits<'a>(
    catalog: &'a CombatCatalogIndex,
    op: &CatalogOperator,
    role: ResolvedRole,
) -> Vec<Option<&'a str>> {
    let has_t4_combat_suits = catalog
        .active_suit_ids
        .iter()
        .any(|s| s != "suit_generaltype" && s != "suit_heal01");
    let mut out: Vec<Option<&'a str>> = Vec::with_capacity(catalog.active_suit_ids.len() + 1);
    for sid in &catalog.active_suit_ids {
        let keep = match sid.as_str() {
            "suit_generaltype" | "suit_heal01" if has_t4_combat_suits => false,
            "suit_phy01" | "suit_poise01" | "suit_crush_fracture" => {
                op.element == Elem::Physical || op.skills.battle.desc.contains("物理伤害")
            }
            "suit_fire_natr01" => {
                matches!(op.element, Elem::Fire | Elem::Natural)
                    || role == ResolvedRole::PureSupport
            }
            "suit_pulse_cryst01" => {
                matches!(op.element, Elem::Pulse | Elem::Cryst) || role == ResolvedRole::PureSupport
            }
            _ => true,
        };
        if keep {
            out.push(Some(sid.as_str()));
        }
    }
    out.push(None);
    out
}

pub fn build_slot_gear_domain(
    catalog: &CombatCatalogIndex,
    slot: &SlotLoadoutInput,
    role: ResolvedRole,
    gear_scope: GearScope,
    team_auras: &[(usize, TeamPanelAura)],
    max_candidates: usize,
) -> Vec<SlotGearCandidate> {
    let Some(op) = catalog.resolve_operator(slot.operator_key()) else {
        return Vec::new();
    };
    let Some(op_idx) = find_op_idx_by_char_id(&op.id) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    let Some(incumbent_panel) = compute_single_slot_panel(catalog, slot, team_auras) else {
        return Vec::new();
    };
    let incumbent_charge_pieces = count_charge_pieces(catalog, &slot.equip_ids);
    let incumbent_proxy = score_panel_damage_proxy(&incumbent_panel, role);
    let incumbent_cand = SlotGearCandidate {
        loadout: slot.clone(),
        panel: incumbent_panel,
        is_incumbent: true,
        charge_pieces: incumbent_charge_pieces,
        damage_proxy: incumbent_proxy,
    };

    let all_equips_locked = slot.equip_locked.iter().all(|&b| b);
    if gear_scope == GearScope::LockedOnly
        || (all_equips_locked && (gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked))
    {
        out.push(incumbent_cand);
        return out;
    }

    let has_t4_combat_suits = catalog
        .active_suit_ids
        .iter()
        .any(|s| s != "suit_generaltype" && s != "suit_heal01");
    let incumbent_is_beginner = has_t4_combat_suits
        && matches!(
            incumbent_cand.panel.report.active_suit_id.as_deref(),
            Some("suit_generaltype" | "suit_heal01")
        );
    if !incumbent_is_beginner {
        out.push(incumbent_cand.clone());
    }

    let weapon_ids = enumerate_weapon_candidates(catalog, op, slot, gear_scope, role);
    let forge_idx = slot.equip_forge.min(3) as usize;
    let has_stance = query_stance_label(op_idx, 300, 100) != query_stance_label(op_idx, 100, 300);

    let equip_tuples: Vec<[String; 4]> = if all_equips_locked {
        vec![slot.equip_ids.clone()]
    } else {
        let suits = candidate_relevant_suits(catalog, op, role);
        let mut seen_eq: FxHashSet<[String; 4]> = FxHashSet::default();
        let mut tuples = Vec::with_capacity(256);
        for target_suit in suits {
            let sub = enumerate_equip_tuples_for_suit(
                catalog,
                op,
                op_idx,
                forge_idx,
                slot.equip_locked,
                &slot.equip_ids,
                target_suit,
            );
            for eqs in sub {
                if seen_eq.insert(eqs.clone()) {
                    tuples.push(eqs);
                }
            }
        }
        tuples
    };

    // Stratify by behavioral regime and keep the strongest proxy within each regime.
    // When evaluating multiple weapons (`WeaponsAndEquips`), first extract the Pareto-optimal
    // equip tuples (~60-80 tuples) on the primary weapon before crossing with secondary weapons,
    // avoiding O(|weapons| * 1500) redundant panel compilations in WASM!
    let mut best_by_regime: FxHashMap<RegimeKey, SlotGearCandidate> = FxHashMap::default();
    let mut scratch = slot.clone();

    let mut consider_candidate =
        |wid: &str, eqs: &[String; 4], panel: CompiledSlotPanel, cp: u8| {
            if !incumbent_is_beginner && wid == slot.weapon_id && eqs == &slot.equip_ids {
                return;
            }
            let stance_code = match panel.report.active_stance.as_deref() {
                None => 0,
                Some(s) if s.contains('智') => 1,
                Some(_) => 2,
            };
            let combo_cdr_centi = (panel.report.combo_cd_reduction * 100.0).round() as u8;
            let charge_bucket_2pct = (panel.report.ult_charge_eff * 50.0).floor() as u16;
            let key = RegimeKey {
                weapon_kind: panel.weapon_passive.kind,
                suit_kind: panel.suit_passive.kind,
                stance_code,
                combo_cdr_centi,
                charge_bucket_2pct,
            };
            let proxy = score_panel_damage_proxy(&panel, role);
            let replace = match best_by_regime.get(&key) {
                None => true,
                Some(prev) => {
                    proxy > prev.damage_proxy + 1e-6
                        || ((proxy - prev.damage_proxy).abs() <= 1e-6 && cp < prev.charge_pieces)
                }
            };
            if replace {
                let mut ld = slot.clone();
                ld.weapon_id = wid.to_string();
                ld.equip_ids.clone_from(eqs);
                best_by_regime.insert(
                    key,
                    SlotGearCandidate {
                        loadout: ld,
                        panel,
                        is_incumbent: false,
                        charge_pieces: cp,
                        damage_proxy: proxy,
                    },
                );
            }
        };

    if let Some(first_wid) = weapon_ids.first() {
        scratch.weapon_id.clone_from(first_wid);
        #[derive(Clone, Copy, PartialEq, Eq, Hash)]
        struct EquipParetoKey {
            suit_kind: SuitProcKind,
            stance_code: u8,
            combo_cdr_centi: u8,
            charge_pieces: u8,
            charge_bucket_4pct: u16,
        }
        let need_cross = weapon_ids.len() > 1 && equip_tuples.len() > 64;
        let mut pareto_eq: FxHashMap<EquipParetoKey, (usize, f64)> = FxHashMap::default();
        let mut extreme_wisd_eq: FxHashMap<(SuitProcKind, u8), (usize, i32)> = FxHashMap::default();
        let mut extreme_will_eq: FxHashMap<(SuitProcKind, u8), (usize, i32)> = FxHashMap::default();

        for (t_idx, eqs) in equip_tuples.iter().enumerate() {
            scratch.equip_ids.clone_from(eqs);
            let Some(panel) = compute_single_slot_panel(catalog, &scratch, team_auras) else {
                continue;
            };
            let cp = count_charge_pieces(catalog, eqs);
            if need_cross {
                let stance_code = match panel.report.active_stance.as_deref() {
                    None => 0,
                    Some(s) if s.contains('智') => 1,
                    Some(_) => 2,
                };
                let ek = EquipParetoKey {
                    suit_kind: panel.suit_passive.kind,
                    stance_code,
                    combo_cdr_centi: (panel.report.combo_cd_reduction * 100.0).round() as u8,
                    charge_pieces: cp,
                    charge_bucket_4pct: (panel.report.ult_charge_eff * 25.0).floor() as u16,
                };
                let proxy = score_panel_damage_proxy(&panel, role);
                if pareto_eq
                    .get(&ek)
                    .is_none_or(|&(_, prev_p)| proxy > prev_p + 1e-6)
                {
                    pareto_eq.insert(ek, (t_idx, proxy));
                }
                if has_stance {
                    let diff = panel.report.wisd_val - panel.report.will_val;
                    let sk = (panel.suit_passive.kind, cp);
                    if extreme_wisd_eq.get(&sk).is_none_or(|&(_, d)| diff > d) {
                        extreme_wisd_eq.insert(sk, (t_idx, diff));
                    }
                    if extreme_will_eq.get(&sk).is_none_or(|&(_, d)| diff < d) {
                        extreme_will_eq.insert(sk, (t_idx, diff));
                    }
                }
            }
            consider_candidate(first_wid, eqs, panel, cp);
        }

        if weapon_ids.len() > 1 {
            let cross_indices: Vec<usize> = if need_cross {
                let mut idx_set: FxHashSet<usize> =
                    pareto_eq.into_values().map(|(i, _)| i).collect();
                for (i, _) in extreme_wisd_eq.into_values() {
                    idx_set.insert(i);
                }
                for (i, _) in extreme_will_eq.into_values() {
                    idx_set.insert(i);
                }
                let mut v: Vec<usize> = idx_set.into_iter().collect();
                v.sort_unstable();
                v
            } else {
                (0..equip_tuples.len()).collect()
            };

            for wid in weapon_ids.iter().skip(1) {
                scratch.weapon_id.clone_from(wid);
                for &t_idx in &cross_indices {
                    let eqs = &equip_tuples[t_idx];
                    scratch.equip_ids.clone_from(eqs);
                    let Some(panel) = compute_single_slot_panel(catalog, &scratch, team_auras)
                    else {
                        continue;
                    };
                    let cp = count_charge_pieces(catalog, eqs);
                    consider_candidate(wid, eqs, panel, cp);
                }
            }
        }
    }

    // Prioritize retaining with guaranteed budgets so `(weapon x suit)` diversity NEVER evicts the charge staircase:
    // Pass 1a: Best offensive build for each distinct `(suit_kind, stance_code)`
    // Pass 1b: Best offensive build for each distinct `(weapon_kind, stance_code)`
    // Pass 2a: Fine charge staircase (~6.25% steps + explicit max-charge build per stance)
    // Pass 2b: Per-suit 0/1/2-charge-piece breakpoints (so both DPS & team-aura suits like 长息/拓荒 can trim excess charge!)
    // Pass 3:  Remaining highest `damage_proxy` regimes up to `max_candidates`.
    let mut regimes: Vec<SlotGearCandidate> = best_by_regime.into_values().collect();
    regimes.sort_by(|a, b| {
        b.damage_proxy
            .total_cmp(&a.damage_proxy)
            .then_with(|| a.charge_pieces.cmp(&b.charge_pieces))
            .then_with(|| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
            })
    });

    let stance_of = |c: &SlotGearCandidate| -> u8 {
        match c.panel.report.active_stance.as_deref() {
            None => 0,
            Some(s) if s.contains('智') => 1,
            Some(_) => 2,
        }
    };

    let mut chosen_indices = Vec::new();
    let mut seen_suit_stance: FxHashSet<(SuitProcKind, u8)> = FxHashSet::default();
    let mut seen_wpn_stance: FxHashSet<(WeaponProcKind, u8)> = FxHashSet::default();
    let mut seen_charge_tier: FxHashSet<(u8, u16)> = FxHashSet::default();
    let mut seen_suit_piece_tier: FxHashSet<(SuitProcKind, u8, u8)> = FxHashSet::default();

    let mark_chosen = |idx: usize,
                       c: &SlotGearCandidate,
                       chosen: &mut Vec<usize>,
                       chg_set: &mut FxHashSet<(u8, u16)>,
                       sp_set: &mut FxHashSet<(SuitProcKind, u8, u8)>| {
        if !chosen.contains(&idx) {
            chosen.push(idx);
            let sc = stance_of(c);
            let cb = (c.panel.report.ult_charge_eff * 16.0).floor() as u16;
            let band = ((c.panel.report.ult_charge_eff - 1.0).max(0.0) * 5.5).floor() as u8;
            chg_set.insert((sc, cb));
            sp_set.insert((c.panel.suit_passive.kind, sc, band));
        }
    };

    let pass1_cap = (max_candidates / 2).max(8);

    // Pass 1a: Best offensive build per `(suit_kind, stance_code)`
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass1_cap {
            break;
        }
        let sc = stance_of(c);
        if seen_suit_stance.insert((c.panel.suit_passive.kind, sc)) {
            seen_wpn_stance.insert((c.panel.weapon_passive.kind, sc));
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 1b: Best offensive build per `(weapon_kind, stance_code)`
    let pass1b_cap = ((max_candidates * 11) / 20).max(pass1_cap);
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass1b_cap {
            break;
        }
        let sc = stance_of(c);
        if seen_wpn_stance.insert((c.panel.weapon_passive.kind, sc)) {
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 2a-max: Explicitly guarantee the highest-charge candidate for each available stance (and for J.E.T. when present)!
    for target_sc in [0u8, 1, 2] {
        if out.len() + chosen_indices.len() >= max_candidates {
            break;
        }
        if let Some((max_idx, max_c)) = regimes
            .iter()
            .enumerate()
            .filter(|(_, c)| stance_of(c) == target_sc)
            .max_by(|(_, a), (_, b)| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
                    .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
            })
        {
            mark_chosen(
                max_idx,
                max_c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }
    if out.len() + chosen_indices.len() < max_candidates
        && let Some((jet_max_idx, jet_max_c)) = regimes
            .iter()
            .enumerate()
            .filter(|(_, c)| c.panel.weapon_passive.kind == WeaponProcKind::Jet)
            .max_by(|(_, a), (_, b)| {
                a.panel
                    .report
                    .ult_charge_eff
                    .total_cmp(&b.panel.report.ult_charge_eff)
                    .then_with(|| a.damage_proxy.total_cmp(&b.damage_proxy))
            })
    {
        mark_chosen(
            jet_max_idx,
            jet_max_c,
            &mut chosen_indices,
            &mut seen_charge_tier,
            &mut seen_suit_piece_tier,
        );
    }

    // Pass 2a: Fine charge staircase (~6.25% steps per stance) across top-DPS suits
    let pass2a_cap = ((max_candidates * 14) / 20).max(pass1b_cap + 3);
    for (idx, c) in regimes.iter().enumerate() {
        if out.len() + chosen_indices.len() >= pass2a_cap {
            break;
        }
        if chosen_indices.contains(&idx) {
            continue;
        }
        let sc = stance_of(c);
        let cb = (c.panel.report.ult_charge_eff * 16.0).floor() as u16;
        if seen_charge_tier.insert((sc, cb)) {
            mark_chosen(
                idx,
                c,
                &mut chosen_indices,
                &mut seen_charge_tier,
                &mut seen_suit_piece_tier,
            );
        }
    }

    // Pass 2b: Per-suit 1-charge-piece / low-charge / 2-charge-piece bands (~18% steps, prioritizing band 1 `~118-136%`
    // first since Pass 1a already captured band 0 `100%` for offensive suits, so `动火用`/`50式应龙`/`脉冲式`/`长息`/`拓荒`
    // always retain their 1-charge-piece `~128%` and 2-charge-piece `~153%` breakpoints!)
    for target_band in [1u8, 0, 2, 3] {
        for (idx, c) in regimes.iter().enumerate() {
            if out.len() + chosen_indices.len() >= max_candidates {
                break;
            }
            if chosen_indices.contains(&idx) || c.panel.suit_passive.kind == SuitProcKind::None {
                continue;
            }
            let sc = stance_of(c);
            let band = ((c.panel.report.ult_charge_eff - 1.0).max(0.0) * 5.5).floor() as u8;
            if band == target_band
                && seen_suit_piece_tier.insert((c.panel.suit_passive.kind, sc, target_band))
            {
                chosen_indices.push(idx);
            }
        }
    }

    // Pass 3: Fill remaining slots by damage_proxy
    for idx in 0..regimes.len() {
        if out.len() + chosen_indices.len() >= max_candidates {
            break;
        }
        if !chosen_indices.contains(&idx) {
            chosen_indices.push(idx);
        }
    }

    let rem_cap = max_candidates.saturating_sub(out.len());
    chosen_indices.truncate(rem_cap);
    for idx in chosen_indices {
        out.push(regimes[idx].clone());
    }
    if out.is_empty() {
        out.push(incumbent_cand);
    }
    out
}
