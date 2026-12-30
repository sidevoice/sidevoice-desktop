//! iOS: the app's own call has no service to run. The `audio` background mode keeps the app running while the call's audio
//! session records and plays, the app holds that session itself, and the call shows as its Live Activity
//! (`crate::call_surface`).
use serde::de::DeserializeOwned;
use tauri::{plugin::PluginApi, AppHandle, Runtime};

use super::Os;
use crate::{CallDetails, CallEvents, CallServiceError};

pub struct Native;

impl Os for Native {
    const SYSTEM_CALL: bool = false;

    fn register<R: Runtime, C: DeserializeOwned>(
        _api: PluginApi<R, C>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        Ok(())
    }

    fn start<R: Runtime>(
        _app: &AppHandle<R>,
        _details: &CallDetails,
        _system: bool,
        _events: CallEvents,
    ) -> Result<(), CallServiceError> {
        Ok(())
    }

    fn update<R: Runtime>(
        _app: &AppHandle<R>,
        _details: &CallDetails,
    ) -> Result<(), CallServiceError> {
        Ok(())
    }

    fn stop<R: Runtime>(_app: &AppHandle<R>) -> Result<(), CallServiceError> {
        Ok(())
    }

    /// There is no focus to ask for: the app activates its audio session again itself.
    fn refocus<R: Runtime>(_app: &AppHandle<R>) -> Result<(), CallServiceError> {
        Ok(())
    }
}
