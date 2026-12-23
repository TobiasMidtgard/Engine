//! The craft's surfaces: a small set of tiling, physically sized materials every part shares
//! (painted panels with seams and rivets, cryogenic foam, brushed stainless with weld rings,
//! regeneratively cooled copper, niobium, ablator, gold foil, envelope fabric, carbon…), each
//! textured with procedural maps in metre UVs so a 70 m tank and a 1 m fin read at the same
//! scale. Paints are keyed by their colour, so a livery change makes new keys, never edits.

use std::f32::consts::TAU;

use engine_assets::Assets;
use engine_core::math::{Vec2, Vec3};
use engine_core::prelude::World;
use engine_render::{AlphaMode, Image, MaterialPreset, StandardMaterial};

use crate::models::aircraft::toolkit::{hex, image_fn, normal_image, rand, smoothstep, srgb};

/// Key prefix of everything the craft meshes register.
pub const PREFIX: &str = "craft";

/// A surface a part piece is drawn with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mat {
    /// Painted sheet metal with panel seams and rivets, in a livery colour.
    Panels(u32),
    /// Glossy smooth paint (car bodies, boat topsides), in a livery colour.
    Gloss(u32),
    /// Satin paint without seams (small parts, fabric-like fairings), in a colour.
    Satin(u32),
    /// Sprayed-on orange cryogenic insulation foam.
    Foam,
    /// Brushed stainless steel with weld rings.
    Stainless,
    /// Bare aluminium panels.
    Aluminium,
    /// Carbon-fibre twill.
    Carbon,
    /// Dark anodised metal (engine plumbing, struts).
    Gunmetal,
    /// A brake disc's machined cast iron (it glows when hot: `crash::disc_glow_visuals`).
    Rotor,
    /// Black plastic and rubber trim.
    Trim,
    /// Tyre rubber.
    Rubber,
    /// Polished alloy rims.
    Alloy,
    /// Chrome.
    Chrome,
    /// Regeneratively cooled copper-alloy chamber and bell (brazed tubes).
    Copper,
    /// Radiatively cooled niobium nozzle extension.
    Niobium,
    /// Heat-blued steel (jet exhaust cones and afterburner petals).
    HotSteel,
    /// Tinted glass: dark, mirror smooth.
    Glass,
    /// See-through tinted car glass (the cabin shows behind it).
    CarGlass,
    /// Headlamp lens.
    Lamp,
    /// Tail-lamp lens.
    TailLamp,
    /// The headlamp's clear lens over its dark chrome reflector.
    LampLens,
    /// A tail lamp's smoked red lens where it is not lit.
    TailLens,
    /// Ablative heat-shield (charred honeycomb).
    Ablator,
    /// Gold multi-layer insulation foil.
    Gold,
    /// Envelope fabric in a colour, with gore seams.
    Fabric(u32),
    /// Teak deck planks.
    Deck,
    /// Antifouling hull paint below the waterline.
    Antifoul,
    /// A see-through spinning propeller disc.
    Blur,
    /// Solar cells on a dark substrate.
    Solar,
    /// Soot-blackened nozzle interiors.
    Soot,
    /// Nickel-aluminium bronze (ship screws).
    Bronze,
    /// A design material's own surface (its place in `craft::materials`' list).
    Made(u16),
    /// A lit panel in a colour (cabin lights, screens, grow lights).
    Glow(u32),
}

impl Mat {
    pub fn key(self) -> String {
        match self {
            Mat::Panels(c) => format!("{PREFIX}/mat/panels/{c:06x}"),
            Mat::Gloss(c) => format!("{PREFIX}/mat/gloss/{c:06x}"),
            Mat::Satin(c) => format!("{PREFIX}/mat/satin/{c:06x}"),
            Mat::Fabric(c) => format!("{PREFIX}/mat/fabric/{c:06x}"),
            Mat::Glow(c) => format!("{PREFIX}/mat/glow/{c:06x}"),
            Mat::Made(i) => {
                let h = crate::craft::materials::at(i as usize).map_or(0, |m| m.hash());
                format!("{PREFIX}/mat/made/{i}/{h:016x}")
            }
            other => format!("{PREFIX}/mat/{other:?}").to_lowercase(),
        }
    }

