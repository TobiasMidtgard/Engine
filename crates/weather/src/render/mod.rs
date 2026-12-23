//! What the weather looks like: volumetric clouds and rain curtains, the sun, moon and stars,
//! falling rain and snow with splashes, lightning bolts, and puddles that reflect the world.
//! All of it plugs into the renderer as [`RenderFeature`](engine_render::RenderFeature)s.

mod clouds;
mod ground;
mod precipitation;

use engine_core::prelude::*;
use engine_render::{RenderAppExt, wgpu};
use serde::{Deserialize, Serialize};

pub use clouds::CloudFeature;
pub use ground::GroundFeature;
pub use precipitation::PrecipitationFeature;

/// Volumetric cloud quality and look.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSettings {
    pub enabled: bool,
    /// Cloud image resolution relative to the screen (0.25–1).
    pub resolution_scale: f32,
    /// March a quarter of the cloud image each frame and reproject the rest from the last
    /// frames (about 4× cheaper; off marches every pixel every frame).
    pub temporal: bool,
    /// Pixels along the side of the block one pixel of which is marched a frame, with
    /// `temporal`: 2 marches a quarter of the image a frame, 3 a ninth, 4 a sixteenth (as
    /// Horizon Zero Dawn does). 0 follows the frame rate (`engine_render::FramePacing`): 2 up
    /// to about 55 frames a second, 3 from there and 4 from about 100, so the whole image is
    /// marched again every 130 to 160 ms at any rate; with the renderer's pacing off that is 2.
    pub temporal_side: u32,
    /// Samples along each view ray through the cloud layer.
    pub steps: u32,
    /// Samples toward the sun or moon from each cloud sample (self-shadowing).
    pub light_steps: u32,
    /// Samples per ray in the environment map (ambient light and reflections).
    pub environment_steps: u32,
    /// Extinction at full density, 1/m (higher = darker, more solid clouds).
    pub extinction: f32,
    /// Clouds fade out by this distance, m.
    pub max_distance_m: f32,
    /// Size of the billowy shape noise tile, m.
    pub shape_scale_m: f32,
    /// Size of the wispy detail noise tile, m.
    pub detail_scale_m: f32,
    /// Draw the clear sky behind the clouds too, covering the sky's own flat cloud layer.
    pub replace_sky: bool,
    /// Grey curtains of rain under distant rain clouds.
    pub rain_shafts: bool,
    /// Star and Milky Way brightness relative to the real sky (the eye sees more stars at
    /// night than a linear exposure shows).
    pub star_brightness: f32,
    /// Moon disc size relative to the real one (the moon looks bigger to the eye than in a
    /// photo of the same view).
    pub moon_scale: f32,
    /// Clouds cast shadows on the ground and into the fog (the renderer's cloud shadow map).
    pub cloud_shadows: bool,
    /// Texels per side of the cloud shadow map.
    pub cloud_shadow_size: u32,
    /// Side of the square the cloud shadow map covers around the camera, m.
    pub cloud_shadow_extent_m: f32,
    /// Samples toward the sun through the cloud layer per shadow texel.
    pub cloud_shadow_steps: u32,
    /// The damp air under the clouds is drawn, lit where the sun gets through them and dark in
    /// their shadows: shafts of light under a breaking sky, a grey veil under a closed one.
    /// Follows the weather (damp air, wet ground after rain, fog); dry air has next to none
    /// and the pass is skipped.
    pub sun_shafts: bool,
    /// Samples along each view ray through the haze.
    pub shaft_steps: u32,
    /// Extinction of the haze at the ground in the dampest air, 1/m (0.00028: hills 4 km off
    /// half hidden; under 0.00015 the shafts are hard to see).
    pub haze_damp: f32,
    /// Its scale height, m: how high the damp air reaches.
    pub haze_height_m: f32,
    /// The haze is drawn out to this distance, m.
    pub haze_distance_m: f32,
    /// A storm front leads with a shelf cloud: a smooth roll lying along the gust front at
    /// the foot of its wall of towers.
    pub shelf_cloud: bool,
}

