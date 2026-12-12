//! Changing objects: moving, scaling, recomputing bounding boxes, and
//! building new paths for the drawing tools.

use crate::drawfile::{Bbox, Element, FontTable, Object, Opaque, Path, Point, Text};
use crate::render::Typeface;
use crate::text;

/// Bézier control distance for a quarter circle of radius 1.
const KAPPA: f64 = 0.552_284_75;

/// Moves an object by `dx, dy` draw units.
pub fn translate(object: &mut Object, dx: i32, dy: i32) {
    let shift = |p: Point| Point::new(p.x + dx, p.y + dy);
    match object {
        Object::FontTable(_) => {}
        Object::Path(p) => {
            p.bbox = p.bbox.offset(dx, dy);
            p.elements.iter_mut().for_each(|e| *e = e.map(shift));
        }
        Object::Text(t) => {
            t.bbox = t.bbox.offset(dx, dy);
            t.origin = shift(t.origin);
        }
        Object::Group(g) => {
            g.bbox = g.bbox.offset(dx, dy);
            g.objects.iter_mut().for_each(|o| translate(o, dx, dy));
        }
        Object::Tagged(t) => {
            t.bbox = t.bbox.offset(dx, dy);
            translate(&mut t.object, dx, dy);
        }
        Object::Opaque(o) => translate_opaque(o, dx, dy),
    }
}

/// Opaque objects keep positions in their data too: the matrix of
/// transformed sprites and JPEGs, the column boxes of text areas.
fn translate_opaque(o: &mut Opaque, dx: i32, dy: i32) {
    o.bbox = o.bbox.offset(dx, dy);
    let at = match o.kind {
        13 => vec![16],
        16 => vec![32],
        9 => text_area_columns(&o.data),
        _ => Vec::new(),
    };
    for offset in at {
        add_word(&mut o.data, offset, dx);
        add_word(&mut o.data, offset + 4, dy);
        if o.kind == 9 {
            add_word(&mut o.data, offset + 8, dx);
            add_word(&mut o.data, offset + 12, dy);
        }
    }
}

/// Offsets of the bounding boxes of a text area's columns.
fn text_area_columns(data: &[u8]) -> Vec<usize> {
    let mut boxes = Vec::new();
    let mut at = 0;
    while let Some(kind) = word(data, at) {
        if kind != 10 {
            break;
        }
        boxes.push(at + 8);
        at += 24;
    }
    boxes
}

fn word(data: &[u8], at: usize) -> Option<i32> {
    let b = data.get(at..at + 4)?;
    Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn add_word(data: &mut [u8], at: usize, delta: i32) {
    if let Some(v) = word(data, at) {
        data[at..at + 4].copy_from_slice(&(v + delta).to_le_bytes());
    }
}

/// A scaling about `anchor` by `sx, sy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub anchor: Point,
    pub sx: f64,
    pub sy: f64,
}

impl Scale {
    fn point(&self, p: Point) -> Point {
        let f = |v: i32, a: i32, s: f64| a + (f64::from(v - a) * s).round() as i32;
        Point::new(
            f(p.x, self.anchor.x, self.sx),
            f(p.y, self.anchor.y, self.sy),
        )
    }

    fn bbox(&self, b: Bbox) -> Bbox {
        let (p, q) = (
            self.point(Point::new(b.x0, b.y0)),
            self.point(Point::new(b.x1, b.y1)),
        );
        Bbox::new(p.x.min(q.x), p.y.min(q.y), p.x.max(q.x), p.y.max(q.y))
    }
}

/// Scales paths, text, sprites and groups of them; bounding boxes are
/// left for [`rebox`].
pub fn scale(object: &mut Object, s: &Scale) {
    match object {
        Object::Path(p) => {
            p.elements
                .iter_mut()
                .for_each(|e| *e = e.map(|q| s.point(q)));
        }
        Object::Text(t) => {
            t.origin = s.point(t.origin);
            let size = |v: u32, f: f64| (f64::from(v) * f.abs()).round().max(1.0) as u32;
            t.size = (size(t.size.0, s.sx), size(t.size.1, s.sy));
        }
        Object::Group(g) => g.objects.iter_mut().for_each(|o| scale(o, s)),
        Object::Tagged(t) => scale(&mut t.object, s),
        Object::Opaque(o) if o.kind == 5 => o.bbox = s.bbox(o.bbox),
        Object::Opaque(_) | Object::FontTable(_) => {}
    }
}

