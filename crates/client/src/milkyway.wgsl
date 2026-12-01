// The sky: the Milky Way and the stars as they truly lie, from a map in J2000 equatorial
// coordinates (NASA/Goddard SVS, "Deep Star Maps 2020", from ESA's Gaia and Hipparcos-Tycho).
//
// The game's frame is the ecliptic: x toward the vernal equinox, y toward the ecliptic's north
// pole, z completing it (the ecliptic's y axis is -z). A direction is turned into the equator's
// frame (tilted by the Earth's obliquity), then into right ascension and declination, which is
// where it falls on the map: right ascension 0h at the map's middle, growing to the left, the
// north celestial pole along its top.

#import bevy_pbr::forward_io::VertexOutput
#import bevy_pbr::mesh_view_bindings::view

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var sky: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var sky_sampler: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var<uniform> brightness: vec4<f32>;

const OBLIQUITY: f32 = 0.4090928;
const PI: f32 = 3.14159265;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = normalize(in.world_position.xyz - view.world_position);
    // Ecliptic coordinates.
    let x = d.x;
    let y = -d.z;
    let z = d.y;
    // Equatorial coordinates.
    let c = cos(OBLIQUITY);
    let s = sin(OBLIQUITY);
    let qy = y * c - z * s;
    let qz = y * s + z * c;
    let ra = atan2(qy, x);
    let dec = asin(clamp(qz, -1.0, 1.0));
    let uv = vec2<f32>(fract(0.5 - ra / (2.0 * PI)), 0.5 - dec / PI);
    let color = textureSampleLevel(sky, sky_sampler, uv, 0.0).rgb;
    return vec4<f32>(color * brightness.x, 1.0);
}
