//! What the game needs to know about the device: reduced motion, pixel ratio,
//! phone vs desktop. Browser APIs are only touched on wasm; native builds read
//! environment variables (handy for screenshots and tests).

use bevy::prelude::*;

#[derive(Resource, Clone, Debug)]
pub struct Platform {
    /// `prefers-reduced-motion: reduce`: no pulse, static ready ring.
    pub reduced_motion: bool,
    /// Device pixel ratio as reported (capped later at 2).
    pub dpr: f32,
    /// Coarse pointer (touch-first device): no MSAA, half-resolution bloom.
    pub phone: bool,
    /// Redraw rate while ready units pulse.
    pub pulse_fps: f32,
}

/// The spec caps the device pixel ratio at 2. Not applied yet: on the web a window
/// scale-factor override does not shrink the canvas (winit sizes it from
/// `devicePixelContentBoxSize`), it only shrinks Bevy's logical size and breaks the
/// 46 px/unit scale. See docs/decisions.md V7 for the planned render-to-texture cap.
pub const MAX_DPR: f32 = 2.0;

impl Platform {
    pub fn detect() -> Self {
        let pulse_fps = 30.0;
        #[cfg(target_arch = "wasm32")]
        {
            let w = web_sys::window().expect("window");
            let media = |q: &str| w.match_media(q).ok().flatten().is_some_and(|m| m.matches());
            let params = w.location().search().unwrap_or_default();
            Self {
                reduced_motion: media("(prefers-reduced-motion: reduce)")
                    || params.contains("reduced-motion"),
                dpr: w.device_pixel_ratio() as f32,
                phone: media("(pointer: coarse)"),
                pulse_fps,
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let flag = |k: &str| std::env::var(k).is_ok_and(|v| v != "0");
            Self {
                reduced_motion: flag("ANTIYOY_REDUCED_MOTION"),
                dpr: 1.0,
                phone: flag("ANTIYOY_PHONE"),
                pulse_fps,
            }
        }
    }

    /// Whether this device exceeds the DPR cap (logged; see `MAX_DPR`).
    pub fn over_dpr_cap(&self) -> bool {
        self.dpr > MAX_DPR
    }
}
