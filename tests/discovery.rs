#![cfg(unix)]
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};
use tart_driver::{Error, TartClient};

// Avoid inheriting another test's writable executable descriptor during fork.
static TEST_LOCK: Mutex<()> = Mutex::new(());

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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture
        .executable("test \"$#\" = 1 && test \"$1\" = --version || exit 9; printf '2.0.0\\n'");
    let client = TartClient::discover_in(fixture.0.as_os_str()).unwrap();
    assert_eq!(client.executable(), fs::canonicalize(path).unwrap());
    assert_eq!(client.version().unwrap(), "2.0.0");
}

#[test]
fn explicit_home_is_passed_to_child() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("printf '%s' \"$TART_HOME\"");
    let client = TartClient::from_executable(path)
        .unwrap()
        .with_home("/tmp/home with spaces");
    assert_eq!(client.version().unwrap(), "/tmp/home with spaces");
}

#[test]
fn missing_and_non_executable_files_are_rejected() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("exit 0");
    let client = TartClient::from_executable(&path).unwrap();
    fs::remove_file(path).unwrap();
    assert!(matches!(client.version(), Err(Error::Io(_))));
}

#[test]
fn lists_local_inventory() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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

#[test]
fn clone_uses_local_names_and_disables_pruning() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$#" = 3 && test "$1" = clone && test "$2" = 'golden vm' && test "$3" = worker && test "$TART_NO_AUTO_PRUNE" = 1"#);
    let client = TartClient::from_executable(path).unwrap();
    let timeout = std::time::Duration::from_secs(5);
    client.clone_local("golden vm", "worker", timeout).unwrap();
    assert!(matches!(
        client.clone_local("golden vm", "golden vm", timeout),
        Err(Error::InvalidVmName)
    ));
    assert!(matches!(
        client.clone_local("registry/image:latest", "worker", timeout),
        Err(Error::InvalidVmName)
    ));
}

#[test]
fn configures_resources_and_rejects_zero() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$#" = 6 && test "$1" = set && test "$2" = worker && test "$3" = --cpu && test "$4" = 4 && test "$5" = --memory && test "$6" = 8192"#);
    let client = TartClient::from_executable(path).unwrap();
    let timeout = std::time::Duration::from_secs(5);
    client
        .configure_resources(
            "worker",
            tart_driver::VmResources {
                cpu: 4,
                memory_mib: 8192,
            },
            timeout,
        )
        .unwrap();
    assert!(matches!(
        client.configure_resources(
            "worker",
            tart_driver::VmResources {
                cpu: 0,
                memory_mib: 8192
            },
            timeout
        ),
        Err(Error::InvalidResources)
    ));
}

#[test]
fn mutation_times_out_and_reports_failed_exit() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("exec sleep 30");
    let client = TartClient::from_executable(path).unwrap();
    let started = std::time::Instant::now();
    assert!(matches!(
        client.clone_local("base", "worker", std::time::Duration::from_millis(100)),
        Err(Error::TimedOut)
    ));
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    let fixture = Fixture::new();
    let path = fixture.executable("exit 7");
    let client = TartClient::from_executable(path).unwrap();
    match client.clone_local("base", "worker", std::time::Duration::from_secs(5)) {
        Err(Error::CommandFailed { status, .. }) => assert_eq!(status.code(), Some(7)),
        other => panic!("unexpected result: {other:?}"),
    }
}

#[test]
fn run_passes_headless_and_bridged_options() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$#" = 4 && test "$1" = run && test "$2" = 'my vm' && test "$3" = --no-graphics && test "$4" = '--net-bridged=Wi-Fi'"#);
    let client = TartClient::from_executable(path).unwrap();
    let options = tart_driver::RunOptions {
        headless: true,
        network: tart_driver::Network::Bridged("Wi-Fi".into()),
    };
    let mut process = client.run("my vm", &options).unwrap();
    assert!(
        process
            .wait_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .success()
    );
}

#[test]
fn run_wait_timeout_does_not_terminate_child() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("sleep 1; exit 7");
    let client = TartClient::from_executable(path).unwrap();
    let mut process = client.run("worker", &Default::default()).unwrap();
    drop(client);
    assert!(matches!(
        process.wait_timeout(std::time::Duration::ZERO),
        Err(Error::TimedOut)
    ));
    assert_eq!(
        process
            .wait_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .code(),
        Some(7)
    );
}

#[test]
fn dropping_run_handle_does_not_stop_child() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("sleep 1; printf done > \"$TART_HOME/done\"");
    let client = TartClient::from_executable(path)
        .unwrap()
        .with_home(&fixture.0);
    let process = client.run("worker", &Default::default()).unwrap();
    drop(process);
    let started = std::time::Instant::now();
    while !fixture.0.join("done").exists() {
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn stop_and_display_use_verified_flags() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$*" = 'stop worker --timeout 1'"#);
    let client = TartClient::from_executable(path).unwrap();
    let timeout = std::time::Duration::from_secs(5);
    client.stop("worker", 1, timeout).unwrap();
    assert!(matches!(
        client.stop("worker", 5, timeout),
        Err(Error::InvalidRunOptions)
    ));
    let fixture = Fixture::new();
    let path = fixture.executable(r#"test "$*" = 'set worker --display 1920x1080'"#);
    let client = TartClient::from_executable(path).unwrap();
    client
        .configure_display("worker", 1920, 1080, timeout)
        .unwrap();
    assert!(matches!(
        client.configure_display("worker", 0, 1080, timeout),
        Err(Error::InvalidRunOptions)
    ));
}

#[test]
fn ip_resolves_typed_address_and_flags() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(
        r#"test "$*" = 'ip worker --resolver arp --wait 1' && printf '192.168.1.42\n'"#,
    );
    let client = TartClient::from_executable(path).unwrap();
    assert_eq!(
        client
            .ip(
                "worker",
                tart_driver::IpResolver::Arp,
                1,
                std::time::Duration::from_secs(5)
            )
            .unwrap(),
        std::net::Ipv4Addr::new(192, 168, 1, 42)
    );
}

