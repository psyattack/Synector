pub mod client;
pub mod framing;
pub mod overlay_wire;
pub mod protocol;
pub mod update;

pub use client::IpcClient;
pub use framing::MAX_PAYLOAD_BYTES;
pub use protocol::{ActiveRuleExecutionState, DaemonState, IpcRequest, IpcResponse};
pub use update::{InstallMode, ReleaseInfo, UpdateAsset};

pub const PIPE_NAME: &str = r"\\.\pipe\Synector_Daemon";
