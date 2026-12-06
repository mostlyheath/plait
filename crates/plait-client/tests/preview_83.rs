include!("../../../tests/fixtures/preview-83/desktop.rs");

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
        graph_supported: false,
    }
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
    check(scratch.path(), false);
    check(scratch.path(), true);
    if let Some(previous) = std::env::var_os("PLAIT_PREVIEW_83") {
        let reader = Path::new(&previous).join("desktop-reader");
        assert!(
            Command::new(reader)
                .arg("rollback")
                .arg(scratch.path())
                .status()
                .unwrap()
                .success()
        );
    }
}
