#![cfg(unix)]
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
use tart_driver::{Error, TartClient};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "tart-driver-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("{error}"),
            }
        }
    }

    fn executable(&self, body: &str) -> PathBuf {
        let path = self.0.join("tart");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn discovers_executable_and_queries_version() {
    let fixture = Fixture::new();
    let path = fixture
        .executable("test \"$#\" = 1 && test \"$1\" = --version || exit 9; printf '2.0.0\\n'");
    let client = TartClient::discover_in(fixture.0.as_os_str()).unwrap();
    assert_eq!(client.executable(), fs::canonicalize(path).unwrap());
    assert_eq!(client.version().unwrap(), "2.0.0");
}

#[test]
fn explicit_home_is_passed_to_child() {
    let fixture = Fixture::new();
    let path = fixture.executable("printf '%s' \"$TART_HOME\"");
    let client = TartClient::from_executable(path)
        .unwrap()
        .with_home("/tmp/home with spaces");
    assert_eq!(client.version().unwrap(), "/tmp/home with spaces");
}

#[test]
fn missing_and_non_executable_files_are_rejected() {
    let fixture = Fixture::new();
    assert!(matches!(
        TartClient::discover_in(fixture.0.as_os_str()),
        Err(Error::NotFound)
    ));
    let path = fixture.0.join("tart");
    fs::write(&path, "not executable").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(matches!(
        TartClient::from_executable(path),
        Err(Error::InvalidExecutable(_))
    ));
    assert!(matches!(
        TartClient::discover_in(fixture.0.as_os_str()),
        Err(Error::NotFound)
    ));
}

#[test]
fn reports_failed_command() {
    let fixture = Fixture::new();
    let path = fixture.executable("printf 'failure' >&2; exit 7");
    match TartClient::from_executable(path).unwrap().version() {
        Err(Error::CommandFailed { status, stderr }) => {
            assert_eq!(status.code(), Some(7));
            assert_eq!(stderr, "failure");
        }
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn rejects_empty_or_invalid_version() {
    let fixture = Fixture::new();
    for body in ["printf '  \\n'", "printf '\\377'"] {
        let path = fixture.executable(body);
        assert!(matches!(
            TartClient::from_executable(path).unwrap().version(),
            Err(Error::InvalidVersionOutput)
        ));
    }
}

#[test]
fn reports_spawn_failure() {
    let fixture = Fixture::new();
    let path = fixture.executable("exit 0");
    let client = TartClient::from_executable(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(matches!(client.version(), Err(Error::Io(_))));
}
