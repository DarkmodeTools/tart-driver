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
    for body in ["printf '  \\n'", "printf '\\377'"] {
        let fixture = Fixture::new();
        let path = fixture.executable(body);
        let result = TartClient::from_executable(path).unwrap().version();
        assert!(
            matches!(result, Err(Error::InvalidVersionOutput)),
            "unexpected result for {body}: {result:?}"
        );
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

#[test]
fn lists_local_inventory() {
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$*" = 'list --source local --format json' || exit 9
printf '%s' '[{"Name":"dev","Source":"local","Running":true,"State":"running","Disk":null},{"Name":"base","Source":"local","Running":false,"State":"stopped","Size":12}]'"#);
    let vms = TartClient::from_executable(path).unwrap().list().unwrap();
    assert_eq!(vms.len(), 2);
    assert_eq!(vms[0].name, "dev");
    assert!(vms[0].running);
    assert_eq!(vms[1].state, "stopped");
}

#[test]
fn inspects_vm_with_spaces() {
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$#" = 4 && test "$1" = get && test "$2" = 'my vm' && test "$3" = --format && test "$4" = json || exit 9
printf '%s' '{"OS":"darwin","CPU":6,"Memory":8192,"Display":"1920x1080","MACAddress":"00:11:22:33:44:55","Running":false,"State":"suspended","Size":"12.345"}'"#);
    let client = TartClient::from_executable(path).unwrap();
    let vm = client.inspect("my vm").unwrap();
    assert_eq!(vm.cpu, 6);
    assert_eq!(vm.memory_mib, 8192);
    assert_eq!(vm.state, "suspended");
    assert!(matches!(
        client.inspect("--help"),
        Err(Error::InvalidVmName)
    ));
    assert!(matches!(
        client.inspect("../other"),
        Err(Error::InvalidVmName)
    ));
}

#[test]
fn inventory_errors_are_not_empty_inventory() {
    let fixture = Fixture::new();
    for body in ["printf 'not json'", "printf '[{}]'"] {
        let fixture = Fixture::new();
        let path = fixture.executable(body);
        let result = TartClient::from_executable(path).unwrap().list();
        assert!(
            matches!(result, Err(Error::InvalidInventory(_))),
            "unexpected result for {body}: {result:?}"
        );
    }
    let fixture = Fixture::new();
    let path = fixture.executable("printf '[]'");
    assert!(
        TartClient::from_executable(path)
            .unwrap()
            .list()
            .unwrap()
            .is_empty()
    );
    let fixture = Fixture::new();
    let path = fixture.executable("exit 4");
    assert!(matches!(
        TartClient::from_executable(path).unwrap().list(),
        Err(Error::CommandFailed { .. })
    ));
}
