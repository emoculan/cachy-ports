//! Multi-call binary entrypoint for `cachy-ports` and `cachy-ports-helper`.

use std::env;
use std::path::Path;
use std::process::ExitCode;

use cachy_ports::{cli, helper};

fn is_helper_arg(arg: &str) -> bool {
    matches!(
        arg,
        "--helper" | "--timeout" | "--env-json" | "--panel-env-json" | "scan" | "signal" | "stop" | "unit"
    ) || arg.starts_with("--helper=")
        || arg.starts_with("--timeout=")
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let prog = args
        .first()
        .and_then(|s| Path::new(s).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let code = if prog == "cachy-ports-helper"
        || args.get(1).is_some_and(|a| is_helper_arg(a))
    {
        helper::run(&args[1..])
    } else {
        cli::run(&args[1..])
    };
    ExitCode::from(code.clamp(0, 255) as u8)
}
