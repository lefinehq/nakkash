//! Which second of its source a clip shows at each moment, through every
//! clock between the two.

use crate::fcpxml::model::TimePoint;
use crate::layered::REMAP;
use crate::model::{Child, Layer, Property, Span, Stream, Value};
use crate::timeline::straight;

/// Two rates closer than this are one.
const SAME: f64 = 1e-6;

/// What a source's clock shows over the time of a composition.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Flow {
    /// It runs at one speed.
    Even {
        /// A moment of the composition.
        at: f64,
        /// What the clock shows then.
        shows: f64,
        /// How fast it runs: 1 at the composition's own speed, less than 0
        /// backwards, 0 for a held frame.
        rate: f64,
    },
    /// Its speed changes at these moments, each with what the clock shows
    /// then, straight between them. It goes on as it ends.
    Changing(Vec<[f64; 2]>),
}

impl Flow {
    /// The clock that shows `shows` at `at` and runs at the composition's
    /// speed.
    pub(super) fn from(at: f64, shows: f64) -> Flow {
        Flow::Even {
            at,
            shows,
            rate: 1.0,
        }
    }

    /// What the clock shows at `time`.
    pub(super) fn at(&self, time: f64) -> f64 {
        match self {
            Flow::Even { at, shows, rate } => shows + (time - at) * rate,
            Flow::Changing(points) => {
                let next = points
                    .partition_point(|[at, _]| *at <= time)
                    .clamp(1, points.len() - 1);
                let ([a, from], [b, to]) = (points[next - 1], points[next]);
                from + (time - a) * (to - from) / (b - a)
            }
        }
    }

    /// The clock of a source that `points` retime, from this one, which is
    /// the clip's.
    pub(super) fn retimed(self, points: &[TimePoint]) -> Flow {
        // Of points at one time, the last counts.
        let mut points: Vec<[f64; 2]> = points.iter().map(|p| [p.time, p.value]).collect();
        points.dedup_by(|b, a| {
            let same = b[0] - a[0] < SAME;
            if same {
                a[1] = b[1];
            }
            same
        });
        let Flow::Even { at, shows, rate } = self else {
            return self;
        };
        if points.len() < 2 || rate == 0.0 {
            return self;
        }
        for point in &mut points {
            point[0] = at + (point[0] - shows) / rate;
        }
        // A point the speed does not change at says nothing.
        let mut turns: Vec<[f64; 2]> = Vec::with_capacity(points.len());
        for point in points {
            if let [.., a, b] = turns.as_slice()
                && (speed(*a, *b) - speed(*b, point)).abs() < SAME
            {
                turns.pop();
            }
            turns.push(point);
        }
        match turns.as_slice() {
            [a, b] => Flow::Even {
                at: a[0],
                shows: a[1],
                rate: speed(*a, *b),
            },
            _ => Flow::Changing(turns),
        }
    }

    /// The same clock read by another: `made` of what it shows, which must
    /// be a straight line.
    pub(super) fn read(self, made: impl Fn(f64) -> f64) -> Flow {
        match self {
            Flow::Even { at, shows, rate } => Flow::Even {
                at,
                shows: made(shows),
                rate: made(rate) - made(0.0),
            },
            Flow::Changing(points) => Flow::Changing(
                points
                    .into_iter()
                    .map(|[at, shows]| [at, made(shows)])
                    .collect(),
            ),
        }
    }

    /// The least and the most the clock shows over `span`.
    pub(super) fn over(&self, span: Span) -> [f64; 2] {
        let inner = match self {
            Flow::Even { .. } => &[][..],
            Flow::Changing(points) => points,
        };
        inner
            .iter()
            .filter(|[at, _]| (span.start..=span.end).contains(at))
            .map(|[_, shows]| *shows)
            .chain([self.at(span.start), self.at(span.end)])
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], shows| {
                [low.min(shows), high.max(shows)]
            })
    }

    /// Has `layer`, over its span, show of its source what this clock does.
    pub(super) fn drive(&self, layer: &mut Layer) {
        let (start, end) = (layer.in_point, layer.out_point);
        let mut points = match self {
            Flow::Even { at, shows, rate } if rate.abs() >= SAME => {
                layer.stretch = 1.0 / rate;
                layer.start_time = at - shows / rate;
                return;
            }
            Flow::Even { .. } => Vec::new(),
            Flow::Changing(points) => points
                .iter()
                .copied()
                .filter(|[at, _]| *at > start && *at < end)
                .collect(),
        };
        points.insert(0, [start, self.at(start)]);
        points.push([end, self.at(end)]);
        let keys = points
            .into_iter()
            .map(|[at, shows]| straight(at, Value::Number(shows)))
            .collect();
        layer
            .properties
            .children
            .push(Child::Property(Property::new(
                REMAP,
                Stream::Animated(keys),
            )));
    }
}

/// How fast a clock goes from `a` to `b`.
fn speed(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[1] - a[1]) / (b[0] - a[0])
}

#[cfg(test)]
#[path = "../../../tests/unit/fcpxml/layers/flow.rs"]
mod tests;
