//! Orthogonal routing of reference lines.
//!
//! * [`route_around`]: automatic routing that avoids tables. Builds a sparse
//!   grid from the edges of nearby tables (expanded by a margin) and runs
//!   Dijkstra with a penalty per bend, from candidate ports on every side of
//!   the child table to candidate ports of the parent table.
//! * [`route_manual`]: user-routed lines. The user's waypoints are kept and
//!   the ends re-attach orthogonally to the tables, so moving a table keeps a
//!   clean line.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::geom::{Point, Rect};

/// Clearance kept between lines and tables.
pub const MARGIN: f32 = 14.0;
/// Extra cost of a bend, in diagram units: prefers simple routes.
const BEND_COST: f32 = 40.0;
/// Spacing of parallel references between the same tables.
pub const SLOT_SPACING: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    /// Lines leave/enter this side horizontally.
    fn horizontal(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

#[derive(Debug, Clone, Copy)]
struct Port {
    /// Point on the table border.
    at: Point,
    /// Point at `MARGIN` outside the border, where routing starts.
    stub: Point,
    side: Side,
}

fn overlap_center(a0: f32, a1: f32, b0: f32, b1: f32) -> Option<f32> {
    let lo = a0.max(b0);
    let hi = a1.min(b1);
    (hi - lo >= 2.0 * MARGIN).then_some((lo + hi) / 2.0)
}

/// Candidate connection points of `r`, given the table at the other end.
fn ports(r: &Rect, other: &Rect, slot: f32) -> Vec<Port> {
    let off = slot * SLOT_SPACING;
    let clamp_x = |x: f32| x.clamp(r.x + 6.0, (r.x + r.w - 6.0).max(r.x + 6.0));
    let clamp_y = |y: f32| y.clamp(r.y + 6.0, (r.y + r.h - 6.0).max(r.y + 6.0));
    let mut xs = vec![clamp_x(r.center().x + off)];
    if let Some(c) = overlap_center(r.x, r.x + r.w, other.x, other.x + other.w) {
        xs.push(clamp_x(c + off));
    }
    let mut ys = vec![clamp_y(r.center().y + off)];
    if let Some(c) = overlap_center(r.y, r.y + r.h, other.y, other.y + other.h) {
        ys.push(clamp_y(c + off));
    }
    let mut v = Vec::new();
    for &x in &xs {
        v.push(Port { at: Point::new(x, r.y), stub: Point::new(x, r.y - MARGIN), side: Side::Top });
        v.push(Port { at: Point::new(x, r.y + r.h), stub: Point::new(x, r.y + r.h + MARGIN), side: Side::Bottom });
    }
    for &y in &ys {
        v.push(Port { at: Point::new(r.x, y), stub: Point::new(r.x - MARGIN, y), side: Side::Left });
        v.push(Port { at: Point::new(r.x + r.w, y), stub: Point::new(r.x + r.w + MARGIN, y), side: Side::Right });
    }
    v
}

/// Strictly inside (borders are free to walk along).
fn inside(r: &Rect, p: Point) -> bool {
    p.x > r.x + 0.01 && p.x < r.x + r.w - 0.01 && p.y > r.y + 0.01 && p.y < r.y + r.h - 0.01
}

fn h_blocked(obs: &[Rect], y: f32, x0: f32, x1: f32) -> bool {
    obs.iter().any(|r| y > r.y + 0.01 && y < r.y + r.h - 0.01 && x0 < r.x + r.w - 0.01 && x1 > r.x + 0.01)
}

fn v_blocked(obs: &[Rect], x: f32, y0: f32, y1: f32) -> bool {
    obs.iter().any(|r| x > r.x + 0.01 && x < r.x + r.w - 0.01 && y0 < r.y + r.h - 0.01 && y1 > r.y + 0.01)
}

/// Sorted unique coordinates, plus the midpoints between neighbours (so that
/// lines can run in the middle of the channels between tables).
fn axis(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    let mids: Vec<f32> = v.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
    v.extend(mids);
    v.sort_by(f32::total_cmp);
    v.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    v
}

fn index_of(v: &[f32], x: f32) -> Option<usize> {
    let i = v.partition_point(|a| *a < x - 0.01);
    (i < v.len() && (v[i] - x).abs() < 0.02).then_some(i)
}

#[derive(Clone, Copy, PartialEq)]
struct State {
    cost: f32,
    node: usize,
}
impl Eq for State {}
impl Ord for State {
    fn cmp(&self, o: &Self) -> Ordering {
        o.cost.total_cmp(&self.cost).then_with(|| self.node.cmp(&o.node))
    }
}
impl PartialOrd for State {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Removes duplicate points and middle points of straight runs.
pub fn simplify(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        if out.last().is_some_and(|q| q.dist(p) < 0.01) {
            continue;
        }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let collinear = ((a.x - b.x).abs() < 0.01 && (b.x - p.x).abs() < 0.01)
                || ((a.y - b.y).abs() < 0.01 && (b.y - p.y).abs() < 0.01);
            if collinear {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// Routes an orthogonal line from `child` to `parent` around `obstacles`
/// (the other tables). Returns `None` when no route exists (e.g. the two
/// tables overlap).
pub fn route_around(child: &Rect, parent: &Rect, obstacles: &[Rect], slot: f32) -> Option<Vec<Point>> {
    let local = nearby_obstacles(child, parent, obstacles);
    route_with(child, parent, &local, slot).or_else(|| {
        if local.len() < obstacles.len() {
            route_with(child, parent, obstacles, slot)
        } else {
            None
        }
    })
}

/// Obstacles close enough to the two tables to influence a route.
pub fn nearby_obstacles(child: &Rect, parent: &Rect, obstacles: &[Rect]) -> Vec<Rect> {
    let near = child.union(parent).expand(4.0 * MARGIN + 60.0);
    obstacles.iter().copied().filter(|o| o.expand(MARGIN).intersects(&near)).collect()
}

fn route_with(child: &Rect, parent: &Rect, others: &[Rect], slot: f32) -> Option<Vec<Point>> {
    let mut obs: Vec<Rect> = others.iter().map(|r| r.expand(MARGIN)).collect();
    obs.push(child.expand(MARGIN));
    obs.push(parent.expand(MARGIN));

    let src = ports(child, parent, slot);
    let dst = ports(parent, child, slot);

    let region = obs.iter().fold(child.union(parent), |a, r| a.union(r)).expand(MARGIN);
    let mut xs = vec![region.x, region.x + region.w];
    let mut ys = vec![region.y, region.y + region.h];
    for r in &obs {
        xs.extend([r.x, r.x + r.w]);
        ys.extend([r.y, r.y + r.h]);
    }
    for p in src.iter().chain(dst.iter()) {
        xs.push(p.stub.x);
        ys.push(p.stub.y);
    }
    let xs = axis(xs);
    let ys = axis(ys);
    let (nx, ny) = (xs.len(), ys.len());
    let valid: Vec<bool> = (0..nx * ny).map(|k| !obs.iter().any(|r| inside(r, Point::new(xs[k / ny], ys[k % ny])))).collect();

    // State = node * 2 + direction (0 = moving horizontally, 1 = vertically).
    let n_states = nx * ny * 2;
    let mut dist = vec![f32::INFINITY; n_states];
    let mut prev = vec![usize::MAX; n_states];
    let mut heap = BinaryHeap::new();
    let node_of = |p: Point| Some(index_of(&xs, p.x)? * ny + index_of(&ys, p.y)?);

    for p in &src {
        let Some(n) = node_of(p.stub) else { continue };
        if !valid[n] {
            continue;
        }
        let s = n * 2 + usize::from(!p.side.horizontal());
        dist[s] = 0.0;
        heap.push(State { cost: 0.0, node: s });
    }

    while let Some(State { cost, node: s }) = heap.pop() {
        if cost > dist[s] {
            continue;
        }
        let n = s / 2;
        let dir = s % 2;
        let (i, j) = (n / ny, n % ny);
        let mut relax = |ni: usize, nj: usize, ndir: usize, len: f32, heap: &mut BinaryHeap<State>| {
            let nn = ni * ny + nj;
            if !valid[nn] {
                return;
            }
            let c = cost + len + if ndir != dir { BEND_COST } else { 0.0 };
            let ns = nn * 2 + ndir;
            if c < dist[ns] {
                dist[ns] = c;
                prev[ns] = s;
                heap.push(State { cost: c, node: ns });
            }
        };
        let (x, y) = (xs[i], ys[j]);
        if i + 1 < nx && !h_blocked(&obs, y, x, xs[i + 1]) {
            relax(i + 1, j, 0, xs[i + 1] - x, &mut heap);
        }
        if i > 0 && !h_blocked(&obs, y, xs[i - 1], x) {
            relax(i - 1, j, 0, x - xs[i - 1], &mut heap);
        }
        if j + 1 < ny && !v_blocked(&obs, x, y, ys[j + 1]) {
            relax(i, j + 1, 1, ys[j + 1] - y, &mut heap);
        }
        if j > 0 && !v_blocked(&obs, x, ys[j - 1], y) {
            relax(i, j - 1, 1, y - ys[j - 1], &mut heap);
        }
    }

    // Best arrival: entering the parent's port perpendicular to its side.
    let mut best: Option<(f32, usize, Port)> = None;
    for p in &dst {
        let Some(n) = node_of(p.stub) else { continue };
        for dir in 0..2 {
            let s = n * 2 + dir;
            let need = usize::from(!p.side.horizontal());
            let c = dist[s] + if dir != need { BEND_COST } else { 0.0 };
            if c.is_finite() && best.as_ref().is_none_or(|b| c < b.0) {
                best = Some((c, s, *p));
            }
        }
    }
    let (_, mut s, end) = best?;
    let mut nodes = Vec::new();
    loop {
        let n = s / 2;
        nodes.push(Point::new(xs[n / ny], ys[n % ny]));
        if prev[s] == usize::MAX {
            break;
        }
        s = prev[s];
    }
    nodes.reverse();
    let first = nodes[0];
    let start = src.iter().find(|p| p.stub.dist(first) < 0.05)?;
    let mut pts = vec![start.at];
    pts.extend(nodes);
    pts.push(end.at);
    Some(simplify(pts))
}

/// Orthogonal connection from the border of `r` towards `p` (outside `r`):
/// the border point, plus a bend when `p` is diagonal from the table.
/// `next` is the point that follows `p` on the way out: the last stretch
/// reaches `p` perpendicular to `p → next`, so the line never doubles back.
/// The returned points go from the border towards `p` (excluding `p`).
pub fn attach(r: &Rect, p: Point, next: Point) -> Vec<Point> {
    if r.contains(p) {
        return vec![r.boundary_towards(p)];
    }
    let in_x = p.x >= r.x && p.x <= r.x + r.w;
    let in_y = p.y >= r.y && p.y <= r.y + r.h;
    let clamp_x = |x: f32| x.clamp(r.x + 6.0, (r.x + r.w - 6.0).max(r.x + 6.0));
    let clamp_y = |y: f32| y.clamp(r.y + 6.0, (r.y + r.h - 6.0).max(r.y + 6.0));
    let edge_y = if p.y < r.y { r.y } else { r.y + r.h };
    let edge_x = if p.x < r.x { r.x } else { r.x + r.w };
    if in_x {
        vec![Point::new(p.x, edge_y)]
    } else if in_y {
        vec![Point::new(edge_x, p.y)]
    } else if (next.x - p.x).abs() < (next.y - p.y).abs() {
        // `p → next` is vertical: arrive at `p` horizontally.
        let x = clamp_x(p.x);
        vec![Point::new(x, edge_y), Point::new(x, p.y)]
    } else {
        // `p → next` is horizontal: arrive at `p` vertically.
        let y = clamp_y(p.y);
        vec![Point::new(edge_x, y), Point::new(p.x, y)]
    }
}

/// Route through user waypoints, attached orthogonally to both tables.
pub fn route_manual(child: &Rect, parent: &Rect, waypoints: &[Point]) -> Vec<Point> {
    let n = waypoints.len();
    let (first, last) = (waypoints[0], waypoints[n - 1]);
    let after_first = if n > 1 { waypoints[1] } else { parent.center() };
    let before_last = if n > 1 { waypoints[n - 2] } else { child.center() };
    let mut pts = attach(child, first, after_first);
    pts.extend_from_slice(waypoints);
    let mut end = attach(parent, last, before_last);
    end.reverse();
    pts.extend(end);
    simplify(pts)
}

/// Index of the segment of `route` closest to `p`.
pub fn nearest_segment(route: &[Point], p: Point) -> usize {
    route
        .windows(2)
        .enumerate()
        .map(|(i, w)| (i, crate::geom::dist_to_segment(p, w[0], w[1])))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(0, |x| x.0)
}

/// Whether segment `seg` of `route` is (mostly) horizontal.
pub fn segment_is_horizontal(route: &[Point], seg: usize) -> bool {
    let (a, b) = (route[seg], route[seg + 1]);
    (b.y - a.y).abs() <= (b.x - a.x).abs()
}

/// New waypoints after dragging segment `seg` of an orthogonal `route` by
/// `delta`. The segment moves perpendicular to itself (like PowerDesigner),
/// its neighbours stretch, and the ends stay attached to the tables.
pub fn drag_segment(route: &[Point], seg: usize, delta: Point, snap: impl Fn(f32) -> f32) -> Vec<Point> {
    let n = route.len() - 1;
    let horizontal = segment_is_horizontal(route, seg);
    let mv = |q: Point| {
        if horizontal {
            Point::new(q.x, snap(q.y + delta.y))
        } else {
            Point::new(snap(q.x + delta.x), q.y)
        }
    };
    if n == 1 {
        // A single straight segment: move its middle part, keeping the ends.
        let d = route[1].sub(route[0]);
        return vec![mv(route[0].add(d.scale(1.0 / 3.0))), mv(route[0].add(d.scale(2.0 / 3.0)))];
    }
    let mut w = route[1..n].to_vec();
    for k in [seg, seg + 1] {
        if (1..n).contains(&k) {
            w[k - 1] = mv(w[k - 1]);
        }
    }
    w
}

/// New waypoints after dragging a straight (non-orthogonal) `route` from
/// `press` to `to`: moves the bend under the pointer, or inserts one.
pub fn drag_free(route: &[Point], seg: usize, press: Point, to: Point, tolerance: f32) -> Vec<Point> {
    let n = route.len() - 1;
    let mut w = route[1..n].to_vec();
    let d = to.sub(press);
    match (1..n).find(|&k| route[k].dist(press) <= tolerance) {
        Some(k) => w[k - 1] = route[k].add(d),
        None => w.insert(seg.min(w.len()), to),
    }
    w
}

/// True when every segment is horizontal or vertical.
pub fn is_orthogonal(pts: &[Point]) -> bool {
    pts.windows(2).all(|w| (w[0].x - w[1].x).abs() < 0.01 || (w[0].y - w[1].y).abs() < 0.01)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crosses(pts: &[Point], r: &Rect) -> bool {
        // Sample each segment; good enough for axis-aligned segments.
        pts.windows(2).any(|w| {
            (0..=50).any(|k| {
                let t = k as f32 / 50.0;
                inside(r, w[0].add(w[1].sub(w[0]).scale(t)))
            })
        })
    }

    #[test]
    fn straight_when_facing() {
        let a = Rect::new(0.0, 0.0, 100.0, 60.0);
        let b = Rect::new(300.0, 0.0, 100.0, 60.0);
        let r = route_around(&a, &b, &[], 0.0).unwrap();
        assert_eq!(r, vec![Point::new(100.0, 30.0), Point::new(300.0, 30.0)]);
    }

    #[test]
    fn avoids_a_table_in_between() {
        let a = Rect::new(0.0, 0.0, 100.0, 60.0);
        let b = Rect::new(400.0, 0.0, 100.0, 60.0);
        let wall = Rect::new(200.0, -40.0, 80.0, 140.0);
        let r = route_around(&a, &b, &[wall], 0.0).unwrap();
        assert!(is_orthogonal(&r), "{r:?}");
        assert!(!crosses(&r, &wall), "{r:?}");
        assert!(!crosses(&r, &a) && !crosses(&r, &b), "{r:?}");
        // Starts on the child border and ends on the parent border.
        assert!(a.expand(0.01).contains(r[0]) && !inside(&a, r[0]));
        let end = *r.last().unwrap();
        assert!(b.expand(0.01).contains(end) && !inside(&b, end));
    }

    #[test]
    fn diagonal_uses_few_bends() {
        let a = Rect::new(0.0, 0.0, 100.0, 60.0);
        let b = Rect::new(400.0, 300.0, 100.0, 60.0);
        let r = route_around(&a, &b, &[], 0.0).unwrap();
        assert!(is_orthogonal(&r));
        assert!(r.len() <= 4, "{r:?}");
    }

    #[test]
    fn manual_route_reattaches() {
        let a = Rect::new(0.0, 0.0, 100.0, 60.0);
        let b = Rect::new(0.0, 300.0, 100.0, 60.0);
        // A detour to the right.
        let w = [Point::new(160.0, 30.0), Point::new(160.0, 330.0)];
        let r = route_manual(&a, &b, &w);
        assert_eq!(
            r,
            vec![Point::new(100.0, 30.0), Point::new(160.0, 30.0), Point::new(160.0, 330.0), Point::new(100.0, 330.0)]
        );
        // Moving the parent keeps the route orthogonal.
        let b2 = Rect::new(300.0, 500.0, 100.0, 60.0);
        assert!(is_orthogonal(&route_manual(&a, &b2, &w)));
    }

    #[test]
    fn dragging_segments() {
        let a = Rect::new(0.0, 0.0, 100.0, 60.0);
        let b = Rect::new(300.0, 0.0, 100.0, 60.0);
        let id = |v: f32| v;
        // Straight horizontal line dragged down: still straight, lower.
        let route = route_around(&a, &b, &[], 0.0).unwrap();
        let w = drag_segment(&route, 0, Point::new(50.0, 15.0), id);
        let r = route_manual(&a, &b, &w);
        assert_eq!(r, vec![Point::new(100.0, 45.0), Point::new(300.0, 45.0)]);
        // Dragged far below both tables: becomes a U-shaped detour.
        let w = drag_segment(&route, 0, Point::new(0.0, 170.0), id);
        let r = route_manual(&a, &b, &w);
        assert!(is_orthogonal(&r), "{r:?}");
        assert!(r.iter().any(|p| p.y >= 200.0), "{r:?}");
        // Middle segment of a Z route moves sideways.
        let c = Rect::new(300.0, 300.0, 100.0, 60.0);
        let z = vec![Point::new(100.0, 30.0), Point::new(200.0, 30.0), Point::new(200.0, 330.0), Point::new(300.0, 330.0)];
        let w = drag_segment(&z, 1, Point::new(40.0, 999.0), |v| (v / 10.0).round() * 10.0);
        assert_eq!(w, vec![Point::new(240.0, 30.0), Point::new(240.0, 330.0)]);
        assert!(is_orthogonal(&route_manual(&a, &c, &w)));
    }

    #[test]
    fn dragging_free_lines() {
        let route = vec![Point::new(0.0, 0.0), Point::new(100.0, 100.0)];
        let w = drag_free(&route, 0, Point::new(50.0, 50.0), Point::new(80.0, 20.0), 5.0);
        assert_eq!(w, vec![Point::new(80.0, 20.0)]);
        let route = vec![Point::new(0.0, 0.0), Point::new(80.0, 20.0), Point::new(100.0, 100.0)];
        let w = drag_free(&route, 0, Point::new(81.0, 21.0), Point::new(91.0, 11.0), 5.0);
        assert_eq!(w, vec![Point::new(90.0, 10.0)]);
    }

    #[test]
    fn performance_many_tables() {
        // 10x10 grid of tables, each linked to its right and bottom neighbours.
        let rects: Vec<Rect> = (0..100)
            .map(|i| Rect::new((i % 10) as f32 * 260.0, (i / 10) as f32 * 220.0, 160.0, 120.0))
            .collect();
        let t = std::time::Instant::now();
        let mut n = 0;
        for i in 0..100 {
            for j in [i + 1, i + 10] {
                if j < 100 && (j != i + 1 || i % 10 != 9) {
                    let others: Vec<Rect> =
                        rects.iter().enumerate().filter(|(k, _)| *k != i && *k != j).map(|(_, r)| *r).collect();
                    assert!(route_around(&rects[i], &rects[j], &others, 0.0).is_some());
                    n += 1;
                }
            }
        }
        eprintln!("{n} routes in {:?}", t.elapsed());
    }
}
