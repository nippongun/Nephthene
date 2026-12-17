//! Nephthene: a weather system for Bevy. One plugin, one config.
//!
//! ```ignore
//! app.add_plugins(NephthenePlugin::default());                      // all defaults
//! app.add_plugins(NephthenePlugin::new(Config::load(path)?));       // from a JSON file
//! ```
//! The scene supplies a camera with [`bevy::pbr::AtmosphereSettings`] (plus `Exposure` / `DistanceFog` if it wants them driven) and one
//! `DirectionalLight` marked [`NephtheneSun`]. The plugin spawns the Atmosphere, the moon and the stars, moves the sun along the clock,
//! draws volumetric clouds with cloud shadows, rain, optional storms, optional terrain-following ground fog, and (feature `panel`) a mouse-driven weather panel.
//! A host takes a piece at a time: `NephthenePlugin::default().without(Module::Rays)` or `.only(&[Module::Clouds])` (the sky is always on).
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
pub use rain::{Ground, RainCapture, RainObserver, RainState, Shelter, Surfaces};
pub use sky::{Moon, NephtheneSun, Weather};
pub use storms::Storms;

/// Ordering handles for host systems: `Tick` is the clock / wind / sun update, `Drive` the cloud uniforms (after the panel's overrides). The two sets run in that order: Tick, then Drive.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum NephtheneSet { Tick, Drive }

/// The cloud march in the render world's `Core3d` schedule. It also redraws the sun's shadow cookie, so a host pass that samples the cookie orders itself `.after(CloudMarch)`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CloudMarch;

/// The pieces of the weather a host can leave out. The sky (clock, sun, moon, atmosphere, [`Weather`], frame timing) is always on; a module
/// that is off is never added: no plugin, systems, render passes, textures or resources, and the state it publishes is absent
/// (a host reads it as an `Option<Res<..>>`: [`CloudParams`], [`RainState`], [`Storms`], [`Flashes`], [`FogState`], [`Orographic`]).
/// - `Clouds`: the volumetric clouds, their shadow cookies and the rain shafts under raining cloud (`clouds.shaft_scale`; they follow the weather
///   map's precipitation, not the `Rain` module). Also off when `config.clouds.enabled` is false.
/// - `Rain`: rain, snow and splashes, [`RainState`], [`Surfaces`], the depth capture.
/// - `Storms`: the storm fronts ([`Storms`]) and the weather they make at the camera. Lightning needs it: `without(Storms)` drops `Lightning` too.
/// - `Lightning`: flashes, bolts, [`LightningStrike`], [`Thunder`]. Needs `Storms`: `only(&[Lightning])` keeps `Storms` on as well. With it off the
///   two message types are not registered: a host reads them only when it builds `Lightning` (a `MessageReader` of an unregistered message fails).
/// - `GroundFog`: the terrain-following fog pass and [`FogState`].
/// - `Rays`: screen-space god rays.
/// - `Orographic`: terrain uplift of precipitation ([`Orographic`]).
/// - `Panel`: the weather panel (only with the `panel` feature). It hides the Fog and Storms sections when those modules are off; its other
///   sections and toggles stay and do nothing for a module that is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Module { Clouds, Rain, Storms, Lightning, GroundFog, Rays, Orographic, Panel }
impl Module {
    pub const ALL: [Module; 8] = [Module::Clouds, Module::Rain, Module::Storms, Module::Lightning, Module::GroundFog, Module::Rays, Module::Orographic, Module::Panel];
    /// The snake_case name (`ground_fog`), as the example's `--without` takes it.
    pub fn name(self) -> &'static str {
        match self {
            Module::Clouds => "clouds", Module::Rain => "rain", Module::Storms => "storms", Module::Lightning => "lightning",
            Module::GroundFog => "ground_fog", Module::Rays => "rays", Module::Orographic => "orographic", Module::Panel => "panel",
        }
    }
    /// The module called `name` (see [`Module::name`]).
    pub fn from_name(name: &str) -> Option<Module> { Module::ALL.into_iter().find(|m| m.name() == name) }
}

