//! Clean-room closed-loop profile detector for parametric 2D sketches.
//!
//! Prepares validated closed profiles (area, perimeter, winding, ordered segments)
//! directly consumable by `Extrude` / `Revolve` in Stage 3C.

use dc_math::tolerance::{AREA_EPS_MM2, MERGE_TOL_MM};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

pub type SketchEntityId = u32;
pub type SketchPointId = u32;

/// Geometric sketch primitive referencing vertex/point IDs inside a sketch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SketchPrimitive2D {
    Line {
        id: SketchEntityId,
        a: SketchPointId,
        b: SketchPointId,
    },
    Circle {
        id: SketchEntityId,
        center: SketchPointId,
        circle_var: u32,
        radius_mm: f64,
    },
    Arc {
        id: SketchEntityId,
        center: SketchPointId,
        a: SketchPointId,
        b: SketchPointId,
        circle_var: u32,
        radius_mm: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopWinding {
    Ccw,
    Cw,
}

/// Detected closed profile ready for Stage 3C `Extrude` / `Revolve`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClosedLoop {
    pub segment_ids: Vec<SketchEntityId>,
    pub point_ids: Vec<SketchPointId>,
    pub signed_area_mm2: f64,
    pub perimeter_mm: f64,
    pub winding: LoopWinding,
    pub is_circle: bool,
}

/// Detect closed profiles inside a sketch (both standalone circles and
/// closed chains of line/arc segments).
///
/// Endpoints within `max(MERGE_TOL_MM, merge_tol_mm)` are treated as coincident.
pub fn detect_closed_loops(
    points: &BTreeMap<SketchPointId, (f64, f64)>,
    entities: &[SketchPrimitive2D],
    merge_tol_mm: f64,
) -> Vec<ClosedLoop> {
    let tol = merge_tol_mm.max(MERGE_TOL_MM);
    let mut loops = Vec::new();

    // 1. Standalone circles are always closed profiles.
    for ent in entities {
        if let SketchPrimitive2D::Circle {
            id,
            center,
            radius_mm,
            ..
        } = ent
        {
            if radius_mm.is_finite() && *radius_mm > 0.0 && points.contains_key(center) {
                loops.push(ClosedLoop {
                    segment_ids: vec![*id],
                    point_ids: vec![*center],
                    signed_area_mm2: PI * radius_mm * radius_mm,
                    perimeter_mm: 2.0 * PI * radius_mm,
                    winding: LoopWinding::Ccw,
                    is_circle: true,
                });
            }
        }
    }

    // 2. Cluster coincident points into canonical graph vertices.
    let mut canonical: BTreeMap<SketchPointId, usize> = BTreeMap::new();
    let mut node_coords: Vec<(f64, f64)> = Vec::new();
    let mut node_rep_id: Vec<SketchPointId> = Vec::new();

    for (&pid, &(px, py)) in points {
        if !px.is_finite() || !py.is_finite() {
            continue;
        }
        let mut found = None;
        for (idx, &(nx, ny)) in node_coords.iter().enumerate() {
            if (px - nx).hypot(py - ny) <= tol {
                found = Some(idx);
                break;
            }
        }
        let cid = match found {
            Some(idx) => idx,
            None => {
                let idx = node_coords.len();
                node_coords.push((px, py));
                node_rep_id.push(pid);
                idx
            }
        };
        canonical.insert(pid, cid);
    }

    let mut edges: Vec<Edge> = Vec::new();
    let mut adj: BTreeMap<usize, Vec<usize>> = BTreeMap::new();

    for ent in entities {
        let (ent_id, a, b, arc_r) = match ent {
            SketchPrimitive2D::Line { id, a, b } => (*id, *a, *b, None),
            SketchPrimitive2D::Arc {
                id,
                a,
                b,
                radius_mm,
                ..
            } => (*id, *a, *b, Some(*radius_mm)),
            SketchPrimitive2D::Circle { .. } => continue,
        };
        let (Some(&u), Some(&v)) = (canonical.get(&a), canonical.get(&b)) else {
            continue;
        };
        if u == v {
            continue;
        }
        let (ux, uy) = node_coords[u];
        let (vx, vy) = node_coords[v];
        let chord = (vx - ux).hypot(vy - uy);
        let len = match arc_r {
            Some(r) if r.is_finite() && r > chord * 0.5 && chord > MERGE_TOL_MM => {
                2.0 * r * (chord / (2.0 * r)).clamp(-1.0, 1.0).asin()
            }
            _ => chord,
        };
        let eidx = edges.len();
        edges.push(Edge { ent_id, u, v, len });
        adj.entry(u).or_default().push(eidx);
        adj.entry(v).or_default().push(eidx);
    }

    // 3. Extract minimal simple cycles (each edge belongs to at most 2 faces; cap at 64 loops).
    let mut seen_signatures: BTreeSet<Vec<SketchEntityId>> = BTreeSet::new();
    let mut node_order: Vec<usize> = adj.keys().copied().collect();
    node_order.sort_unstable();

    for start in node_order {
        if loops.len() >= 64 {
            break;
        }
        let neighbors = adj.get(&start).cloned().unwrap_or_default();
        for start_edge in neighbors {
            let e = &edges[start_edge];
            let next_node = if e.u == start { e.v } else { e.u };
            let mut path_nodes = vec![start, next_node];
            let mut path_edges = vec![start_edge];
            let mut visited_nodes: BTreeSet<usize> = BTreeSet::new();
            visited_nodes.insert(next_node);

            dfs_find_cycle(
                start,
                next_node,
                &edges,
                &adj,
                &mut path_nodes,
                &mut path_edges,
                &mut visited_nodes,
                &mut seen_signatures,
                &node_coords,
                &node_rep_id,
                &mut loops,
                16,
            );
        }
    }

    loops
}

