use super::suits::{CompiledSuitPassive, SuitProcKind};
use super::weapons::{CompiledWeaponPassive, WeaponProcKind};

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotDamageSensitivity {
    pub d_flat_atk: f64,
    pub d_atk_pct: f64,
    pub d_ability_scalar: f64,
    pub d_elem_dmg: [f64; 5],
    pub d_spell_dmg: f64,
    pub d_normal_dmg: f64,
    pub d_battle_dmg: f64,
    pub d_combo_dmg: f64,
    pub d_ult_dmg: f64,
    pub d_broken_dmg: f64,
    pub d_crit_rate: f64,
    pub d_crit_dmg: f64,
    pub d_arts_intensity: f64,
}

#[inline]
pub(super) fn clamp_ms(ms: u64) -> u32 {
    ms.min(u32::MAX as u64) as u32
}

/// Fixed-capacity unweighted stack expiry buffer in `u32` combat milliseconds
/// (lossless up to ~49.7 days of combat; 4 bytes per stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FixedStacks<const N: usize> {
    expiries_ms: [u32; N],
}

impl<const N: usize> Default for FixedStacks<N> {
    #[inline]
    fn default() -> Self {
        Self {
            expiries_ms: [0; N],
        }
    }
}

impl<const N: usize> FixedStacks<N> {
    #[inline]
    pub(super) fn count(&self, now_ms: u64) -> u8 {
        let now = clamp_ms(now_ms);
        self.expiries_ms.iter().filter(|&&exp| exp > now).count() as u8
    }

    pub(super) fn add_stack(&mut self, max_stacks: usize, now_ms: u64, expires_ms: u64) {
        let now = clamp_ms(now_ms);
        let exp = clamp_ms(expires_ms);
        let cap = max_stacks.clamp(1, N);
        let mut active = 0usize;
        for i in 0..N {
            let cur = self.expiries_ms[i];
            if cur > now {
                self.expiries_ms[active] = cur;
                active += 1;
            }
        }
        if active < cap {
            self.expiries_ms[active] = exp;
            active += 1;
        } else {
            self.expiries_ms.copy_within(1..cap, 0);
            self.expiries_ms[cap - 1] = exp;
            active = cap;
        }
        self.expiries_ms[active..N].fill(0);
    }
}

/// Fixed-size 10-slot deterministic weighted stack tracker (supports fractional expected crit
/// weights in milli-units while remaining `Copy`, `Eq`, `Hash`, and 60 bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct WeightedStacks10 {
    expiries_ms: [u32; 10],
    weights_milli: [u16; 10],
}

impl WeightedStacks10 {
    #[inline]
    pub(super) fn weighted_stacks(&self, now_ms: u64, max_stacks: u8) -> f64 {
        let now = clamp_ms(now_ms);
        let mut sum_milli: u32 = 0;
        for (&exp, &w) in self.expiries_ms.iter().zip(self.weights_milli.iter()) {
            if exp > now {
                sum_milli += w as u32;
            }
        }
        let cap_milli = (max_stacks as u32) * 1000;
        (sum_milli.min(cap_milli) as f64) / 1000.0
    }

    fn add_full_stack(&mut self, max_stacks: usize, now: u32, exp: u32) {
        let cap = max_stacks.clamp(1, 10);
        let mut active = 0usize;
        for i in 0..10 {
            let cur = self.expiries_ms[i];
            if cur > now {
                self.expiries_ms[active] = cur;
                self.weights_milli[active] = 1000;
                active += 1;
            }
        }
        if active < cap {
            self.expiries_ms[active] = exp;
            self.weights_milli[active] = 1000;
            active += 1;
        } else {
            self.expiries_ms.copy_within(1..cap, 0);
            self.weights_milli.copy_within(1..cap, 0);
            self.expiries_ms[cap - 1] = exp;
            self.weights_milli[cap - 1] = 1000;
            active = cap;
        }
        self.expiries_ms[active..10].fill(0);
        self.weights_milli[active..10].fill(0);
    }

