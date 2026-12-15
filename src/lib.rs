//! Direct Tart CLI mechanisms, independent of orchestration policy.
use std::{
    env, fmt, fs, io,
    io::Read,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

#[derive(Debug)]
pub enum Error {
    NotFound,
    InvalidExecutable(PathBuf),
    Io(io::Error),
    CommandFailed { status: ExitStatus, stderr: String },
    InvalidVersionOutput,
    InvalidInventory(serde_json::Error),
    InvalidVmName,
    InvalidVmDirectory,
    InvalidResources,
    InvalidRunOptions,
    InvalidIpOutput,
    VmStillPresent,
    OutputTooLarge,
    TimedOut,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound => write!(f, "Tart executable not found on PATH"),
            Self::InvalidExecutable(path) => {
                write!(f, "Not an executable file: {}", path.display())
            }
            Self::Io(error) => write!(f, "Tart I/O error: {error}"),
            Self::CommandFailed { status, .. } => write!(f, "Tart command failed: {status}"),
            Self::InvalidInventory(error) => write!(f, "Invalid Tart inventory: {error}"),
            Self::InvalidVmName => write!(f, "Invalid VM name"),
            Self::InvalidVmDirectory => write!(f, "Invalid or unsupported local VM directory"),
            Self::InvalidResources => write!(f, "Invalid VM resource configuration"),
            Self::InvalidRunOptions => write!(f, "Invalid VM run options"),
            Self::InvalidIpOutput => write!(f, "Invalid Tart IPv4 output"),
            Self::VmStillPresent => write!(f, "VM remains in local inventory"),
            Self::OutputTooLarge => write!(f, "Tart output exceeds capture limit"),
            Self::TimedOut => write!(f, "Tart command timed out; VM state may have changed"),
            Self::InvalidVersionOutput => {
                write!(f, "Tart returned empty or invalid UTF-8 version output")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::InvalidInventory(error) => Some(error),
            _ => None,
        }
    }
}

/// Filesystem observation, not proof of ownership or a persistent volume UUID.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalDirectoryIdentity {
    pub device: u64,
    pub inode: u64,
    pub created: std::time::SystemTime,
}

#[derive(Debug, Clone)]
pub struct TartClient {
    executable: PathBuf,
    home: Option<PathBuf>,
}

impl TartClient {
    /// Resolve Tart using the current process PATH.
    pub fn discover() -> Result<Self, Error> {
        let path = env::var_os("PATH").ok_or(Error::NotFound)?;
        Self::discover_in(&path)
    }

    /// Resolve Tart using a caller-supplied PATH search list.
    pub fn discover_in(path: &std::ffi::OsStr) -> Result<Self, Error> {
        for directory in env::split_paths(path) {
            let candidate = directory.join("tart");
            if executable_file(&candidate) {
                return Self::from_executable(candidate);
            }
        }
        Err(Error::NotFound)
    }

    /// Resolve an explicit executable to an absolute path.
    pub fn from_executable(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        if !executable_file(path) {
            return Err(Error::InvalidExecutable(path.to_owned()));
        }
        Ok(Self {
            executable: fs::canonicalize(path).map_err(Error::Io)?,
            home: None,
        })
    }

    /// Override TART_HOME for this client's subprocesses only.
    /// Without an override, the subprocess inherits the environment.
    pub fn with_home(mut self, home: impl Into<PathBuf>) -> Self {
        self.home = Some(home.into());
        self
    }

    pub fn executable(&self) -> &Path {
        &self.executable
    }

    /// Return trimmed version text without assuming a semantic version format.
    pub fn version(&self) -> Result<String, Error> {
        let output = self.output(&["--version"])?;
        let version = String::from_utf8(output).map_err(|_| Error::InvalidVersionOutput)?;
        let version = version.trim();
        if version.is_empty() {
            return Err(Error::InvalidVersionOutput);
        }
        Ok(version.to_owned())
    }

