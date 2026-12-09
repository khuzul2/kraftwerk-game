//! Embedded SVG asset ingestion and cached `vello::Scene` fragment library.
//!
//! All 24 canonical SVGs in `assets/svg/` are embedded at compile time via `include_str!`
//! so binaries and tests run with zero runtime filesystem dependency.

use game_data::AoiExpression;
use kurbo::{Affine, Size};

/// Parsed and pre-encoded SVG scene fragment centered on its SVG `(0, 0)` origin.
#[derive(Clone)]
pub struct SvgAsset {
    pub name: &'static str,
    pub scene: vello::Scene,
    pub size: Size,
}

impl std::fmt::Debug for SvgAsset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SvgAsset")
            .field("name", &self.name)
            .field("size", &self.size)
            .finish()
    }
}

/// Immutable library of all 24 embedded KRAFTWERK SVG character, enemy, prop, and architecture parts.
#[derive(Clone, Debug)]
pub struct SvgLibrary {
    // Aoi Takahashi rig parts (6)
    pub torso_jacket: SvgAsset,
    pub head_focused: SvgAsset,
    pub head_ecstatic: SvgAsset,
    pub head_surprised: SvgAsset,
    pub head_exhausted: SvgAsset,
    pub head_determined: SvgAsset,

    // Enemy & Boss SVG sheets (10)
    pub ground_hum: SvgAsset,
    pub noise_gate_closed: SvgAsset,
    pub noise_gate_open: SvgAsset,
    pub sub_golem: SvgAsset,
    pub eviction_transformer: SvgAsset,
    pub hi_pass_drone: SvgAsset,
    pub feedback_swarmer: SvgAsset,
    pub phase_linker: SvgAsset,
    pub radiator_warden: SvgAsset,
    pub capacitor_tower: SvgAsset,

    // 2:1 Isometric Berlin architectural modules & props (8)
    pub wg_studio_backdrop: SvgAsset,
    pub spaeti_corner_facade: SvgAsset,
    pub altbau_wall_module: SvgAsset,
    pub hinterhof_courtyard_facade: SvgAsset,
    pub ubahn_tunnel_wall: SvgAsset,
    pub prop_voltage_pylon: SvgAsset,
    pub prop_supply_crate: SvgAsset,
    pub prop_cover_pillar: SvgAsset,
}

/// Errors encountered while parsing or encoding embedded SVG assets.
#[derive(Debug, Clone)]
pub struct SvgLoadError {
    pub asset_name: &'static str,
    pub message: String,
}

impl std::fmt::Display for SvgLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Failed to load SVG '{}': {}", self.asset_name, self.message)
    }
}

impl std::error::Error for SvgLoadError {}

impl SvgLibrary {
    /// Parses and pre-encodes all 24 embedded SVGs into reusable `vello::Scene` fragments.
    pub fn new() -> Result<Self, SvgLoadError> {
        Ok(Self {
            torso_jacket: load_embedded_svg(
                "aoi/torso_jacket",
                include_str!("../../../assets/svg/aoi/torso_jacket.svg"),
            )?,
            head_focused: load_embedded_svg(
                "aoi/head_focused",
                include_str!("../../../assets/svg/aoi/head_focused.svg"),
            )?,
            head_ecstatic: load_embedded_svg(
                "aoi/head_ecstatic",
                include_str!("../../../assets/svg/aoi/head_ecstatic.svg"),
            )?,
            head_surprised: load_embedded_svg(
                "aoi/head_surprised",
                include_str!("../../../assets/svg/aoi/head_surprised.svg"),
            )?,
            head_exhausted: load_embedded_svg(
                "aoi/head_exhausted",
                include_str!("../../../assets/svg/aoi/head_exhausted.svg"),
            )?,
            head_determined: load_embedded_svg(
                "aoi/head_determined",
                include_str!("../../../assets/svg/aoi/head_determined.svg"),
            )?,
            ground_hum: load_embedded_svg(
                "enemies/ground_hum",
                include_str!("../../../assets/svg/enemies/ground_hum.svg"),
            )?,
            noise_gate_closed: load_embedded_svg(
                "enemies/noise_gate_closed",
                include_str!("../../../assets/svg/enemies/noise_gate_closed.svg"),
            )?,
            noise_gate_open: load_embedded_svg(
                "enemies/noise_gate_open",
                include_str!("../../../assets/svg/enemies/noise_gate_open.svg"),
            )?,
            sub_golem: load_embedded_svg(
                "enemies/sub_golem",
                include_str!("../../../assets/svg/enemies/sub_golem.svg"),
            )?,
            eviction_transformer: load_embedded_svg(
                "enemies/eviction_transformer",
                include_str!("../../../assets/svg/enemies/eviction_transformer.svg"),
            )?,
            hi_pass_drone: load_embedded_svg(
                "enemies/hi_pass_drone",
                include_str!("../../../assets/svg/enemies/hi_pass_drone.svg"),
            )?,
            feedback_swarmer: load_embedded_svg(
                "enemies/feedback_swarmer",
                include_str!("../../../assets/svg/enemies/feedback_swarmer.svg"),
            )?,
            phase_linker: load_embedded_svg(
                "enemies/phase_linker",
                include_str!("../../../assets/svg/enemies/phase_linker.svg"),
            )?,
            radiator_warden: load_embedded_svg(
                "enemies/radiator_warden",
                include_str!("../../../assets/svg/enemies/radiator_warden.svg"),
            )?,
            capacitor_tower: load_embedded_svg(
                "enemies/capacitor_tower",
                include_str!("../../../assets/svg/enemies/capacitor_tower.svg"),
            )?,
            wg_studio_backdrop: load_embedded_svg(
                "env/wg_studio_backdrop",
                include_str!("../../../assets/svg/env/wg_studio_backdrop.svg"),
            )?,
            spaeti_corner_facade: load_embedded_svg(
                "env/spaeti_corner_facade",
                include_str!("../../../assets/svg/env/spaeti_corner_facade.svg"),
            )?,
            altbau_wall_module: load_embedded_svg(
                "env/altbau_wall_module",
                include_str!("../../../assets/svg/env/altbau_wall_module.svg"),
            )?,
            hinterhof_courtyard_facade: load_embedded_svg(
                "env/hinterhof_courtyard_facade",
                include_str!("../../../assets/svg/env/hinterhof_courtyard_facade.svg"),
            )?,
            ubahn_tunnel_wall: load_embedded_svg(
                "env/ubahn_tunnel_wall",
                include_str!("../../../assets/svg/env/ubahn_tunnel_wall.svg"),
            )?,
            prop_voltage_pylon: load_embedded_svg(
                "env/prop_voltage_pylon",
                include_str!("../../../assets/svg/env/prop_voltage_pylon.svg"),
            )?,
            prop_supply_crate: load_embedded_svg(
                "env/prop_supply_crate",
                include_str!("../../../assets/svg/env/prop_supply_crate.svg"),
            )?,
            prop_cover_pillar: load_embedded_svg(
                "env/prop_cover_pillar",
                include_str!("../../../assets/svg/env/prop_cover_pillar.svg"),
            )?,
        })
    }

