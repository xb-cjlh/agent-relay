use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashMap;

fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or_else(|| v.as_i64().unwrap_or(0) != 0))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub machine_id: Option<String>,
    #[serde(default)]
    pub online: bool,
    #[serde(default)]
    pub capabilities: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub cwd: String,
    #[serde(default)]
    pub custom_title: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default, deserialize_with = "flag")]
    pub favorite: bool,
    #[serde(default, deserialize_with = "flag")]
    pub controllable: bool,
    #[serde(default, deserialize_with = "flag")]
    pub busy: bool,
    #[serde(default, alias = "activity")]
    pub last_activity: f64,
    #[serde(default)]
    pub preview: Option<String>,
}
impl Agent {
    pub fn title(&self) -> &str {
        self.custom_title
            .as_deref()
            .filter(|s| !s.is_empty())
            .or(self.title.as_deref().filter(|s| !s.is_empty()))
            .unwrap_or(&self.name)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Snapshot {
    #[serde(default)]
    pub directories: Vec<Value>,
    #[serde(default)]
    pub artifacts: Vec<Value>,
    #[serde(default)]
    pub jobs: Vec<Value>,
    #[serde(default)]
    pub devices: Vec<Device>,
    #[serde(default)]
    pub agents: Vec<Agent>,
    #[serde(default)]
    pub has_more: bool,
    pub next_cursor: Option<String>,
    pub selected_agent: Option<Agent>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AgentPage {
    pub agents: Vec<Agent>,
    pub has_more: bool,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Segment {
    pub start: usize,
    pub end: usize,
    pub created_at: f64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub size: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub role: String,
    pub content: Option<String>,
    pub created_at: f64,
    #[serde(default)]
    pub segments: Vec<Segment>,
    pub status: Option<String>,
    pub error: Option<String>,
    pub diagnostics: Option<String>,
    #[serde(default)]
    pub images: Vec<Attachment>,
    #[serde(default)]
    pub files: Vec<Attachment>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub status: String,
    pub artifact_id: Option<String>,
    pub error: Option<String>,
    pub result: Option<Value>,
    #[serde(default)]
    pub output: String,
}
impl Job {
    pub fn terminal(&self) -> bool {
        matches!(self.status.as_str(), "succeeded" | "failed" | "cancelled")
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Approval {
    pub id: String,
    pub job_id: String,
    pub method: String,
    pub details: Value,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Conversation {
    pub agent: Agent,
    pub messages: Vec<Message>,
    pub has_more: bool,
    pub active_jobs: Vec<Job>,
    #[serde(default)]
    pub approvals: Vec<Approval>,
    #[serde(default)]
    pub suppressed_message_ids: Vec<String>,
}

#[derive(Clone, Default)]
pub struct History {
    pub messages: HashMap<String, Message>,
    pub has_more: bool,
    pub jobs: Vec<Job>,
    pub approvals: Vec<Approval>,
}
impl History {
    pub fn merge(&mut self, page: Conversation, older: bool) {
        let first = self.messages.is_empty();
        for id in page.suppressed_message_ids {
            self.messages.remove(&id);
        }
        for m in page.messages {
            self.messages.insert(m.id.clone(), m);
        }
        if older || first {
            self.has_more = page.has_more;
        }
        if !older || first {
            self.jobs = page.active_jobs;
            self.approvals = page.approvals;
        }
    }
    pub fn cursor(&self) -> Option<String> {
        self.messages
            .values()
            .min_by(|a, b| a.created_at.total_cmp(&b.created_at).then(a.id.cmp(&b.id)))
            .map(|m| format!("{}|{}", m.created_at, m.id))
    }
    pub fn timeline(&self) -> Vec<TimelineRow> {
        let mut rows = Vec::new();
        for m in self.messages.values() {
            let text = m.content.as_deref().unwrap_or("");
            if text.is_empty() && m.status.as_deref() == Some("queued") && m.role == "assistant" {
                continue;
            }
            if m.role == "assistant" && !m.segments.is_empty() {
                for (index, s) in m.segments.iter().enumerate() {
                    rows.push(TimelineRow {
                        message: m.clone(),
                        text: utf16_slice(text, s.start, s.end),
                        time: s.created_at,
                        part: s.start,
                        last: index + 1 == m.segments.len(),
                    });
                }
            } else {
                rows.push(TimelineRow {
                    message: m.clone(),
                    text: text.into(),
                    time: m.created_at,
                    part: 0,
                    last: true,
                });
            }
        }
        rows.sort_by(|a, b| {
            a.time
                .total_cmp(&b.time)
                .then(a.message.id.cmp(&b.message.id))
                .then(a.part.cmp(&b.part))
        });
        rows
    }
}
#[derive(Clone)]
pub struct TimelineRow {
    pub message: Message,
    pub text: String,
    pub time: f64,
    pub part: usize,
    pub last: bool,
}
fn utf16_slice(text: &str, start: usize, end: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&units[start.min(units.len())..end.max(start).min(units.len())])
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FileMetadata {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FileGrant {
    #[serde(flatten)]
    pub file: FileMetadata,
    pub storage: String,
    pub url: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Preferences {
    pub server: String,
    #[serde(default)]
    pub selected: String,
}
