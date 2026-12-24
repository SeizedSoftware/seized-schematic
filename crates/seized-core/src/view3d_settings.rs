//! The settings of the 3D viewport (T8.1, ADR-0118; spec GED-050, P3D-008, P3D-009, UI-051).

use crate::settings::Settings;
use seized_geom::view3d::View;

pub const BACKGROUND_1_SETTING: &str = "user.view3d.background_1";
pub const BACKGROUND_2_SETTING: &str = "user.view3d.background_2";
/// "pan" (pan, Shift rotates) or "rotate" (rotate, Shift pans) (GED-050).
pub const MIDDLE_BUTTON_SETTING: &str = "user.view3d.middle_button";
pub const ANIMATE_SETTING: &str = "user.view3d.animate_viewpoints";
pub const CUBE_VISIBLE_SETTING: &str = "user.view3d.cube_visible";
/// The axes at the origin, and the point the view turns about (HDOC-064).
pub const TRIAD_SETTING: &str = "user.view3d.axes_visible";
pub const ROTATION_CENTRE_SETTING: &str = "user.view3d.rotation_centre";
/// The same point while a 3D mouse turns the view (HLIB-047).
pub const TURN_CENTRE_SETTING: &str = "user.view3d.rotation_centre_3d_mouse";
pub const CUBE_SIZE_SETTING: &str = "user.view3d.cube_size";
/// The 3D grid (GED-018): snapping to it while picking, and its increment in mm.
pub const GRID_SNAP_SETTING: &str = "user.view3d.grid_snap";
pub const GRID_SIZE_SETTING: &str = "user.view3d.grid_size";
/// Its lines shown on the surface worked on, and the sizes offered for its increment.
pub const GRID_SHOW_SETTING: &str = "user.view3d.grid_show";
pub const GRID_SIZES_SETTING: &str = "user.view3d.grid_sizes";
/// The colours of colliding items and of the surface placed on (GED-050).
pub const COLLISION_COLOR_SETTING: &str = "user.view3d.collision_color";
pub const ACTIVE_SURFACE_COLOR_SETTING: &str = "user.view3d.active_surface_color";
/// The colour of the copper bundle a busbar joins (GED-050).
pub const ACTIVE_BUNDLE_COLOR_SETTING: &str = "user.view3d.active_bundle_color";
/// What a simplified layout space reduces (GED-050): terminal strips to a block; 3D macros,
/// rails and wire ducts to cuboids.
pub const SIMPLIFIED_STRIPS_SETTING: &str = "user.view3d.simplified_terminal_strips";
pub const SIMPLIFIED_MACROS_SETTING: &str = "user.view3d.simplified_macros";
/// What item names show (P3D-003, Configure representation): keys of
/// [`crate::devices3d::REPRESENTATION`], comma-separated.
pub const REPRESENTATION_SETTING: &str = "user.view3d.representation";
pub const HOME_VIEW_SETTING: &str = "user.view3d.home_view";
/// The home view that is no named viewpoint but [`OWN_HOME_SETTING`] (HPRJ-024).
pub const OWN_HOME: &str = "own";
pub const OWN_HOME_SETTING: &str = "user.view3d.own_home_view";
/// UI-051: available graphics performance, the multisampling samples.
pub const PERFORMANCE_SETTING: &str = "station.graphics.performance";
/// UI-051: smoother tessellation of curved surfaces, only at Very high.
pub const DETAIL_SETTING: &str = "station.graphics.increase_detail";

/// The performance levels and their samples (UI-051).
pub const PERFORMANCE: [(&str, u32); 4] =
    [("low", 1), ("medium", 2), ("high", 4), ("very_high", 8)];

/// The level whose values the user sets one by one (HDOC-064): those are locked at the
/// others.
pub const CUSTOM: &str = "custom";
pub const SAMPLES_SETTING: &str = "station.graphics.custom.samples";
pub const SHADING_SETTING: &str = "station.graphics.custom.shading";
pub const CULLING_SETTING: &str = "station.graphics.custom.culling_px";
pub const BACKFACES_SETTING: &str = "station.graphics.custom.cull_backfaces";
pub const TRANSPARENCY_SETTING: &str = "station.graphics.custom.alternate_transparency";
/// Small objects are left out while the view moves too slowly, up to the threshold.
pub const FRAME_RATE_SETTING: &str = "station.graphics.constant_frame_rate";
pub const FRAME_RATE_CULLING_SETTING: &str = "station.graphics.constant_frame_rate_px";
/// The graphics driver, read when the program starts.
pub const DRIVER_SETTING: &str = "station.graphics.driver";
/// How curved surfaces of 3D views are shaded.
pub const SHADINGS: [&str; 4] = ["flat", "gouraud", "phong", "gooch"];

/// How a 3D view is drawn (HDOC-064, HLIB-067).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quality {
    pub samples: u32,
    /// The index of [`SHADINGS`].
    pub shading: usize,
    /// Objects smaller than this many pixels are left out.
    pub culling: f32,
    pub cull_backfaces: bool,
    /// Transparent parts as a pattern of opaque dots: right whatever the order they lie in.
    pub alternate_transparency: bool,
}

impl Default for Quality {
    fn default() -> Self {
        Quality {
            samples: 4,
            shading: 1,
            culling: 0.0,
            cull_backfaces: false,
            alternate_transparency: false,
        }
    }
}