impl Default for CloudSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            resolution_scale: 0.5,
            temporal: true,
            temporal_side: 0,
            steps: 72,
            light_steps: 5,
            environment_steps: 24,
            extinction: 0.08,
            max_distance_m: 120_000.0,
            shape_scale_m: 4_000.0,
            detail_scale_m: 700.0,
            replace_sky: true,
            rain_shafts: true,
            star_brightness: 4.0,
            moon_scale: 2.0,
            cloud_shadows: true,
            cloud_shadow_size: 512,
            cloud_shadow_extent_m: 48_000.0,
            cloud_shadow_steps: 16,
            sun_shafts: true,
            shaft_steps: 14,
            haze_damp: 0.00028,
            haze_height_m: 450.0,
            haze_distance_m: 24_000.0,
            shelf_cloud: true,
        }
    }
}

/// Falling rain and snow, splashes and lightning bolts.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrecipitationSettings {
    pub enabled: bool,
    /// Rain streaks in the heaviest rain.
    pub max_drops: u32,
    /// Snowflakes in the heaviest snow.
    pub max_flakes: u32,
    /// Splash rings on the ground in the heaviest rain.
    pub max_splashes: u32,
    /// Width and depth of the box of falling drops around the camera, m.
    pub area_m: f32,
    /// Raindrop diameter, m.
    pub drop_width_m: f32,
    /// Streak length as camera shutter time, s.
    pub shutter_s: f32,
    /// Draw lightning bolts.
    pub bolts: bool,
    /// Splashes land within this distance of the camera, m.
    pub splash_radius_m: f32,
    /// Rain past the box of drops, as sheets of streaks and spray in rings around the camera.
    pub sheets: bool,
    /// Rings of sheets: the first at 13 m, each 1.8 times further than the last (6 reach 250 m,
    /// where the clouds' veil of far rain takes over).
    pub sheet_rings: u32,
    /// How much the spray of a downpour greys the distance (1 = a street's far end fades in a
    /// cloudburst, 0 = streaks only).
    pub spray: f32,
    /// Water runs off roof edges in strings of drops while it rains and for a while after.
    pub run_off: bool,
    /// The water of high tops (a quarry's ledges, a cliff, a wall walk) gathers at spots of
    /// the lip and falls from them in streams while it rains hard enough.
    pub falls: bool,
}

impl Default for PrecipitationSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            max_drops: 100_000,
            max_flakes: 120_000,
            max_splashes: 9_000,
            area_m: 30.0,
            drop_width_m: 0.0025,
            shutter_s: 1.0 / 30.0,
            bolts: true,
            splash_radius_m: 14.0,
            sheets: true,
            sheet_rings: 6,
            spray: 1.0,
            run_off: true,
            falls: true,
        }
    }
}

/// Puddles, wet and snowy ground drawn from the simulated ground cover.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroundEffectSettings {
    pub enabled: bool,
    /// Screen-space reflection steps in puddles (0 = reflect only the sky).
    pub reflection_steps: u32,
    /// Raindrop rings on puddles.
    pub ripples: bool,
    /// Water runs down rock faces and walls in rain: wet bands under the lips, a sheen,
    /// threads that catch the sky.
    pub faces: bool,
    /// How far from the camera faces run, m (the weather's map of the wet reaches 256 m).
    pub face_reach_m: f32,
}

impl Default for GroundEffectSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            reflection_steps: 32,
            ripples: true,
            faces: true,
            face_reach_m: 236.0,
        }
    }
}

