//! A card is addressed by its thread on one connection. Generations separate
//! individual openings and revisions separate overlapping reads of that card.
use super::*;
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct CardReads {
    pub card: OpenedCard,
    requested: Option<u64>,
    busy: bool,
    // A latest-run ended row must remain in every latest reply until the next turn.
    ended_witness: Option<String>,
    not_found: HashSet<String>,
    run: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardRead {
    generation: u64,
    revision: u64,
}

impl CardReads {
    pub fn close(&mut self) {
        self.card.close();
        self.requested = None;
        self.run = None;
        self.ended_witness = None;
        self.not_found.clear();
    }

    pub fn observe(&mut self, revision: u64, busy: bool, run: Option<&str>) -> Option<CardRead> {
        if self.card.is_open()
            && ((!self.busy && busy) || run.zip(self.run.as_deref()).is_some_and(|(a, b)| a != b))
        {
            self.card.new_turn();
            self.ended_witness = None;
            self.run = None;
            self.requested = None;
        }
        if let Some(run) = run {
            self.run = Some(run.to_owned());
        }
        self.busy = busy;
        self.card.open();
        if self.requested.is_some_and(|old| old >= revision) {
            return None;
        }
        self.requested = Some(revision);
        Some(CardRead {
            generation: self.card.generation(),
            revision,
        })
    }

    pub fn accepts(&self, read: CardRead) -> bool {
        self.card.is_open()
            && self.card.generation() == read.generation
            && self.requested == Some(read.revision)
    }

    pub fn failed(&mut self, read: CardRead) {
        if self.accepts(read) {
            self.requested = None;
        }
    }

    pub fn apply(&mut self, read: CardRead, reply: &ThreadAgentsReply) -> Option<CardRead> {
        if !self.accepts(read) || reply.revision < read.revision {
            return None;
        }
        if self
            .ended_witness
            .as_deref()
            .is_some_and(|id| !reply.agents.iter().any(|a| a.id == id))
        {
            self.card.new_turn();
            self.run = None;
        }
        let ended = reply.agents.iter().find(|a| a.state.is_ended());
        self.ended_witness = ended.map(|a| a.id.clone());
        if let Some(agent) = ended {
            self.run = Some(agent.run.clone());
        }
        self.requested = Some(reply.revision);
        let read = CardRead {
            generation: self.card.generation(),
            revision: reply.revision,
        };
        self.card.update_from_reply(
            reply,
            ReplyScope::Latest,
            self.run.as_deref().unwrap_or(""),
            read.generation,
        );
        Some(read)
    }

    pub fn needs_detail(&self) -> Vec<String> {
        self.card
            .needs_detail()
            .into_iter()
            .filter(|id| !self.not_found.contains(id))
            .collect()
    }

    pub fn detail_not_found(&mut self, read: CardRead, id: &str) {
        // A newer list does not give a missing, stable agent ID a new identity.
        if self.card.is_open() && self.card.generation() == read.generation {
            self.not_found.insert(id.to_owned());
        }
    }

    pub fn detail(&mut self, read: CardRead, id: &str, reply: &ThreadAgentReply) {
        if self.accepts(read) && id == reply.agent.id {
            self.card.apply_detail(reply, read.generation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queued_turn_clears_ended_lines_on_its_first_latest_reply() {
        use super::super::tests::agent;
        let mut card = CardReads::default();
        let mut reply = ThreadAgentsReply {
            schema: 1,
            revision: 1,
            before: None,
            dropped: 0,
            agents: vec![
                agent("old", "one", AgentState::Completed),
                agent("ongoing", "one", AgentState::Running),
            ],
        };
        let read = card.observe(1, true, None).unwrap();
        card.apply(read, &reply).unwrap();
        reply.agents.remove(0);
        reply.agents.push(agent("new", "two", AgentState::Running));
        reply.revision += 1;
        let read = card.observe(2, true, None).unwrap();
        let next = card.apply(read, &reply).unwrap();
        assert_ne!(next.generation, read.generation);
        assert_eq!(
            card.card
                .lines(HarnessId::Claude)
                .lines
                .iter()
                .map(|l| l.id.as_str())
                .collect::<Vec<_>>(),
            ["ongoing", "new"]
        );
        reply.agents[1].state = AgentState::Completed;
        reply.revision += 1;
        let read = card.observe(3, true, None).unwrap();
        assert_eq!(
            card.apply(read, &reply).unwrap().generation,
            next.generation
        );
    }

    #[test]
    fn an_omitted_card_line_refused_as_not_found_is_not_requested_again() {
        use super::super::tests::agent;
        let mut card = CardReads::default();
        let mut reply = ThreadAgentsReply {
            schema: 1,
            revision: 1,
            before: None,
            dropped: 0,
            agents: vec![
                agent("previous", "one", AgentState::Running),
                agent("latest", "two", AgentState::Completed),
            ],
        };
        let read = card.observe(1, true, None).unwrap();
        card.apply(read, &reply).unwrap();
        reply.agents.remove(0);
        reply.revision += 1;
        let read = card.observe(2, true, None).unwrap();
        let read = card.apply(read, &reply).unwrap();
        assert_eq!(card.needs_detail(), ["previous"]);
        let omitted = read;
        reply.revision += 1;
        let read = card.observe(3, true, None).unwrap();
        card.apply(read, &reply).unwrap();
        // The terminal reply can race the next latest-list read.
        card.detail_not_found(omitted, "previous");
        assert!(card.needs_detail().is_empty());
    }

    #[test]
    fn card_lines_use_the_conversation_state_words() {
        use super::super::tests::agent;
        for (state, word) in [
            (AgentState::Failed, Some("Failed")),
            (AgentState::Paused, Some("Paused")),
            (AgentState::Stopped, Some("Stopped")),
            (AgentState::Running, None),
            (AgentState::Completed, None),
            (AgentState::Unknown, None),
        ] {
            assert_eq!(
                CardLine::from_agent(&agent("a", "r", state), HarnessId::Claude).state_word,
                word
            );
        }
    }

    #[test]
    fn cold_card_shows_the_paused_line_from_the_latest_list() {
        let mut card = CardReads::default();
        let read = card.observe(1, false, None).unwrap();
        let reply = ThreadAgentsReply {
            schema: 1,
            revision: 1,
            agents: vec![super::super::tests::agent(
                "paused",
                "run",
                AgentState::Paused,
            )],
            before: None,
            dropped: 0,
        };
        card.apply(read, &reply).unwrap();
        let lines = card.card.lines(HarnessId::Claude);
        assert_eq!(lines.lines[0].id, "paused");
        assert!(lines.lines[0].accessible.contains("Paused"));
    }

    #[test]
    fn only_the_current_opening_and_revision_can_refresh_a_card() {
        let mut card = CardReads::default();
        let first = card.observe(3, true, Some("r")).unwrap();
        let next = card.observe(4, true, Some("r")).unwrap();
        let reply = ThreadAgentsReply {
            schema: 1,
            revision: 5,
            agents: vec![],
            before: None,
            dropped: 0,
        };
        assert!(card.apply(first, &reply).is_none());
        let details = card.apply(next, &reply).unwrap();
        assert!(!card.accepts(next));
        assert!(card.accepts(details));
        card.close();
        card.observe(5, true, Some("r")).unwrap();
        assert!(!card.accepts(details));
        let newer = card.observe(6, true, Some("s")).unwrap();
        assert!(card.apply(newer, &reply).is_none());
    }
}

/// A disclosure keeps its last reply on screen while a newer report is read.
#[derive(Default)]
pub struct AgentDetails {
    reads: HashMap<String, OpenDetail>,
    not_found: HashSet<String>,
    disclosed: HashSet<String>,
    selected: Option<String>,
    serial: u64,
}

pub struct DetailText {
    pub command: Option<Arc<str>>,
    pub prompt: Option<Arc<str>>,
    pub ending: Option<Arc<str>>,
    pub earlier: Option<Arc<str>>,
    pub steps: Vec<StepText>,
    pub running_step: Option<usize>,
}

pub struct StepText {
    pub name: Arc<str>,
    pub target: Option<Arc<str>>,
    pub status: &'static str,
    pub label: Arc<str>,
}

impl From<&ThreadAgentReply> for DetailText {
    fn from(reply: &ThreadAgentReply) -> Self {
        let escape = |text: &str| Arc::<str>::from(display_text::escape(text));
        let skip = reply.steps.len().saturating_sub(5);
        Self {
            command: (reply.agent.kind == AgentKind::Command).then(|| escape(&reply.agent.task)),
            prompt: reply.prompt.as_deref().map(escape),
            ending: reply
                .result
                .as_deref()
                .or(reply.agent.note.as_deref())
                .map(escape),
            earlier: (skip > 0)
                .then(|| format!("{skip} earlier step{}", if skip == 1 { "" } else { "s" }).into()),
            running_step: reply
                .steps
                .iter()
                .rposition(|s| s.status == crate::host::ToolStatus::Running),
            steps: reply
                .steps
                .iter()
                .map(|s| {
                    let name = escape(&s.name);
                    let target = s.target.as_deref().map(escape);
                    let status = s.status.label();
                    let label = match &target {
                        Some(target) => format!("{name} {target}, {status}"),
                        None => format!("{name}, {status}"),
                    };
                    StepText {
                        name,
                        target,
                        status,
                        label: label.into(),
                    }
                })
                .collect(),
        }
    }
}

pub struct OpenDetail {
    serial: u64,
    requested: Option<Agent>,
    pending: bool,
    pub reply: Option<ThreadAgentReply>,
    pub text: Option<DetailText>,
    pub earlier: bool,
    pub error: Option<Arc<str>>,
}

impl AgentDetails {
    pub fn get(&self, id: &str) -> Option<&OpenDetail> {
        self.reads.get(id)
    }
    pub fn needs_read(&self, id: &str) -> bool {
        !self.not_found.contains(id)
            && self
                .get(id)
                .is_none_or(|d| !d.pending && (d.requested.is_none() || d.error.is_some()))
    }

    pub fn selected(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    /// The panel and an in-place disclosure may share a read of the same agent.
    pub fn select(&mut self, id: Option<&str>) {
        if self.selected() == id {
            return;
        }
        if let Some(previous) = self.selected.take()
            && !self.disclosed.contains(&previous)
            && !self.not_found.contains(&previous)
        {
            self.reads.remove(&previous);
        }
        self.selected = id.map(str::to_owned);
    }
    pub fn disclosure(&self, id: &str) -> Option<&OpenDetail> {
        self.disclosed.contains(id).then(|| self.get(id)).flatten()
    }
    pub fn open_disclosure(&mut self, id: &str) {
        self.disclosed.insert(id.to_owned());
    }
    pub fn close(&mut self, id: &str) -> bool {
        let was_open = self.disclosed.remove(id);
        if self.selected() != Some(id) && !self.not_found.contains(id) {
            self.reads.remove(id);
        }
        was_open
    }
    pub fn toggle_steps(&mut self, id: &str) {
        if let Some(detail) = self.reads.get_mut(id) {
            detail.earlier = !detail.earlier;
        }
    }
    pub fn begin(&mut self, agent: &Agent) -> u64 {
        self.serial += 1;
        let detail = self
            .reads
            .entry(agent.id.clone())
            .or_insert_with(|| OpenDetail {
                serial: self.serial,
                requested: None,
                pending: false,
                reply: None,
                text: None,
                earlier: false,
                error: None,
            });
        detail.requested = Some(agent.clone());
        detail.serial = self.serial;
        detail.pending = true;
        detail.error = None;
        self.serial
    }
    pub fn pause(&mut self) {
        for detail in self.reads.values_mut().filter(|d| d.pending) {
            detail.pending = false;
            detail.requested = None;
        }
    }
    pub fn changed(&self, store: &AgentStore) -> Vec<String> {
        self.reads
            .iter()
            .filter(|(id, d)| {
                !self.not_found.contains(*id)
                    && !d.pending
                    && store
                        .get(id)
                        .is_some_and(|a| Some(a) != d.requested.as_ref())
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
    pub fn complete(
        &mut self,
        id: &str,
        serial: u64,
        result: Result<ThreadAgentReply, crate::host::Error>,
    ) -> bool {
        let Some(detail) = self
            .reads
            .get_mut(id)
            .filter(|d| d.serial == serial && d.pending)
        else {
            return false;
        };
        detail.pending = false;
        match result {
            Ok(reply) if reply.agent.id == id => {
                detail.text = Some((&reply).into());
                detail.reply = Some(reply);
            }
            Ok(_) => detail.error = Some("Host returned a different agent.".into()),
            Err(error) => {
                if matches!(&error, crate::host::Error::Rejected(e) if e.code == "not_found") {
                    self.not_found.insert(id.to_owned());
                }
                detail.error = Some(error.to_string().into());
            }
        }
        true
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    use crate::agents::tests::agent;
    #[test]
    fn panel_selection_retires_old_replies_and_shares_open_disclosures() {
        let a = agent("a", "run", AgentState::Running);
        let mut details = AgentDetails::default();
        details.select(Some("a"));
        let first = details.begin(&a);
        details.select(Some("b"));
        assert!(!details.complete("a", first, Err(crate::host::Error::Transport("old".into()))));
        details.select(Some("a"));
        let second = details.begin(&a);
        assert!(!details.complete("a", first, Err(crate::host::Error::Transport("old".into()))));
        assert!(details.disclosure("a").is_none());
        details.open_disclosure("a");
        details.select(None);
        assert!(details.complete(
            "a",
            second,
            Err(crate::host::Error::Transport("current".into()))
        ));
        assert!(details.disclosure("a").is_some());
        details.select(Some("a"));
        assert!(details.close("a"));
        assert!(details.get("a").is_some());
        details.select(None);
        assert!(details.get("a").is_none());
    }

    #[test]
    fn shared_details_retry_on_activation_and_remember_not_found() {
        use crate::host::{Error, HostError};
        let mut a = agent("a", "run", AgentState::Running);
        let mut details = AgentDetails::default();
        details.open_disclosure("a");
        details.select(Some("a"));
        details.begin(&a);
        assert!(!details.needs_read("a"));
        details.pause();
        assert!(details.needs_read("a"));
        let read = details.begin(&a);
        assert!(details.complete("a", read, Err(Error::Transport("disconnected".into()))));
        details.close("a");
        details.open_disclosure("a");
        assert!(details.needs_read("a"));
        let read = details.begin(&a);
        let missing = HostError {
            code: "not_found".into(),
            message: "Missing agent".into(),
            retry_after_seconds: None,
            outcome: None,
        };
        assert!(details.complete("a", read, Err(Error::Rejected(missing))));
        details.select(None);
        details.close("a");
        a.state = AgentState::Completed;
        let mut store = AgentStore::default();
        store.apply(vec![a], false);
        assert!(details.changed(&store).is_empty());
        details.select(Some("a"));
        assert!(!details.needs_read("a"));
        assert_eq!(
            details.get("a").unwrap().error.as_deref(),
            Some("not_found: Missing agent")
        );
    }

    #[test]
    fn pausing_retires_inflight_details_and_resumes_even_without_a_new_report() {
        let a = agent("a", "run", AgentState::Running);
        let mut store = AgentStore::default();
        store.apply(vec![a.clone()], false);
        let mut details = AgentDetails::default();
        let stale = details.begin(&a);
        details.pause();
        assert_eq!(details.changed(&store), ["a"]);
        let current = details.begin(&a);
        assert!(!details.complete("a", stale, Err(crate::host::Error::Transport("old".into()))));
        assert!(details.complete(
            "a",
            current,
            Err(crate::host::Error::Transport("current".into()))
        ));
        assert!(details.changed(&store).is_empty());
    }

    #[test]
    fn a_reply_from_a_closed_disclosure_cannot_fill_a_reopened_one() {
        let a = agent("a", "run", AgentState::Running);
        let mut details = AgentDetails::default();
        let old = details.begin(&a);
        details.close("a");
        let new = details.begin(&a);
        assert!(!details.complete("a", old, Err(crate::host::Error::Transport("stale".into()))));
        assert!(details.complete(
            "a",
            new,
            Err(crate::host::Error::Transport("disconnected".into()))
        ));
        assert_eq!(
            details.get("a").unwrap().error.as_deref(),
            Some("disconnected")
        );
    }
}
