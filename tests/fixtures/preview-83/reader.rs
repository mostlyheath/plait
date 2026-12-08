include!("desktop.rs");

fn catalog<'a>(
    host: &'a HostKey,
    checkouts: &'a [CheckoutKey],
    threads: &'a [ThreadSummary],
    drafts: &'a [TabTarget],
) -> persistence::RestoreContext<'a> {
    persistence::RestoreContext {
        host,
        checkouts,
        threads,
        drafts,
        connection: None,
    }
}

fn generate(root: &Path) {
    let (journal, mut session) = Journal::open(&root.join("session"), STORE.into()).unwrap();
    session.checkout = Some(PROJECT.into());
    session.selected = Some(THREAD.into());
    session
        .update_thread(THREAD.into(), saved_thread())
        .unwrap();
    session.set_draft_tab("ideas".into(), tab("Unsent first message"));
    use plait_client::linear_issues::{IssueRef, reference};
    let issue = IssueRef {
        workspace_id: Some("workspace-1".into()),
        issue_id: "issue-1".into(),
        identifier: "PL-1".into(),
        title: "Original".into(),
        url: "https://linear.example/PL-1".into(),
    };
    session.set_draft_tab(
        "linear".into(),
        tab(&reference(&issue, Some("Original body"))),
    );
    let mut work = MachineWork::default();
    work.import_legacy(&session.draft_tabs, &session.threads);
    work.drafts
        .insert("ideas".into(), tab("Machine's newer text"));
    journal.queue_machine(&MachineId::default(), work);
    journal.queue(session);
    journal.flush().unwrap();
    linear_drafts::Writer::default()
        .write(&journal, 1, &forms())
        .unwrap();

    let mut prefs = preferences::Preferences {
        device_id: "fixture-device".into(),
        sidebar_width: Some(ORIGINAL.width),
        ask_before_actions: true,
        thread_tabs: Some(ThreadTabs::Show),
        ..Default::default()
    };
    let remote = prefs
        .machines
        .add(
            "Build machine",
            plait_client::machines::Transport::Tailnet {
                host: "build.example".into(),
                port: 4242,
            },
        )
        .unwrap();
    let mut remote_work = MachineWork::default();
    remote_work
        .drafts
        .insert("ideas".into(), tab("Separate remote draft"));
    journal.queue_machine(&remote, remote_work);
    journal.flush().unwrap();
    preferences::save(&root.join("desktop.json"), &prefs).unwrap();
    with_catalog(|ctx, thread, unsent| {
        let mut window = plait_client::tabs::WindowTabs::new(WindowId(1));
        let id = window.open(thread, None).unwrap();
        window
            .save_bookmark(
                id,
                plait_client::tabs::bookmark::BookmarkRecord::capture(&bookmark()).unwrap(),
            )
            .unwrap();
        window.open(unsent, None).unwrap();
        storage::write(
            &root.join(persistence::FILE_NAME),
            &persistence::encode(&window, ctx).unwrap(),
        )
        .unwrap();
    });
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let root = Path::new(&args[2]);
    match args[1].as_str() {
        "generate" => generate(root),
        "rollback" => {
            check(root, &UPGRADED, Some(&ROLLED_BACK));
            check_tabs(root, UPGRADED.active, None, Some(ROLLED_BACK.active));
        }
        _ => panic!("expected generate or rollback"),
    }
}
