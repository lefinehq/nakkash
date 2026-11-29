//! A toy for the evaluator's end-to-end test: `nakkash <frame>` draws one
//! "frame" and prints one JSON line with its hash. Frames run different
//! code: frame 0 `even`, frame 1 `odd`, frame 2 `tabled` (a table a
//! `const fn` fills), frame 3 the shapes (a trait method a new inherent one
//! could shadow, a struct read through a generic), frames 4 and 5 an order
//! and a sum (trait methods the impls take from their traits), frame 6 a
//! blend (a trait imported `as _`).

mod blend;
mod order;
mod shapes;

/// A table entry, evaluated while compiling.
const fn scaled(x: u64) -> u64 {
    x * 3 + 1
}

/// The table frame 2 reads.
const TABLE: [u64; 4] = [scaled(1), scaled(2), 5, 7];

/// Mixes `v` into the hash `h`.
fn mix(h: u64, v: u64) -> u64 {
    (h.rotate_left(5) ^ v).wrapping_mul(0x0100_0000_01b3)
}

/// Frame 0.
fn even(frame: u64) -> u64 {
    let mut h = 17;
    h = mix(h, frame + 2);
    h
}

/// Frame 1.
fn odd(frame: u64) -> u64 {
    mix(31, frame * 5)
}

/// Frame 2.
fn tabled(frame: u64) -> u64 {
    let at = usize::try_from(frame % 4).unwrap_or(0);
    mix(TABLE[0] + TABLE[1] + TABLE[at], frame)
}

/// Twice `a` when it is the smaller, else `b`.
fn smaller(a: u64, b: u64) -> u64 {
    if a < b { a * 2 } else { b }
}

fn main() {
    let frame: u64 = std::env::args()
        .nth(1)
        .and_then(|arg| arg.parse().ok())
        .unwrap_or(0);
    let hash = match frame {
        0 => even(frame),
        1 => odd(frame),
        2 => tabled(frame),
        3 => shapes::drawn(frame, smaller(frame, 3)),
        4 => order::nearer(frame),
        5 => order::summed(frame),
        _ => blend::blended(frame),
    };
    println!("{{\"frame\":{frame},\"hash\":\"{hash:016x}\"}}");
}
