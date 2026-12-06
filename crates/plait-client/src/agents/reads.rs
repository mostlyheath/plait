//! A card is addressed by its thread on one connection. Generations separate
//! individual openings and revisions separate overlapping reads of that card.
use super::*;

#[derive(Debug, Default)]
pub struct CardReads {
    pub card: OpenedCard,
    requested: Option<u64>,
    busy: bool,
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
    }

    pub fn observe(&mut self, revision: u64, busy: bool, run: Option<&str>) -> Option<CardRead> {
        if self.card.is_open()
            && ((!self.busy && busy) || run.zip(self.run.as_deref()).is_some_and(|(a, b)| a != b))
        {
            self.card.new_turn();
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
        // Only the latest run's ended agents occur in a latest reply.
        if let Some(run) = reply
            .agents
            .iter()
            .find(|a| a.state.is_ended())
            .map(|a| &a.run)
        {
            if self.run.as_ref().is_some_and(|old| old != run) {
                self.card.new_turn();
            }
            self.run = Some(run.clone());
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
    serial: u64,
}

pub struct OpenDetail {
    serial: u64,
    requested: Agent,
    pending: bool,
    pub reply: Option<ThreadAgentReply>,
    pub earlier: bool,
    pub error: Option<String>,
}

impl AgentDetails {
    pub fn get(&self, id: &str) -> Option<&OpenDetail> {
        self.reads.get(id)
    }
    pub fn close(&mut self, id: &str) -> bool {
        self.reads.remove(id).is_some()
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
                requested: agent.clone(),
                pending: false,
                reply: None,
                earlier: false,
                error: None,
            });
        detail.requested = agent.clone();
        detail.serial = self.serial;
        detail.pending = true;
        detail.error = None;
        self.serial
    }
    pub fn changed(&self, store: &AgentStore) -> Vec<String> {
        self.reads
            .iter()
            .filter(|(id, d)| !d.pending && store.get(id).is_some_and(|a| a != &d.requested))
            .map(|(id, _)| id.clone())
            .collect()
    }
    pub fn complete(
        &mut self,
        id: &str,
        serial: u64,
        result: Result<ThreadAgentReply, String>,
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
            Ok(reply) if reply.agent.id == id => detail.reply = Some(reply),
            Ok(_) => detail.error = Some("Host returned a different agent.".into()),
            Err(error) => detail.error = Some(error),
        }
        true
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    use crate::agents::tests::agent;
    #[test]
    fn a_reply_from_a_closed_disclosure_cannot_fill_a_reopened_one() {
        let a = agent("a", "run", AgentState::Running);
        let mut details = AgentDetails::default();
        let old = details.begin(&a);
        details.close("a");
        let new = details.begin(&a);
        assert!(!details.complete("a", old, Err("stale".into())));
        assert!(details.complete("a", new, Err("disconnected".into())));
        assert_eq!(
            details.get("a").unwrap().error.as_deref(),
            Some("disconnected")
        );
    }
}
