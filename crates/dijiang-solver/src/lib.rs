pub(crate) mod catalog;
pub(crate) mod mask;
pub(crate) mod physics;
pub mod solver;
pub mod types;

use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

fn json_ffi<Req, Resp>(
    input_json: &str,
    handler: impl FnOnce(&Req) -> Resp,
    on_err: impl FnOnce(types::DijiangError) -> Resp,
) -> String
where
    Req: DeserializeOwned,
    Resp: Serialize,
{
    let out = match serde_json::from_str::<Req>(input_json) {
        Ok(req) => handler(&req),
        Err(err) => on_err(types::DijiangError::invalid_input(err.to_string())),
    };
    serde_json::to_string(&out).expect("dijiang FFI response must serialize")
}

#[wasm_bindgen]
pub fn solve_json(input_json: &str) -> String {
    json_ffi(input_json, solver::solve, types::SolveOutput::err)
}

#[wasm_bindgen]
pub fn evaluate_manual_json(input_json: &str) -> String {
    json_ffi(input_json, solver::evaluate_manual, types::SolveOutput::err)
}
