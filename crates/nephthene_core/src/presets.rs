//! Named looks: partial configs merged over the defaults. Embedded in the binary, so a host needs no files at runtime.
use crate::Config;
use serde_json::Value;

/// (name, one-line description) of every preset `Config::preset` knows.
pub const PRESETS: &[(&str, &str)] = &[
    ("fair_cumulus", "separate fair-weather cumulus, warm light, deep blue sky (afternoon; try hour 17)"),
    ("fair_cumulus_dusk", "the same field at sunset: orange clouds, horizon glow (try hour 18.85)"),
];

const SOURCES: &[(&str, &str)] = &[
    ("fair_cumulus", include_str!("../presets/fair_cumulus.json")),
    ("fair_cumulus_dusk", include_str!("../presets/fair_cumulus_dusk.json")),
];

/// Merge `patch` over `base` recursively by object key; any other value (number, string, array) in `patch` replaces the one in `base`.
/// This is the rule of the example's `--config`: a partial file leaves every key it does not name at the base's value.
pub fn merge_json(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(x), Value::Object(y)) => for (k, v) in y { match x.get_mut(&k) { Some(e) => merge_json(e, v), None => { x.insert(k, v); } } },
        (a, b) => *a = b,
    }
}

impl Config {
    /// The default config with the named preset's partial JSON merged over it; None for a name not in [`PRESETS`].
    pub fn preset(name: &str) -> Option<Config> {
        let src = SOURCES.iter().find(|(n, _)| *n == name)?.1;
        let mut v = serde_json::to_value(Config::default()).expect("config serialises");
        merge_json(&mut v, serde_json::from_str(src).unwrap_or_else(|e| panic!("preset {name}: {e}")));
        Some(serde_json::from_value(v).unwrap_or_else(|e| panic!("preset {name}: {e}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_listed_preset_has_a_source_and_every_source_is_listed() {
        let listed: Vec<_> = PRESETS.iter().map(|p| p.0).collect();
        let sources: Vec<_> = SOURCES.iter().map(|p| p.0).collect();
        assert_eq!(listed, sources);
    }

    #[test]
    fn every_preset_loads_round_trips_and_differs_from_the_default() {
        for (name, desc) in PRESETS {
            assert!(!desc.is_empty(), "{name}: no description");
            let c = Config::preset(name).unwrap_or_else(|| panic!("{name}: not found"));
            assert_eq!(Config::from_json(&c.to_json()).expect("round trip"), c, "{name}: JSON round trip");
            assert_ne!(c, Config::default(), "{name}: identical to the default");
        }
    }

    #[test]
    fn an_unknown_name_is_none() {
        assert!(Config::preset("no_such_look").is_none());
        assert!(Config::preset("").is_none());
    }

    #[test]
    fn the_merge_leaves_unspecified_fields_at_their_defaults() {
        let mut v = serde_json::to_value(Config::default()).unwrap();
        merge_json(&mut v, json!({ "clouds": { "light_gain": 7.5 } }));
        let c: Config = serde_json::from_value(v).unwrap();
        let d = Config::default();
        assert_eq!(c.clouds.light_gain, 7.5);
        let mut back = c.clone();
        back.clouds.light_gain = d.clouds.light_gain;
        assert_eq!(back, d, "only the named leaf moved");
        // A preset leaves what it does not name alone too: the clock is in neither file.
        assert_eq!(Config::preset("fair_cumulus").unwrap().clock, d.clock);
    }
}
