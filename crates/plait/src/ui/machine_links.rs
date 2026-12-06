//! The links Plait keeps to the saved machines a window is not on, so the
//! machine menu can say what each is doing. A link reads its machine's host
//! on a background executor, waits, and reads again; what it reports and how
//! long it waits are decided in `plait_client::machine_links`.

use super::{Plait, settings_machines::probe_machine};
use gpui::*;
use plait_client::{
    host::Client,
    machine::Link,
    machine_links::{self, Answer, Counts, Reading, Report},
    machines::{MachineId, Transport},
};
use std::time::Duration;

/// Links wait this long after launch, so they never compete with it.
const LAUNCH_DELAY: Duration = Duration::from_secs(3);

/// What a scene's machines answer, in place of a connection.
#[cfg(test)]
pub(super) type TestLink =
    std::sync::Arc<dyn Fn(&Transport) -> Result<Answer, String> + Send + Sync>;

/// How a link reads: the client the read before left, and how the machine
/// is reached.
type Read = std::sync::Arc<
    dyn Fn(Option<Client>, &Transport) -> (Result<Answer, String>, Option<Client>) + Send + Sync,
>;

#[cfg(test)]
fn scripted_read(answer: TestLink) -> Read {
    std::sync::Arc::new(move |held, transport| (answer(transport), held))
}

/// One read over a link. It connects when the read before left no client,
/// and a read that fails drops the client, so the next one connects again.
#[cfg_attr(test, allow(dead_code))]
fn read_link(
    held: Option<Client>,
    transport: &Transport,
) -> (Result<Answer, String>, Option<Client>) {
    let client = match held {
        Some(client) => client,
        None => match probe_machine(transport.clone()) {
            Ok(client) => client,
            Err(error) => return (Err(error.to_string()), None),
        },
    };
    match machine_links::read(&client) {
        Ok(answer) => (Ok(answer), Some(client)),
        Err(error) => (Err(error.to_string()), None),
    }
}

impl Plait {
    /// Starts the links once launch is over. Scenes start theirs by hand.
    pub(super) fn start_machine_links_after_launch(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LAUNCH_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                this.machines.links_allowed = true;
                this.sync_machine_links(cx);
            });
        })
        .detach();
    }

    /// Brings the links in line with the saved machines: one to each machine
    /// the window is not on. Call it when the saved machines change and when
    /// the window moves to another machine.
    pub(super) fn sync_machine_links(&mut self, cx: &mut Context<Self>) {
        if !self.machines.links_allowed {
            return;
        }
        let active = &self.machines.active;
        let saved = self.preferences.value.machines.list();
        let wanted = saved
            .iter()
            .filter(|machine| machine.id != *active)
            .map(|machine| (&machine.id, &machine.transport));
        for (id, transport, epoch) in self.machines.links.sync(wanted) {
            self.run_machine_link(id, transport, epoch, cx);
        }
        // A renamed machine is listed under its new name.
        self.navigation.invalidate_projects();
        cx.notify();
    }

    /// One link: read, record, wait, and again, until the record says the
    /// link is no longer wanted.
    pub(super) fn run_machine_link(
        &mut self,
        id: MachineId,
        transport: Transport,
        epoch: u64,
        cx: &mut Context<Self>,
    ) {
        // A scene's machines answer from a script; one with none starts no link.
        #[cfg(test)]
        let Some(read) = self.machines.test_link.clone().map(scripted_read) else {
            return;
        };
        #[cfg(not(test))]
        let read: Read = std::sync::Arc::new(read_link);
        cx.spawn(async move |this, cx| {
            let mut client = None;
            loop {
                let (held, reached, read) = (client.take(), transport.clone(), read.clone());
                let (result, kept) = cx
                    .background_executor()
                    .spawn(async move { read(held, &reached) })
                    .await;
                client = kept;
                let wait = this.update(cx, |this, cx| {
                    let listed = this.machines.links.revision();
                    let wait = this.machines.links.record(&id, epoch, result);
                    // The open menu draws every report, and the sidebar what a
                    // machine lists. Nothing else redraws for a read.
                    if this.navigation.menu.as_deref() == Some("machines")
                        || this.machines.links.revision() != listed
                    {
                        cx.notify();
                    }
                    wait
                });
                let Ok(Some(wait)) = wait else {
                    return;
                };
                cx.background_executor().timer(wait).await;
                // A link dropped while it waited makes no new connection.
                let wanted = this.update(cx, |this, _| this.machines.links.current(&id, epoch));
                if !matches!(wanted, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// What is known about a saved machine. The window's own machine is
    /// read from the window's own connection, which is already live.
    pub(super) fn machine_report(&self, id: &MachineId) -> Report {
        if *id != self.machines.active {
            return self.machines.links.report(id).clone();
        }
        match self.machine_link() {
            Link::Connecting => Report::Checking,
            Link::Offline => Report::Unreachable("The host is not connected.".into()),
            Link::Connected => Report::Reachable(Reading {
                counts: Counts {
                    working: self.activity().working,
                    need_you: self.needs_me(),
                    automations: self
                        .automations
                        .supported
                        .then_some(self.automations.items.len()),
                },
                host_version: None,
            }),
        }
    }
}
