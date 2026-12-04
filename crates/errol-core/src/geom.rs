//! Minimal 2D geometry, independent from any GUI library.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[allow(clippy::should_implement_trait)] // `add`/`sub` read well and avoid operator ambiguity
impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Point { x, y }
    }
    pub fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }
    pub fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
    pub fn scale(self, s: f32) -> Point {
        Point::new(self.x * s, self.y * s)
    }
    pub fn len(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }
    pub fn dist(self, o: Point) -> f32 {
        self.sub(o).len()
    }
    pub fn normalized(self) -> Point {
        let l = self.len();
        if l < 1e-6 {
            Point::new(0.0, 0.0)
        } else {
            self.scale(1.0 / l)
        }
    }
    /// Perpendicular vector (rotated 90° counter-clockwise in screen coords).
    pub fn perp(self) -> Point {
        Point::new(-self.y, self.x)
    }
    pub fn snap(self, grid: f32) -> Point {
        if grid <= 0.0 {
            return self;
        }
        Point::new((self.x / grid).round() * grid, (self.y / grid).round() * grid)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn from_points(a: Point, b: Point) -> Self {
        Rect::new(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs())
    }
    pub fn min(&self) -> Point {
        Point::new(self.x, self.y)
    }
    pub fn max(&self) -> Point {
        Point::new(self.x + self.w, self.y + self.h)
    }
    pub fn center(&self) -> Point {
        Point::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    /// True if `o` is completely inside `self`.
    pub fn contains_rect(&self, o: &Rect) -> bool {
        o.x >= self.x && o.y >= self.y && o.x + o.w <= self.x + self.w && o.y + o.h <= self.y + self.h
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }
    pub fn expand(&self, m: f32) -> Rect {
        Rect::new(self.x - m, self.y - m, self.w + 2.0 * m, self.h + 2.0 * m)
    }
    pub fn translate(&self, d: Point) -> Rect {
        Rect::new(self.x + d.x, self.y + d.y, self.w, self.h)
    }

    /// Point where the segment from the rect center towards `target` leaves the rect.
    pub fn boundary_towards(&self, target: Point) -> Point {
        let c = self.center();
        let d = target.sub(c);
        if d.x.abs() < 1e-6 && d.y.abs() < 1e-6 {
            return c;
        }
        let hw = self.w / 2.0;
        let hh = self.h / 2.0;
        let tx = if d.x.abs() > 1e-6 { hw / d.x.abs() } else { f32::INFINITY };
        let ty = if d.y.abs() > 1e-6 { hh / d.y.abs() } else { f32::INFINITY };
        let t = tx.min(ty);
        c.add(d.scale(t))
    }
}

/// Distance from `p` to the segment `a`-`b`.
pub fn dist_to_segment(p: Point, a: Point, b: Point) -> f32 {
    let ab = b.sub(a);
    let l2 = ab.x * ab.x + ab.y * ab.y;
    if l2 < 1e-9 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l2).clamp(0.0, 1.0);
    p.dist(a.add(ab.scale(t)))
}

/// Distance from `p` to a polyline.
pub fn dist_to_polyline(p: Point, pts: &[Point]) -> f32 {
    pts.windows(2).map(|w| dist_to_segment(p, w[0], w[1])).fold(f32::INFINITY, f32::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_hits_edges() {
        let r = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(r.boundary_towards(Point::new(200.0, 25.0)), Point::new(100.0, 25.0));
        assert_eq!(r.boundary_towards(Point::new(50.0, -100.0)), Point::new(50.0, 0.0));
    }

    #[test]
    fn segment_distance() {
        let d = dist_to_segment(Point::new(5.0, 5.0), Point::new(0.0, 0.0), Point::new(10.0, 0.0));
        assert!((d - 5.0).abs() < 1e-5);
    }
}