    /// The material itself (textures resolved from `images`, built there the first time).
    pub fn material(self, images: &mut Assets<Image>) -> StandardMaterial {
        let mut tex = |name: &str, make: fn() -> Image| {
            Some(images.get_or_insert_keyed(&format!("{PREFIX}/tex/{name}"), make))
        };
        let lin = |c: u32| {
            let v = hex(c);
            [v.x, v.y, v.z, 1.0]
        };
        let base = |color: [f32; 4], metallic: f32, rough: f32| StandardMaterial {
            base_color: color,
            metallic,
            perceptual_roughness: rough,
            ..Default::default()
        };
        match self {
            Mat::Panels(c) => StandardMaterial {
                normal_texture: tex("panels_n", panels_normal),
                metallic_roughness_texture: tex("panels_orm", panels_orm),
                occlusion_texture: tex("panels_orm", panels_orm),
                texture_scale: PANEL_TILE,
                normal_scale: 1.0,
                detail: 0.06,
                detail_scale: 0.02,
                reflectance: 0.5,
                ..base(lin(c), 0.0, 0.42)
            },
            Mat::Gloss(c) => StandardMaterial {
                reflectance: 0.62,
                detail: 0.015,
                detail_scale: 0.01,
                ..base(lin(c), 0.0, 0.16)
            },
            Mat::Satin(c) => StandardMaterial {
                detail: 0.08,
                detail_scale: 0.015,
                ..base(lin(c), 0.0, 0.5)
            },
            Mat::Foam => StandardMaterial {
                base_color_texture: tex("foam_c", foam_color),
                normal_texture: tex("foam_n", foam_normal),
                texture_scale: FOAM_TILE,
                normal_scale: 1.0,
                detail: 0.1,
                detail_scale: 0.01,
                ..base([1.0; 4], 0.0, 0.86)
            },
            Mat::Stainless => StandardMaterial {
                normal_texture: tex("steel_n", steel_normal),
                metallic_roughness_texture: tex("steel_orm", steel_orm),
                occlusion_texture: tex("steel_orm", steel_orm),
                texture_scale: STEEL_TILE,
                ..base([0.66, 0.66, 0.67, 1.0], 1.0, 0.3)
            },
            Mat::Aluminium => StandardMaterial {
                normal_texture: tex("panels_n", panels_normal),
                metallic_roughness_texture: tex("panels_orm", panels_orm),
                occlusion_texture: tex("panels_orm", panels_orm),
                texture_scale: PANEL_TILE,
                detail: 0.08,
                detail_scale: 0.02,
                ..base([0.82, 0.83, 0.85, 1.0], 1.0, 0.36)
            },
            Mat::Carbon => StandardMaterial {
                normal_texture: tex("carbon_n", carbon_normal),
                texture_scale: CARBON_TILE,
                normal_scale: 0.7,
                reflectance: 0.6,
                ..base([0.035, 0.036, 0.04, 1.0], 0.0, 0.22)
            },
            Mat::Rotor => StandardMaterial {
                detail: 0.2,
                detail_scale: 0.004,
                ..base([0.30, 0.30, 0.31, 1.0], 1.0, 0.36)
            },
            Mat::Gunmetal => StandardMaterial {
                detail: 0.15,
                detail_scale: 0.01,
                ..base([0.20, 0.205, 0.21, 1.0], 1.0, 0.45)
            },
            Mat::Trim => StandardMaterial {
                detail: 0.2,
                detail_scale: 0.004,
                ..base([0.028, 0.029, 0.031, 1.0], 0.0, 0.62)
            },
            Mat::Rubber => StandardMaterial {
                detail: 0.25,
                detail_scale: 0.003,
                receives_wetness: true,
                ..base([0.032, 0.032, 0.034, 1.0], 0.0, 0.88)
            },
            Mat::Alloy => StandardMaterial {
                detail: 0.04,
                detail_scale: 0.004,
                ..base([0.62, 0.63, 0.65, 1.0], 1.0, 0.24)
            },
            Mat::Chrome => base([0.92, 0.92, 0.93, 1.0], 1.0, 0.06),
            Mat::Copper => StandardMaterial {
                normal_texture: tex("tubes_n", tubes_normal),
                texture_scale: TUBE_TILE,
                normal_scale: 1.0,
                detail: 0.12,
                detail_scale: 0.02,
                ..base([0.74, 0.45, 0.31, 1.0], 1.0, 0.36)
            },
            Mat::Niobium => StandardMaterial {
                detail: 0.18,
                detail_scale: 0.03,
                ..base([0.16, 0.165, 0.19, 1.0], 1.0, 0.48)
            },
            Mat::HotSteel => StandardMaterial {
                base_color_texture: tex("heat_c", heat_color),
                texture_scale: 1.0,
                detail: 0.15,
                detail_scale: 0.02,
                ..base([1.0; 4], 1.0, 0.42)
            },
            Mat::Glass => StandardMaterial {
                reflectance: 1.0,
                receives_wetness: true,
                ..base([0.012, 0.014, 0.017, 1.0], 0.0, 0.03)
            },
            Mat::CarGlass => StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                reflectance: 0.9,
                receives_wetness: false,
                ..base([0.035, 0.045, 0.05, 0.5], 0.0, 0.07)
            },
            // About as bright as an office light panel (3 000 cd/m²).
            Mat::Glow(c) => StandardMaterial {
                emissive: {
                    let v = lin(c);
                    [v[0], v[1], v[2]]
                },
                emissive_strength: 3_000.0,
                ..base(lin(c), 0.0, 0.6)
            },
            Mat::Lamp => StandardMaterial {
                emissive: [1.0, 0.97, 0.9],
                emissive_strength: 2.0,
                reflectance: 1.0,
                ..base([0.75, 0.76, 0.78, 1.0], 0.0, 0.04)
            },
            Mat::LampLens => StandardMaterial {
                reflectance: 1.0,
                receives_wetness: true,
                ..base([0.3, 0.31, 0.33, 1.0], 1.0, 0.1)
            },
            Mat::TailLens => StandardMaterial {
                reflectance: 1.0,
                receives_wetness: true,
                ..base([0.11, 0.008, 0.01, 1.0], 0.2, 0.05)
            },
            Mat::TailLamp => StandardMaterial {
                emissive: [0.9, 0.05, 0.03],
                emissive_strength: 3.0,
                reflectance: 0.8,
                ..base([0.45, 0.02, 0.02, 1.0], 0.0, 0.06)
            },
            Mat::Ablator => StandardMaterial {
                base_color_texture: tex("ablator_c", ablator_color),
                normal_texture: tex("ablator_n", ablator_normal),
                texture_scale: ABLATOR_TILE,
                detail: 0.2,
                detail_scale: 0.01,
                ..base([1.0; 4], 0.0, 0.9)
            },
            Mat::Gold => StandardMaterial {
                base_color_texture: tex("gold_c", gold_color),
                normal_texture: tex("gold_n", gold_normal),
                texture_scale: GOLD_TILE,
                ..base([1.0; 4], 1.0, 0.3)
            },
            Mat::Fabric(c) => StandardMaterial {
                normal_texture: tex("fabric_n", fabric_normal),
                texture_scale: 1.0,
                subsurface: 0.15,
                detail: 0.05,
                detail_scale: 0.01,
                ..base(lin(c), 0.0, 0.62)
            },
            Mat::Deck => StandardMaterial {
                texture_scale: 1.2,
                ..StandardMaterial::preset(MaterialPreset::WoodPlanks)
            },
            Mat::Antifoul => StandardMaterial {
                detail: 0.15,
                detail_scale: 0.02,
                ..base(lin(0x7a1d1a), 0.0, 0.7)
            },
            Mat::Solar => StandardMaterial {
                base_color_texture: tex("solar_c", solar_color),
                normal_texture: tex("solar_n", solar_normal),
                texture_scale: SOLAR_TILE,
                // Anti-reflection coated cover glass (about 1.5% at normal incidence), so
                // the deep blue cells show through instead of a silver sheet of sky.
                reflectance: 0.3,
                ..base([1.0; 4], 0.0, 0.38)
            },
            Mat::Soot => StandardMaterial {
                detail: 0.3,
                detail_scale: 0.02,
                ..base([0.025, 0.023, 0.022, 1.0], 0.2, 0.75)
            },
            Mat::Bronze => StandardMaterial {
                detail: 0.08,
                detail_scale: 0.01,
                ..base([0.78, 0.6, 0.36, 1.0], 1.0, 0.28)
            },
            Mat::Made(i) => {
                use crate::craft::materials::MaterialClass as C;
                let Some(m) = crate::craft::materials::at(i as usize) else {
                    return base([0.7, 0.7, 0.7, 1.0], 0.0, 0.5);
                };
                let look = m.look;
                let mut s = base(lin(look.color), look.metallic, look.roughness);
                match m.class {
                    C::Ablator => {
                        s.normal_texture = tex("ablator_n", ablator_normal);
                        s.texture_scale = ABLATOR_TILE;
                        s.detail = 0.25;
                        s.detail_scale = 0.01;
                    }
                    C::Metal | C::Exotic if look.metallic > 0.5 => {
                        s.normal_texture = tex("panels_n", panels_normal);
                        s.texture_scale = PANEL_TILE;
                        s.detail = 0.07;
                        s.detail_scale = 0.02;
                    }
                    _ => {
                        s.detail = 0.12;
                        s.detail_scale = 0.012;
                    }
                }
                if look.weave {
                    s.normal_texture = tex("carbon_n", carbon_normal);
                    s.texture_scale = CARBON_TILE;
                    s.normal_scale = 0.7;
                    s.reflectance = 0.6;
                }
                if m.traits.transparent {
                    s.alpha_mode = AlphaMode::Blend;
                    s.double_sided = true;
                    s.base_color[3] = 0.4;
                    s.reflectance = 0.9;
                }
                if look.glow > 0.0 {
                    let c = hex(look.color);
                    s.emissive = [c.x, c.y, c.z];
                    s.emissive_strength = look.glow * 6.0;
                }
                if m.traits.antigravity > 0.0 {
                    // A gravity-repelling crystal: tilted facets that each catch the light
                    // their own way, a tint and gloss per facet, and the glow only along the
                    // veins between them.
                    s.normal_texture = tex("crystal_n", crystal_normal);
                    s.base_color_texture = tex("crystal_c", crystal_color);
                    s.metallic_roughness_texture = tex("crystal_orm", crystal_orm);
                    s.emissive_texture = tex("crystal_e", crystal_glow);
                    s.texture_scale = CRYSTAL_TILE;
                    s.normal_scale = 1.0;
                    s.detail = 0.0;
                    s.reflectance = 0.7;
                    s.emissive_strength = look.glow * 40.0;
                }
                s
            }
            Mat::Blur => StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                receives_wetness: false,
                ..base([0.05, 0.05, 0.055, 0.22], 0.0, 0.5)
            },
        }
    }
}

