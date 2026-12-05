pub struct DebugInspectorPlugin;

#[cfg(feature = "debug-inspector")]
mod debug_inspector_impl;

#[cfg(not(feature = "debug-inspector"))]
mod debug_inspector_impl {
    /// The default width of each panel of the debug inspector. Zero, because the debug inspector
    /// has no panels without the `debug-inspector` feature.
    pub const DEFAULT_PANEL_WIDTH: f32 = 0.0;

    impl bevy::app::Plugin for super::DebugInspectorPlugin {
        #[inline(always)]
        fn build(&self, _app: &mut bevy::app::App) {}
    }
}

pub use debug_inspector_impl::*;
