// Shared assertions, compiled against both the current and preview.83 client.
use plait_client::{
    host::{ApprovalMode, ModelChoice, ThreadSummary},
    host_state::PendingSubmit,
    linear_drafts::{self, Drafts, SavedForm, SavedKind},
    machines::MachineId,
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
        forms: vec![SavedForm {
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
        }],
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

// All reads go through the same bounded readers used at startup. Each rewritten file
// gets an observable edit so a writer that stops saving cannot pass the rollback check.
fn check(root: &Path, edited: bool) {
    let path = root.join("desktop.json");
    let mut prefs = preferences::load(&path).unwrap();
    assert_eq!(prefs.device_id, "fixture-device");
    assert_eq!(prefs.thread_tabs, Some(ThreadTabs::Show));
    assert!(prefs.ask_before_actions);
    assert_eq!(prefs.sidebar_width, Some(if edited { 300 } else { 284 }));

    let (journal, mut session) = Journal::open(&root.join("session"), STORE.into()).unwrap();
    let mut expected = Session::empty(STORE.into());
    expected.checkout = Some(PROJECT.into());
    expected.selected = Some(THREAD.into());
    expected
        .update_thread(THREAD.into(), saved_thread())
        .unwrap();
    expected.set_draft_tab(
        "ideas".into(),
        tab(if edited {
            "Revised first message"
        } else {
            "Unsent first message"
        }),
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
    let remote_work = machines.remove(&remote.id).unwrap();
    assert_eq!(remote_work.drafts["ideas"], tab("Separate remote draft"));
    let mut work = machines.remove(&MachineId::default()).unwrap();
    let mut expected = MachineWork::default();
    expected.import_legacy(&session.draft_tabs, &session.threads);
    expected.drafts.insert(
        "ideas".into(),
        tab(if edited {
            "Revised machine text"
        } else {
            "Machine's newer text"
        }),
    );
    assert_eq!(work, expected);

    if !edited {
        prefs.sidebar_width = Some(300);
        preferences::save(&path, &prefs).unwrap();
        session.set_draft_tab("ideas".into(), tab("Revised first message"));
        journal.queue(session);
        work.drafts
            .insert("ideas".into(), tab("Revised machine text"));
        journal.queue_machine(&MachineId::default(), work);
        journal.flush().unwrap();
    }
    check_tabs(root, edited);
    check_linear(&journal, edited);
}

fn check_linear(journal: &Journal, edited: bool) {
    let mut linear: Drafts = journal
        .read_record(linear_drafts::RECORD, linear_drafts::RECORD_LIMIT)
        .unwrap()
        .unwrap();
    let mut expected = forms();
    if edited {
        expected.forms[0].title = "Revised issue".into();
    }
    assert_eq!(linear, expected);

    if !edited {
        linear.forms[0].title = "Revised issue".into();
        linear_drafts::Writer::default()
            .write(journal, 1, &linear)
            .unwrap();
    }
}

fn check_tabs(root: &Path, edited: bool) {
    with_catalog(|ctx, thread, draft| {
        let path = root.join(persistence::FILE_NAME);
        let bytes = storage::read(&path).unwrap().unwrap();
        let restored = persistence::decode(&bytes, WindowId(2), ctx);
        assert_eq!(restored.status, persistence::RestoreStatus::Restored);
        let mut window = restored.window;
        assert_eq!(
            window
                .tabs()
                .iter()
                .map(|t| t.session().target())
                .collect::<Vec<_>>(),
            [&thread, &draft]
        );
        assert_eq!(
            window.tabs()[0].session().bookmark().inline(),
            Some(bookmark())
        );
        let active = if edited { 0 } else { 1 };
        assert_eq!(window.active(), Some(window.tabs()[active].id()));
        if !edited {
            window.activate(window.tabs()[0].id()).unwrap();
            storage::write(&path, &persistence::encode(&window, ctx).unwrap()).unwrap();
        }
    });
}
