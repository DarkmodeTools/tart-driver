//! Direct Tart CLI mechanisms, independent of orchestration policy.
use std::{
    env, fmt, fs, io,
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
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
        let output = self.output(&["get", name, "--format", "json"])?;
        serde_json::from_slice(&output).map_err(Error::InvalidInventory)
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