    pub(super) fn add_weighted_stack(
        &mut self,
        max_stacks: usize,
        now_ms: u64,
        expires_ms: u64,
        weight: f64,
    ) {
        let w_milli = (weight * 1000.0).round() as i32;
        if w_milli <= 0 {
            return;
        }
        let now = clamp_ms(now_ms);
        let exp = clamp_ms(expires_ms);
        if w_milli >= 1000 {
            self.add_full_stack(max_stacks, now, exp);
            return;
        }
        let mut active = 0usize;
        for i in 0..10 {
            let cur = self.expiries_ms[i];
            if cur > now {
                self.expiries_ms[active] = cur;
                self.weights_milli[active] = self.weights_milli[i];
                active += 1;
            }
        }
        if active < 10 {
            self.expiries_ms[active] = exp;
            self.weights_milli[active] = w_milli as u16;
            active += 1;
        } else {
            self.expiries_ms.copy_within(1..10, 0);
            self.weights_milli.copy_within(1..10, 0);
            self.expiries_ms[9] = exp;
            self.weights_milli[9] = w_milli as u16;
        }
        self.expiries_ms[active..10].fill(0);
        self.weights_milli[active..10].fill(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WeaponLocalState {
    #[default]
    None,
    CastOnceFlag {
        triggered: bool,
    },
    JunctionPoint {
        stacks: FixedStacks<2>,
        cast_triggered: bool,
    },
    JadeVessel {
        armed: bool,
        until_ms: u32,
        active_cast_armed: bool,
        cast_triggered: bool,
    },
    GrandVision {
        armed: bool,
        until_ms: u32,
        armed_at_ms: u32,
        active_cast_armed: bool,
    },
    LupineScarlet {
        stacks: u8,
        crit_milli: u32,
        fury_until_ms: u32,
    },
    Clannibal {
        cd_until_ms: u32,
    },
    LoneBarge {
        stacks: FixedStacks<3>,
    },
    PhantomPain {
        stacks: FixedStacks<5>,
    },
    SunderingSteel {
        stacks: FixedStacks<5>,
        icd_until_ms: u32,
    },
    ArtzyTyrannical {
        stacks: WeightedStacks10,
        icd_until_ms: u32,
    },
    BedazzlingNightDebut {
        per_slot_stacks: [FixedStacks<4>; 4],
    },
}

impl WeaponLocalState {
    pub fn for_passive(wp: &CompiledWeaponPassive) -> Self {
        match wp.kind {
            WeaponProcKind::DreamsOfTheStarryBeach
            | WeaponProcKind::DetonationUnit
            | WeaponProcKind::MountainBearer => Self::CastOnceFlag { triggered: false },
            WeaponProcKind::JunctionPoint => Self::JunctionPoint {
                stacks: FixedStacks::default(),
                cast_triggered: false,
            },
            WeaponProcKind::JadeVessel => Self::JadeVessel {
                armed: false,
                until_ms: 0,
                active_cast_armed: false,
                cast_triggered: false,
            },
            WeaponProcKind::GrandVision => Self::GrandVision {
                armed: false,
                until_ms: 0,
                armed_at_ms: 0,
                active_cast_armed: false,
            },
            WeaponProcKind::LupineScarlet => Self::LupineScarlet {
                stacks: 0,
                crit_milli: 0,
                fury_until_ms: 0,
            },
            WeaponProcKind::Clannibal => Self::Clannibal { cd_until_ms: 0 },
            WeaponProcKind::LoneBarge => Self::LoneBarge {
                stacks: FixedStacks::default(),
            },
            WeaponProcKind::PhantomPain => Self::PhantomPain {
                stacks: FixedStacks::default(),
            },
            WeaponProcKind::SunderingSteel => Self::SunderingSteel {
                stacks: FixedStacks::default(),
                icd_until_ms: 0,
            },
            WeaponProcKind::ArtzyTyrannical => Self::ArtzyTyrannical {
                stacks: WeightedStacks10::default(),
                icd_until_ms: 0,
            },
            WeaponProcKind::BedazzlingNightDebut => Self::BedazzlingNightDebut {
                per_slot_stacks: [FixedStacks::default(); 4],
            },
            _ => Self::None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SuitLocalState {
    #[default]
    None,
    EternalXiranite {
        cast_triggered: bool,
    },
    Swordmancer {
        cd_until_ms: u32,
    },
    Qingbo {
        stacks: FixedStacks<2>,
    },
    DeepRampart {
        stacks: FixedStacks<3>,
        icd_until_ms: u32,
    },
    Xiranflow {
        stacks: FixedStacks<3>,
    },
    Aethertech {
        stacks: FixedStacks<4>,
        extra_until_ms: u32,
    },
    MiSecurity {
        stacks: WeightedStacks10,
    },
}

impl SuitLocalState {
    pub fn for_passive(sp: &CompiledSuitPassive) -> Self {
        match sp.kind {
            SuitProcKind::EternalXiranite => Self::EternalXiranite {
                cast_triggered: false,
            },
            SuitProcKind::Swordmancer => Self::Swordmancer { cd_until_ms: 0 },
            SuitProcKind::Qingbo => Self::Qingbo {
                stacks: FixedStacks::default(),
            },
            SuitProcKind::DeepRampart => Self::DeepRampart {
                stacks: FixedStacks::default(),
                icd_until_ms: 0,
            },
            SuitProcKind::Xiranflow => Self::Xiranflow {
                stacks: FixedStacks::default(),
            },
            SuitProcKind::Aethertech => Self::Aethertech {
                stacks: FixedStacks::default(),
                extra_until_ms: 0,
            },
            SuitProcKind::MiSecurity => Self::MiSecurity {
                stacks: WeightedStacks10::default(),
            },
            _ => Self::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_local_state_enums_remain_compact() {
        assert!(
            std::mem::size_of::<WeaponLocalState>() <= 72,
            "WeaponLocalState grew to {} bytes",
            std::mem::size_of::<WeaponLocalState>()
        );
        assert!(
            std::mem::size_of::<SuitLocalState>() <= 72,
            "SuitLocalState grew to {} bytes",
            std::mem::size_of::<SuitLocalState>()
        );
    }
}
