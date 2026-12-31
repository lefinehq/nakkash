//! The modifiers of a composition that compute a number of others: which
//! there are, and what each does with its numbers ([D414]). Where the numbers
//! come from is up to who runs one.
//!
//! [D414]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D414-modifiers-that-compute-a-number-are-run.md

use std::f64::consts::{FRAC_PI_2, TAU};

use super::formula::Refusal;

/// Each kind that is run, and the output it gives its number from.
const KINDS: [(&str, &str); 6] = [
    ("LUTLookup", "Value"),
    ("Calculation", "Result"),
    ("PerturbNumber", "Value"),
    (EXPRESSION, "NumberResult"),
    (EXPRESSION, "PointResult"),
    (EXPRESSION, "TextResult"),
];

/// The modifier whose expressions make a number, a point and a text of the
/// numbers, points and texts it is given.
pub(super) const EXPRESSION: &str = "Expression";

/// The name of the kind `kind`, where what it gives as `output` is run.
pub(super) fn run(kind: &str, output: &str) -> Option<&'static str> {
    let mut kinds = KINDS.into_iter();
    let (name, _) = kinds.find(|known| *known == (kind, output))?;
    Some(name)
}

/// Where what an [`EXPRESSION`] gives as `output` comes from: the
/// expressions that make it, two for the two sides of a point.
pub(super) fn made_by(output: &str) -> Option<&'static [&'static str]> {
    Some(match output {
        "NumberResult" => &["NumberExpression"],
        "PointResult" => &["PointExpressionX", "PointExpressionY"],
        "TextResult" => &["TextExpression"],
        _ => return None,
    })
}

/// The point an expression of an [`EXPRESSION`] means by `name`, and which
/// side of it: `p1x` is that across of `p1`.
pub(super) fn point_side(name: &str) -> Option<(&str, usize)> {
    let point = name.get(..2)?;
    let given = numbered(point).is_some_and(|kind| kind == 'p');
    match (given, &name[2..]) {
        (true, "x") => Some((point, 0)),
        (true, "y") => Some((point, 1)),
        _ => None,
    }
}

/// What the input `name` of an [`EXPRESSION`] takes: `n1` to `n9` a number,
/// `p1` to `p9` a point, `s1` to `s9` a text.
pub(super) fn numbered(name: &str) -> Option<char> {
    let mut letters = name.chars();
    let (kind, number) = (letters.next()?, letters.next()?);
    let is = matches!(kind, 'n' | 'p' | 's') && matches!(number, '1'..='9');
    (is && letters.next().is_none()).then_some(kind)
}

/// How an ease leaves 0: slowly at first, as a power or another curve does.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ease {
    Power(i32),
    Sine,
    Exponent,
    Circle,
    Back,
    Elastic,
    Bounce,
}

/// How far an ease goes back before it leaves.
const BACK: f64 = 1.70158;

impl Ease {
    /// The ease called `name`; `None` for none.
    fn named(name: &str) -> Result<Option<Ease>, Refusal> {
        Ok(Some(match name {
            "Linear" => return Ok(None),
            "Quad" => Ease::Power(2),
            "Cubic" => Ease::Power(3),
            "Quart" => Ease::Power(4),
            "Quint" => Ease::Power(5),
            "Sine" => Ease::Sine,
            "Expo" => Ease::Exponent,
            "Circ" => Ease::Circle,
            "Back" => Ease::Back,
            "Elastic" => Ease::Elastic,
            "Bounce" => Ease::Bounce,
            other => return Err(Refusal::new(format!("that eases by `{other}`"))),
        }))
    }

