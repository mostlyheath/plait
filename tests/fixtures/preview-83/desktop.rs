// Shared assertions, compiled against both the current and preview.83 client.
use plait_client::{
    host::{ApprovalMode, ModelChoice, ThreadSummary},
    host_state::PendingSubmit,
    linear_drafts::{self, Drafts, SavedForm, SavedKind},
    machines::{MachineId, Transport},
    preferences::{self, ThreadTabs},
    session::{Draft, DraftTab, Journal, MachineWork, Session, Thread},
    tabs::{CheckoutKey, HostKey, TabTarget, WindowId, persistence, storage},
};
use std::path::Path;

const STORE: &str = "/fixture/store";
const PROJECT: &str = "/tmp/plait-preview83-project";
const THREAD: &str = "review";

fn draft(text: &str) -> Draft {
    Draft {
        text: text.into(),
        revision: 4,
        ..Default::default()
    }
}

fn tab(text: &str) -> DraftTab {
    DraftTab {
        draft: draft(text),
        checkout: PROJECT.into(),
        legacy: false,
        creation: None,
        settings: Default::default(),
    }
}

fn saved_thread() -> Thread {
    Thread {
        checkout: PROJECT.into(),
        model: ModelChoice {
            provider: "claude".into(),
            model_id: "default".into(),
        },
        title: "Review notes".into(),
        draft: draft("Unsent reply"),
        pending: None,
        pending_submissions: vec![],
        queued_submissions: vec![PendingSubmit {
            request_id: "later".into(),
            text: "Check the index".into(),
            draft_revision: Some(3),
            when_busy: None,
            checkout_wait: true,
            images: vec![],
            approval: Some(ApprovalMode::Ask),
        }],
        approval: Some(ApprovalMode::Ask),
    }
}

