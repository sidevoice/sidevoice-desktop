//! Android: no player of its own yet; the page plays the sound in its own Web Audio (the foreground service keeps the
//! webview's audio, which is not the case of iOS's native call session).
use super::Os;

pub struct Native;

impl Os for Native {
    fn available() -> bool {
        false
    }

    fn decode(_: &[u8]) -> Result<(Vec<f32>, u32), String> {
        Err("cue-unavailable".into())
    }

    fn load(_: &[u8]) -> Result<(), String> {
        Err("cue-unavailable".into())
    }

    fn sound(_: bool) -> Result<(), String> {
        Err("cue-unavailable".into())
    }

    fn plays() -> bool {
        false
    }

    fn unload() {}
}