    /// How far it is at `part` of its way.
    fn at(self, part: f64) -> f64 {
        match self {
            Ease::Power(power) => libm::pow(part, f64::from(power)),
            Ease::Sine => 1.0 - libm::cos(part * FRAC_PI_2),
            // The curve starts at a thousandth; its end is at rest.
            Ease::Exponent | Ease::Elastic if part <= 0.0 => 0.0,
            Ease::Exponent => libm::exp2(10.0 * (part - 1.0)),
            Ease::Circle => 1.0 - libm::sqrt((1.0 - part * part).max(0.0)),
            Ease::Back => part * part * ((BACK + 1.0) * part - BACK),
            Ease::Elastic if part >= 1.0 => 1.0,
            Ease::Elastic => {
                let turns = (10.0 * part - 10.75) / 3.0;
                -libm::exp2(10.0 * (part - 1.0)) * libm::sin(turns * TAU)
            }
            Ease::Bounce => 1.0 - bounced(1.0 - part),
        }
    }
}

/// How high what falls from 1 to 0 and bounces there three times has come
/// at `part` of its way, counted from the floor.
fn bounced(part: f64) -> f64 {
    // Each arc: the part it ends at, where its middle is, and how high that is.
    const ARCS: [(f64, f64, f64); 4] = [
        (1.0, 0.0, 0.0),
        (2.0, 1.5, 0.75),
        (2.5, 2.25, 0.9375),
        (f64::INFINITY, 2.625, 0.984_375),
    ];
    let along = part * 2.75;
    let arc = ARCS.iter().find(|(end, ..)| along < *end);
    let (_, middle, height) = *arc.unwrap_or(&ARCS[3]);
    (along - middle) * (along - middle) + height
}

/// The curve a number follows from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Shape {
    enters: Option<Ease>,
    leaves: Option<Ease>,
}

impl Shape {
    /// The curve of the kind `curve`, which `enters` and `leaves` its ends
    /// by eases of these names.
    pub(super) fn named(curve: &str, enters: &str, leaves: &str) -> Result<Shape, Refusal> {
        match curve {
            "Linear" => Ok(Shape {
                enters: None,
                leaves: None,
            }),
            "Easing" => Ok(Shape {
                enters: Ease::named(enters)?,
                leaves: Ease::named(leaves)?,
            }),
            _ => Err(Refusal::new("that follows a curve of its own")),
        }
    }

    /// Where it is at `part` of its way. One ease at both ends has half of it
    /// at each. Two kinds go all of the way both, and one gives way to the
    /// other as `Quint` at both ends goes ([D475]).
    ///
    /// [D475]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D475-two-kinds-of-ease-give-way-to-each-other.md
    pub(super) fn at(self, part: f64) -> f64 {
        let leaving = |ease: Ease, part: f64| 1.0 - ease.at(1.0 - part);
        match (self.enters, self.leaves) {
            (None, None) => part,
            (Some(enters), None) => enters.at(part),
            (None, Some(leaves)) => leaving(leaves, part),
            (Some(enters), Some(leaves)) if enters != leaves => {
                let quint = Some(Ease::Power(5));
                let given = Shape {
                    enters: quint,
                    leaves: quint,
                };
                let (from, to) = (enters.at(part), leaving(leaves, part));
                from + (to - from) * given.at(part)
            }
            (Some(enters), Some(_)) if part < 0.5 => enters.at(part * 2.0) / 2.0,
            (Some(_), Some(leaves)) => f64::midpoint(1.0, leaving(leaves, part * 2.0 - 1.0)),
        }
    }
}

/// What is done with two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Operation {
    Add,
    Subtract,
    Multiply,
    Divide,
}

impl Operation {
    /// The operation the file numbers `number`.
    pub(super) fn numbered(number: f64) -> Result<Operation, Refusal> {
        [
            (0.0, Operation::Add),
            (1.0, Operation::Subtract),
            (2.0, Operation::Multiply),
            (3.0, Operation::Divide),
        ]
        .into_iter()
        .find(|(known, _)| *known == number)
        .map(|(_, operation)| operation)
        .ok_or_else(|| Refusal::new(format!("with the operation numbered {number}")))
    }

    pub(super) fn of(self, [first, second]: [f64; 2]) -> f64 {
        match self {
            Operation::Add => first + second,
            Operation::Subtract => first - second,
            Operation::Multiply => first * second,
            Operation::Divide => first / second,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/modifier.rs"]
mod tests;
