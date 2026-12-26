// SPDX-License-Identifier: MIT OR Apache-2.0

//! Wire bodies: curves without faces (spec 03 §3.2.1, from
//! `GEOMETRIC_CURVE_SET`, DXF and SVG).

use crate::Lost;
use fluut_geom::{Affine, Curve3, Interval};
use std::sync::Arc;

/// One curve of a wire body over its parameter range.
#[derive(Debug, Clone, PartialEq)]
pub struct WireCurve {
    pub curve: Curve3,
    pub range: Interval,
}

/// How a drawing shows a curve: what a person would go by to find it again.
/// It says nothing of where the curve is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CurveLook {
    pub layer: Option<String>,
    /// The groups or blocks it is in, the outermost first, joined with `/`.
    pub group: Option<String>,
    /// The name of its shape, or its id in the file.
    pub name: Option<String>,
    /// `#rrggbb`: of the line, or of the fill of a shape without a line.
    pub color: Option<String>,
    /// The drawing does not show it.
    pub hidden: bool,
    /// The shape is filled.
    pub fill: bool,
    /// The width of its line in file units, when it is drawn with a line.
    pub stroke: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct WireBody {
    pub name: String,
    pub tol_model: f64,
    pub curves: Vec<WireCurve>,
    /// The curves that the importer could not read (#192). Without them the
    /// body is not the drawing: an outline or an island may be missing.
    pub lost: Vec<Lost>,
    /// The look of each curve; empty when the source says nothing of it.
    /// The curves of one shape share one.
    pub looks: Vec<Arc<CurveLook>>,
    /// The number of each curve in its file, where some were left out
    /// ([`WireBody::kept`]); empty when it is the index. The numbers rise.
    pub numbers: Vec<u32>,
}

impl WireBody {
    /// The number of the curve at index `i`, which its id has.
    pub fn number(&self, i: usize) -> u32 {
        self.numbers.get(i).copied().unwrap_or(i as u32)
    }

    /// The index of the curve with the number `n`.
    pub fn index_of(&self, n: u32) -> Option<usize> {
        if self.numbers.is_empty() {
            return Some(n as usize).filter(|i| *i < self.curves.len());
        }
        self.numbers.binary_search(&n).ok()
    }

    /// The curve with the number `n`.
    pub fn curve(&self, n: u32) -> Option<&WireCurve> {
        self.curves.get(self.index_of(n)?)
    }

    pub fn look(&self, i: usize) -> Option<&CurveLook> {
        self.looks.get(i).map(|l| &**l)
    }

    /// Whether the drawing hides the curve at index `i`.
    pub fn is_hidden(&self, i: usize) -> bool {
        self.look(i).is_some_and(|l| l.hidden)
    }

    /// The curves that a pick of the whole body means: those that the drawing
    /// shows.
    pub fn shown(&self) -> impl Iterator<Item = &WireCurve> {
        let all = self.curves.iter().enumerate();
        all.filter(|(i, _)| !self.is_hidden(*i)).map(|(_, c)| c)
    }

    /// The body with only the curves whose index `keep` takes. They have
    /// their numbers still.
    pub fn kept(&self, keep: impl Fn(usize) -> bool) -> WireBody {
        let at: Vec<usize> = (0..self.curves.len()).filter(|i| keep(*i)).collect();
        WireBody {
            name: self.name.clone(),
            tol_model: self.tol_model,
            curves: at.iter().map(|&i| self.curves[i].clone()).collect(),
            lost: self.lost.clone(),
            looks: at
                .iter()
                .filter_map(|&i| self.looks.get(i).cloned())
                .collect(),
            numbers: at.iter().map(|&i| self.number(i)).collect(),
        }
    }

    /// The body moved by `a`; `None` if a curve cannot be transformed.
    /// Ranges follow [`Curve3::transformed_range`], so each curve keeps its
    /// end points.
    pub fn transformed(&self, a: &Affine) -> Option<WireBody> {
        let curves = self
            .curves
            .iter()
            .map(|c| {
                Some(WireCurve {
                    curve: c.curve.transformed(a)?,
                    range: c.curve.transformed_range(a, c.range),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(WireBody {
            name: self.name.clone(),
            tol_model: self.tol_model,
            curves,
            lost: (self.lost.iter())
                .map(|l| Lost {
                    at: l.at.map(|p| a.apply_point(p)),
                    ..l.clone()
                })
                .collect(),
            looks: self.looks.clone(),
            numbers: self.numbers.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fluut_geom::{Point3, UnitVec3, Vec3};

    #[test]
    fn scaled_line_keeps_its_end_points() {
        let p0 = Point3::new(1.0, 1.0, 0.0);
        let w = WireBody {
            name: "w".into(),
            tol_model: 1e-4,
            curves: vec![WireCurve {
                curve: Curve3::line(p0, UnitVec3::new(Vec3::new(1.0, 1.0, 0.0)).unwrap()),
                range: Interval { lo: 0.0, hi: 2.0 },
            }],
            ..WireBody::default()
        };
        let a = Affine::scale(25.4, 25.4, 1.0);
        let t = w.transformed(&a).unwrap();
        let c = &t.curves[0];
        let p1 = w.curves[0].curve.eval(2.0);
        assert!(c.curve.eval(c.range.lo).distance(a.apply_point(p0)) < 1e-12);
        assert!(c.curve.eval(c.range.hi).distance(a.apply_point(p1)) < 1e-12);
    }

    #[test]
    fn a_curve_that_stays_keeps_its_number() {
        let line = |x: f64| WireCurve {
            curve: Curve3::line(
                Point3::new(x, 0.0, 0.0),
                UnitVec3::new(Vec3::new(0.0, 1.0, 0.0)).unwrap(),
            ),
            range: Interval { lo: 0.0, hi: 1.0 },
        };
        let look = |hidden| {
            Arc::new(CurveLook {
                hidden,
                ..CurveLook::default()
            })
        };
        let w = WireBody {
            curves: (0..5).map(|i| line(f64::from(i))).collect(),
            looks: [false, true, false, true, false].map(look).to_vec(),
            ..WireBody::default()
        };
        assert_eq!(w.shown().count(), 3);
        assert_eq!(w.curve(4), Some(&w.curves[4]));
        assert_eq!(w.curve(5), None);
        // Left out twice: the numbers are still those of the file.
        let k = w.kept(|i| i != 0).kept(|i| i != 1);
        assert_eq!(k.numbers, [1, 3, 4]);
        assert_eq!(k.curve(3), Some(&w.curves[3]));
        assert_eq!(k.curve(2), None);
        assert!(k.is_hidden(1));
        assert_eq!(k.shown().count(), 1);
        // Nothing left is not the same as "the index is the number".
        assert_eq!(w.kept(|_| false).curve(0), None);
    }
}
