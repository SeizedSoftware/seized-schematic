//! The settings of the 3D viewport (T8.1, ADR-0118; spec GED-050, P3D-008, P3D-009, UI-051).

use crate::settings::Settings;

pub const BACKGROUND_1_SETTING: &str = "user.view3d.background_1";
pub const BACKGROUND_2_SETTING: &str = "user.view3d.background_2";
/// "pan" (pan, Shift rotates) or "rotate" (rotate, Shift pans) (GED-050).
pub const MIDDLE_BUTTON_SETTING: &str = "user.view3d.middle_button";
pub const ANIMATE_SETTING: &str = "user.view3d.animate_viewpoints";
pub const CUBE_VISIBLE_SETTING: &str = "user.view3d.cube_visible";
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
/// What item names show (P3D-003, Configure representation): keys of
/// [`crate::devices3d::REPRESENTATION`], comma-separated.
pub const REPRESENTATION_SETTING: &str = "user.view3d.representation";
pub const HOME_VIEW_SETTING: &str = "user.view3d.home_view";
/// UI-051: available graphics performance, the multisampling samples.
pub const PERFORMANCE_SETTING: &str = "station.graphics.performance";
/// UI-051: smoother tessellation of curved surfaces, only at Very high.
pub const DETAIL_SETTING: &str = "station.graphics.increase_detail";

/// The performance levels and their samples (UI-051).
pub const PERFORMANCE: [(&str, u32); 4] =
    [("low", 1), ("medium", 2), ("high", 4), ("very_high", 8)];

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
    PERFORMANCE
        .iter()
        .find(|(k, _)| *k == level)
        .map_or(4, |(_, n)| *n)
}

/// Whether increase detail is offered (UI-051: at Very high only).
pub fn detail_offered(s: &Settings) -> bool {
    s.text(PERFORMANCE_SETTING) == "very_high"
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
        // P3D-009: five cube sizes, growing.
        let sizes: Vec<f32> = CUBE_SIZES.iter().map(|(_, n)| *n).collect();
        assert!(sizes.windows(2).all(|w| w[0] < w[1]));
        s.set(CUBE_SIZE_SETTING, Value::Text("very_large".into()))
            .unwrap();
        assert_eq!(cube_size(&s), 136.0);
        assert!(!middle_rotates(&s));
    }
}
