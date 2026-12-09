//! KRAFTWERK game data schemas: Dark Scales, `.patch.ron` cartridges, zone profiles, and Macro controls.

pub mod patch;
pub mod scale;
pub mod zone;

pub use patch::{
    ArpMode, EnvelopeConfig, EuclideanConfig, FilterConfig, FxNode, GroovePreset, LfoConfig,
    LfoTarget, MacroControls, OscConfig, PatchCartridge, SequencerConfig, SlotType, SynthEngine,
    VisualPalette, Waveform,
};
pub use scale::{midi_to_hz, DarkScale, DistrictAudioProfile};
pub use zone::{Act1ZoneId, AoiAnimState, AoiExpression, DialogueBeat, EnemyKind};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn starter_cartridges_all_parse_and_roundtrip_base64() {
        let cartridges = PatchCartridge::starter_cartridges();
        assert_eq!(cartridges.len(), 8, "Expected all 8 starter/collectible patches");

        let expected_names = [
            "Neukoelln_Sub_Pulse",
            "Hirajoshi_Acid_Slicer",
            "Rain_Pad_Shimmer",
            "Transient_Rim_Parry",
            "Spaeti_Overdrive_Breaker",
            "Phrygian_303_Venom",
            "Gate_Crusher_Cannon",
            "Berlin_Tape_Echo_Swarm",
        ];

        for (patch, expected_name) in cartridges.iter().zip(expected_names.iter()) {
            assert_eq!(patch.patch_name, *expected_name);

            let encoded = patch
                .to_base64_string()
                .expect("base64 encode should succeed");
            let decoded = PatchCartridge::from_base64_string(&encoded)
                .expect("base64 decode should succeed");
            assert_eq!(patch, &decoded, "Round-trip mismatch for {expected_name}");
        }
    }

    #[test]
    fn load_directory_reads_all_eight_patch_files() {
        let patches_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("assets")
            .join("patches");
        let loaded = PatchCartridge::load_directory(&patches_dir);
        assert_eq!(loaded.len(), 8);
        assert_eq!(loaded[0].patch_name, "Neukoelln_Sub_Pulse");
        assert_eq!(loaded[7].patch_name, "Berlin_Tape_Echo_Swarm");
    }

    #[test]
    fn dark_scale_intervals_and_quantization() {
        assert_eq!(DarkScale::Hirajoshi.intervals(), &[0, 2, 3, 7, 8]);
        assert_eq!(DarkScale::Phrygian.intervals(), &[0, 1, 3, 5, 7, 8, 10]);
        assert_eq!(DarkScale::Locrian.intervals(), &[0, 1, 3, 5, 6, 8, 10]);
        assert_eq!(DarkScale::InSen.intervals(), &[0, 1, 5, 7, 10]);

        // Hirajoshi from C4 (60)
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 0, 0), 60);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 1, 0), 62);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 2, 0), 63);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 3, 0), 67);
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 4, 0), 68);
        // Wraps cleanly to next octave
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, 5, 0), 72);
        // Negative degree wraps downward accurately
        assert_eq!(DarkScale::Hirajoshi.quantize_degree(60, -1, 0), 56);
        // Clamped to MIDI 24..=108
        assert_eq!(DarkScale::Phrygian.quantize_degree(36, 0, -5), 24);
        assert_eq!(DarkScale::InSen.quantize_degree(84, 25, 4), 108);

        assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-4);
        assert!((midi_to_hz(57.0) - 220.0).abs() < 1e-4);
    }

    #[test]
    fn hex_rgba_and_macro_controls_work() {
        assert_eq!(VisualPalette::parse_hex_rgba("#00F5D4"), [0, 245, 212, 255]);
        assert_eq!(VisualPalette::parse_hex_rgba("#FF2A8580"), [255, 42, 133, 128]);

        let mut patch = PatchCartridge::starter_cartridges().remove(1);
        let macros = MacroControls {
            edge: 0.9,
            reach: 0.85,
            tail: 0.7,
            groove: GroovePreset::EuclideanSwarm,
        };
        macros.apply_to_patch(&mut patch);
        let extracted = MacroControls::from_patch(&patch);
        assert_eq!(extracted.groove, GroovePreset::EuclideanSwarm);
        assert!((extracted.edge - 0.9).abs() < 0.05);
        assert!((extracted.reach - 0.85).abs() < 0.05);
    }
}
