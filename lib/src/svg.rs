//! Writing a drawing as SVG: paths keep their style, text and text areas
//! become outlines of the glyphs drawplus draws (so they look the same
//! without RISC OS fonts), sprites and JPEGs are embedded. Coordinates
//! are in points, the page is the box around what is exported.

use std::fmt::Write;

use tiny_skia::{Path as SkPath, PathSegment};

use crate::drawfile::{
    Cap, Colour, Drawing, Element, FontTable, Join, Object, Opaque, Path, Point,
};
use crate::images::{self, JPEG};
use crate::render::{self, Typeface};
use crate::{edit, png, text, textarea};

/// Draw units per point.
const PT: f64 = 640.0;
/// Width of Draw's thinnest line, in points.
const THIN: f64 = 0.25;

/// The SVG of the top-level objects of `drawing` not on a layer set in
/// `hidden_layers`.
pub fn export(drawing: &Drawing, typeface: &Typeface, hidden_layers: u32) -> String {
    let shown: Vec<&Object> = drawing
        .objects
        .iter()
        .filter(|o| hidden_layers >> o.layer() & 1 == 0 && edit::selectable(o))
        .collect();
    let bbox = shown
        .iter()
        .filter_map(|o| o.bbox())
        .reduce(|a, b| a.union(b));
    let bbox = bbox.unwrap_or_default();
    let mut w = Writer {
        out: String::new(),
        origin: (f64::from(bbox.x0), f64::from(bbox.y1)),
        typeface,
        table: drawing.fonts(),
    };
    let (width, height) = (
        num(f64::from(bbox.x1 - bbox.x0) / PT),
        num(f64::from(bbox.y1 - bbox.y0) / PT),
    );
    let _ = write!(
        w.out,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" \
         xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{width}pt\" height=\"{height}pt\" viewBox=\"0 0 {width} {height}\">\n"
    );
    shown.into_iter().for_each(|o| w.object(o));
    w.out.push_str("</svg>\n");
    w.out
}

struct Writer<'a> {
    out: String,
    /// Draw coordinates of the page's top left.
    origin: (f64, f64),
    typeface: &'a Typeface<'a>,
    table: Option<&'a FontTable>,
}

