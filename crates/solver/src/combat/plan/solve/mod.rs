mod finalize;
mod loadout_opt;
mod session;
mod shard_exec;

pub(crate) use self::finalize::replay_combat;
pub use self::shard_exec::{SolveShardResult, SolveShardTask};

use std::cell::RefCell;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::combat::api::{CombatSolveRequest, CombatSolveResponse};
use crate::combat::catalog::CombatCatalogIndex;

use self::session::{ParallelSolveSession, SolveSessionStep};
use self::shard_exec::{SharedSolveEnv, execute_solve_shard};

#[cfg(not(target_arch = "wasm32"))]
fn execute_shards_native_parallel(
    catalog: &'static CombatCatalogIndex,
    env: &SharedSolveEnv,
    tasks: &[SolveShardTask],
) -> Vec<SolveShardResult> {
    let n_tasks = tasks.len();
    if n_tasks <= 1 {
        return tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, env, t))
            .collect();
    }
    let max_threads = std::thread::available_parallelism()
        .map(|n| n.get().clamp(1, 8))
        .unwrap_or(4)
        .min(n_tasks);
    if max_threads <= 1 {
        return tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, env, t))
            .collect();
    }
    let next_idx = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Option<SolveShardResult>>> =
        (0..n_tasks).map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..max_threads {
            s.spawn(|| {
                loop {
                    let i = next_idx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= n_tasks {
                        break;
                    }
                    let out = execute_solve_shard(catalog, env, &tasks[i]);
                    *results[i].lock().unwrap() = Some(out);
                }
            });
        }
    });
    results
        .into_iter()
        .map(|m| m.into_inner().unwrap().expect("shard result missing"))
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn solve_combat_serial(
    catalog: &'static CombatCatalogIndex,
    req: &CombatSolveRequest,
) -> CombatSolveResponse {
    let env = match SharedSolveEnv::build(catalog, req) {
        Ok(e) => Arc::new(e),
        Err(msg) => return CombatSolveResponse::err(msg),
    };
    let mut session = ParallelSolveSession::new(Arc::clone(&env));
    let mut step = session.start(catalog);
    while let SolveSessionStep::Pending(tasks) = step {
        let results: Vec<SolveShardResult> = tasks
            .iter()
            .map(|t| execute_solve_shard(catalog, &env, t))
            .collect();
        step = session.resume(catalog, results);
    }
    match step {
        SolveSessionStep::Done(resp) => *resp,
        SolveSessionStep::Pending(_) => unreachable!(),
    }
}

pub(crate) fn solve_combat(
    catalog: &'static CombatCatalogIndex,
    req: &CombatSolveRequest,
) -> CombatSolveResponse {
    #[cfg(target_arch = "wasm32")]
    {
        solve_combat_serial(catalog, req)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let env = match SharedSolveEnv::build(catalog, req) {
            Ok(e) => Arc::new(e),
            Err(msg) => return CombatSolveResponse::err(msg),
        };
        let mut session = ParallelSolveSession::new(Arc::clone(&env));
        let mut step = session.start(catalog);
        while let SolveSessionStep::Pending(tasks) = step {
            let results = execute_shards_native_parallel(catalog, &env, &tasks);
            step = session.resume(catalog, results);
        }
        match step {
            SolveSessionStep::Done(resp) => *resp,
            SolveSessionStep::Pending(_) => unreachable!(),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatorStepWire {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub done: bool,
    #[serde(default)]
    pub tasks: Vec<SolveShardTask>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<CombatSolveResponse>,
}

impl CoordinatorStepWire {
    pub fn err(msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(msg.into()),
            done: true,
            tasks: Vec::new(),
            response: None,
        }
    }

    fn from_step(step: SolveSessionStep) -> Self {
        match step {
            SolveSessionStep::Pending(tasks) => Self {
                ok: true,
                error: None,
                done: false,
                tasks,
                response: None,
            },
            SolveSessionStep::Done(resp) => Self {
                ok: resp.ok,
                error: resp.error.clone(),
                done: true,
                tasks: Vec::new(),
                response: Some(*resp),
            },
        }
    }
}

thread_local! {
    static WORKER_SOLVE_ENV: RefCell<Option<(u32, Arc<SharedSolveEnv>)>> = const { RefCell::new(None) };
    static COORDINATOR_SESSION: RefCell<Option<(u32, ParallelSolveSession)>> = const { RefCell::new(None) };
}

pub(crate) fn session_start(
    catalog: &'static CombatCatalogIndex,
    session_id: u32,
    req: &CombatSolveRequest,
) -> CoordinatorStepWire {
    let env = match SharedSolveEnv::build(catalog, req) {
        Ok(e) => Arc::new(e),
        Err(msg) => return CoordinatorStepWire::err(msg),
    };
    WORKER_SOLVE_ENV.with(|cell| {
        *cell.borrow_mut() = Some((session_id, Arc::clone(&env)));
    });
    let mut session = ParallelSolveSession::new(env);
    let step = session.start(catalog);
    let wire = CoordinatorStepWire::from_step(step);
    COORDINATOR_SESSION.with(|cell| {
        *cell.borrow_mut() = if wire.done {
            None
        } else {
            Some((session_id, session))
        };
    });
    wire
}

pub(crate) fn session_resume(
    catalog: &'static CombatCatalogIndex,
    session_id: u32,
    results: Vec<SolveShardResult>,
) -> CoordinatorStepWire {
    COORDINATOR_SESSION.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some((active_id, ref mut session)) = *borrow else {
            return CoordinatorStepWire::err("活跃求解会话不存在或已结束");
        };
        if active_id != session_id {
            return CoordinatorStepWire::err("求解会话 ID 已过期");
        }
        let step = session.resume(catalog, results);
        let wire = CoordinatorStepWire::from_step(step);
        if wire.done {
            *borrow = None;
        }
        wire
    })
}