/// Recomputes the bounding boxes of paths, text and groups.
pub fn rebox(object: &mut Object, typeface: &Typeface, table: Option<&FontTable>) {
    match object {
        Object::Path(p) => p.bbox = path_bbox(p),
        Object::Text(t) => t.bbox = text_bbox(t, typeface, table),
        Object::Group(g) => {
            g.objects.iter_mut().for_each(|o| rebox(o, typeface, table));
            g.bbox = union(&g.objects).unwrap_or(g.bbox);
        }
        Object::Tagged(t) => {
            rebox(&mut t.object, typeface, table);
            t.bbox = t.object.bbox().unwrap_or(t.bbox);
        }
        Object::Opaque(_) | Object::FontTable(_) => {}
    }
}

/// The box of a text object as laid out.
pub fn text_bbox(t: &Text, typeface: &Typeface, table: Option<&FontTable>) -> Bbox {
    text::shape(t, typeface.fonts, table, typeface.system).bbox
}

/// The box around a path's points, control points included, widened by
/// half the line width.
pub fn path_bbox(p: &Path) -> Bbox {
    let half = i32::try_from(p.width / 2).unwrap_or(i32::MAX / 4);
    let points: Vec<Point> = p.elements.iter().flat_map(Element::points).collect();
    let Some(first) = points.first() else {
        return p.bbox;
    };
    let b = points
        .iter()
        .fold(Bbox::new(first.x, first.y, first.x, first.y), |b, q| {
            b.union(Bbox::new(q.x, q.y, q.x, q.y))
        });
    Bbox::new(b.x0 - half, b.y0 - half, b.x1 + half, b.y1 + half)
}

/// The box around all objects that have one.
pub fn union(objects: &[Object]) -> Option<Bbox> {
    objects.iter().filter_map(Object::bbox).reduce(Bbox::union)
}

/// The topmost object whose box contains `p`, grown by `slop`.
pub fn object_at(objects: &[Object], p: Point, slop: i32) -> Option<usize> {
    objects.iter().rposition(|o| {
        selectable(o)
            && o.bbox().is_some_and(|b| {
                Bbox::new(b.x0 - slop, b.y0 - slop, b.x1 + slop, b.y1 + slop).contains(p)
            })
    })
}

/// Whether the user can select the object: not the font table or the
/// options object.
pub fn selectable(o: &Object) -> bool {
    !matches!(
        o,
        Object::FontTable(_) | Object::Opaque(Opaque { kind: 11, .. })
    )
}

/// Path elements for straight lines through `points`, closed if asked.
pub fn polyline(points: &[Point], closed: bool) -> Vec<Element> {
    let mut elements: Vec<Element> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            if i == 0 {
                Element::Move(p)
            } else {
                Element::Line(p)
            }
        })
        .collect();
    if closed {
        elements.push(Element::Close);
    }
    elements
}