/// Make sure `mat` is registered in the world's material store and return its key.
pub fn ensure(world: &mut World, mat: Mat) -> String {
    let key = mat.key();
    let have = world
        .get_resource::<Assets<StandardMaterial>>()
        .is_none_or(|m| m.by_key(&key).is_some());
    if !have && let Some(mut images) = world.get_resource_mut::<Assets<Image>>() {
        let m = mat.material(&mut images);
        world
            .resource_mut::<Assets<StandardMaterial>>()
            .get_or_insert_keyed(&key, || m);
    }
    key
}

// ------------------------------------------------------------------ tile sizes (metres)

/// Painted and bare panels: 2 m.
pub const PANEL_TILE: f32 = 2.0;
pub const FOAM_TILE: f32 = 1.2;
pub const STEEL_TILE: f32 = 3.6;
pub const CARBON_TILE: f32 = 0.06;
pub const TUBE_TILE: f32 = 0.12;
pub const ABLATOR_TILE: f32 = 0.6;
pub const GOLD_TILE: f32 = 0.7;
pub const SOLAR_TILE: f32 = 0.32;
pub const CRYSTAL_TILE: f32 = 1.8;

const N: usize = 512;

// ------------------------------------------------------------------ tileable noise

/// Value noise that tiles every `period` cells (u, v in 0..1 × period).
fn pnoise(u: f32, v: f32, period: i32, seed: u32) -> f32 {
    let (x, y) = (u * period as f32, v * period as f32);
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (tx, ty) = (x - fx, y - fy);
    let (tx, ty) = (tx * tx * (3.0 - 2.0 * tx), ty * ty * (3.0 - 2.0 * ty));
    let r = |i: i32, j: i32| rand(i.rem_euclid(period), j.rem_euclid(period), 0, seed);
    let a = r(ix, iy) + (r(ix + 1, iy) - r(ix, iy)) * tx;
    let b = r(ix, iy + 1) + (r(ix + 1, iy + 1) - r(ix, iy + 1)) * tx;
    a + (b - a) * ty
}

