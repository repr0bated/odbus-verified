//! Container-owned, headless responder. The notification relay launches exactly
//! one assigned turn. This process binds no listener and has no host fallback.
use std::{path::PathBuf, sync::Arc};
use op_chat_interface::{
    errors::TypedError,
    guard::SecretGuard,
    mounted::MountedBackend,
    responder::process_pending_turn,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut mount = std::env::var_os("CHAT_ROUTE_MOUNT").map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/mounts/3tchedFS"));
    let mut turn = None;
    let mut diagnose = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mount" => mount = args.next().ok_or("--mount requires a path")?.into(),
            "--process-pending-turn" => turn = Some(args.next().ok_or("--process-pending-turn requires a UUID")?),
            "--diagnose-receipt" => diagnose = true,
            "--help" | "-h" => {
                println!(
                    "chat-route --process-pending-turn <UUID> [--mount <identity-bound 3tchedFS>]\n\
                     chat-route --diagnose-receipt [--mount <identity-bound 3tchedFS>]"
                );
                return Ok(());
            }
            _ => return Err("unsupported argument; no standalone host ChatService is available".into()),
        }
    }
    if diagnose {
        report(MountedBackend::diagnose_receipt(&mount).await.map(|_| ()))?;
        return Ok(());
    }
    let turn = turn.ok_or("--process-pending-turn is required")?;
    let backend = match MountedBackend::open(&mount, Arc::new(SecretGuard::new())) {
        Ok(backend) => backend,
        Err(error) => {
            report_error(&error);
            return Err(error.into());
        }
    };
    eprintln!(
        "chat-route processing turn: turn_id={turn} principal_id={} session_id={}",
        backend.identity().principal_id,
        backend.identity().session_id
    );
    report(process_pending_turn(&backend, &turn).await)?;
    Ok(())
}

fn report(result: Result<(), TypedError>) -> Result<(), TypedError> {
    match result {
        Ok(()) => Ok(()),
        Err(error) => {
            report_error(&error);
            Err(error)
        }
    }
}

fn report_error(error: &TypedError) {
    // Structured stderr for journald; Debug of TypedError also carries detail.
    match serde_json::to_string(error) {
        Ok(json) => eprintln!("chat-route typed error: {json}"),
        Err(_) => eprintln!("chat-route typed error: {error}"),
    }
}
