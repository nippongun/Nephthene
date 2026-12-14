//! Nephthene: a weather system for Bevy. One plugin, one config.
//!
//! ```ignore
//! app.add_plugins(NephthenePlugin::default());                      // all defaults
//! app.add_plugins(NephthenePlugin::new(Config::load(path)?));       // from a JSON file
//! ```
//! The scene supplies a camera with [`bevy::pbr::AtmosphereSettings`] (plus `Exposure` / `DistanceFog` if it wants them driven) and one
//! `DirectionalLight` marked [`NephtheneSun`]. The plugin spawns the Atmosphere, the moon and the stars, moves the sun along the clock,
//! draws volumetric clouds with cloud shadows, rain, optional storms, optional terrain-following ground fog, and (feature `panel`) a mouse-driven weather panel.
//! Runtime state: [`Weather`], [`RainState`], [`Storms`], [`Flashes`], [`Orographic`]; messages [`LightningStrike`] and [`Thunder`];
//! [`Surfaces`] reads the wetness and snow on the ground at any (x, z). Mark a mesh [`Shelter`] to keep precipitation out from under it.
//! Nephthene publishes state and draws only the weather itself: it writes to none of the host's materials and ships none, so surface
//! looks stay the host's choice (`examples/sky.rs` has a worked ground material built from [`Surfaces`]).
//! Every tunable is in [`Config`] (re-exported from `nephthene_core`).
use bevy::prelude::*;
pub use nephthene_core::{self as core, Config, WeatherMap};

mod clouds;
mod fog;
mod lightning;
mod orographic;
#[cfg(feature = "panel")]
mod panel;
mod rain;
mod rays;
mod sky;
mod storms;
mod timing;

pub use clouds::CloudParams;
pub use fog::FogState;
pub use lightning::{Flashes, LightningStrike, Thunder};
pub use orographic::Orographic;
#[cfg(feature = "panel")]
pub use panel::{Panel, Wid};
pub use rain::{Ground, RainCapture, RainState, Shelter, Surfaces};
pub use sky::{Moon, NephtheneSun, Weather};
pub use storms::Storms;

/// Ordering handles for host systems: `Tick` is the clock / wind / sun update, `Drive` the cloud uniforms (after the panel's overrides). The two sets run in that order: Tick, then Drive.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum NephtheneSet { Tick, Drive }

/// The cloud march in the render world's `Core3d` schedule. It also redraws the sun's shadow cookie, so a host pass that samples the cookie orders itself `.after(CloudMarch)`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CloudMarch;

pub struct NephthenePlugin {
    pub config: Config,
    /// The weather map; None = the built-in procedural one from `config.map`.
    pub map: Option<WeatherMap>,
    /// The climate map (`WeatherMap::load_named(dir, "climate_map")`, fixed to the world); None = `config.climate.uniform` everywhere.
    pub climate: Option<WeatherMap>,
}
impl Default for NephthenePlugin {
    fn default() -> Self { Self { config: Config::default(), map: None, climate: None } }
}
impl NephthenePlugin {
    pub fn new(config: Config) -> Self { Self { config, map: None, climate: None } }
}

impl Plugin for NephthenePlugin {
    fn build(&self, app: &mut App) {
        // Drive reads what Tick and the overrides wrote this frame; a host system in Drive is ordered too, not only the plugin's own (which also say .after(Tick)).
        app.configure_sets(Update, (NephtheneSet::Tick, NephtheneSet::Drive).chain());
        let map = self.map.clone().unwrap_or_else(|| WeatherMap::procedural(&self.config.map));
        sky::build(app, &self.config, map, self.climate.clone());
        if self.config.clouds.enabled { app.add_plugins(clouds::CloudPlugin); }
        app.add_plugins((rain::RainPlugin, storms::StormPlugin, lightning::LightningPlugin));
        app.add_plugins(fog::FogPlugin);
        app.add_plugins(rays::RaysPlugin);
        app.add_plugins(orographic::OroPlugin);
        timing::plugin(app, self.config.clouds.frame_timing);
        #[cfg(feature = "panel")]
        app.add_plugins(panel::PanelPlugin);
    }
}

/// The pipeline a pass draws with while a knob may swap its shader variant in: the variant once `ready` says it has compiled, else the plain one
/// (`plain` runs only then, so a variant that is not wanted costs nothing). A pass that returns until its variant is ready skips frames.
pub(crate) fn variant_or_plain<T: Copy>(variant: Option<T>, ready: impl Fn(T) -> bool, plain: impl FnOnce() -> T) -> T {
    match variant { Some(v) if ready(v) => v, _ => plain() }
}

#[cfg(test)]
mod variant_tests {
    use super::variant_or_plain;

    #[test]
    fn a_variant_that_is_still_compiling_falls_back_to_the_plain_one() {
        assert_eq!(variant_or_plain(Some(2), |_| false, || 1), 1, "variant not ready: the plain pipeline draws, the pass does not return");
        assert_eq!(variant_or_plain(Some(2), |v| v == 2, || 1), 2, "variant ready: it draws");
    }

    #[test]
    fn no_variant_asked_for_draws_the_plain_one_and_queues_nothing() {
        assert_eq!(variant_or_plain(None, |_| true, || 1), 1);
        // The ready test is never consulted without a variant: nothing to compile.
        assert_eq!(variant_or_plain(None::<u32>, |_| panic!("asked about a variant nobody wanted"), || 1), 1);
    }
}