/// Fractal tileable noise, 0..1.
fn pfbm(u: f32, v: f32, period: i32, seed: u32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut p) = (0.0, 0.5, 0.0, period);
    for o in 0..octaves {
        sum += pnoise(u, v, p, seed.wrapping_add(o * 131)) * amp;
        norm += amp;
        amp *= 0.5;
        p *= 2;
    }
    sum / norm
}

fn wrap(x: f32) -> f32 {
    x - x.floor()
}

/// Distance (in tile units) to the nearest multiple of `step`.
fn to_line(x: f32, step: f32) -> f32 {
    let k = x / step;
    (k - k.round()).abs() * step
}

fn rgba(c: Vec3, a: f32) -> [u8; 4] {
    let s = srgb(c);
    [s[0], s[1], s[2], (a.clamp(0.0, 1.0) * 255.0) as u8]
}

fn orm(occlusion: f32, rough: f32, metal: f32) -> [u8; 4] {
    let b = |x: f32| (x.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    [b(occlusion), b(rough), b(metal), 255]
}

// ------------------------------------------------------------------ panels

/// Panel seams on a 2 m tile: 1 m wide panels in u, rows of 0.5 m and 0.75 m staggered in v,
/// 2.5 mm grooves with rivet rows 12 mm off each seam at 45 mm pitch.
fn panel_height(u: f32, v: f32) -> f32 {
    let (x, y) = (u * PANEL_TILE, v * PANEL_TILE);
    // Rows: two of 0.5 m and one of 1 m make the 2 m tile.
    let rows = [0.0, 0.5, 1.0, 2.0];
    let row = rows
        .windows(2)
        .position(|w| y >= w[0] && y < w[1])
        .unwrap_or(0);
    let stagger = [0.0, 0.5, 0.25][row];
    let dx = to_line(x - stagger, 1.0);
    let dy = rows.iter().map(|r| (y - r).abs()).fold(f32::MAX, f32::min);
    let seam = dx.min(dy);
    let groove = -0.0009 * (1.0 - smoothstep(0.0008, 0.0022, seam));
    // Rivets along both sides of every seam.
    let pitch = 0.045;
    let rivet = |along: f32, off: f32| {
        let a = to_line(along, pitch);
        let d = Vec2::new(a, (off - 0.012).abs()).length();
        0.0005 * (1.0 - smoothstep(0.0012, 0.0022, d))
    };
    let r = rivet(y, dx).max(rivet(x - stagger, dy));
    // Oil-canning: panels dish very slightly between their frames.
    let dish = -0.0004 * (1.0 - (2.0 * dx).min(1.0)) * (1.0 - (4.0 * dy).min(1.0));
    groove + r + dish
}

fn panels_normal() -> Image {
    normal_image(N, N, PANEL_TILE, PANEL_TILE, panel_height)
}

fn panels_orm() -> Image {
    image_fn(N, N, false, |u, v| {
        let h = panel_height(u, v);
        let grime = pfbm(u, v, 8, 11, 4);
        let streak = pfbm(u * 0.25, v, 32, 17, 3);
        let ao = 1.0 - (h.min(0.0) / -0.0009).clamp(0.0, 1.0) * 0.55;
        orm(ao, 0.82 + 0.22 * grime + 0.12 * streak, 1.0)
    })
}

// ------------------------------------------------------------------ crystal

/// Facets per tile side.
const FACETS: i32 = 4;

/// The facet under (u, v): its cell, the distance to its seed and the gap to the next
/// nearest seed (0 on a vein), all in tile units.
fn facet(u: f32, v: f32) -> ((i32, i32), f32, f32) {
    let (x, y) = (u * FACETS as f32, v * FACETS as f32);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (mut best, mut second, mut cell) = (f32::MAX, f32::MAX, (0, 0));
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (cx + i, cy + j);
            let (wx, wy) = (gx.rem_euclid(FACETS), gy.rem_euclid(FACETS));
            let sx = gx as f32 + 0.15 + 0.7 * rand(wx, wy, 0, 71);
            let sy = gy as f32 + 0.15 + 0.7 * rand(wx, wy, 1, 71);
            let d = Vec2::new(x - sx, y - sy).length();
            if d < best {
                second = best;
                best = d;
                cell = (wx, wy);
            } else if d < second {
                second = d;
            }
        }
    }
    let k = 1.0 / FACETS as f32;
    (cell, best * k, (second - best) * k)
}

