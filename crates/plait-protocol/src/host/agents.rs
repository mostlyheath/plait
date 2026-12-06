//! Wire types for agents and background commands started by a thread's harness.
//! `docs/HOST.md` "Agents a thread starts" is the contract.

use super::{ToolStatus, harness::HarnessId};
use serde::{Deserialize, Deserializer, Serialize, de::Error};

/// Whether a reported entry is an agent or a background command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Agent,
    Command,
}

/// Lifecycle state of an agent or background command.
///
/// Any state string this client does not know decodes as `Unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Starting,
    Running,
    Paused,
    Completed,
    Failed,
    Stopped,
    #[serde(other)]
    Unknown,
}

impl AgentState {
    /// Whether the agent is actively starting or running.
    pub fn is_running(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }

    /// Whether the agent has reached a terminal state, including `Unknown`.
    pub fn is_ended(self) -> bool {
        self.has_reported_end() || self == Self::Unknown
    }

    /// Whether the harness reported how the agent ended.
    pub fn has_reported_end(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Stopped)
    }
}

/// The latest step a running agent is performing; live only and never stored.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDoing {
    pub name: String,
    #[serde(deserialize_with = "nullable")]
    pub target: Option<String>,
}

// Option fields on this wire shape must be present, even when null.
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(deserializer)
}

fn schema_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    match u32::deserialize(deserializer)? {
        1 => Ok(1),
        schema => Err(D::Error::custom(format!(
            "unsupported agent schema {schema}"
        ))),
    }
}

fn decode_harness<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<HarnessId>, D::Error> {
    Ok(
        match Option::<String>::deserialize(deserializer)?.as_deref() {
            Some("pi") => Some(HarnessId::Pi),
            Some("codex") => Some(HarnessId::Codex),
            Some("claude") => Some(HarnessId::Claude),
            Some(_) => Some(HarnessId::Other),
            None => None,
        },
    )
}

/// One agent or background command reported by the host for a thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub id: String,
    pub kind: AgentKind,
    pub state: AgentState,
    pub task: String,
    pub run: String,
    pub started_at: u64,
    pub ended_at: Option<u64>,
    pub call: Option<String>,
    pub parent: Option<String>,
    pub name: Option<String>,
    pub doing: Option<AgentDoing>,
    pub note: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub steps: Option<u64>,
    pub tokens: Option<u64>,
    pub elapsed_ms: Option<u64>,
    pub background: Option<bool>,
    pub harness: Option<HarnessId>,
}

#[derive(Deserialize)]
#[serde(remote = "Agent", deny_unknown_fields)]
struct AgentWire {
    id: String,
    kind: AgentKind,
    state: AgentState,
    task: String,
    run: String,
    started_at: u64,
    #[serde(deserialize_with = "nullable")]
    ended_at: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    call: Option<String>,
    #[serde(deserialize_with = "nullable")]
    parent: Option<String>,
    #[serde(deserialize_with = "nullable")]
    name: Option<String>,
    #[serde(deserialize_with = "nullable")]
    doing: Option<AgentDoing>,
    #[serde(deserialize_with = "nullable")]
    note: Option<String>,
    #[serde(deserialize_with = "nullable")]
    model: Option<String>,
    #[serde(deserialize_with = "nullable")]
    effort: Option<String>,
    #[serde(deserialize_with = "nullable")]
    steps: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    tokens: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    elapsed_ms: Option<u64>,
    #[serde(deserialize_with = "nullable")]
    background: Option<bool>,
    #[serde(deserialize_with = "decode_harness")]
    harness: Option<HarnessId>,
}

impl<'de> Deserialize<'de> for Agent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut agent = AgentWire::deserialize(deserializer)?;
        if agent.kind == AgentKind::Agent {
            agent.harness = None;
        }
        Ok(agent)
    }
}

impl Agent {
    /// A command running another harness's own program counts as an agent.
    pub fn counts_as_agent(&self) -> bool {
        self.kind == AgentKind::Agent || self.harness.is_some()
    }
}

/// Compact agent counts carried on a thread summary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadAgents {
    pub running: u64,
    pub commands: u64,
    pub revision: u64,
}

/// Select the latest run, or a page of the thread's full agent list.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "run", rename_all = "snake_case")]
pub enum AgentList {
    Latest,
    #[serde(untagged)]
    Page {
        #[serde(skip_serializing_if = "Option::is_none")]
        limit: Option<u32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        before: Option<String>,
    },
}

