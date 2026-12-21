//! What can go wrong, in the kinds an interface treats differently.

use std::fmt;

/// Why a call did not do what was asked. `message` is for the log: what
/// the user is told is up to the interface, which knows what was tried.
// Flat: the other side gets the kind and the message as one text. A field
// called `message` is one an exception of Kotlin already has.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
#[uniffi(flat_error)]
pub enum BridgeError {
    /// The token is missing, wrong or no longer valid: sign in again.
    Unauthorized { message: String },
    /// The PIN of a profile was refused.
    WrongPin { message: String },
    /// What was asked for is not there (any more).
    NotFound { message: String },
    /// The server could not be reached; trying again later may help.
    Network { message: String },
    /// There is no server connected, or no sign-in that waits.
    NotConnected { message: String },
    /// Anything else.
    Failed { message: String },
    /// The core has stopped: it was started twice, or it crashed.
    Stopped { message: String },
}

impl BridgeError {
    pub(crate) fn not_connected() -> Self {
        Self::NotConnected {
            message: "no server is connected".into(),
        }
    }

    pub(crate) fn failed(message: impl fmt::Display) -> Self {
        Self::Failed {
            message: message.to_string(),
        }
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Unauthorized { message }
            | Self::WrongPin { message }
            | Self::NotFound { message }
            | Self::Network { message }
            | Self::NotConnected { message }
            | Self::Failed { message }
            | Self::Stopped { message } => message,
        }
    }
}

impl fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.message())
    }
}

impl std::error::Error for BridgeError {}

impl From<girens_model::Error> for BridgeError {
    fn from(error: girens_model::Error) -> Self {
        let message = error.to_string();
        match error {
            girens_model::Error::Unauthorized => Self::Unauthorized { message },
            girens_model::Error::WrongPin => Self::WrongPin { message },
            girens_model::Error::NotFound(_) => Self::NotFound { message },
            girens_model::Error::Network(_) | girens_model::Error::NoConnection(_) => {
                Self::Network { message }
            }
            _ => Self::Failed { message },
        }
    }
}

/// Why the application could not do what the core asked of it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
pub enum HostError {
    Failed { reason: String },
}

impl fmt::Display for HostError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Failed { reason } = self;
        formatter.write_str(reason)
    }
}

impl std::error::Error for HostError {}

impl From<uniffi::UnexpectedUniFFICallbackError> for HostError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Failed {
            reason: error.reason,
        }
    }
}