#[test]
fn ip_rejects_invalid_output_and_times_out() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable("printf invalid");
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.ip(
            "worker",
            Default::default(),
            0,
            std::time::Duration::from_secs(5)
        ),
        Err(Error::InvalidIpOutput)
    ));
    let fixture = Fixture::new();
    let path = fixture.executable("exec sleep 30");
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.ip(
            "worker",
            Default::default(),
            0,
            std::time::Duration::from_millis(100)
        ),
        Err(Error::TimedOut)
    ));
}

#[test]
fn deletion_requires_confirmed_absence() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let path = fixture.executable(
        r#"case "$*" in
        'delete worker') exit 0 ;;
        'list --source local --format json') printf '[]' ;;
        *) exit 9 ;;
    esac"#,
    );
    let client = TartClient::from_executable(path).unwrap();
    let timeout = std::time::Duration::from_secs(5);
    client.delete_local("worker", timeout).unwrap();
    assert!(matches!(
        client.delete_local("remote:tag", timeout),
        Err(Error::InvalidVmName)
    ));
    let fixture = Fixture::new();
    let path = fixture.executable(
        r#"case "$1" in
        delete) exit 0 ;;
        list) printf '[{"Name":"worker","Source":"local","Running":false,"State":"stopped"}]' ;;
        *) exit 9 ;;
    esac"#,
    );
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.delete_local("worker", timeout),
        Err(Error::VmStillPresent)
    ));
    let fixture = Fixture::new();
    let path = fixture.executable("test \"$1\" = delete");
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.delete_local("worker", timeout),
        Err(Error::CommandFailed { .. })
    ));
}

#[test]
fn bounded_inventory_and_inspection_parse_verified_schema() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    use std::time::Duration;
    let fixture = Fixture::new();
    let path = fixture.executable(r#"case "$*" in
        'list --source local --format json') printf '[{"Name":"worker","Source":"local","Running":false,"State":"stopped"}]' ;;
        'get worker --format json') printf '{"OS":"darwin","CPU":4,"Memory":8192,"Display":"1024x768","MACAddress":"02:00:00:00:00:01","Running":false,"State":"stopped"}' ;;
        *) exit 9 ;;
    esac"#);
    let client = TartClient::from_executable(path).unwrap();
    let timeout = Duration::from_secs(5);
    assert_eq!(client.list_timeout(timeout).unwrap()[0].name, "worker");
    assert_eq!(
        client
            .inspect_timeout("worker", timeout)
            .unwrap()
            .memory_mib,
        8192
    );
    assert!(matches!(
        client.inspect_timeout("remote:tag", timeout),
        Err(Error::InvalidVmName)
    ));
}

#[test]
fn bounded_observation_propagates_timeout_and_errors() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    use std::time::Duration;
    let fixture = Fixture::new();
    let path = fixture.executable("exec sleep 30");
    let client = TartClient::from_executable(path).unwrap();
    let timeout = Duration::from_millis(100);
    let result = client.list_timeout(timeout);
    assert!(matches!(result, Err(Error::TimedOut)), "{result:?}");
    let result = client.inspect_timeout("worker", timeout);
    assert!(matches!(result, Err(Error::TimedOut)), "{result:?}");
    assert!(matches!(
        client.list_timeout(Duration::ZERO),
        Err(Error::TimedOut)
    ));
    let fixture = Fixture::new();
    let path = fixture.executable("printf invalid");
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.list_timeout(Duration::from_secs(5)),
        Err(Error::InvalidInventory(_))
    ));
    let fixture = Fixture::new();
    let path = fixture.executable("exit 7");
    let client = TartClient::from_executable(path).unwrap();
    assert!(matches!(
        client.inspect_timeout("worker", Duration::from_secs(5)),
        Err(Error::CommandFailed { .. })
    ));
}

#[test]
fn local_identity_rejects_missing_and_symlinked_layouts() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let fixture = Fixture::new();
    let home = fs::canonicalize(&fixture.0).unwrap();
    let client = TartClient::from_executable(fixture.executable("exit 99"))
        .unwrap()
        .with_home(&home);
    let vm = home.join("vms/worker");
    fs::create_dir_all(&vm).unwrap();
    assert!(client.local_directory_identity("worker").is_err());
    for file in ["config.json", "nvram.bin", "disk.img"] {
        fs::write(vm.join(file), "").unwrap();
    }
    // Some filesystems do not expose creation time; absence must fail closed.
    if fs::metadata(&vm).unwrap().created().is_ok() {
        let identity = client.local_directory_identity("worker").unwrap();
        assert_eq!(identity, client.local_directory_identity("worker").unwrap());
    } else {
        assert!(client.local_directory_identity("worker").is_err());
    }
    std::os::unix::fs::symlink(&vm, home.join("vms/alias")).unwrap();
    assert!(client.local_directory_identity("alias").is_err());
    fs::remove_file(vm.join("disk.img")).unwrap();
    std::os::unix::fs::symlink(vm.join("config.json"), vm.join("disk.img")).unwrap();
    assert!(client.local_directory_identity("worker").is_err());
    assert!(client.local_directory_identity("../worker").is_err());
}