impl Writer<'_> {
    /// Page coordinates in points of draw coordinates `x, y`.
    fn at(&self, x: f64, y: f64) -> (String, String) {
        (num((x - self.origin.0) / PT), num((self.origin.1 - y) / PT))
    }

    fn object(&mut self, object: &Object) {
        match object {
            Object::Path(p) => self.path(p),
            Object::Text(t) => {
                let shape = text::shape(t, self.typeface.fonts, self.table, self.typeface.system);
                self.glyphs(shape.path.as_ref(), t.colour);
            }
            Object::Group(g) => {
                self.out.push_str("<g>\n");
                g.objects.iter().for_each(|o| self.object(o));
                self.out.push_str("</g>\n");
            }
            Object::Tagged(t) => self.object(&t.object),
            Object::Opaque(o) if o.kind == 9 => self.text_area(o),
            Object::Opaque(o) => self.picture(o),
            Object::FontTable(_) => {}
        }
    }

    fn path(&mut self, p: &Path) {
        let d = self.elements(&p.elements);
        let fill = colour(p.fill);
        let _ = write!(self.out, "<path d=\"{d}\" fill=\"{fill}\"");
        if p.even_odd() {
            self.out.push_str(" fill-rule=\"evenodd\"");
        }
        if p.outline != Colour::NONE {
            self.stroke(p);
        }
        self.out.push_str("/>\n");
        if let Some(line) = p.outline.components().map(|_| p.outline) {
            for head in render::triangle_caps(p) {
                self.glyphs(Some(&head), line);
            }
        }
    }

    fn stroke(&mut self, p: &Path) {
        let width = if p.width == 0 {
            THIN
        } else {
            f64::from(p.width) / PT
        };
        let cap = match p.end_cap() {
            Cap::Butt | Cap::Triangle => "butt",
            Cap::Round => "round",
            Cap::Square => "square",
        };
        let join = match p.join() {
            Join::Mitred => "miter",
            Join::Round => "round",
            Join::Bevelled => "bevel",
        };
        let _ = write!(
            self.out,
            " stroke=\"{}\" stroke-width=\"{}\" stroke-linecap=\"{cap}\" stroke-linejoin=\"{join}\"",
            colour(p.outline),
            num(width),
        );
        if let Some(dash) = &p.dash {
            let lengths: Vec<String> = dash
                .pattern
                .iter()
                .map(|&l| num(f64::from(l) / PT))
                .collect();
            let _ = write!(
                self.out,
                " stroke-dasharray=\"{}\" stroke-dashoffset=\"{}\"",
                lengths.join(" "),
                num(f64::from(dash.offset) / PT),
            );
        }
    }

    fn elements(&self, elements: &[Element]) -> String {
        let mut d = String::new();
        let point = |d: &mut String, p: Point| {
            let (x, y) = self.at(f64::from(p.x), f64::from(p.y));
            let _ = write!(d, " {x} {y}");
        };
        for e in elements {
            match *e {
                Element::Move(p) => {
                    d.push_str(" M");
                    point(&mut d, p);
                }
                Element::Line(p) => {
                    d.push_str(" L");
                    point(&mut d, p);
                }
                Element::Curve(a, b, p) => {
                    d.push_str(" C");
                    [a, b, p].into_iter().for_each(|q| point(&mut d, q));
                }
                Element::Close => d.push_str(" Z"),
            }
        }
        d.trim_start().into()
    }

    /// A filled outline in draw units, e.g. the glyphs of a text.
    fn glyphs(&mut self, path: Option<&SkPath>, fill: Colour) {
        let (Some(path), Some(_)) = (path, fill.components()) else {
            return;
        };
        let mut d = String::new();
        let point = |d: &mut String, p: tiny_skia::Point| {
            let (x, y) = self.at(f64::from(p.x), f64::from(p.y));
            let _ = write!(d, " {x} {y}");
        };
        for segment in path.segments() {
            match segment {
                PathSegment::MoveTo(p) => {
                    d.push_str(" M");
                    point(&mut d, p);
                }
                PathSegment::LineTo(p) => {
                    d.push_str(" L");
                    point(&mut d, p);
                }
                PathSegment::QuadTo(a, p) => {
                    d.push_str(" Q");
                    [a, p].into_iter().for_each(|q| point(&mut d, q));
                }
                PathSegment::CubicTo(a, b, p) => {
                    d.push_str(" C");
                    [a, b, p].into_iter().for_each(|q| point(&mut d, q));
                }
                PathSegment::Close => d.push_str(" Z"),
            }
        }
        let _ = writeln!(
            self.out,
            "<path d=\"{}\" fill=\"{}\"/>",
            d.trim_start(),
            colour(fill)
        );
    }

    fn text_area(&mut self, o: &Opaque) {
        let laid = textarea::layout(&o.data, self.typeface);
        for t in &laid.lines {
            let shape = text::shape(
                t,
                self.typeface.fonts,
                Some(&laid.table),
                self.typeface.system,
            );
            self.glyphs(shape.path.as_ref(), t.colour);
        }
    }

    /// A sprite, transformed sprite or JPEG as an embedded image; other
    /// objects are left out.
    fn picture(&mut self, o: &Opaque) {
        let (image, href) = match o.kind {
            5 => images::sprite(&o.data).map(|i| {
                let png = png::encode(i.width, i.height, &i.rgba);
                (i, data_uri("image/png", &png))
            }),
            13 => o
                .data
                .get(images::TRANSFORMED_SPRITE.picture..)
                .and_then(images::sprite)
                .map(|i| {
                    let png = png::encode(i.width, i.height, &i.rgba);
                    (i, data_uri("image/png", &png))
                }),
            16 => images::jpeg(&o.data).and_then(|i| {
                let len = usize::try_from(images::word(&o.data, 40)?).ok()?;
                let bytes = o.data.get(JPEG.picture..JPEG.picture + len)?;
                Some((i, data_uri("image/jpeg", bytes)))
            }),
            _ => None,
        }
        .unzip();
        let (Some(image), Some(href)) = (image, href) else {
            return;
        };
        let (w, h) = (f64::from(image.width), f64::from(image.height));
        let place = match images::layout(o.kind) {
            None => {
                let b = o.bbox;
                let (bw, bh) = (f64::from(b.x1 - b.x0), f64::from(b.y1 - b.y0));
                [bw / w, 0.0, 0.0, -bh / h, f64::from(b.x0), f64::from(b.y1)]
            }
            Some(layout) => {
                let Some(m) = images::matrix(&o.data, layout.matrix) else {
                    return;
                };
                let [a, b, c, d, e, f] = m.0.map(f64::from);
                let k = 65536.0;
                let (px, py) = image.pixel;
                let pixels = [px, 0.0, 0.0, -py, 0.0, h * py];
                compose([a / k, b / k, c / k, d / k, e, f], pixels)
            }
        };
        let to_page = [
            1.0 / PT,
            0.0,
            0.0,
            -1.0 / PT,
            -self.origin.0 / PT,
            self.origin.1 / PT,
        ];
        let m = compose(to_page, place).map(num).join(" ");
        let smooth = if o.kind == 16 {
            ""
        } else {
            " image-rendering=\"pixelated\""
        };
        let _ = writeln!(
            self.out,
            "<image width=\"{w}\" height=\"{h}\" transform=\"matrix({m})\"{smooth} \
             preserveAspectRatio=\"none\" xlink:href=\"{href}\"/>"
        );
    }
}

