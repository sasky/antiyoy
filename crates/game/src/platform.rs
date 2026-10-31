//! What the game needs to know about the device: reduced motion, pixel ratio,
//! phone vs desktop. Browser APIs are only touched on wasm; native builds read
//! environment variables (handy for screenshots and tests).

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

#[derive(Resource, Clone, Debug)]
pub struct Platform {
    /// `prefers-reduced-motion: reduce`: no pulse, static ready ring.
    pub reduced_motion: bool,
    /// Device pixel ratio as reported (the board renders at `min(dpr, MAX_DPR)`).
    pub dpr: f32,
    /// Coarse pointer (touch-first device): no MSAA, half-resolution bloom.
    pub phone: bool,
    /// Redraw rate while ready units pulse.
    pub pulse_fps: f32,
    /// Safe-area insets in CSS px: top, right, bottom, left. Browser: the `--sa-*`
    /// custom properties `pwa/index.html` sets from `env(safe-area-inset-*)`, re-read
    /// when the window resizes or rotates (`refresh_safe_area`). Native: zero, or
    /// `ANTIYOY_SAFE_AREA=t,r,b,l` to emulate a notch. The HUD gets it through
    /// `HudSnapshot.safe_area`.
    pub safe_area: [f32; 4],
}

/// The spec caps the device pixel ratio at 2. Applied by rendering the board into an
/// offscreen image at this ratio (`present.rs`); a window scale-factor override would
/// not do it on the web (docs/decisions.md V7).
pub const MAX_DPR: f32 = 2.0;

/// Pixel ratio of the board's render target for a window with this scale factor.
pub fn target_scale(window_scale_factor: f32) -> f32 {
    window_scale_factor.min(MAX_DPR)
}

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
                safe_area: read_safe_area(),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let flag = |k: &str| std::env::var(k).is_ok_and(|v| v != "0");
            Self {
                reduced_motion: flag("ANTIYOY_REDUCED_MOTION"),
                dpr: dpr_override().unwrap_or(1.0),
                phone: flag("ANTIYOY_PHONE"),
                pulse_fps,
                safe_area: safe_area_override().unwrap_or([0.0; 4]),
            }
        }
    }

    /// Whether this device exceeds the DPR cap (logged; see `MAX_DPR`).
    pub fn over_dpr_cap(&self) -> bool {
        self.dpr > MAX_DPR
    }
}

/// Re-reads the safe area whenever the window's size changes (a rotation moves the
/// notch and the home indicator). Writes `Platform` only on a real change, so the HUD
/// snapshot (and the HUD rebuild it triggers) follows only real changes.
pub fn refresh_safe_area(
    window: Single<&Window, (With<PrimaryWindow>, Changed<Window>)>,
    mut platform: ResMut<Platform>,
    mut size: Local<Vec2>,
) {
    let now = window.resolution.size();
    if now == *size {
        return;
    }
    *size = now;
    #[cfg(target_arch = "wasm32")]
    let read = read_safe_area();
    #[cfg(not(target_arch = "wasm32"))]
    let read = platform.safe_area;
    if platform.safe_area != read {
        info!("platform: safe area {:?}", read);
        platform.safe_area = read;
    }
}

/// Native: `ANTIYOY_SAFE_AREA=t,r,b,l` (css px) emulates a device's safe-area insets.
#[cfg(not(target_arch = "wasm32"))]
fn safe_area_override() -> Option<[f32; 4]> {
    let v = std::env::var("ANTIYOY_SAFE_AREA").ok()?;
    let parts: Vec<f32> = v
        .split(',')
        .map(|p| {
            p.trim()
                .parse::<f32>()
                .ok()
                .filter(|x| x.is_finite() && *x >= 0.0)
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// Reads `--sa-t --sa-r --sa-b --sa-l` from the computed style of `document.body`.
#[cfg(target_arch = "wasm32")]
fn read_safe_area() -> [f32; 4] {
    let read = || -> Option<[f32; 4]> {
        let window = web_sys::window()?;
        let body = window.document()?.body()?;
        let style = window.get_computed_style(&body).ok()??;
        let get = |name: &str| {
            style
                .get_property_value(name)
                .ok()
                .and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok())
                .filter(|v| v.is_finite() && *v >= 0.0)
                .unwrap_or(0.0)
        };
        Some([get("--sa-t"), get("--sa-r"), get("--sa-b"), get("--sa-l")])
    };
    read().unwrap_or([0.0; 4])
}

/// Native: `ANTIYOY_DPR=<f32>` emulates a device pixel ratio (window scale-factor
/// override). Always `None` on wasm, where the browser's ratio is used.
pub fn dpr_override() -> Option<f32> {
    if cfg!(target_arch = "wasm32") {
        return None;
    }
    std::env::var("ANTIYOY_DPR")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|d| d.is_finite() && *d > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_scale_caps_at_two() {
        assert_eq!(target_scale(1.0), 1.0);
        assert_eq!(target_scale(2.0), 2.0);
        assert_eq!(target_scale(3.0), 2.0);
    }
}
