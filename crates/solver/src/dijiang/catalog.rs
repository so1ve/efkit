use std::sync::LazyLock;

use rustc_hash::{FxHashMap, FxHashSet};
use serde::Deserialize;

use crate::combat::operators::OperatorId;

use super::types::{MfgKind, OperatorRosterInput, ResolvedOperator};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GrowMaterialKind {
    Fungus,
    Crystal,
    Mineral,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FacilitySkillEffect {
    MoodRecoveryAll {
        rate: f64,
    },
    RoomMoodConsumeDown {
        rate: f64,
    },
    ManufactureEfficiencyUp {
        #[serde(rename = "expType")]
        exp_type: MfgKind,
        rate: f64,
    },
    GrowSpeedUp {
        #[serde(rename = "growType")]
        grow_type: GrowMaterialKind,
        rate: f64,
    },
    ClueEfficiencyUp {
        rate: f64,
    },
    ClueProbabilityUp {
        #[serde(rename = "clueNo")]
        clue_no: u8,
        tier: u8,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FacilitySkillSpec {
    pub skill_id: String,
    pub unlock: u8,
    pub room_type: u8,
    pub effect: FacilitySkillEffect,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DijiangOperatorSpec {
    pub id: String,
    pub name: String,
    pub skills: Vec<FacilitySkillSpec>,
}

#[derive(Debug, Deserialize)]
struct RawDijiangSolverCatalog {
    operators: Vec<DijiangOperatorSpec>,
}

pub(crate) struct DijiangCatalog {
    operators: Vec<DijiangOperatorSpec>,
    index_by_id: FxHashMap<String, usize>,
}

impl DijiangCatalog {
    fn from_raw_json(raw_json: &str) -> Result<Self, String> {
        let raw: RawDijiangSolverCatalog = serde_json::from_str(raw_json)
            .map_err(|e| format!("dijiang-solver.json 解析失败: {e}"))?;
        let mut index_by_id = FxHashMap::default();
        for (idx, op) in raw.operators.iter().enumerate() {
            index_by_id.insert(op.id.clone(), idx);
        }
        Ok(Self {
            operators: raw.operators,
            index_by_id,
        })
    }

    fn lookup(&self, raw_id: &str) -> Option<&DijiangOperatorSpec> {
        let trimmed = raw_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(&idx) = self.index_by_id.get(trimmed) {
            return Some(&self.operators[idx]);
        }
        OperatorId::from_id_or_alias(trimmed)
            .and_then(|op| self.index_by_id.get(op.as_char_id()))
            .map(|&idx| &self.operators[idx])
    }

    pub(crate) fn resolve_roster(&self, roster: &[OperatorRosterInput]) -> Vec<ResolvedOperator> {
        let mut seen: FxHashSet<&str> = FxHashSet::default();
        let mut out = Vec::with_capacity(roster.len());

        for entry in roster {
            if !entry.owned {
                continue;
            }
            let Some(spec) = self.lookup(&entry.id) else {
                continue;
            };
            if !seen.insert(spec.id.as_str()) {
                continue;
            }

            let elite = entry.elite.min(4);
            let mut resolved = ResolvedOperator {
                id: spec.id.clone(),
                name: spec.name.clone(),
                ..Default::default()
            };

            for sk in &spec.skills {
                if sk.unlock > elite {
                    continue;
                }
                if let Some(ref active_ids) = entry.active_skill_ids
                    && !active_ids.iter().any(|id| id == &sk.skill_id)
                {
                    continue;
                }

                match (sk.room_type, &sk.effect) {
                    (0, FacilitySkillEffect::MoodRecoveryAll { rate }) => {
                        resolved.center_recovery = resolved.center_recovery.max(*rate);
                    }
                    (1, FacilitySkillEffect::RoomMoodConsumeDown { rate }) => {
                        resolved.mfg_mood_down = resolved.mfg_mood_down.max(*rate);
                    }
                    (
                        1,
                        FacilitySkillEffect::ManufactureEfficiencyUp {
                            exp_type: MfgKind::OpExp,
                            rate,
                        },
                    ) => {
                        resolved.mfg_op_exp = resolved.mfg_op_exp.max(*rate);
                    }
                    (
                        1,
                        FacilitySkillEffect::ManufactureEfficiencyUp {
                            exp_type: MfgKind::WpExp,
                            rate,
                        },
                    ) => {
                        resolved.mfg_wp_exp = resolved.mfg_wp_exp.max(*rate);
                    }
                    (2, FacilitySkillEffect::RoomMoodConsumeDown { rate }) => {
                        resolved.grow_mood_down = resolved.grow_mood_down.max(*rate);
                    }
                    (
                        2,
                        FacilitySkillEffect::GrowSpeedUp {
                            grow_type: GrowMaterialKind::Crystal,
                            rate,
                        },
                    ) => {
                        resolved.grow_crystal = resolved.grow_crystal.max(*rate);
                    }
                    (
                        2,
                        FacilitySkillEffect::GrowSpeedUp {
                            grow_type: GrowMaterialKind::Fungus,
                            rate,
                        },
                    ) => {
                        resolved.grow_fungus = resolved.grow_fungus.max(*rate);
                    }
                    (
                        2,
                        FacilitySkillEffect::GrowSpeedUp {
                            grow_type: GrowMaterialKind::Mineral,
                            rate,
                        },
                    ) => {
                        resolved.grow_mineral = resolved.grow_mineral.max(*rate);
                    }
                    (3 | 5, FacilitySkillEffect::ClueEfficiencyUp { rate }) => {
                        resolved.guest_efficiency = resolved.guest_efficiency.max(*rate);
                    }
                    (3 | 5, FacilitySkillEffect::RoomMoodConsumeDown { rate }) => {
                        resolved.guest_mood_down = resolved.guest_mood_down.max(*rate);
                    }
                    (3 | 5, FacilitySkillEffect::ClueProbabilityUp { clue_no, tier })
                        if (1..=7).contains(clue_no) && *tier > resolved.clue_tier =>
                    {
                        resolved.clue_index = *clue_no;
                        resolved.clue_tier = *tier;
                    }
                    _ => {}
                }
            }

            out.push(resolved);
        }

        out
    }
}

pub(crate) static DIJIANG_CATALOG: LazyLock<DijiangCatalog> = LazyLock::new(|| {
    DijiangCatalog::from_raw_json(include_str!("../../data/dijiang-solver.json"))
        .expect("embedded dijiang-solver.json must parse")
});
