use super::report::{CrashReport, empty_report, write_report};
use super::rotation::{rotate, rotate_for_test};
use super::session::PanicRecord;
use super::supervisor::{LoopState, TerminationKind, classify, next_loop_state};
use super::ui::{FrontendError, append_frontend_error};
use super::{RetentionPolicy, now_ms, reports_dir};
use std::fs::File;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime};

fn run(command: &str) -> std::process::ExitStatus {
    Command::new("sh")
        .args(["-c", command])
        .status()
        .expect("sh debe estar disponible")
}

fn set_modified(path: &Path, seconds: u64) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

#[cfg(unix)]
#[test]
fn exit_statuses_are_classified() {
    let normal = classify(run("exit 0"), None);
    assert_eq!(normal.kind, TerminationKind::Normal);

    let failure = classify(run("exit 7"), None);
    assert_eq!(failure.kind, TerminationKind::Crash);
    assert_eq!(failure.exit_code, Some(7));

    let external = classify(run("kill -TERM $$"), None);
    assert_eq!(external.kind, TerminationKind::External);

    let aborted = classify(run("kill -ABRT $$"), None);
    assert_eq!(aborted.kind, TerminationKind::Crash);

    let segmented = classify(run("kill -SEGV $$"), None);
    assert_eq!(segmented.kind, TerminationKind::Crash);
    assert!(
        segmented
            .signal
            .as_deref()
            .is_some_and(|signal| signal.contains("SIGSEGV"))
    );

    let restart = classify(run("exit 1"), Some("restart"));
    assert_eq!(restart.kind, TerminationKind::Restart);
    let update = classify(run("exit 1"), Some("update"));
    assert_eq!(update.kind, TerminationKind::Update);
}

#[cfg(windows)]
#[test]
fn exit_statuses_are_classified() {
    let status = Command::new("cmd")
        .args(["/C", "exit", "0"])
        .status()
        .unwrap();
    assert_eq!(classify(status, None).kind, TerminationKind::Normal);
    let status = Command::new("cmd")
        .args(["/C", "exit", "7"])
        .status()
        .unwrap();
    assert_eq!(classify(status, None).kind, TerminationKind::Crash);
    let status = Command::new("cmd")
        .args(["/C", "exit", "7"])
        .status()
        .unwrap();
    assert_eq!(
        classify(status, Some("update")).kind,
        TerminationKind::Update
    );
}

#[test]
fn loop_state_resets_after_a_normal_close() {
    let previous = LoopState {
        last_crash_ms: now_ms(),
        consecutive: 2,
    };
    assert_eq!(next_loop_state(previous.clone(), true).consecutive, 3);
    assert_eq!(next_loop_state(previous, false).consecutive, 0);

    let stale = LoopState {
        last_crash_ms: 1,
        consecutive: 9,
    };
    assert_eq!(next_loop_state(stale, true).consecutive, 1);
}

fn sample_report(reason: &str) -> CrashReport {
    let mut report = empty_report(
        "11111111-2222-3333-4444-555555555555".into(),
        reason.into(),
        "Núcleo de Tauri".into(),
    );
    report.created_at = super::now_datetime();
    report
        .environment
        .push(("Cuenta".into(), "usuario@example.com 203.0.113.7".into()));
    report.supervisor_log = "Authorization: Bearer supersecrettoken\n".into();
    report.panic = Some(PanicRecord {
        message: "fallo con access_token=verysecretvalue".into(),
        location: Some("src/lib.rs:1:1".into()),
        thread: "main".into(),
        backtrace: Some("backtrace limpio".into()),
        at_ms: now_ms(),
    });
    report
}

#[test]
fn reports_redact_credentials_and_personal_data() {
    let report = sample_report("token=abcdef123456 usuario@example.com");
    let text = report.to_text();
    let summary = report.summary();
    for output in [&text, &summary] {
        assert!(!output.contains("abcdef123456"));
        assert!(!output.contains("verysecretvalue"));
        assert!(!output.contains("supersecrettoken"));
        assert!(!output.contains("usuario@example.com"));
        assert!(!output.contains("203.0.113.7"));
    }
    assert!(text.contains('*'));
    assert!(text.contains("<email>"));
    assert!(text.contains("<ip>"));
}

