include!("../../../tests/fixtures/preview-83/desktop.rs");

use plait_client::{
    host::{
        automations::{CommandPolicy, Definition, Schedule, Target},
        harness::HarnessId,
    },
    machine_tint::Tint,
    preferences::SidebarMachines,
    session::AutomationCreateEntry,
};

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
        graph_supported: true,
    }
}

fn graph(checkout: CheckoutKey) -> TabTarget {
    TabTarget::Graph { checkout }
}

fn write_new_preferences(root: &Path) -> MachineId {
    let path = root.join("desktop.json");
    let mut prefs = preferences::load(&path).unwrap();
    let remote = prefs
        .machines
        .list()
        .iter()
        .find(|m| m.name == "Build machine")
        .unwrap()
        .id
        .clone();
    prefs.machines.set_tint(&remote, Some(Tint::Teal)).unwrap();
    prefs.show_reasoning_traces = Some(true);
    prefs.show_thread_models = Some(true);
    prefs.show_header_chips = Some(true);
    prefs.show_diagnostics = Some(true);
    prefs.show_counts_and_hints = Some(true);
    prefs.sidebar_machines = SidebarMachines::All;
    preferences::save(&path, &prefs).unwrap();
    assert_eq!(preferences::load(&path).unwrap(), prefs);
    remote
}

fn open_graph_tab(root: &Path) {
    with_catalog(|ctx, thread, _| {
        let path = root.join(persistence::FILE_NAME);
        let bytes = storage::read(&path).unwrap().unwrap();
        let mut window = persistence::decode(&bytes, WindowId(2), ctx).window;
        window.open(graph(thread.checkout().clone()), None).unwrap();
        window
            .activate(window.tabs()[UPGRADED.active].id())
            .unwrap();
        storage::write(&path, &persistence::encode(&window, ctx).unwrap()).unwrap();
    });
}

fn write_machine_files(root: &Path, remote: &MachineId) -> (AutomationCreateEntry, String) {
    let (journal, _) = Journal::open(&root.join("session"), STORE.into()).unwrap();
    let definition = Definition {
        name: "Review notes".into(),
        instructions: "Read the changes".into(),
        target: Target::Project {
            checkout: PROJECT.into(),
        },
        harness: HarnessId::Pi,
        provider: "fixture".into(),
        model_id: "small".into(),
        mode: None,
        thinking: None,
        approval: ApprovalMode::Ask,
        command_policy: CommandPolicy::Trusted,
        schedule: Schedule::Weekdays {
            time: "09:00".into(),
            time_zone: "UTC".into(),
        },
        catch_up_ms: None,
    };
    let pending = journal
        .save_automation_create(remote, "schedule-review", &definition, Some(THREAD))
        .unwrap();
    let click = journal.run_click(remote, "automation-1").unwrap();
    assert_eq!(pending.definition, definition);
    assert_eq!(pending.caller_thread_id.as_deref(), Some(THREAD));
    (pending, click)
}

fn check_machine_files(
    root: &Path,
    remote: &MachineId,
    pending: &AutomationCreateEntry,
    click: &str,
) {
    let (journal, _) = Journal::open(&root.join("session"), STORE.into()).unwrap();
    assert_eq!(
        journal
            .automation_create(remote, "schedule-review")
            .unwrap()
            .as_ref(),
        Some(pending)
    );
    assert_eq!(journal.run_click(remote, "automation-1").unwrap(), click);
}

#[test]
fn preview_83_desktop_survives_upgrade_and_resave() {
    use std::{fs, os::unix::fs::PermissionsExt, process::Command};

    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/preview-83/desktop");
    let scratch = plait_test_support::directory();
    let mut files: Vec<_> = [
        "desktop.json",
        "tabs.json",
        "session/desktop.json",
        "session/tabs/linear-issue-drafts",
    ]
    .into_iter()
    .map(|name| fixture.join(name))
    .collect();
    files.extend(
        fs::read_dir(fixture.join("session/desktop-machines"))
            .unwrap()
            .map(|file| file.unwrap().path()),
    );
    for file in files {
        let path = scratch.path().join(file.strip_prefix(&fixture).unwrap());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(file, &path).unwrap();
        // Git does not preserve the private file mode required by the journal.
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let root = scratch.path();
    check(root, &ORIGINAL, Some(&UPGRADED));
    check_tabs(root, ORIGINAL.active, None, None);
    let remote = write_new_preferences(root);
    open_graph_tab(root);
    let (pending, click) = write_machine_files(root, &remote);
    check(root, &UPGRADED, None);
    check_tabs(root, UPGRADED.active, Some(graph), None);
    check_machine_files(root, &remote, &pending, &click);
    if let Some(previous) = std::env::var_os("PLAIT_PREVIEW_83") {
        let reader = Path::new(&previous).join("desktop-reader");
        assert!(
            Command::new(reader)
                .arg("rollback")
                .arg(root)
                .status()
                .unwrap()
                .success()
        );
        check(root, &ROLLED_BACK, None);
        check_tabs(root, ROLLED_BACK.active, None, None);
        check_machine_files(root, &remote, &pending, &click);
    }
}
