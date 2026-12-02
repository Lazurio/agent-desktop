use agent_desktop_core::{AdapterError, ErrorCode};

/// A `screencapture` that ran out of time names macOS's question about direct screen access
/// instead of a bare timeout, keeping the timeout and any failure to stop it in
/// `platform_detail`. A capture that could not be stopped may still run: its disposition stays.
pub(super) fn screen_access_hint(mut error: AdapterError) -> AdapterError {
    if error.code != ErrorCode::Timeout {
        return error;
    }
    let cleanup = error.platform_detail.take();
    let then = match &cleanup {
        Some(_) => {
            ". The capture could not be stopped (see platform_detail): wait until \
                    screencapture has ended before taking the screenshot again"
        }
        None => ", then take the screenshot again",
    };
    error.platform_detail = Some(match &cleanup {
        Some(cleanup) => format!("{}; cleanup: {cleanup}", error.message),
        None => error.message.clone(),
    });
    error.message = "screencapture took no screenshot in time; macOS may be asking the \
                     person whether this app may access the screen directly"
        .to_string();
    error.suggestion = Some(format!(
        "Ask the person at this Mac to answer macOS's question about screen access{then}"
    ));
    match cleanup {
        Some(_) => error,
        None => error.with_disposition(agent_desktop_core::DeliverySemantics::not_delivered()),
    }
}