/// The quality of the workstation's performance level, or the user's own.
pub fn quality(s: &Settings) -> Quality {
    let samples = samples(s);
    if s.text(PERFORMANCE_SETTING) != CUSTOM {
        return Quality {
            samples,
            ..Quality::default()
        };
    }
    let shading = s.text(SHADING_SETTING);
    Quality {
        samples,
        shading: SHADINGS.iter().position(|k| *k == shading).unwrap_or(1),
        culling: s.int(CULLING_SETTING) as f32,
        cull_backfaces: s.bool(BACKFACES_SETTING),
        alternate_transparency: s.bool(TRANSPARENCY_SETTING),
    }
}

/// Whether setting `path` counts at the user's own level only.
pub fn custom_only(path: &str) -> bool {
    path.starts_with("station.graphics.custom.")
}

/// The pixels to leave out next while the view moves (HDOC-064): more when a frame took
/// longer than a twenty-fifth of a second, up to the threshold; none once it stands still.
pub fn frame_rate_culling(s: &Settings, now: f32, moving: bool, seconds: f32) -> f32 {
    if !moving || !s.bool(FRAME_RATE_SETTING) {
        return 0.0;
    }
    let most = s.int(FRAME_RATE_CULLING_SETTING) as f32;
    if seconds > 1.0 / 25.0 {
        (now + 2.0).min(most)
    } else {
        now.min(most)
    }
}

/// The navigation cube sizes (P3D-009) and their edge in points.
pub const CUBE_SIZES: [(&str, f32); 5] = [
    ("very_small", 48.0),
    ("small", 64.0),
    ("medium", 80.0),
    ("large", 104.0),
    ("very_large", 136.0),
];

/// The multisampling samples of the workstation's performance level (UI-051).
pub fn samples(s: &Settings) -> u32 {
    let level = s.text(PERFORMANCE_SETTING);
    if level == CUSTOM {
        return s.text(SAMPLES_SETTING).parse().unwrap_or(4);
    }
    PERFORMANCE
        .iter()
        .find(|(k, _)| *k == level)
        .map_or(4, |(_, n)| *n)
}

/// Whether increase detail is offered (UI-051: at Very high, and where the user decides).
pub fn detail_offered(s: &Settings) -> bool {
    ["very_high", CUSTOM].contains(&s.text(PERFORMANCE_SETTING).as_ref())
}

/// The navigation cube's edge in points (P3D-009).
pub fn cube_size(s: &Settings) -> f32 {
    let size = s.text(CUBE_SIZE_SETTING);
    CUBE_SIZES
        .iter()
        .find(|(k, _)| *k == size)
        .map_or(80.0, |(_, n)| *n)
}

/// Whether the middle button rotates (and Shift pans) rather than pans (GED-050).
pub fn middle_rotates(s: &Settings) -> bool {
    s.text(MIDDLE_BUTTON_SETTING) == "rotate"
}

/// A view as [`OWN_HOME_SETTING`] holds it: azimuth, elevation and roll in degrees.
pub fn view_text(v: View) -> String {
    format!("{};{};{}", v.azimuth, v.elevation, v.roll)
}

/// The user's own home view, when one is kept.
pub fn own_home_view(s: &Settings) -> Option<View> {
    let text = s.text(OWN_HOME_SETTING);
    let parts: Vec<f64> = text
        .split(';')
        .map(|t| t.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [azimuth, elevation, roll] = parts.try_into().ok()?;
    Some(View {
        azimuth,
        elevation,
        roll,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsRegistry;
    use crate::value::Value;

    #[test]
    fn increase_detail_is_offered_at_very_high_only() {
        // UI-051 AC: Very high enables the tessellation checkbox; lower disables it.
        let mut s = Settings::new(SettingsRegistry::standard());
        assert_eq!(samples(&s), 4, "High by default");
        assert_eq!(s.forced(DETAIL_SETTING), Some(Value::Bool(false)));
        s.set(PERFORMANCE_SETTING, Value::Text("very_high".into()))
            .unwrap();
        assert_eq!(samples(&s), 8);
        assert_eq!(s.forced(DETAIL_SETTING), None);
        s.set(PERFORMANCE_SETTING, Value::Text("low".into()))
            .unwrap();
        assert_eq!(samples(&s), 1);
        assert!(s.forced(DETAIL_SETTING).is_some());
        // HDOC-064 AC: the user's own level enables the settings that depend on it.
        assert!(s.forced(SHADING_SETTING).is_some());
        s.set(SHADING_SETTING, Value::Text("phong".into())).unwrap();
        assert_eq!(quality(&s).shading, 1, "not at another level");
        s.set(PERFORMANCE_SETTING, Value::Text(CUSTOM.into()))
            .unwrap();
        assert_eq!(s.forced(SHADING_SETTING), None);
        assert_eq!(quality(&s).shading, 2);
        // The culling grows while frames are slow and the view moves.
        s.set(FRAME_RATE_SETTING, Value::Bool(true)).unwrap();
        let slow = frame_rate_culling(&s, 0.0, true, 0.1);
        assert!(slow > 0.0);
        assert_eq!(frame_rate_culling(&s, slow, true, 0.01), slow);
        assert_eq!(frame_rate_culling(&s, slow, false, 0.1), 0.0);
        // P3D-009: five cube sizes, growing.
        let sizes: Vec<f32> = CUBE_SIZES.iter().map(|(_, n)| *n).collect();
        assert!(sizes.windows(2).all(|w| w[0] < w[1]));
        s.set(CUBE_SIZE_SETTING, Value::Text("very_large".into()))
            .unwrap();
        assert_eq!(cube_size(&s), 136.0);
        assert!(!middle_rotates(&s));
    }
}