/// `m` after `n`, as SVG matrices `a b c d e f`.
fn compose(m: [f64; 6], n: [f64; 6]) -> [f64; 6] {
    let [a, b, c, d, e, f] = m;
    let [p, q, r, s, t, u] = n;
    [
        a * p + c * q,
        b * p + d * q,
        a * r + c * s,
        b * r + d * s,
        a * t + c * u + e,
        b * t + d * u + f,
    ]
}

fn colour(c: Colour) -> String {
    match c.components() {
        Some((r, g, b)) => format!("#{r:02x}{g:02x}{b:02x}"),
        None => "none".into(),
    }
}

/// `v` with at most three decimals and no trailing zeros.
fn num(v: f64) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

fn data_uri(mime: &str, bytes: &[u8]) -> String {
    format!("data:{mime};base64,{}", base64(bytes))
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::drawfile::{Bbox, Dash};
    use crate::style::Style;

    fn export_objects(objects: Vec<Object>) -> String {
        let config = Config::builtin();
        let drawing = Drawing {
            objects,
            ..Drawing::default()
        };
        export(&drawing, &config.typeface(), 0)
    }

    /// A 1 by 1 inch square whose bottom left is at `x, y` inches.
    fn square(x: i32, y: i32, style: impl FnOnce(&mut Path)) -> Object {
        let inch = 46080;
        let corner = |dx: i32, dy: i32| Point::new((x + dx) * inch, (y + dy) * inch);
        let mut p = Style::default().path(edit::rectangle(corner(0, 0), corner(1, 1)));
        style(&mut p);
        p.bbox = edit::path_bbox(&p);
        Object::Path(p)
    }

    #[test]
    fn paths_keep_their_style_in_points() {
        let svg = export_objects(vec![
            square(0, 0, |p| {
                p.fill = Colour::rgb(255, 0, 0);
                p.outline = Colour::NONE;
            }),
            square(1, 1, |p| {
                p.width = 640;
                p.dash = Some(Dash {
                    offset: 0,
                    pattern: vec![1280, 640],
                });
            }),
        ]);
        let cases = [
            "width=\"144.5pt\" height=\"144.5pt\" viewBox=\"0 0 144.5 144.5\"",
            "<path d=\"M 0 144.5 L 72 144.5 L 72 72.5 L 0 72.5 Z\" fill=\"#ff0000\"/>",
            "fill=\"none\" stroke=\"#000000\" stroke-width=\"1\"",
            "stroke-dasharray=\"2 1\" stroke-dashoffset=\"0\"",
        ];
        for want in cases {
            assert!(svg.contains(want), "{want}\n{svg}");
        }
    }

    #[test]
    fn hidden_layers_are_left_out() {
        let config = Config::builtin();
        let mut on_two = square(0, 0, |_| {});
        on_two.set_layer(2);
        let drawing = Drawing {
            objects: vec![on_two, square(2, 0, |_| {})],
            ..Drawing::default()
        };
        let svg = export(&drawing, &config.typeface(), 1 << 2);
        assert_eq!(svg.matches("<path").count(), 1, "{svg}");
    }

    #[test]
    fn sprites_are_embedded_as_png() {
        let sprite = crate::images::tests::make_sprite(32, 1, &[vec![0x00FF_0000]], None, &[]);
        let svg = export_objects(vec![Object::Opaque(Opaque {
            high: 0,
            kind: 5,
            bbox: Bbox::new(0, 0, 4608, 4608),
            data: sprite,
        })]);
        assert!(
            svg.contains("xlink:href=\"data:image/png;base64,iVBORw0KGgo"),
            "{svg}"
        );
        assert!(
            svg.contains("transform=\"matrix(7.2 0 0 7.2 0 0)\""),
            "{svg}"
        );
    }

    #[test]
    fn helpers() {
        let cases = [
            (&b"Man"[..], "TWFu"),
            (b"Ma", "TWE="),
            (b"M", "TQ=="),
            (b"", ""),
        ];
        for (bytes, want) in cases {
            assert_eq!(base64(bytes), want);
        }
        let m = [2.0, 0.0, 0.0, 3.0, 1.0, 1.0];
        assert_eq!(
            compose(m, [1.0, 0.0, 0.0, 1.0, 1.0, 1.0]),
            [2.0, 0.0, 0.0, 3.0, 3.0, 4.0]
        );
        assert_eq!([num(1.0), num(-0.0001), num(2.54321)], ["1", "0", "2.543"]);
    }
}
