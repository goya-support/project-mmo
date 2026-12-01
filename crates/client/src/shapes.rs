//! Meshes the primitives do not give, all faceted: flat faces, sharp edges, a cut-crystal look.
//!
//! Every triangle gets its own three vertices and its face's normal, so light breaks on each facet.
//! Triangles are turned to face away from a point known to be inside the shape, so the shapes can
//! be described without minding the order of their corners.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// Triangles being gathered into a faceted mesh.
#[derive(Default)]
pub struct Facets {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
}

impl Facets {
    /// A triangle, facing away from `inside`.
    pub fn triangle(&mut self, a: Vec3, b: Vec3, c: Vec3, inside: Vec3) {
        let mut normal = (b - a).cross(c - a);
        let (b, c) = if normal.dot(a - inside) < 0.0 {
            normal = -normal;
            (c, b)
        } else {
            (b, c)
        };
        let normal = normal.normalize_or(Vec3::Z).to_array();
        for corner in [a, b, c] {
            self.positions.push(corner.to_array());
            self.normals.push(normal);
        }
    }

    pub fn into_mesh(self) -> Mesh {
        // One NaN corner and the renderer culls the whole mesh, silently: say so loudly instead.
        if self.positions.iter().flatten().any(|v| !v.is_finite()) {
            warn!("a faceted mesh has corners that are not finite numbers and will not show");
        }
        let count = self.positions.len() as u32;
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; count as usize])
        .with_inserted_indices(Indices::U32((0..count).collect()))
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.positions.len() / 3
    }
}

/// A crystal along the Z axis: a ring of corners at `ring_z`, closed by a point at `front` (ahead,
/// toward -Z) and one at `back`. `ring` gives the corners' (x, y).
pub fn crystal(front: f32, ring_z: f32, back: f32, ring: &[Vec2]) -> Mesh {
    let mut facets = Facets::default();
    let inside = Vec3::new(0.0, 0.0, ring_z);
    let (tip, end) = (Vec3::new(0.0, 0.0, front), Vec3::new(0.0, 0.0, back));
    for i in 0..ring.len() {
        let a = ring[i].extend(ring_z);
        let b = ring[(i + 1) % ring.len()].extend(ring_z);
        facets.triangle(tip, a, b, inside);
        facets.triangle(end, a, b, inside);
    }
    facets.into_mesh()
}

/// The corners of a flattened hexagon: `width` across, `height` high.
pub fn hexagon(width: f32, height: f32) -> Vec<Vec2> {
    let (w, h) = (width / 2.0, height / 2.0);
    vec![
        Vec2::new(w, 0.0),
        Vec2::new(w * 0.5, h),
        Vec2::new(-w * 0.5, h),
        Vec2::new(-w, 0.0),
        Vec2::new(-w * 0.5, -h),
        Vec2::new(w * 0.5, -h),
    ]
}

/// A blade along `path`: at each point, a diamond `widths[k]` across (in the plane of `across`,
/// perpendicular to the path) and `thickness[k]` through (along `through`). Widths and
/// thicknesses of zero at the ends close it to points.
pub fn blade(path: &[Vec3], widths: &[f32], thickness: &[f32], through: Vec3) -> Mesh {
    let n = path.len();
    let rings: Vec<[Vec3; 4]> = (0..n)
        .map(|k| {
            let tangent = (path[(k + 1).min(n - 1)] - path[k.saturating_sub(1)]).normalize();
            let across = tangent.cross(through).normalize_or(Vec3::X);
            let up = across.cross(tangent).normalize();
            let (w, t) = (widths[k] / 2.0, thickness[k] / 2.0);
            [
                path[k] + across * w,
                path[k] + up * t,
                path[k] - across * w,
                path[k] - up * t,
            ]
        })
        .collect();
    let mut facets = Facets::default();
    for k in 0..n - 1 {
        let inside = (path[k] + path[k + 1]) / 2.0;
        for j in 0..4 {
            let (a, b) = (rings[k][j], rings[k][(j + 1) % 4]);
            let (c, d) = (rings[k + 1][(j + 1) % 4], rings[k + 1][j]);
            facets.triangle(a, b, c, inside);
            facets.triangle(a, c, d, inside);
        }
    }
    facets.into_mesh()
}

/// Zero at both ends of `t` in 0..1, one in the middle: how thick a blade is along its length.
/// sin(pi) comes out a hair below zero in f32, and a negative number to a fractional power is
/// NaN, which hides the whole mesh: hence the clamp.
pub fn swell(t: f32, power: f32) -> f32 {
    (t * std::f32::consts::PI).sin().max(0.0).powf(power)
}

/// A point on a quadratic Bézier curve.
pub fn bezier(a: Vec3, control: Vec3, b: Vec3, t: f32) -> Vec3 {
    a.lerp(control, t).lerp(control.lerp(b, t), t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facets_face_away_from_the_inside() {
        let mut facets = Facets::default();
        // Wound either way, a triangle above the origin faces up.
        facets.triangle(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::ZERO,
        );
        facets.triangle(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::ZERO,
        );
        assert!(facets.normals.iter().all(|n| n[1] > 0.99));
        assert_eq!(facets.len(), 2);
    }

    #[test]
    fn shapes_have_the_facets_expected() {
        let ring = hexagon(1.0, 0.5);
        assert_eq!(crystal(-2.0, 0.0, 1.0, &ring).count_vertices(), 6 * 2 * 3);
        let path: Vec<Vec3> = (0..5).map(|i| Vec3::new(0.0, 0.0, i as f32)).collect();
        let sizes = [0.0, 1.0, 1.0, 1.0, 0.0];
        assert_eq!(
            blade(&path, &sizes, &sizes, Vec3::Y).count_vertices(),
            4 * 4 * 2 * 3
        );
        assert_eq!(bezier(Vec3::ZERO, Vec3::X, Vec3::Y, 0.0), Vec3::ZERO);
        for i in 0..=100 {
            let t = i as f32 / 100.0;
            assert!(swell(t, 0.6).is_finite(), "{t}");
        }
        assert_eq!(swell(1.0, 0.6), 0.0);
        assert_eq!(bezier(Vec3::ZERO, Vec3::X, Vec3::Y, 1.0), Vec3::Y);
    }
}
