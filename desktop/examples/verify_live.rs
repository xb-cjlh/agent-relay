//! Opt-in, read-only production API check. Never submits prompts or file jobs.
use relay_desktop::{api::Api, local, model::Snapshot};
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let (server, credential) = local::import_cli()?;
    let api = Api::new(&server, credential)?;
    api.identity().await?;
    let state: Snapshot = api.get("/api/state?view=web").await?;
    let machine = local::machine_id()?;
    let locals = state
        .devices
        .iter()
        .filter(|d| local::is_local(d, Some(&machine)))
        .count();
    let catalog: Snapshot = api
        .get("/api/state?view=web&organization=directory")
        .await?;
    let inbox: serde_json::Value = api.get("/api/notifications").await?;
    let mut messages = 0;
    if let Some(agent) = state.agents.first() {
        let page = api.conversation(&agent.id, None).await?;
        messages = page.messages.len();
    }
    println!(
        "{}",
        serde_json::json!({"authenticated":true,"devices":state.devices.len(),"local_devices":locals,"sessions_on_page":state.agents.len(),"conversation_messages_parsed":messages,"directories":catalog.directories.len(),"notification_inbox_readable":inbox["notifications"].is_array(),"production_prompts_submitted":0,"production_file_jobs_created":0})
    );
    anyhow::ensure!(locals <= 1, "More than one physical local device matched");
    Ok(())
}