    /// Returns the head SVG asset corresponding to Aoi's current [`AoiExpression`].
    #[inline]
    pub fn head_for_expression(&self, expr: AoiExpression) -> &SvgAsset {
        match expr {
            AoiExpression::Focused => &self.head_focused,
            AoiExpression::Ecstatic => &self.head_ecstatic,
            AoiExpression::Surprised => &self.head_surprised,
            AoiExpression::Exhausted => &self.head_exhausted,
            AoiExpression::Determined => &self.head_determined,
        }
    }

    /// Iterates over all 24 loaded SVG assets for validation/introspection.
    pub fn all_assets(&self) -> [&SvgAsset; 24] {
        [
            &self.torso_jacket,
            &self.head_focused,
            &self.head_ecstatic,
            &self.head_surprised,
            &self.head_exhausted,
            &self.head_determined,
            &self.ground_hum,
            &self.noise_gate_closed,
            &self.noise_gate_open,
            &self.sub_golem,
            &self.eviction_transformer,
            &self.hi_pass_drone,
            &self.feedback_swarmer,
            &self.phase_linker,
            &self.radiator_warden,
            &self.capacitor_tower,
            &self.wg_studio_backdrop,
            &self.spaeti_corner_facade,
            &self.altbau_wall_module,
            &self.hinterhof_courtyard_facade,
            &self.ubahn_tunnel_wall,
            &self.prop_voltage_pylon,
            &self.prop_supply_crate,
            &self.prop_cover_pillar,
        ]
    }
}

fn load_embedded_svg(name: &'static str, svg_xml: &str) -> Result<SvgAsset, SvgLoadError> {
    let opts = usvg::Options::default();
    let tree = usvg::Tree::from_str(svg_xml, &opts).map_err(|err| SvgLoadError {
        asset_name: name,
        message: err.to_string(),
    })?;

    // Re-center the usvg tree back onto the SVG's own `(0, 0)` origin so local transforms
    // rotate and scale naturally around the character/prop anchor.
    let (vb_min_x, vb_min_y) = parse_viewbox_origin(svg_xml).unwrap_or((0.0, 0.0));
    let mut scene = vello::Scene::new();
    vello_svg::append_tree_with_transform(
        &mut scene,
        &tree,
        Affine::translate((vb_min_x, vb_min_y)),
    );

    let sz = tree.size();
    Ok(SvgAsset {
        name,
        scene,
        size: Size::new(sz.width() as f64, sz.height() as f64),
    })
}

fn parse_viewbox_origin(svg_xml: &str) -> Option<(f64, f64)> {
    let idx = svg_xml.find("viewBox=")?;
    let rest = &svg_xml[idx + "viewBox=".len()..];
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let inner = &rest[1..];
    let end = inner.find(quote)?;
    let vb = &inner[..end];
    let mut parts = vb
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let min_x: f64 = parts.next()?.parse().ok()?;
    let min_y: f64 = parts.next()?.parse().ok()?;
    Some((min_x, min_y))
}
