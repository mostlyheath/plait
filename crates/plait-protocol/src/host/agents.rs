//! Wire types for agents and background commands started by a thread's harness.
//! `docs/HOST.md` "Agents a thread starts" is the contract.

use super::{ToolStatus, harness::HarnessId};
use serde::Deserialize;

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
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Stopped | Self::Unknown
        )
    }
}

/// The latest step a running agent is performing; live only and never stored.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentDoing {
    pub name: String,
    pub target: Option<String>,
}

// A newer host may report a harness ID this build does not know; read it as None.
fn decode_harness<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<HarnessId>, D::Error> {
    Ok(
        match Option::<String>::deserialize(deserializer)?.as_deref() {
            Some("pi") => Some(HarnessId::Pi),
            Some("codex") => Some(HarnessId::Codex),
            Some("claude") => Some(HarnessId::Claude),
            _ => None,
        },
    )
}

/// One agent or background command reported by the host for a thread.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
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
    #[serde(deserialize_with = "decode_harness")]
    pub harness: Option<HarnessId>,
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

/// Reply to `thread_agents`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadAgentsReply {
    pub schema: u32,
    pub agents: Vec<Agent>,
    pub before: Option<String>,
    pub revision: u64,
    pub dropped: u64,
}

/// One recorded step in a `thread_agent` detail reply.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AgentStep {
    pub name: String,
    pub target: Option<String>,
    pub status: ToolStatus,
}

/// Reply to `thread_agent`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreadAgentReply {
    pub schema: u32,
    pub agent: Agent,
    pub prompt: Option<String>,
    pub result: Option<String>,
    pub steps: Vec<AgentStep>,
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
    fn contract_summary_example_parses() {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wrapper {
            agents: ThreadAgents,
        }
        let parsed: Wrapper =
            serde_json::from_str(r#"{"agents":{"running":2,"commands":1,"revision":7}}"#).unwrap();
        assert_eq!(
            parsed.agents,
            ThreadAgents {
                running: 2,
                commands: 1,
                revision: 7,
            }
        );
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
    fn harness_is_read_leniently_and_unknown_values_become_none() {
        let cases = [
            (json!(null), None, false),
            (json!("pi"), Some(HarnessId::Pi), true),
            (json!("codex"), Some(HarnessId::Codex), true),
            (json!("claude"), Some(HarnessId::Claude), true),
            (json!("other"), None, false),
            (json!("future_harness"), None, false),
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