fn crystal_normal() -> Image {
    // Each facet a plane tilted its own way, up to about 10 degrees, written straight from
    // its slope so the planes' offsets don't make cliffs at the edges.
    image_fn(N, N, false, |u, v| {
        let ((i, j), _, gap) = facet(u, v);
        let a = rand(i, j, 2, 71) * TAU;
        let t = 0.05 + 0.12 * rand(i, j, 3, 71);
        let mut n = Vec3::new(-t * a.cos(), t * a.sin(), 1.0);
        // A narrow bevel along each vein.
        let bevel = 1.0 - smoothstep(0.0, 0.01, gap);
        n.z -= 0.6 * bevel;
        let n = n.normalize();
        let b = |x: f32| ((x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        [b(n.x), b(n.y), b(n.z), 255]
    })
}

fn crystal_color() -> Image {
    image_fn(N, N, true, |u, v| {
        let ((i, j), d, gap) = facet(u, v);
        // Facets deeper toward their middles, some paler, the veins pale.
        let shade = 0.82 + 0.18 * rand(i, j, 4, 71);
        let depth = 1.0 - 0.3 * (1.0 - (d * FACETS as f32 * 1.4).min(1.0));
        let vein = 1.0 - smoothstep(0.004, 0.014, gap);
        let c = Vec3::splat(shade * depth).lerp(Vec3::new(0.85, 1.0, 0.95), vein * 0.85);
        rgba(c, 1.0)
    })
}

fn crystal_orm() -> Image {
    image_fn(N, N, false, |u, v| {
        let ((i, j), _, gap) = facet(u, v);
        let rough = 0.08 + 0.3 * rand(i, j, 5, 71) + 0.25 * (1.0 - smoothstep(0.0, 0.008, gap));
        orm(1.0, rough, 1.0)
    })
}

fn crystal_glow() -> Image {
    image_fn(N, N, true, |u, v| {
        let ((i, j), _, gap) = facet(u, v);
        let vein = 1.0 - smoothstep(0.003, 0.012, gap);
        // Veins pulse brighter in places; facets keep a faint inner light.
        let pulse = 0.45 + 0.55 * pfbm(u, v, 4, 73, 3);
        let inner = 0.04 + 0.05 * rand(i, j, 6, 71);
        let g = (vein * pulse + inner).min(1.0);
        rgba(Vec3::splat(g), 1.0)
    })
}

// ------------------------------------------------------------------ foam

fn foam_height(u: f32, v: f32) -> f32 {
    // Sprayed cells and the spray gun's overlapping passes (bands in v).
    let cells = pfbm(u, v, 48, 3, 4);
    let passes = (wrap(v * 7.0 + 0.15 * pnoise(u, v, 6, 5)) * TAU).sin() * 0.5 + 0.5;
    0.004 * cells + 0.0015 * passes
}

fn foam_normal() -> Image {
    normal_image(N, N, FOAM_TILE, FOAM_TILE, foam_height)
}

fn foam_color() -> Image {
    image_fn(N, N, true, |u, v| {
        let n = pfbm(u, v, 6, 21, 4);
        let fine = pfbm(u, v, 64, 23, 2);
        // Rust-orange foam, sun-browned a little in soft patches.
        let c = hex(0xbd6a30).lerp(hex(0xa35a28), 0.55 * smoothstep(0.25, 0.85, n))
            * (0.95 + 0.08 * fine);
        rgba(c, 1.0)
    })
}

// ------------------------------------------------------------------ stainless

fn steel_height(u: f32, v: f32) -> f32 {
    // A circumferential weld bead every 1.8 m (two per tile) and a long seam every 1.2 m
    // around (three per tile), offset per ring like the real stacked rings.
    let y = v * STEEL_TILE;
    let ring = to_line(y, 1.8);
    let bead = 0.0012 * (1.0 - smoothstep(0.002, 0.006, ring));
    let row = (y / 1.8).floor();
    let x = u * STEEL_TILE + row * 0.6;
    let seam = to_line(x, 1.2);
    let long = 0.0008 * (1.0 - smoothstep(0.0015, 0.004, seam));
    // Rings are not perfectly round: a faint waviness between beads.
    let wave = 0.0006 * pnoise(u, v, 12, 31);
    bead + long + wave
}

fn steel_normal() -> Image {
    normal_image(N, N, STEEL_TILE, STEEL_TILE, steel_height)
}

fn steel_orm() -> Image {
    image_fn(N, N, false, |u, v| {
        // Brushed along u: streaks fine across v, long along u.
        let streak = pfbm(u, v * 1.0, 4, 41, 2) * 0.5 + pnoise(u, v, 512, 43) * 0.25;
        let heat = pfbm(u, v, 3, 47, 3);
        let y = v * STEEL_TILE;
        let weld = 1.0 - smoothstep(0.004, 0.02, to_line(y, 1.8));
        orm(
            1.0 - 0.15 * weld,
            0.78 + 0.35 * streak + 0.25 * weld + 0.1 * heat,
            1.0,
        )
    })
}

// ------------------------------------------------------------------ carbon

fn carbon_height(u: f32, v: f32) -> f32 {
    // 2×2 twill, 4 tows per tile each way.
    let (x, y) = (u * 4.0, v * 4.0);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let over = (ix + iy).rem_euclid(4) < 2;
    let (fx, fy) = (x.fract(), y.fract());
    let bulge = if over {
        (fy * std::f32::consts::PI).sin()
    } else {
        (fx * std::f32::consts::PI).sin()
    };
    0.0002 * bulge
}

fn carbon_normal() -> Image {
    normal_image(256, 256, CARBON_TILE, CARBON_TILE, carbon_height)
}

// ------------------------------------------------------------------ copper tubes

fn tubes_height(u: f32, _v: f32) -> f32 {
    // Eight brazed tubes across the tile (15 mm pitch), running along the bell (v).
    let x = wrap(u * 8.0) * 2.0 - 1.0;
    0.003 * (1.0 - x * x).max(0.0).sqrt()
}

fn tubes_normal() -> Image {
    normal_image(256, 256, TUBE_TILE, TUBE_TILE, tubes_height)
}

// ------------------------------------------------------------------ heat-blued steel

fn heat_color() -> Image {
    image_fn(256, 256, true, |u, v| {
        let n = pfbm(u, v, 4, 51, 4);
        let t = wrap(v + 0.3 * n);
        // Straw → bronze → blue → gray temper colours.
        let stops = [
            hex(0x8e8a80),
            hex(0x9d7c4e),
            hex(0x6a4a5a),
            hex(0x3c4a6e),
            hex(0x5e6168),
        ];
        let s = t * (stops.len() - 1) as f32;
        let i = (s.floor() as usize).min(stops.len() - 2);
        let c = stops[i].lerp(stops[i + 1], s - i as f32);
        rgba(c, 1.0)
    })
}

// ------------------------------------------------------------------ ablator

fn ablator_height(u: f32, v: f32) -> f32 {
    // AVCOAT-like honeycomb, 3 cm cells, filled and charred.
    let p = Vec2::new(u, v) * 20.0;
    let q = Vec2::new(p.x + p.y * 0.5, p.y * 0.866);
    let cell = Vec2::new(q.x - q.x.round(), q.y - q.y.round());
    let edge = 0.5 - cell.abs().max_element();
    let wall = 0.0006 * (1.0 - smoothstep(0.0, 0.08, edge));
    wall + 0.0015 * pfbm(u, v, 16, 61, 4)
}

fn ablator_normal() -> Image {
    normal_image(N, N, ABLATOR_TILE, ABLATOR_TILE, ablator_height)
}

fn ablator_color() -> Image {
    image_fn(N, N, true, |u, v| {
        let n = pfbm(u, v, 8, 63, 4);
        let c = hex(0x2a221c).lerp(hex(0x5b4636), smoothstep(0.3, 0.8, n));
        rgba(c, 1.0)
    })
}

// ------------------------------------------------------------------ gold foil

fn gold_height(u: f32, v: f32) -> f32 {
    // Crinkled foil: ridged noise.
    let r = 1.0 - (pfbm(u, v, 10, 71, 5) * 2.0 - 1.0).abs();
    0.003 * r * r
}

fn gold_normal() -> Image {
    normal_image(N, N, GOLD_TILE, GOLD_TILE, gold_height)
}

fn gold_color() -> Image {
    image_fn(256, 256, true, |u, v| {
        let n = pfbm(u, v, 10, 73, 3);
        rgba(hex(0xd9a441).lerp(hex(0xf2cf74), n) * (0.9 + 0.2 * n), 1.0)
    })
}

// ------------------------------------------------------------------ envelope fabric

fn fabric_height(u: f32, v: f32) -> f32 {
    // One gore per tile in u: a doubled seam at its edge; the fabric between bellies out a
    // little. Fine weave in both directions.
    let seam = to_line(u, 1.0);
    let bead = 0.004 * (1.0 - smoothstep(0.004, 0.012, seam));
    let belly = 0.01 * (u * std::f32::consts::PI).sin();
    let weave = 0.0002 * ((u * 900.0 * TAU).sin() + (v * 400.0 * TAU).sin());
    bead + belly + weave
}

fn fabric_normal() -> Image {
    // A gore is ~2 m wide; the tile's v covers 4 m (see the envelope's UVs).
    normal_image(N, N, 2.0, 4.0, fabric_height)
}

// ------------------------------------------------------------------ solar cells

/// 4 × 4 cells of 8 cm per tile with silver bus bars and gaps.
fn solar_cell(u: f32, v: f32) -> (f32, f32, f32) {
    let (x, y) = (wrap(u * 4.0), wrap(v * 4.0));
    let gap = (x.min(1.0 - x)).min(y.min(1.0 - y));
    let cell = smoothstep(0.015, 0.03, gap);
    let bus = 1.0 - smoothstep(0.004, 0.012, to_line(x, 1.0 / 3.0).min(1.0));
    let finger = 1.0 - smoothstep(0.002, 0.004, to_line(y, 1.0 / 24.0));
    (cell, bus * cell, finger * cell)
}

fn solar_color() -> Image {
    image_fn(256, 256, true, |u, v| {
        let (cell, bus, finger) = solar_cell(u, v);
        // Deep blue cells, a touch of violet where the coating thins, silver busbars and
        // fingers, and the gold-brown polyimide backing in the gaps between cells.
        let c = hex(0x0f1d42)
            .lerp(hex(0x22336a), pfbm(u, v, 4, 81, 2))
            .lerp(hex(0x9aa0a8), (bus * 0.8 + finger * 0.18).min(1.0));
        rgba(c.lerp(hex(0x9c7440), 1.0 - cell), 1.0)
    })
}

fn solar_normal() -> Image {
    normal_image(256, 256, SOLAR_TILE, SOLAR_TILE, |u, v| {
        let (cell, bus, _) = solar_cell(u, v);
        0.0004 * cell + 0.0002 * bus
    })
}