pub(crate) fn register(app: &mut App) {
    app.init_resource::<CloudSettings>()
        .init_resource::<PrecipitationSettings>()
        .init_resource::<GroundEffectSettings>()
        .register_resource::<CloudSettings>(
            "Volumetric clouds: enabled, resolution_scale, temporal, steps, light_steps, \
             environment_steps, extinction (1/m), max_distance_m, shape_scale_m, \
             detail_scale_m, replace_sky, rain_shafts, sun_shafts (damp air lit through cloud \
             gaps), shaft_steps, haze_damp (1/m), haze_height_m, haze_distance_m, shelf_cloud \
             (the roll under a storm front's leading edge).",
        )
        .register_resource::<PrecipitationSettings>(
            "Falling rain and snow: enabled, max_drops, max_flakes, max_splashes, area_m, \
             drop_width_m, shutter_s (streak length), bolts (draw lightning), splash_radius_m, \
             sheets (rain past the drops, in sheet_rings rings), spray (how much a downpour \
             greys the distance), run_off (roof edges drip), falls (streams off high ledges \
             and cliff tops).",
        )
        .register_resource::<GroundEffectSettings>(
            "Puddles and wet/snowy ground: enabled, reflection_steps, ripples, faces (water \
             running down rock faces and walls in rain), face_reach_m.",
        )
        .add_render_feature(CloudFeature::default())
        .add_render_feature(GroundFeature::default())
        .add_render_feature(PrecipitationFeature::default())
        .add_systems(Update, sky_cloud_layer_system);
}

/// While the volumetric clouds are on, the renderer's own flat cloud layer is off: where the
/// clouds blend over the sky (`replace_sky` off) it showed as a second deck under them, and
/// elsewhere it was drawn only to be painted over. It comes back when the clouds are switched
/// off, unless something else had turned it off.
fn sky_cloud_layer_system(
    clouds: Res<CloudSettings>,
    settings: Option<ResMut<engine_render::RenderSettings>>,
    mut turned_off: Local<bool>,
) {
    let Some(mut settings) = settings else {
        return;
    };
    if clouds.enabled {
        if settings.sky_cloud_layer {
            settings.sky_cloud_layer = false;
            *turned_off = true;
        }
    } else if *turned_off {
        settings.sky_cloud_layer = true;
        *turned_off = false;
    }
}

/// A weather shader's source: the one built in, or the file of that name in the folder
/// `ENGINE_WEATHER_SHADERS` names when there is one (shader work without a rebuild).
pub(crate) fn shader_source(file: &str, built_in: &'static str) -> std::borrow::Cow<'static, str> {
    std::env::var_os("ENGINE_WEATHER_SHADERS")
        .and_then(|dir| std::fs::read_to_string(std::path::Path::new(&dir).join(file)).ok())
        .map_or(built_in.into(), Into::into)
}

/// Standard alpha blending for premultiplied color where alpha is how much of the background
/// still shows (transmittance).
pub(crate) fn transmittance_blend() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::SrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

/// Depth state that never rejects and never writes (fullscreen passes over everything).
pub(crate) fn depth_always(gpu: &engine_render::GpuShared) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format: gpu.formats.depth,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::Always),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

#[cfg(test)]
mod tests {
    use engine_render::{compose_shader, validate_wgsl};

    #[test]
    fn shaders_validate() {
        for (name, src, frame) in [
            (
                "cloud_noise",
                include_str!("../shaders/cloud_noise.wgsl"),
                false,
            ),
            ("clouds", include_str!("../shaders/clouds.wgsl"), true),
            (
                "cloud_composite",
                include_str!("../shaders/cloud_composite.wgsl"),
                true,
            ),
            (
                "precipitation",
                include_str!("../shaders/precipitation.wgsl"),
                true,
            ),
            ("ground", include_str!("../shaders/ground.wgsl"), true),
        ] {
            let code = if name == "cloud_noise" {
                src.to_string()
            } else if name.starts_with("cloud") {
                // The clouds' march and the composite share the dust.
                let with_dust = include_str!("../shaders/dust.wgsl").to_string() + src;
                compose_shader(&with_dust, frame)
            } else {
                compose_shader(src, frame)
            };
            if let Err(e) = validate_wgsl(name, &code) {
                panic!("{e}");
            }
        }
    }
}
