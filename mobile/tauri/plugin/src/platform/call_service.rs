//! What differs by OS in the call's service: Android has a foreground service (Kotlin, `android/`), which can add a
//! self-managed call to Telecom; iOS has none. No other OS runs the mobile app (the crate exists only for a phone:
//! `#![cfg(mobile)]`). Each OS file implements `Os`; the common code is `crate::call_service`.
use serde::de::DeserializeOwned;
use tauri::{plugin::PluginApi, AppHandle, Runtime};

use crate::{CallDetails, CallEvents, CallServiceError};

#[cfg_attr(target_os = "android", path = "call_service/android.rs")]
#[cfg_attr(target_os = "ios", path = "call_service/ios.rs")]
mod imp;
use imp::Native;

trait Os {
    /// Whether the call can be a call of the system's (Android: Telecom).
    const SYSTEM_CALL: bool;

    /// What the plugin sets up when the app starts: on Android, the Kotlin plugin the service is reached through.
    fn register<R: Runtime, C: DeserializeOwned>(
        api: PluginApi<R, C>,
    ) -> Result<(), Box<dyn std::error::Error>>;

    /// Starts the call; `system`: as a system's call (only where there is one: [`Os::SYSTEM_CALL`]), else as the app's own.
    fn start<R: Runtime>(
        app: &AppHandle<R>,
        details: &CallDetails,
        system: bool,
        events: CallEvents,
    ) -> Result<(), CallServiceError>;

    fn update<R: Runtime>(
        app: &AppHandle<R>,
        details: &CallDetails,
    ) -> Result<(), CallServiceError>;

    fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), CallServiceError>;

    /// Asks the service to request the audio focus again; the answer comes as a focus event.
    fn refocus<R: Runtime>(app: &AppHandle<R>) -> Result<(), CallServiceError>;
}

pub fn register<R: Runtime, C: DeserializeOwned>(
    api: PluginApi<R, C>,
) -> Result<(), Box<dyn std::error::Error>> {
    Native::register(api)
}

pub fn start<R: Runtime>(
    app: &AppHandle<R>,
    details: &CallDetails,
    system: bool,
    events: CallEvents,
) -> Result<(), CallServiceError> {
    Native::start(app, details, system, events)
}

pub fn update<R: Runtime>(
    app: &AppHandle<R>,
    details: &CallDetails,
) -> Result<(), CallServiceError> {
    Native::update(app, details)
}

pub fn stop<R: Runtime>(app: &AppHandle<R>) -> Result<(), CallServiceError> {
    Native::stop(app)
}

pub fn refocus<R: Runtime>(app: &AppHandle<R>) -> Result<(), CallServiceError> {
    Native::refocus(app)
}

pub fn system_call_available() -> bool {
    Native::SYSTEM_CALL
}