#[test]
fn report_files_use_unique_names_and_fail_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = sample_report("fallo uno");
    first.created_at = time::OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap();
    let mut second = sample_report("fallo dos");
    second.incident_id = "99999999-2222-3333-4444-555555555555".into();
    second.created_at = first.created_at;

    let first_path = write_report(dir.path(), &first).unwrap();
    let second_path = write_report(dir.path(), &second).unwrap();
    assert_ne!(first_path, second_path);
    assert!(first_path.is_file());
    assert!(second_path.is_file());

    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, b"archivo").unwrap();
    assert!(write_report(&blocked, &first).is_err());
}

#[test]
fn older_reports_are_compressed_and_newest_stays_readable() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("crash-old.txt");
    let new = dir.path().join("crash-new.txt");
    std::fs::write(&old, b"reporte antiguo con datos").unwrap();
    std::fs::write(&new, b"reporte reciente").unwrap();
    set_modified(&old, 1_000);
    set_modified(&new, 2_000);
    let keep = new.clone();

    rotate_for_test(
        dir.path(),
        Some(&keep),
        RetentionPolicy {
            limit: 30,
            max_bytes: u64::MAX,
        },
    );

    assert!(new.is_file());
    assert!(!old.exists());
    let zip_path = old.with_extension("zip");
    assert!(zip_path.is_file());
    let bytes = std::fs::read(&zip_path).unwrap();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut entry = archive.by_name("crash-old.txt").unwrap();
    let mut content = String::new();
    std::io::Read::read_to_string(&mut entry, &mut content).unwrap();
    assert_eq!(content, "reporte antiguo con datos");
}

#[test]
fn failed_compression_keeps_the_original_report() {
    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("crash-old.txt");
    let new = dir.path().join("crash-new.txt");
    std::fs::write(&old, b"reporte que debe sobrevivir").unwrap();
    std::fs::write(&new, b"reciente").unwrap();
    set_modified(&old, 1_000);
    set_modified(&new, 2_000);
    std::fs::create_dir(old.with_extension("zip")).unwrap();

    rotate_for_test(
        dir.path(),
        Some(&new),
        RetentionPolicy {
            limit: 30,
            max_bytes: u64::MAX,
        },
    );

    assert!(old.is_file());
    assert_eq!(
        std::fs::read_to_string(&old).unwrap(),
        "reporte que debe sobrevivir"
    );
}

#[test]
fn retention_removes_oldest_reports_but_never_the_newest() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for index in 0..5 {
        let path = dir.path().join(format!("crash-{index}.txt"));
        std::fs::write(&path, format!("reporte {index}")).unwrap();
        set_modified(&path, 1_000 + index as u64);
        paths.push(path);
    }

    rotate(
        dir.path(),
        None,
        RetentionPolicy {
            limit: 2,
            max_bytes: u64::MAX,
        },
    );

    assert!(!paths[0].exists() && !paths[0].with_extension("zip").exists());
    assert!(!paths[1].exists() && !paths[1].with_extension("zip").exists());
    assert!(!paths[2].exists() && !paths[2].with_extension("zip").exists());
    assert!(paths[3].with_extension("zip").exists());
    assert!(paths[4].exists());
}

#[test]
fn frontend_errors_are_journaled_without_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("frontend-errors.log");
    let error = FrontendError {
        kind: "unhandledrejection".into(),
        message: "Authorization: Bearer supersecretvalue".into(),
        stack: Some("usuario@example.com".into()),
        fatal: true,
    };
    append_frontend_error(&path, &error).unwrap();
    append_frontend_error(&path, &error).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("fatal=true"));
    assert!(text.contains("unhandledrejection"));
    assert!(!text.contains("supersecretvalue"));
    assert!(!text.contains("usuario@example.com"));
    assert_eq!(text.matches("fatal=true").count(), 2);
}

#[test]
fn launcher_reports_are_separate_from_instance_crashes() {
    let dir = reports_dir();
    assert_eq!(
        dir.file_name().and_then(|name| name.to_str()),
        Some("crash-reports")
    );
    assert_eq!(
        dir.parent()
            .and_then(|parent| parent.file_name())
            .and_then(|n| n.to_str()),
        Some(".cubic")
    );
}
