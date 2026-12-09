//! Move this container's first-person identity between hosts.
//!
//!   op-perspective export --to HOST     on the old host, bridge stopped
//!   op-perspective import --host HOST   on the new host, bridge stopped

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match op_grpc_bridge::perspective_command(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("op-perspective: {error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}
