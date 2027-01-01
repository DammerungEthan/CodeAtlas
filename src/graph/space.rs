//! Three-dimensional layout and perspective camera. No user interface types.
//!
//! Screen conventions are kept: x grows to the right and y downwards. Positive
//! z points away from the viewer when the camera is not rotated.

use std::ops::{Add, Mul, Sub};

use super::{CodeGraph, layout::layout};

/// Distance between consecutive call depths.
const LAYER_SPACING: f32 = 300.0;
/// Controls how far apart the nodes of one depth are.
const DISC_SPACING: f32 = 145.0;
const GOLDEN_ANGLE: f32 = 2.399_963;
/// Points closer to the camera than this are not drawn.
const NEAR: f32 = 60.0;
const MAX_PITCH: f32 = 1.45;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    /// Unit vector, or `fallback` when the length is negligible.
    pub fn normalized_or(self, fallback: Self) -> Self {
        let length = self.length();
        if length < 1e-4 {
            fallback
        } else {
            self * (1.0 / length)
        }
    }
}

impl Add for Vec3 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f32> for Vec3 {
    type Output = Self;
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}

/// Deterministic positions: call depth along x, and the nodes of each depth
/// spread over a disc in the y–z plane.
pub fn layout3d(graph: &CodeGraph) -> Vec<Vec3> {
    let flat = layout(graph);
    let mut order: Vec<usize> = (0..flat.len()).collect();
    order.sort_by(|&a, &b| {
        flat[a]
            .0
            .total_cmp(&flat[b].0)
            .then(flat[a].1.total_cmp(&flat[b].1))
    });

    let mut positions = vec![Vec3::default(); flat.len()];
    let mut layer = 0;
    let mut start = 0;
    while start < order.len() {
        let x = flat[order[start]].0;
        let count = order[start..]
            .iter()
            .take_while(|&&n| flat[n].0 == x)
            .count();
        for (i, &node) in order[start..start + count].iter().enumerate() {
            let radius = DISC_SPACING * (i as f32).sqrt();
            let angle = i as f32 * GOLDEN_ANGLE;
            positions[node] = Vec3::new(
                layer as f32 * LAYER_SPACING,
                radius * angle.sin() * 0.85,
                radius * angle.cos(),
            );
        }
        start += count;
        layer += 1;
    }
    positions
}

/// Orbits around `target` at `distance`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
}

/// A point on screen, relative to the viewport center.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Projected {
    pub x: f32,
    pub y: f32,
    pub depth: f32,
    /// Screen units per world unit at this depth.
    pub scale: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            target: Vec3::default(),
            yaw: -0.6,
            pitch: 0.4,
            distance: 1200.0,
        }
    }
}

impl Camera {
    fn focal(height: f32) -> f32 {
        height.max(1.0) * 1.2
    }

    /// Rotates a world offset into view space.
    fn rotate(&self, p: Vec3) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let x = p.x * cy - p.z * sy;
        let z = p.x * sy + p.z * cy;
        Vec3::new(x, p.y * cp - z * sp, p.y * sp + z * cp)
    }

    /// Turns a view-space direction back into a world direction.
    pub fn unrotate(&self, v: Vec3) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let y = v.y * cp + v.z * sp;
        let z = -v.y * sp + v.z * cp;
        Vec3::new(v.x * cy + z * sy, y, -v.x * sy + z * cy)
    }

    /// `None` for points behind or too close to the camera.
    pub fn project(&self, point: Vec3, height: f32) -> Option<Projected> {
        let view = self.rotate(point - self.target);
        let depth = view.z + self.distance;
        (depth > NEAR).then(|| {
            let scale = Self::focal(height) / depth;
            Projected {
                x: view.x * scale,
                y: view.y * scale,
                depth,
                scale,
            }
        })
    }

    pub fn orbit(&mut self, yaw: f32, pitch: f32) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Moves the scene by a screen offset measured at the target's depth.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32) {
        let world = self.distance / Self::focal(height);
        self.target = self.target - self.unrotate(Vec3::new(dx, dy, 0.0)) * world;
    }

    pub fn zoom(&mut self, factor: f32) {
        self.distance = (self.distance / factor).clamp(150.0, 60_000.0);
    }

    /// Centers on the points and moves back until all of them, padded by
    /// `margin` world units, are inside a viewport of the given size.
    pub fn fit(&mut self, points: &[Vec3], margin: (f32, f32), width: f32, height: f32) {
        let Some(&first) = points.first() else {
            return;
        };
        let (low, high) = points.iter().fold((first, first), |(low, high), p| {
            (
                Vec3::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z)),
                Vec3::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z)),
            )
        });
        self.target = (low + high) * 0.5;
        let focal = Self::focal(height);
        let half = (width.max(2.0) / 2.0, height.max(2.0) / 2.0);
        // Never closer than the distance that shows nodes at their 2D size.
        self.distance = points.iter().fold(focal, |distance, &p| {
            let v = self.rotate(p - self.target);
            distance
                .max((v.x.abs() + margin.0) * focal / half.0 - v.z)
                .max((v.y.abs() + margin.1) * focal / half.1 - v.z)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-2
    }

    #[test]
    fn unrotate_reverses_rotate() {
        let camera = Camera {
            yaw: 0.7,
            pitch: -0.4,
            ..Camera::default()
        };
        let p = Vec3::new(10.0, -20.0, 30.0);
        assert!(close(camera.unrotate(camera.rotate(p)), p));
    }

    #[test]
    fn target_projects_to_the_center_and_far_things_shrink() {
        let camera = Camera::default();
        let center = camera.project(camera.target, 600.0).unwrap();
        assert!(center.x.abs() < 1e-3 && center.y.abs() < 1e-3);
        let away = camera.unrotate(Vec3::new(0.0, 0.0, 500.0));
        assert!(camera.project(away, 600.0).unwrap().scale < center.scale);
    }

    #[test]
    fn points_behind_the_camera_are_dropped() {
        let camera = Camera::default();
        let behind = camera.unrotate(Vec3::new(0.0, 0.0, -camera.distance - 10.0));
        assert!(camera.project(behind, 600.0).is_none());
    }

    #[test]
    fn fit_keeps_every_point_inside_the_viewport() {
        let points: Vec<Vec3> = (0..40)
            .map(|i| {
                let i = i as f32;
                Vec3::new(i * 150.0, (i * 1.7).sin() * 900.0, (i * 0.9).cos() * 700.0)
            })
            .collect();
        for (yaw, pitch) in [(0.0, 0.0), (1.4, 0.9), (-2.5, -1.2)] {
            let mut camera = Camera {
                yaw,
                pitch,
                ..Camera::default()
            };
            camera.fit(&points, (100.0, 20.0), 800.0, 500.0);
            for &p in &points {
                let s = camera.project(p, 500.0).expect("visible");
                assert!(s.x.abs() <= 400.5 && s.y.abs() <= 250.5, "{s:?}");
            }
        }
    }

    #[test]
    fn panning_follows_the_pointer() {
        let mut camera = Camera::default();
        let point = camera.target;
        camera.pan(50.0, -20.0, 600.0);
        let moved = camera.project(point, 600.0).unwrap();
        assert!((moved.x - 50.0).abs() < 0.5 && (moved.y + 20.0).abs() < 0.5);
    }
}