struct Edge {
    ent_id: SketchEntityId,
    u: usize,
    v: usize,
    len: f64,
}

#[allow(clippy::too_many_arguments)]
fn dfs_find_cycle(
    start: usize,
    cur: usize,
    edges: &[Edge],
    adj: &BTreeMap<usize, Vec<usize>>,
    path_nodes: &mut Vec<usize>,
    path_edges: &mut Vec<usize>,
    visited_nodes: &mut BTreeSet<usize>,
    seen_signatures: &mut BTreeSet<Vec<SketchEntityId>>,
    node_coords: &[(f64, f64)],
    node_rep_id: &[SketchPointId],
    loops: &mut Vec<ClosedLoop>,
    max_depth: usize,
) {
    if loops.len() >= 64 || path_edges.len() >= max_depth {
        return;
    }
    let Some(inc) = adj.get(&cur) else {
        return;
    };
    for &eidx in inc {
        if path_edges.contains(&eidx) {
            continue;
        }
        let e = &edges[eidx];
        let next = if e.u == cur { e.v } else { e.u };
        if next == start && path_edges.len() >= 2 {
            let mut seg_ids: Vec<SketchEntityId> =
                path_edges.iter().map(|&i| edges[i].ent_id).collect();
            seg_ids.push(e.ent_id);
            let mut sig = seg_ids.clone();
            sig.sort_unstable();
            if seen_signatures.insert(sig) {
                let mut area2 = 0.0_f64;
                let mut perim = e.len;
                for &i in path_edges.iter() {
                    perim += edges[i].len;
                }
                let n = path_nodes.len();
                for i in 0..n {
                    let (x0, y0) = node_coords[path_nodes[i]];
                    let (x1, y1) = node_coords[path_nodes[(i + 1) % n]];
                    area2 += x0 * y1 - x1 * y0;
                }
                let signed_area = area2 * 0.5;
                if signed_area.abs() > AREA_EPS_MM2 {
                    let winding = if signed_area >= 0.0 {
                        LoopWinding::Ccw
                    } else {
                        LoopWinding::Cw
                    };
                    loops.push(ClosedLoop {
                        segment_ids: seg_ids,
                        point_ids: path_nodes.iter().map(|&c| node_rep_id[c]).collect(),
                        signed_area_mm2: signed_area,
                        perimeter_mm: perim,
                        winding,
                        is_circle: false,
                    });
                }
            }
            continue;
        }
        if next < start || visited_nodes.contains(&next) {
            continue;
        }
        visited_nodes.insert(next);
        path_nodes.push(next);
        path_edges.push(eidx);
        dfs_find_cycle(
            start,
            next,
            edges,
            adj,
            path_nodes,
            path_edges,
            visited_nodes,
            seen_signatures,
            node_coords,
            node_rep_id,
            loops,
            max_depth,
        );
        path_edges.pop();
        path_nodes.pop();
        visited_nodes.remove(&next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_loop_detector_finds_rect_circle_and_ignores_open_chain() {
        let mut pts = BTreeMap::new();
        pts.insert(1, (0.0, 0.0));
        pts.insert(2, (40.0, 0.0));
        pts.insert(3, (40.0, 20.0));
        pts.insert(4, (0.0, 20.0));
        // Separate open chain
        pts.insert(5, (80.0, 0.0));
        pts.insert(6, (90.0, 10.0));
        pts.insert(7, (100.0, 0.0));
        // Circle center
        pts.insert(8, (20.0, 10.0));

        let ents = vec![
            SketchPrimitive2D::Line { id: 1, a: 1, b: 2 },
            SketchPrimitive2D::Line { id: 2, a: 2, b: 3 },
            SketchPrimitive2D::Line { id: 3, a: 3, b: 4 },
            SketchPrimitive2D::Line { id: 4, a: 4, b: 1 },
            SketchPrimitive2D::Line { id: 5, a: 5, b: 6 },
            SketchPrimitive2D::Line { id: 6, a: 6, b: 7 },
            SketchPrimitive2D::Circle {
                id: 7,
                center: 8,
                circle_var: 1,
                radius_mm: 5.0,
            },
        ];

        let loops = detect_closed_loops(&pts, &ents, 1e-3);
        assert_eq!(loops.len(), 2, "expected circle + rectangle, got {loops:?}");
        let cir = loops.iter().find(|l| l.is_circle);
        assert!(cir.is_some());
        if let Some(c) = cir {
            assert!((c.signed_area_mm2 - PI * 25.0).abs() < 1e-6);
        }
        let rect = loops.iter().find(|l| !l.is_circle);
        assert!(rect.is_some());
        if let Some(r) = rect {
            assert_eq!(r.segment_ids.len(), 4);
            assert!((r.signed_area_mm2.abs() - 800.0).abs() < 1e-6);
            assert!((r.perimeter_mm - 120.0).abs() < 1e-6);
        }
    }
}