/// Which [`Module`]s a [`NephthenePlugin`] builds: one bool each, all on by default.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modules { pub clouds: bool, pub rain: bool, pub storms: bool, pub lightning: bool, pub ground_fog: bool, pub rays: bool, pub orographic: bool, pub panel: bool }
impl Default for Modules {
    fn default() -> Self { Self { clouds: true, rain: true, storms: true, lightning: true, ground_fog: true, rays: true, orographic: true, panel: true } }
}
impl Modules {
    fn none() -> Self { Self { clouds: false, rain: false, storms: false, lightning: false, ground_fog: false, rays: false, orographic: false, panel: false } }
    fn set(&mut self, m: Module, on: bool) {
        match m {
            Module::Clouds => self.clouds = on, Module::Rain => self.rain = on, Module::Storms => self.storms = on, Module::Lightning => self.lightning = on,
            Module::GroundFog => self.ground_fog = on, Module::Rays => self.rays = on, Module::Orographic => self.orographic = on, Module::Panel => self.panel = on,
        }
    }
    /// These modules with `m` off (`Storms` off takes `Lightning` with it).
    pub fn without(mut self, m: Module) -> Self {
        self.set(m, false);
        if m == Module::Storms { self.lightning = false; }
        self
    }
    /// Only `ms` on (`Lightning` keeps `Storms` on with it).
    pub fn only(ms: &[Module]) -> Self {
        let mut s = Self::none();
        for &m in ms { s.set(m, true); }
        if s.lightning { s.storms = true; }
        s
    }
}

pub struct NephthenePlugin {
    pub config: Config,
    /// The weather map; None = the built-in procedural one from `config.map`.
    pub map: Option<WeatherMap>,
    /// The climate map (`WeatherMap::load_named(dir, "climate_map")`, fixed to the world); None = `config.climate.uniform` everywhere.
    pub climate: Option<WeatherMap>,
    /// The modules to build (all by default); see [`Module`].
    pub modules: Modules,
}
impl Default for NephthenePlugin {
    fn default() -> Self { Self::new(Config::default()) }
}
impl NephthenePlugin {
    pub fn new(config: Config) -> Self { Self { config, map: None, climate: None, modules: Modules::default() } }
    /// Leave `m` out.
    pub fn without(mut self, m: Module) -> Self { self.modules = self.modules.without(m); self }
    /// Build only these modules (and the sky).
    pub fn only(mut self, ms: &[Module]) -> Self { self.modules = Modules::only(ms); self }
}

impl Plugin for NephthenePlugin {
    fn build(&self, app: &mut App) {
        // Drive reads what Tick and the overrides wrote this frame; a host system in Drive is ordered too, not only the plugin's own (which also say .after(Tick)).
        app.configure_sets(Update, (NephtheneSet::Tick, NephtheneSet::Drive).chain());
        let map = self.map.clone().unwrap_or_else(|| WeatherMap::procedural(&self.config.map));
        sky::build(app, &self.config, map, self.climate.clone());
        let m = self.modules;
        if m.clouds && self.config.clouds.enabled { app.add_plugins(clouds::CloudPlugin); }
        if m.rain { app.add_plugins(rain::RainPlugin); }
        if m.storms { app.add_plugins(storms::StormPlugin); }
        // The lightning systems read `Storms`.
        if m.lightning && m.storms { app.add_plugins(lightning::LightningPlugin); }
        if m.ground_fog { app.add_plugins(fog::FogPlugin); }
        if m.rays { app.add_plugins(rays::RaysPlugin); }
        if m.orographic { app.add_plugins(orographic::OroPlugin); }
        timing::plugin(app, self.config.clouds.frame_timing);
        // Last: the panel reads which of the other modules exist.
        #[cfg(feature = "panel")]
        if m.panel { app.add_plugins(panel::PanelPlugin); }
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
