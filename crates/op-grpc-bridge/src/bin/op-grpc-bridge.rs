//! Start the authenticated production door, native lungs and required owners.
//!
//! `op-grpc-bridge acknowledge-omitted [ledger-dir]` records an unapplied
//! tail and checkpoints past it. The service must be stopped.
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args = std::env::args();
    let _argv0 = args.next();
    if args.next().as_deref() == Some("acknowledge-omitted") {
        let path = args.next();
        if args.next().is_some() {
            anyhow::bail!("acknowledge-omitted takes at most one ledger path");
        }
        let ack = op_grpc_bridge::core::acknowledge_omitted_ledger(path.as_deref().map(std::path::Path::new))?;
        println!("{}", serde_json::to_string(&ack)?);
        return Ok(());
    }
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    op_grpc_bridge::run_from_env().await
}
