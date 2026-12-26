use super::command_parser::ControlCommand;

#[derive(Debug, Clone)]
pub struct ControlClient {
    endpoint: String,
}

impl ControlClient {
    pub fn new(endpoint: impl Into<String>) -> Self {
        Self {
            endpoint: endpoint.into(),
        }
    }

    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Executes a command against the configured control-plane endpoint.
    ///
    /// No control-plane transport is wired into this standalone build, so the
    /// client fails closed rather than reporting fake success.
    pub async fn execute(&self, command: ControlCommand) -> Result<String, String> {
        Err(format!(
            "control-plane transport for endpoint {:?} is not available in this build; refusing to report success for command {:?}",
            self.endpoint, command
        ))
    }
}
