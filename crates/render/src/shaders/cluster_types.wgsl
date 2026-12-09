// Virtual geometry data shared by the culling and drawing shaders (virtual_geometry/gpu.rs).

// One instance of a clustered mesh, camera-relative. Matches `GpuInstance`.
struct ClusterInstance {
    m0: vec4<f32>,      // model matrix rows (camera-relative)
    m1: vec4<f32>,
    m2: vec4<f32>,
    n0: vec4<f32>,      // normal matrix columns
    n1: vec4<f32>,
    n2: vec4<f32>,
    p0: vec4<f32>,      // last frame's model matrix rows, relative to last frame's camera
    p1: vec4<f32>,
    p2: vec4<f32>,
    extra: vec4<u32>,   // material index, flags (INSTANCE_*) | plant wind entry << 16, mesh min y (f32 bits), mesh height (f32 bits)
    sphere: vec4<f32>,  // camera-relative sphere around all its clusters and error spheres, grown by its reach (m)
    mesh: vec4<u32>,    // first level, level count, bucket (texture set and sidedness) in the camera view, shadow bucket (0: opaque, k: masked texture set k - 1)
    lod: vec4<f32>,     // largest axis scale (errors and radii grow by it), normal cone stretch (1: rotation and uniform scale),
                        // reach: how far wind and benders move any point (m), height reach: how far the legacy sway moves its top (m)
};

// The transform mirrors the mesh: two corners of every triangle are swapped so front faces stay
// counter-clockwise.
const INSTANCE_MIRRORED: u32 = 1u;
// Single-sided, rotated and scaled without shear: normal cones are valid for backface culling
// (widened by the instance's stretch).
const INSTANCE_CONE_CULL: u32 = 2u;
const INSTANCE_CASTS_SHADOWS: u32 = 4u;
// Where it casts in each shadow view, two bits per view from bit 4 (`INSTANCE_SHADOW_SHIFT`):
// 0 not drawn, 1 with the moving casters every frame, 2 into the view's static image this
// frame (`SHADOW_NONE`, `SHADOW_MOVING`, `SHADOW_STILL` in virtual_geometry/gpu.rs).
const SHADOW_MOVING: u32 = 1u;
const SHADOW_STILL: u32 = 2u;

// Its mode in view `v` (1: the first shadow view).
fn shadow_mode(inst: ClusterInstance, v: u32) -> u32 {
    return (inst.extra.y >> (2u + 2u * v)) & 3u;
}

// One cluster: up to 128 triangles of one level of detail. Matches `GpuCluster`.
struct Cluster {
    bounds: vec4<f32>,         // sphere around its triangles (mesh space, m)
    lod_bounds: vec4<f32>,     // sphere its error is measured over
    parent_bounds: vec4<f32>,  // the same for the coarser clusters made from its group
    cone: vec4<f32>,           // normal cone axis, cosine of its half angle (<= 0: no cone)
    errors: vec4<f32>,         // own error, parent error (m), unused, unused
    data: vec4<u32>,           // first index, first vertex, vertex count | triangle count << 16, level
};

// Vertices drawn per visible cluster: three per triangle of a full cluster (the corners of
// missing triangles collapse to a point and draw nothing).
const CLUSTER_VERTEX_COUNT: u32 = 384u;

// The sphere a cluster's triangles stay in while it sways (camera-relative center, radius): its
// rest sphere grown by the instance's reach, and by the legacy sway's reach at the height share
// of the sphere's top (the sway grows with the square of height, `plant_sway` in lib_types).
// Culling (frustum, occlusion, shadow views) uses it; the level of detail is picked at rest.
fn cluster_cull_radius(inst: ClusterInstance, cluster: Cluster) -> f32 {
    var radius = cluster.bounds.w * inst.lod.x + inst.lod.z;
    if (inst.lod.w > 0.0) {
        let h = saturate((cluster.bounds.y + cluster.bounds.w - bitcast<f32>(inst.extra.z))
            / max(bitcast<f32>(inst.extra.w), 1e-3));
        radius += inst.lod.w * h * h;
    }
    return radius;
}
