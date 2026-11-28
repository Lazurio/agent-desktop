use serde::{Deserialize, Serialize};

use crate::ProcessId;

/// The top-level window that physical pointer input at a screen point would
/// reach, and the process that owns it. `process_instance` and `app_name`
/// carry the same identity the adapter reports in `list-apps`, when the
/// platform can read them; a pid alone still identifies the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowOwner {
    pub pid: ProcessId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_instance: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_id: Option<String>,
}

impl WindowOwner {
    /// Whether `app` is the process that owns this window. A process
    /// instance on both sides must agree, so a recycled pid never matches.
    pub fn is_owned_by(&self, app: &crate::AppInfo) -> bool {
        if app.pid != self.pid {
            return false;
        }
        match (
            self.process_instance.as_deref().filter(|id| !id.is_empty()),
            app.process_instance.as_deref().filter(|id| !id.is_empty()),
        ) {
            (Some(owner), Some(candidate)) => owner == candidate,
            _ => true,
        }
    }
}

#[cfg(test)]
#[path = "window_owner_tests.rs"]
mod tests;
