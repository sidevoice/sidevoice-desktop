//! The thinking sound's player (`crate::cue`): each OS file implements `Os`.
#[cfg_attr(target_os = "android", path = "cue/android.rs")]
#[cfg_attr(target_os = "ios", path = "cue/ios.rs")]
mod imp;
use imp::Native;

trait Os {
    /// Whether this phone plays the thinking sound itself.
    fn available() -> bool;
    /// A sound's file (AAC in MP4) as mono samples of full scale ±1, and their rate.
    fn decode(m4a: &[u8]) -> Result<(Vec<f32>, u32), String>;
    /// Plays `wav` (a WAV file) as a loop until `unload`, silent, in place of what played. Call on the main thread.
    fn load(wav: &[u8]) -> Result<(), String>;
    /// The loop is heard from its beginning, which is refused when it does not play, or is silent. Call on the main thread.
    fn sound(on: bool) -> Result<(), String>;
    /// Whether the loop plays, heard or silent. Call on the main thread.
    fn plays() -> bool;
    /// Stops it; nothing when none plays. Call on the main thread.
    fn unload();
}

pub fn available() -> bool {
    Native::available()
}

pub fn decode(m4a: &[u8]) -> Result<(Vec<f32>, u32), String> {
    Native::decode(m4a)
}

pub fn load(wav: &[u8]) -> Result<(), String> {
    Native::load(wav)
}

pub fn sound(on: bool) -> Result<(), String> {
    Native::sound(on)
}

pub fn plays() -> bool {
    Native::plays()
}

pub fn unload() {
    Native::unload();
}