    /// List local VMs, excluding cached OCI images.
    pub fn list(&self) -> Result<Vec<VmSummary>, Error> {
        let output = self.output(&["list", "--source", "local", "--format", "json"])?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// Inspect a local VM without changing its configuration.
    pub fn inspect(&self, name: &str) -> Result<VmDetails, Error> {
        validate_name(name)?;
        let output = self.output(&["get", name, "--format", "json"])?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// List local VMs with a caller-supplied observation deadline.
    pub fn list_timeout(&self, timeout: Duration) -> Result<Vec<VmSummary>, Error> {
        let output =
            self.bounded_output(&["list", "--source", "local", "--format", "json"], timeout)?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// Inspect a local VM with a caller-supplied observation deadline.
    pub fn inspect_timeout(&self, name: &str, timeout: Duration) -> Result<VmDetails, Error> {
        validate_local_name(name)?;
        let output = self.bounded_output(&["get", name, "--format", "json"], timeout)?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
    }

    /// Observe a local standalone VM directory without invoking Tart.
    /// Requires an explicit absolute home; rejects symlinked path components.
    /// Caller must exclude concurrent changes and verify persistent volume identity.
    #[cfg(unix)]
    pub fn local_directory_identity(&self, name: &str) -> Result<LocalDirectoryIdentity, Error> {
        use std::os::unix::fs::MetadataExt;
        validate_local_name(name)?;
        let home = self
            .home
            .as_ref()
            .filter(|path| path.is_absolute())
            .ok_or(Error::InvalidVmDirectory)?;
        let directory = home.join("vms").join(name);
        if fs::canonicalize(&directory).map_err(Error::Io)? != directory {
            return Err(Error::InvalidVmDirectory);
        }
        let metadata = fs::symlink_metadata(&directory).map_err(Error::Io)?;
        if !metadata.is_dir() {
            return Err(Error::InvalidVmDirectory);
        }
        for file in ["config.json", "nvram.bin", "disk.img"] {
            let entry = fs::symlink_metadata(directory.join(file)).map_err(Error::Io)?;
            if !entry.is_file() || entry.dev() != metadata.dev() {
                return Err(Error::InvalidVmDirectory);
            }
        }
        match fs::symlink_metadata(directory.join("overlay.asif")) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(Error::Io(error)),
            Ok(_) => return Err(Error::InvalidVmDirectory),
        }
        let created = metadata.created().map_err(Error::Io)?;
        let after = fs::symlink_metadata(&directory).map_err(Error::Io)?;
        if !after.is_dir()
            || after.dev() != metadata.dev()
            || after.ino() != metadata.ino()
            || after.created().map_err(Error::Io)? != created
        {
            return Err(Error::InvalidVmDirectory);
        }
        Ok(LocalDirectoryIdentity {
            device: metadata.dev(),
            inode: metadata.ino(),
            created,
        })
    }

    /// Clone a local VM without requesting overwrite or automatic pruning.
    pub fn clone_local(
        &self,
        source: &str,
        destination: &str,
        timeout: Duration,
    ) -> Result<(), Error> {
        validate_name(source)?;
        validate_name(destination)?;
        if source == destination || source.contains(':') || destination.contains(':') {
            return Err(Error::InvalidVmName);
        }
        self.mutate(&["clone", source, destination], timeout)
    }

    /// Set CPU count and memory in MiB. Caller must authorize the target.
    pub fn configure_resources(
        &self,
        name: &str,
        resources: VmResources,
        timeout: Duration,
    ) -> Result<(), Error> {
        validate_name(name)?;
        if resources.cpu == 0
            || resources.memory_mib == 0
            || resources.memory_mib > u64::MAX / (1024 * 1024)
        {
            return Err(Error::InvalidResources);
        }
        let cpu = resources.cpu.to_string();
        let memory = resources.memory_mib.to_string();
        self.mutate(&["set", name, "--cpu", &cpu, "--memory", &memory], timeout)
    }

    /// Spawn Tart; success does not imply guest readiness.
    pub fn run(&self, name: &str, options: &RunOptions) -> Result<RunProcess, Error> {
        validate_name(name)?;
        let mut command = Command::new(&self.executable);
        command.args(["run", name]);
        if options.headless {
            command.arg("--no-graphics");
        }
        match &options.network {
            Network::Shared => {}
            Network::Bridged(interface) => {
                if interface.trim().is_empty()
                    || interface == "list"
                    || interface.chars().any(char::is_control)
                {
                    return Err(Error::InvalidRunOptions);
                }
                command.arg(format!("--net-bridged={interface}"));
            }
        }
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let child = command.spawn().map_err(Error::Io)?;
        Ok(RunProcess { child: Some(child) })
    }

    /// Stop a named VM, including one started outside this client.
    /// Tart may force termination after graceful_seconds.
    pub fn stop(&self, name: &str, graceful_seconds: u32, timeout: Duration) -> Result<(), Error> {
        validate_name(name)?;
        if timeout <= Duration::from_secs(u64::from(graceful_seconds)) {
            return Err(Error::InvalidRunOptions);
        }
        self.mutate(
            &["stop", name, "--timeout", &graceful_seconds.to_string()],
            timeout,
        )
    }

    /// Set display dimensions before starting a VM.
    pub fn configure_display(
        &self,
        name: &str,
        width: u32,
        height: u32,
        timeout: Duration,
    ) -> Result<(), Error> {
        validate_name(name)?;
        if width == 0 || height == 0 {
            return Err(Error::InvalidRunOptions);
        }
        self.mutate(
            &["set", name, "--display", &format!("{width}x{height}")],
            timeout,
        )
    }

    /// Resolve an IPv4 address. A lease does not prove guest readiness.
    pub fn ip(
        &self,
        name: &str,
        resolver: IpResolver,
        wait_seconds: u16,
        timeout: Duration,
    ) -> Result<Ipv4Addr, Error> {
        validate_local_name(name)?;
        let resolver = match resolver {
            IpResolver::Dhcp => "dhcp",
            IpResolver::Arp => "arp",
            IpResolver::Agent => "agent",
        };
        if timeout <= Duration::from_secs(u64::from(wait_seconds)) {
            return Err(Error::TimedOut);
        }
        let output = self.bounded_output(
            &[
                "ip",
                name,
                "--resolver",
                resolver,
                "--wait",
                &wait_seconds.to_string(),
            ],
            timeout,
        )?;
        std::str::from_utf8(&output)
            .ok()
            .and_then(|value| value.trim().parse().ok())
            .ok_or(Error::InvalidIpOutput)
    }

    /// Delete exactly one authorized local VM and verify its absence.
    /// Caller must ensure ownership and prevent concurrent replacement.
    pub fn delete_local(&self, name: &str, timeout: Duration) -> Result<(), Error> {
        validate_local_name(name)?;
        let started = Instant::now();
        self.mutate(&["delete", name], timeout)?;
        let remaining = timeout.saturating_sub(started.elapsed());
        let inventory = self.list_timeout(remaining)?;
        if inventory.iter().any(|vm| vm.name == name) {
            return Err(Error::VmStillPresent);
        }
        Ok(())
    }

    // Drain stdout on a separate thread; never wait for inherited pipe
    // descriptors beyond the caller's deadline.
    fn bounded_output(&self, args: &[&str], timeout: Duration) -> Result<Vec<u8>, Error> {
        if timeout.is_zero() {
            return Err(Error::TimedOut);
        }
        let started = Instant::now();
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        let mut child = command.spawn().map_err(Error::Io)?;
        let stdout = child.stdout.take().expect("piped stdout");
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        let reader = std::thread::Builder::new().spawn(move || {
            let mut bytes = Vec::new();
            let result = stdout
                .take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map(|_| bytes);
            let _ = sender.send(result);
        });
        if let Err(error) = reader {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io(error));
        }
        let mut process = RunProcess { child: Some(child) };
        let status = match process.wait_timeout(timeout.saturating_sub(started.elapsed())) {
            Ok(status) => status,
            Err(error) => {
                if let Some(child) = process.child.as_mut() {
                    let _ = child.kill();
                }
                return Err(error);
            }
        };
        if !status.success() {
            return Err(Error::CommandFailed {
                status,
                stderr: String::new(),
            });
        }
        let bytes = receiver
            .recv_timeout(timeout.saturating_sub(started.elapsed()))
            .map_err(|_| Error::TimedOut)?
            .map_err(Error::Io)?;
        if bytes.len() > 8 * 1024 * 1024 {
            return Err(Error::OutputTooLarge);
        }
        Ok(bytes)
    }

    // Mutation output is discarded to avoid pipe backpressure or inherited
    // descriptors preventing a bounded wait. Exit status remains available.
    fn mutate(&self, args: &[&str], timeout: Duration) -> Result<(), Error> {
        if timeout.is_zero() {
            return Err(Error::TimedOut);
        }
        let started = Instant::now();
        let mut command = Command::new(&self.executable);
        command
            .args(args)
            .env("TART_NO_AUTO_PRUNE", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        let mut child = command.spawn().map_err(Error::Io)?;
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => {
                    return Err(Error::CommandFailed {
                        status,
                        stderr: String::new(),
                    });
                }
                Ok(None) => {}
                Err(error) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(Error::Io(error));
                }
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                let _ = child.kill();
                child.wait().map_err(Error::Io)?;
                return Err(Error::TimedOut);
            }
            std::thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    }