/// A smooth curve through `points` (Catmull-Rom as Bézier segments).
pub fn smooth(points: &[Point], closed: bool) -> Vec<Element> {
    let n = points.len();
    if n < 3 {
        return polyline(points, closed);
    }
    let at = |i: isize| -> Point {
        if closed {
            points[i.rem_euclid(n as isize) as usize]
        } else {
            points[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let third = |a: Point, b: Point, c: Point, sign: i32| {
        Point::new(a.x + sign * (c.x - b.x) / 6, a.y + sign * (c.y - b.y) / 6)
    };
    let segments = if closed { n } else { n - 1 } as isize;
    let mut elements = vec![Element::Move(points[0])];
    for i in 0..segments {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        elements.push(Element::Curve(
            third(p1, p0, p2, 1),
            third(p2, p1, p3, -1),
            p2,
        ));
    }
    if closed {
        elements.push(Element::Close);
    }
    elements
}

/// A closed rectangle with corners `a` and `b`.
pub fn rectangle(a: Point, b: Point) -> Vec<Element> {
    polyline(&[a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)], true)
}

/// A closed ellipse inside the box with corners `a` and `b`.
pub fn ellipse(a: Point, b: Point) -> Vec<Element> {
    let (cx, cy) = (f64::from(a.x + b.x) / 2.0, f64::from(a.y + b.y) / 2.0);
    let (rx, ry) = (f64::from(b.x - a.x) / 2.0, f64::from(b.y - a.y) / 2.0);
    let p = |x: f64, y: f64| Point::new((cx + x).round() as i32, (cy + y).round() as i32);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    vec![
        Element::Move(p(rx, 0.0)),
        Element::Curve(p(rx, ky), p(kx, ry), p(0.0, ry)),
        Element::Curve(p(-kx, ry), p(-rx, ky), p(-rx, 0.0)),
        Element::Curve(p(-rx, -ky), p(-kx, -ry), p(0.0, -ry)),
        Element::Curve(p(kx, -ry), p(rx, -ky), p(rx, 0.0)),
        Element::Close,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawfile::{Colour, Group};

    fn line(points: &[(i32, i32)], width: u32) -> Path {
        let points: Vec<Point> = points.iter().map(|&(x, y)| Point::new(x, y)).collect();
        Path {
            bbox: Bbox::default(),
            fill: Colour::NONE,
            outline: Colour::BLACK,
            width,
            style: 0,
            dash: None,
            elements: polyline(&points, false),
        }
    }

    #[test]
    fn path_boxes_include_half_the_width() {
        let cases = [
            (line(&[(0, 0), (100, 50)], 0), Bbox::new(0, 0, 100, 50)),
            (line(&[(0, 0), (100, 50)], 20), Bbox::new(-10, -10, 110, 60)),
            (line(&[(5, 5)], 2), Bbox::new(4, 4, 6, 6)),
        ];
        for (path, want) in cases {
            assert_eq!(path_bbox(&path), want);
        }
    }

    #[test]
    fn translate_moves_everything_inside_groups() {
        let mut path = line(&[(0, 0), (10, 10)], 0);
        path.bbox = path_bbox(&path);
        let mut g = Object::Group(Group {
            bbox: path.bbox,
            name: [b' '; 12],
            objects: vec![Object::Path(path)],
        });
        translate(&mut g, 5, -5);
        let Object::Group(g) = g else {
            unreachable!("still a group")
        };
        assert_eq!(g.bbox, Bbox::new(5, -5, 15, 5));
        let Object::Path(p) = &g.objects[0] else {
            unreachable!("still a path")
        };
        assert_eq!(p.elements[1], Element::Line(Point::new(15, 5)));
        assert_eq!(p.bbox, g.bbox);
    }

    #[test]
    fn translate_fixes_positions_inside_opaque_data() {
        let words = |w: &[i32]| -> Vec<u8> { w.iter().flat_map(|v| v.to_le_bytes()).collect() };
        let cases = [
            (
                13,
                words(&[1, 2, 3, 4, 100, 200, 9]),
                words(&[1, 2, 3, 4, 110, 220, 9]),
            ),
            (
                9,
                words(&[10, 24, 0, 0, 50, 60, 10, 24, 1, 1, 2, 2, 0]),
                words(&[10, 24, 10, 20, 60, 80, 10, 24, 11, 21, 12, 22, 0]),
            ),
            (5, words(&[1, 2]), words(&[1, 2])),
        ];
        for (kind, data, want) in cases {
            let mut o = Object::Opaque(Opaque {
                kind,
                bbox: Bbox::default(),
                data,
            });
            translate(&mut o, 10, 20);
            let Object::Opaque(o) = o else {
                unreachable!("still opaque")
            };
            assert_eq!(o.data, want, "kind {kind}");
            assert_eq!(o.bbox, Bbox::new(10, 20, 10, 20));
        }
    }

    #[test]
    fn scaling_about_an_anchor() {
        let s = Scale {
            anchor: Point::new(100, 100),
            sx: 2.0,
            sy: 0.5,
        };
        let mut o = Object::Path(line(&[(100, 100), (150, 200)], 0));
        scale(&mut o, &s);
        let Object::Path(p) = o else {
            unreachable!("still a path")
        };
        assert_eq!(p.elements[1], Element::Line(Point::new(200, 150)));
    }

    #[test]
    fn hit_testing_prefers_the_topmost() {
        let boxed = |b: Bbox| {
            Object::Opaque(Opaque {
                kind: 5,
                bbox: b,
                data: Vec::new(),
            })
        };
        let objects = vec![
            boxed(Bbox::new(0, 0, 100, 100)),
            boxed(Bbox::new(50, 50, 150, 150)),
            Object::Opaque(Opaque {
                kind: 11,
                bbox: Bbox::new(0, 0, 1000, 1000),
                data: Vec::new(),
            }),
        ];
        let cases = [
            (Point::new(10, 10), 0, Some(0)),
            (Point::new(60, 60), 0, Some(1)),
            (Point::new(500, 500), 0, None),
            (Point::new(105, 50), 0, Some(1)),
            (Point::new(155, 50), 5, Some(1)),
        ];
        for (p, slop, want) in cases {
            assert_eq!(object_at(&objects, p, slop), want, "{p:?}");
        }
    }

    #[test]
    fn shapes_for_the_tools() {
        let (a, b) = (Point::new(0, 0), Point::new(100, 50));
        assert_eq!(rectangle(a, b).len(), 5);
        let e = ellipse(a, b);
        assert_eq!(e[0], Element::Move(Point::new(100, 25)));
        assert_eq!(e[1].points()[2], Point::new(50, 50));
        let points = [a, Point::new(60, 60), b];
        let open = smooth(&points, false);
        assert_eq!(open.len(), 3);
        assert_eq!(open[2].points()[2], b, "ends on the last point");
        let closed = smooth(&points, true);
        assert_eq!(closed.len(), 5);
        assert_eq!(closed[3].points()[2], a, "returns to the start");
    }
}