pub(crate) fn seed_worker_env(
    catalog: &'static CombatCatalogIndex,
    session_id: u32,
    req: &CombatSolveRequest,
) -> Result<(), String> {
    let already_seeded = WORKER_SOLVE_ENV.with(|cell| {
        cell.borrow()
            .as_ref()
            .is_some_and(|(sid, _)| *sid == session_id)
    });
    if already_seeded {
        return Ok(());
    }
    let env = Arc::new(SharedSolveEnv::build(catalog, req)?);
    WORKER_SOLVE_ENV.with(|cell| {
        *cell.borrow_mut() = Some((session_id, env));
    });
    Ok(())
}

pub(crate) fn exec_worker_shard(
    catalog: &'static CombatCatalogIndex,
    session_id: u32,
    task: &SolveShardTask,
) -> Result<SolveShardResult, String> {
    let env = WORKER_SOLVE_ENV.with(|cell| {
        cell.borrow()
            .as_ref()
            .and_then(|(sid, env)| (*sid == session_id).then(|| Arc::clone(env)))
    });
    let Some(env) = env else {
        return Err(format!("Worker 未缓存会话 {session_id} 的求解上下文"));
    };
    Ok(execute_solve_shard(catalog, &env, task))
}

#[cfg(test)]
mod tests {
    use crate::combat::api::{ResolvedRole, RoleIntent, SlotLoadoutInput};
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::global_catalog;
    use crate::combat::engine::world::PreCompiledSquadTemplate;
    use crate::combat::plan::contract::select_controller_candidates;

    #[test]
    fn test_select_controller_candidates_prefers_cores_over_support() {
        let cat = global_catalog();
        let mk_input = |name: &str| {
            let o = cat.operator_by_name(name).unwrap();
            SlotLoadoutInput {
                operator_id: o.id.clone(),
                operator_name: o.name.clone(),
                level: 90,
                elite: 4,
                potential: 0,
                skill_levels: [12, 12, 12, 12],
                weapon_id: o
                    .recommended_weapons
                    .first()
                    .cloned()
                    .unwrap_or_else(|| o.default_weapon_id.clone()),
                weapon_level: 90,
                weapon_ranks: [9, 9, 4],
                equip_ids: [String::new(), String::new(), String::new(), String::new()],
                equip_forge: 3,
                role_intent: RoleIntent::Auto,
                weapon_locked: false,
                equip_locked: [false; 4],
                locked_suit_id: None,
                extra_atk_pct: 0.0,
                extra_elem_dmg: 0.0,
                extra_crit_rate: 0.0,
                extra_crit_dmg: 0.0,
                extra_ult_charge: 0.0,
                extra_arts_intensity: 0.0,
            }
        };
        let inputs = vec![
            mk_input("祀"),
            mk_input("汤汤"),
            mk_input("诀"),
            mk_input("梨诺"),
        ];
        let panels = compute_squad_panels(cat, &inputs);
        let tmpl = PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::SubCore,
                ResolvedRole::SubCore,
                ResolvedRole::PrimaryCore,
                ResolvedRole::PureSupport,
            ],
        );
        let cands = select_controller_candidates(&squad, None);
        assert_eq!(
            cands.len(),
            2,
            "expected 2 controller candidates, got {cands:?}"
        );
        assert!(
            !cands.contains(&3),
            "PureSupport 梨诺 (slot 3) must not displace core/subcore candidates: {cands:?}"
        );
    }
}
