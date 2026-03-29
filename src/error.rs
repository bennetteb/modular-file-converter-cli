use thiserror:: Error;

#[derive(Debug, Error)]
pub enum MFCCError {
    #[error("I/O Error: {0}")]
    Io(#[from] std::io::Error),
        
    #[error("Plugin missing or not installed: {0}")]
    PluginNotFound(String),

    #[error("Execution failed for plugin: '{plugin}': {message}")]
    ExecutionError {plugin: String, message: String},
}