    fn output(&self, args: &[&str]) -> Result<Vec<u8>, Error> {
        let mut command = Command::new(&self.executable);
        command.args(args);
        if let Some(home) = &self.home {
            command.env("TART_HOME", home);
        }
        let output = command.output().map_err(Error::Io)?;
        if !output.status.success() {
            return Err(Error::CommandFailed {
                status: output.status,
                stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        Ok(output.stdout)
    }
}

fn executable_file(path: &Path) -> bool {
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VmSummary {
    pub name: String,
    pub source: String,
    pub running: bool,
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct VmDetails {
    #[serde(rename = "OS")]
    pub os: String,
    #[serde(rename = "CPU")]
    pub cpu: u32,
    #[serde(rename = "Memory")]
    pub memory_mib: u64,
    pub display: String,
    #[serde(rename = "MACAddress")]
    pub mac_address: String,
    pub running: bool,
    pub state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VmResources {
    pub cpu: u16,
    pub memory_mib: u64,
}

fn validate_name(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.starts_with('-')
        || name.contains('/')
        || name.contains('\\')
        || name == "."
        || name == ".."
        || name.chars().any(char::is_control)
    {
        return Err(Error::InvalidVmName);
    }
    Ok(())
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Network {
    #[default]
    Shared,
    Bridged(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOptions {
    pub headless: bool,
    pub network: Network,
}

/// Owns a child handle, not authorization to mutate a VM.
/// Dropping it never sends a termination signal.
#[derive(Debug)]
pub struct RunProcess {
    child: Option<Child>,
}

impl RunProcess {
    pub fn id(&self) -> u32 {
        self.child.as_ref().expect("live handle").id()
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, Error> {
        self.child
            .as_mut()
            .expect("live handle")
            .try_wait()
            .map_err(Error::Io)
    }

    /// Wait without killing the VM when the deadline expires.
    pub fn wait_timeout(&mut self, timeout: Duration) -> Result<ExitStatus, Error> {
        let started = Instant::now();
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(Error::TimedOut);
            }
            std::thread::sleep(remaining.min(Duration::from_millis(10)));
        }
    }
}

impl Drop for RunProcess {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take()
            && !matches!(child.try_wait(), Ok(Some(_)))
        {
            // Reap eventually without blocking the caller or stopping the VM.
            let _ = std::thread::Builder::new()
                .name("tart-reaper".into())
                .spawn(move || {
                    let _ = child.wait();
                });
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum IpResolver {
    #[default]
    Dhcp,
    Arp,
    Agent,
}

fn validate_local_name(name: &str) -> Result<(), Error> {
    validate_name(name)?;
    if name.contains(':') {
        return Err(Error::InvalidVmName);
    }
    Ok(())
}