/// Reply to `thread_agents`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadAgentsReply {
    #[serde(deserialize_with = "schema_one")]
    pub schema: u32,
    pub agents: Vec<Agent>,
    #[serde(deserialize_with = "nullable")]
    pub before: Option<String>,
    pub revision: u64,
    pub dropped: u64,
}

/// One recorded step in a `thread_agent` detail reply.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentStep {
    pub name: String,
    #[serde(deserialize_with = "nullable")]
    pub target: Option<String>,
    pub status: ToolStatus,
}

/// Reply to `thread_agent`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadAgentReply {
    #[serde(deserialize_with = "schema_one")]
    pub schema: u32,
    pub agent: Agent,
    #[serde(deserialize_with = "nullable")]
    pub prompt: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub result: Option<String>,
    pub steps: Vec<AgentStep>,
    #[serde(deserialize_with = "nullable")]
    pub steps_total: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const AGENT_EXAMPLE: &str = concat!(
        r#"{"id":"HOST_UUID","kind":"agent","state":"running","#,
        r#""task":"Find where frames are dropped","run":"STABLE_ID","#,
        r#""started_at":1764950000000,"ended_at":null,"call":"STABLE_ID","#,
        r#""parent":null,"name":"Explore","#,
        r#""doing":{"name":"read","target":"runtime/src/claude/transcript.ts"},"#,
        r#""note":null,"model":null,"effort":null,"steps":8,"tokens":19600,"#,
        r#""elapsed_ms":22000,"background":false,"harness":null}"#,
    );

    #[test]
    fn strict_thread_replies_accept_opted_in_and_legacy_shapes() {
        use crate::host::{Snapshot, ThreadSummary, history::HistoryPage};

        let mut summary = json!({"id":"t","checkout":"/repo","model":{"provider":"p","model_id":"m"},"status":"running"});
        let mut snapshot = summary.clone();
        snapshot.as_object_mut().unwrap().extend(json!({
            "messages":[],"live_text":"","tools":[],"pending_approval":null,"error":null,"truncated":false
        }).as_object().unwrap().clone());
        let mut page = json!({"items":[],"before":null});
        let read_summary = |wire| {
            serde_json::from_value::<ThreadSummary>(wire)
                .unwrap()
                .agents
        };
        assert_eq!(read_summary(summary.clone()), None);
        summary["agents"] = json!(null);
        assert_eq!(read_summary(summary.clone()), None);
        summary["agents"] = json!({"running":2,"commands":1,"revision":7});
        assert_eq!(
            read_summary(summary),
            Some(ThreadAgents {
                running: 2,
                commands: 1,
                revision: 7
            })
        );

        let old: Snapshot = serde_json::from_value(snapshot.clone()).unwrap();
        assert!(old.agents.is_empty() && !old.agents_truncated);
        let old: HistoryPage = serde_json::from_value(page.clone()).unwrap();
        assert!(old.agents.is_empty() && !old.agents_truncated);
        let agent: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        for truncated in [false, true] {
            for wire in [&mut snapshot, &mut page] {
                wire["agents"] = json!([agent]);
                wire["agents_truncated"] = json!(truncated);
            }
            let snap: Snapshot = serde_json::from_value(snapshot.clone()).unwrap();
            let history: HistoryPage = serde_json::from_value(page.clone()).unwrap();
            assert_eq!(snap.agents[0].id, "HOST_UUID");
            assert_eq!(snap.agents, history.agents);
            assert_eq!(snap.agents_truncated, truncated);
            assert_eq!(history.agents_truncated, truncated);
        }
    }

    #[test]
    fn agent_reads_match_the_versionless_contract() {
        use crate::host::Request;
        for (query, expected) in [
            (
                AgentList::Latest,
                json!({"op":"thread_agents","thread_id":"HOST_UUID","run":"latest"}),
            ),
            (
                AgentList::Page {
                    limit: Some(50),
                    before: Some("CURSOR".into()),
                },
                json!({"op":"thread_agents","thread_id":"HOST_UUID","limit":50,"before":"CURSOR"}),
            ),
            (
                AgentList::Page {
                    limit: None,
                    before: None,
                },
                json!({"op":"thread_agents","thread_id":"HOST_UUID"}),
            ),
        ] {
            let req = Request::ThreadAgents {
                thread_id: "HOST_UUID".into(),
                query,
            };
            assert_eq!(
                serde_json::to_value(req.with_thread_fields(true, true)).unwrap(),
                expected
            );
        }
        let detail = Request::ThreadAgent {
            thread_id: "HOST_UUID".into(),
            agent_id: "HOST_UUID".into(),
        };
        assert_eq!(
            serde_json::to_value(detail.with_thread_fields(true, true)).unwrap(),
            json!({"op":"thread_agent","thread_id":"HOST_UUID","agent_id":"HOST_UUID"})
        );
    }

    #[test]
    fn contract_agent_example_parses() {
        let agent: Agent = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        assert_eq!(agent.id, "HOST_UUID");
        assert_eq!(agent.kind, AgentKind::Agent);
        assert_eq!(agent.state, AgentState::Running);
        assert_eq!(agent.task, "Find where frames are dropped");
        assert_eq!(agent.run, "STABLE_ID");
        assert_eq!(agent.started_at, 1_764_950_000_000);
        assert_eq!(agent.ended_at, None);
        assert_eq!(agent.call.as_deref(), Some("STABLE_ID"));
        assert_eq!(agent.parent, None);
        assert_eq!(agent.name.as_deref(), Some("Explore"));
        assert_eq!(
            agent.doing,
            Some(AgentDoing {
                name: "read".into(),
                target: Some("runtime/src/claude/transcript.ts".into()),
            })
        );
        assert_eq!(agent.note, None);
        assert_eq!(agent.model, None);
        assert_eq!(agent.effort, None);
        assert_eq!(agent.steps, Some(8));
        assert_eq!(agent.tokens, Some(19_600));
        assert_eq!(agent.elapsed_ms, Some(22_000));
        assert_eq!(agent.background, Some(false));
        assert_eq!(agent.harness, None);
        assert!(agent.counts_as_agent());
    }

    #[test]
    fn contract_thread_agents_and_thread_agent_replies_parse() {
        let list_json = r#"{"schema":1,"agents":[AGENT],"before":null,"revision":7,"dropped":0}"#
            .replace("AGENT", AGENT_EXAMPLE);
        let list: ThreadAgentsReply = serde_json::from_str(&list_json).unwrap();
        assert_eq!(list.schema, 1);
        assert_eq!(list.agents.len(), 1);
        assert_eq!(list.before, None);
        assert_eq!(list.revision, 7);
        assert_eq!(list.dropped, 0);

        let detail_json = concat!(
            r#"{"schema":1,"agent":AGENT,"prompt":"What it was asked","#,
            r#""result":"What it answered","#,
            r#""steps":[{"name":"read","target":"src/main.rs","status":"done"}],"#,
            r#""steps_total":17}"#,
        )
        .replace("AGENT", AGENT_EXAMPLE);
        let detail: ThreadAgentReply = serde_json::from_str(&detail_json).unwrap();
        assert_eq!(detail.schema, 1);
        assert_eq!(detail.agent.id, "HOST_UUID");
        assert_eq!(detail.prompt.as_deref(), Some("What it was asked"));
        assert_eq!(detail.result.as_deref(), Some("What it answered"));
        assert_eq!(
            detail.steps,
            [AgentStep {
                name: "read".into(),
                target: Some("src/main.rs".into()),
                status: ToolStatus::Done,
            }]
        );
        assert_eq!(detail.steps_total, Some(17));
    }

    #[test]
    fn unknown_state_and_all_documented_states_parse() {
        let cases = [
            ("starting", AgentState::Starting, true, false),
            ("running", AgentState::Running, true, false),
            ("paused", AgentState::Paused, false, false),
            ("completed", AgentState::Completed, false, true),
            ("failed", AgentState::Failed, false, true),
            ("stopped", AgentState::Stopped, false, true),
            ("unknown", AgentState::Unknown, false, true),
            ("future_state", AgentState::Unknown, false, true),
        ];
        for (wire, expected, running, ended) in cases {
            let mut value: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
            value["state"] = json!(wire);
            let agent: Agent = serde_json::from_value(value).unwrap();
            assert_eq!(agent.state, expected, "wire state {wire}");
            assert_eq!(agent.state.is_running(), running, "wire state {wire}");
            assert_eq!(agent.state.is_ended(), ended, "wire state {wire}");
        }
    }

    #[test]
    fn null_doing_target_and_null_step_target_parse() {
        let mut value: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        value["doing"] = json!({"name": "read", "target": null});
        let agent: Agent = serde_json::from_value(value).unwrap();
        assert_eq!(
            agent.doing,
            Some(AgentDoing {
                name: "read".into(),
                target: None,
            })
        );

        let raw_step = r#"{"name":"search","target":null,"status":"running"}"#;
        let step: AgentStep = serde_json::from_str(raw_step).unwrap();
        assert_eq!(
            step,
            AgentStep {
                name: "search".into(),
                target: None,
                status: ToolStatus::Running,
            }
        );
    }

    #[test]
    fn command_harness_distinguishes_unknown_names_from_null() {
        let cases = [
            (json!(null), None, false),
            (json!("pi"), Some(HarnessId::Pi), true),
            (json!("codex"), Some(HarnessId::Codex), true),
            (json!("claude"), Some(HarnessId::Claude), true),
            (json!("other"), Some(HarnessId::Other), true),
            (json!("future_harness"), Some(HarnessId::Other), true),
        ];
        for (wire, expected, counts_as_agent) in cases {
            let mut value: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
            value["kind"] = json!("command");
            value["harness"] = wire.clone();
            let agent: Agent = serde_json::from_value(value).unwrap();
            assert_eq!(agent.kind, AgentKind::Command);
            assert_eq!(agent.harness, expected, "wire harness {wire}");
            assert_eq!(agent.counts_as_agent(), counts_as_agent);
        }
    }

    #[test]
    fn harness_on_an_agent_is_ignored() {
        let mut value: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        value["harness"] = json!("codex");
        let agent: Agent = serde_json::from_value(value).unwrap();
        assert_eq!(agent.harness, None);
        assert!(agent.counts_as_agent());
    }

    fn assert_required<T: serde::de::DeserializeOwned>(value: &serde_json::Value, keys: &[&str]) {
        assert!(serde_json::from_value::<T>(value.clone()).is_ok());
        for &key in keys {
            let mut missing = value.clone();
            missing.as_object_mut().unwrap().remove(key).unwrap();
            assert!(
                serde_json::from_value::<T>(missing).is_err(),
                "missing {key}"
            );
        }
    }

    #[test]
    fn nullable_keys_must_be_present() {
        let agent: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        assert_required::<Agent>(
            &agent,
            &[
                "ended_at",
                "call",
                "parent",
                "name",
                "doing",
                "note",
                "model",
                "effort",
                "steps",
                "tokens",
                "elapsed_ms",
                "background",
                "harness",
            ],
        );
        assert_required::<AgentDoing>(&json!({"name":"read", "target":null}), &["target"]);
        assert_required::<AgentStep>(
            &json!({"name":"read", "target":null, "status":"done"}),
            &["target"],
        );
        assert_required::<ThreadAgentsReply>(
            &json!({"schema":1, "agents":[], "before":null, "revision":0, "dropped":0}),
            &["before"],
        );
        assert_required::<ThreadAgentReply>(
            &json!({"schema":1, "agent":agent, "prompt":null, "result":null, "steps":[], "steps_total":null}),
            &["prompt", "result", "steps_total"],
        );
    }

    #[test]
    fn unsupported_reply_schemas_are_rejected() {
        let agent: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        let list = json!({"schema":2, "agents":[], "before":null, "revision":0, "dropped":0});
        let detail = json!({"schema":2, "agent":agent, "prompt":null, "result":null, "steps":[], "steps_total":null});
        assert!(serde_json::from_value::<ThreadAgentsReply>(list).is_err());
        assert!(serde_json::from_value::<ThreadAgentReply>(detail).is_err());
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let mut agent: serde_json::Value = serde_json::from_str(AGENT_EXAMPLE).unwrap();
        agent["extra"] = json!(true);
        assert!(serde_json::from_value::<Agent>(agent).is_err());

        let doing = r#"{"name":"read","target":null,"extra":1}"#;
        assert!(serde_json::from_str::<AgentDoing>(doing).is_err());

        let summary = r#"{"running":0,"commands":0,"revision":0,"extra":1}"#;
        assert!(serde_json::from_str::<ThreadAgents>(summary).is_err());

        let list = r#"{"schema":1,"agents":[],"before":null,"revision":0,"dropped":0,"extra":1}"#;
        assert!(serde_json::from_str::<ThreadAgentsReply>(list).is_err());

        let step = r#"{"name":"read","target":null,"status":"done","extra":1}"#;
        assert!(serde_json::from_str::<AgentStep>(step).is_err());

        let detail = concat!(
            r#"{"schema":1,"agent":AGENT,"prompt":null,"result":null,"#,
            r#""steps":[],"steps_total":null,"extra":1}"#,
        )
        .replace("AGENT", AGENT_EXAMPLE);
        assert!(serde_json::from_str::<ThreadAgentReply>(&detail).is_err());
    }
}
