//! Read one explicitly selected device path without a cloud file job.
use anyhow::{Context, Result};
use relay_desktop::{api::Api, direct::Peer, local, model::Snapshot};
#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let device = args.next().context("device ID required")?;
    let path = args.next().context("path required")?;
    let (server, credential) = local::import_cli()?;
    let api = Api::new(&server, credential)?;
    let snapshot: Snapshot = api.get("/api/state?view=web").await?;
    let device = snapshot
        .devices
        .iter()
        .find(|d| d.id == device)
        .context("device not found")?;
    let mut peer = Peer::discover(api, device, &path)
        .await
        .context("no reachable peer")?;
    let (file, _) = peer.read().await?;
    println!(
        "{}",
        serde_json::json!({"route":"lan","bytes":file.bytes.len(),"verified":true})
    );
    Ok(())
}