fn bookmark() -> plait_client::tabs::bookmark::ThreadBookmark {
    use plait_client::{
        tabs::bookmark::{FileBookmark, ThreadBookmark},
        thread_view::ThreadView,
    };
    ThreadBookmark {
        view: ThreadView::Files,
        files: FileBookmark {
            path: Some("notes.txt".into()),
            line: 2,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn forms() -> Drafts {
    Drafts {
        forms: vec![
            SavedForm {
                checkout: PROJECT.into(),
                kind: SavedKind::Edit {
                    issue_id: "issue-1".into(),
                    expected_updated_at: "2026-01-02T12:00:00Z".into(),
                    base_title: "Original".into(),
                    base_description: "Original body".into(),
                },
                title: "Edited issue".into(),
                description: "Unsent issue text".into(),
                request_id: "edit-1".into(),
            },
            SavedForm {
                checkout: PROJECT.into(),
                kind: SavedKind::New {
                    team_id: "team-1".into(),
                    team_name: Some("Build".into()),
                },
                title: "Add a second check".into(),
                description: "Keep the index intact".into(),
                request_id: "create-issue-1".into(),
            },
        ],
    }
}

fn with_catalog(f: impl FnOnce(&persistence::RestoreContext<'_>, TabTarget, TabTarget)) {
    let host = HostKey {
        id: "fixture-host".into(),
        store: STORE.into(),
    };
    let checkout = CheckoutKey {
        host: host.clone(),
        root: PROJECT.into(),
        directory: None,
    };
    let thread = TabTarget::Existing {
        id: THREAD.into(),
        checkout: checkout.clone(),
    };
    let draft = TabTarget::Draft {
        id: "ideas".into(),
        checkout: checkout.clone(),
    };
    let summary = ThreadSummary {
        id: THREAD.into(),
        checkout: PROJECT.into(),
        ..Default::default()
    };
    let ctx = catalog(
        &host,
        std::slice::from_ref(&checkout),
        std::slice::from_ref(&summary),
        std::slice::from_ref(&draft),
    );
    f(&ctx, thread, draft.clone());
}

// Each writer leaves a different edit in every shared file.
struct DesktopState {
    width: u16,
    journal_text: &'static str,
    local_text: &'static str,
    remote_text: &'static str,
    issue_title: &'static str,
    active: usize,
}

const ORIGINAL: DesktopState = DesktopState {
    width: 284,
    journal_text: "Unsent first message",
    local_text: "Machine's newer text",
    remote_text: "Separate remote draft",
    issue_title: "Edited issue",
    active: 1,
};
const UPGRADED: DesktopState = DesktopState {
    width: 300,
    journal_text: "Revised first message",
    local_text: "Revised machine text",
    remote_text: "Revised remote draft",
    issue_title: "Revised issue",
    active: 0,
};
const ROLLED_BACK: DesktopState = DesktopState {
    width: 312,
    journal_text: "Reply from preview.83",
    local_text: "Local rollback draft",
    remote_text: "Remote rollback draft",
    issue_title: "Issue from preview.83",
    active: 1,
};

fn check(root: &Path, state: &DesktopState, write: Option<&DesktopState>) {
    let path = root.join("desktop.json");
    let mut prefs = preferences::load(&path).unwrap();
    assert_eq!(prefs.device_id, "fixture-device");
    assert_eq!(prefs.thread_tabs, Some(ThreadTabs::Show));
    assert!(prefs.ask_before_actions);
    assert_eq!(prefs.sidebar_width, Some(state.width));

    let (journal, mut session) = Journal::open(&root.join("session"), STORE.into()).unwrap();
    let mut expected = Session::empty(STORE.into());
    expected.checkout = Some(PROJECT.into());
    expected.selected = Some(THREAD.into());
    expected
        .update_thread(THREAD.into(), saved_thread())
        .unwrap();
    expected.set_draft_tab("ideas".into(), tab(state.journal_text));
    expected.set_draft_tab(
        "linear".into(),
        tab("Linear issue PL-1: Original\nhttps://linear.example/PL-1\n\nOriginal body"),
    );
    // Both journals also carry a legacy copy of the second draft in this checkout.
    expected.new_drafts.insert(
        format!("{PROJECT}\0linear").into(),
        expected.draft_tabs["linear"].draft.clone(),
    );
    assert_eq!(session, expected);

    let mut machines = journal.take_machines();
    assert_eq!(machines.len(), 2);
    let remote = prefs
        .machines
        .list()
        .iter()
        .find(|m| m.name == "Build machine")
        .unwrap();
    assert_eq!(
        remote.transport,
        Transport::Tailnet {
            host: "build.example".into(),
            port: 4242
        }
    );
    let mut remote_work = machines.remove(&remote.id).unwrap();
    assert_eq!(remote_work.drafts["ideas"], tab(state.remote_text));
    let local = MachineId::default();
    let mut work = machines.remove(&local).unwrap();
    let mut expected = MachineWork::default();
    expected.import_legacy(&session.draft_tabs, &session.threads);
    expected
        .drafts
        .insert("ideas".into(), tab(state.local_text));
    assert_eq!(work, expected);

    let mut linear: Drafts = journal
        .read_record(linear_drafts::RECORD, linear_drafts::RECORD_LIMIT)
        .unwrap()
        .unwrap();
    let mut expected = forms();
    expected.forms[0].title = state.issue_title.into();
    assert_eq!(linear, expected);

    if let Some(next) = write {
        remote_work
            .drafts
            .insert("ideas".into(), tab(next.remote_text));
        journal.queue_machine(&remote.id, remote_work);
        work.drafts.insert("ideas".into(), tab(next.local_text));
        journal.queue_machine(&local, work);
        session.set_draft_tab("ideas".into(), tab(next.journal_text));
        journal.queue(session);
        journal.flush().unwrap();
        prefs.sidebar_width = Some(next.width);
        preferences::save(&path, &prefs).unwrap();
        linear.forms[0].title = next.issue_title.into();
        linear_drafts::Writer::default()
            .write(&journal, 1, &linear)
            .unwrap();
    }
}

// The tagged reader can only restore its two original tab kinds.
fn check_tabs(
    root: &Path,
    active: usize,
    extra: Option<fn(CheckoutKey) -> TabTarget>,
    write_active: Option<usize>,
) {
    with_catalog(|ctx, thread, draft| {
        let path = root.join(persistence::FILE_NAME);
        let bytes = storage::read(&path).unwrap().unwrap();
        let restored = persistence::decode(&bytes, WindowId(2), ctx);
        assert_eq!(restored.status, persistence::RestoreStatus::Restored);
        let mut window = restored.window;
        let mut targets = vec![thread, draft];
        if let Some(extra) = extra {
            targets.push(extra(targets[0].checkout().clone()));
        }
        assert_eq!(
            window
                .tabs()
                .iter()
                .map(|t| t.session().target())
                .collect::<Vec<_>>(),
            targets.iter().collect::<Vec<_>>()
        );
        assert_eq!(
            window.tabs()[0].session().bookmark().inline(),
            Some(bookmark())
        );
        assert_eq!(window.active(), Some(window.tabs()[active].id()));
        if let Some(next) = write_active {
            window.activate(window.tabs()[next].id()).unwrap();
            storage::write(&path, &persistence::encode(&window, ctx).unwrap()).unwrap();
        }
    });
}
