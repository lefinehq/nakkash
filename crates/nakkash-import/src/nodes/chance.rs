//! What a composition of nodes draws by chance ([D467]). Nothing of it is:
//! each number follows from a seed the file states, by a rule that is
//! published. Three such rules are here, each written from its description.
//!
//! [D467]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D467-what-a-composition-draws-by-chance-is-known.md

/// The Mersenne Twister of Matsumoto and Nishimura (1998), of 32 bits.
pub(crate) struct Twister {
    state: [u32; Twister::LONG],
    next: usize,
}

impl Twister {
    const LONG: usize = 624;
    const APART: usize = 397;

    pub(crate) fn new(seed: u32) -> Twister {
        let mut state = [seed; Twister::LONG];
        for at in 1..Twister::LONG {
            let before = state[at - 1];
            state[at] = 1_812_433_253_u32
                .wrapping_mul(before ^ (before >> 30))
                .wrapping_add(at as u32);
        }
        let mut twister = Twister {
            state,
            next: Twister::LONG,
        };
        twister.turn();
        twister
    }

    fn turn(&mut self) {
        for at in 0..Twister::LONG {
            let low = self.state[(at + 1) % Twister::LONG];
            let both = (self.state[at] & 0x8000_0000) | (low & 0x7fff_ffff);
            let odd = if both & 1 == 1 { 0x9908_b0df } else { 0 };
            self.state[at] = self.state[(at + Twister::APART) % Twister::LONG] ^ (both >> 1) ^ odd;
        }
        self.next = 0;
    }

    /// The next number, from 0 up to 1.
    pub(crate) fn draw(&mut self) -> f64 {
        if self.next == Twister::LONG {
            self.turn();
        }
        let mut n = self.state[self.next];
        self.next += 1;
        n ^= n >> 11;
        n ^= (n << 7) & 0x9d2c_5680;
        n ^= (n << 15) & 0xefc6_0000;
        n ^= n >> 18;
        f64::from(n) / 4_294_967_296.0
    }
}

/// The combined Tausworthe generator of L'Ecuyer (1999) with a period of
/// about 2^223, seeded as the language that scripts of a composition are
/// written in seeds it.
pub(crate) struct Tausworthe([u64; 4]);

impl Tausworthe {
    /// For each of the four parts: how many bits it has, and the two shifts
    /// that take it on.
    const PARTS: [[u32; 3]; 4] = [[63, 31, 18], [58, 19, 28], [55, 24, 7], [47, 21, 8]];

    pub(crate) fn new(seed: f64) -> Tausworthe {
        let mut n = seed;
        let state = Tausworthe::PARTS.map(|[bits, ..]| {
            n = n * std::f64::consts::PI + std::f64::consts::E;
            // What its bits leave out of 64 may not be all of a part.
            let least = 1 << (64 - bits);
            let part = n.to_bits();
            if part < least { part + least } else { part }
        });
        let mut made = Tausworthe(state);
        for _ in 0..10 {
            made.step();
        }
        made
    }

    fn step(&mut self) -> u64 {
        let mut all = 0;
        for (part, [bits, q, s]) in self.0.iter_mut().zip(Tausworthe::PARTS) {
            let kept = *part & (u64::MAX << (64 - bits));
            *part = (((*part << q) ^ *part) >> (bits - s)) ^ (kept << s);
            all ^= *part;
        }
        all
    }

    /// The next number, from 0 up to 1.
    pub(crate) fn draw(&mut self) -> f64 {
        f64::from_bits((self.step() & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000) - 1.0
    }
}

/// The noise Ken Perlin described in 2001, along the line through its
/// lattice on which only `x` counts: `layers` of it, each twice as fine and
/// half as strong as the one before, a fraction weighing the last.
pub(crate) fn wobble(x: f64, layers: f64) -> f64 {
    /// The most layers that are summed.
    const MOST: f64 = 20.0;
    let layers = layers.min(MOST);
    let (mut sum, mut times, mut weight) = (0.0, 1.0, 1.0);
    for n in 0..layers.ceil().max(0.0) as u32 {
        sum += weight * (layers - f64::from(n)).min(1.0) * along(x * times);
        times *= 2.0;
        weight /= 2.0;
    }
    sum
}

/// One layer of [`wobble`].
fn along(x: f64) -> f64 {
    /// The square of how far a corner of the lattice reaches: 0.3 times the
    /// square root of 3.
    const REACH: f64 = 0.519_615_242_270_663_2;
    const HEIGHT: f64 = 41.605_071_96;
    let skew = x / 3.0;
    let cell = [(x + skew).floor(), skew.floor(), skew.floor()];
    let back = cell.iter().sum::<f64>() / 6.0;
    let near = [x - cell[0] + back, back - cell[1], back - cell[2]];
    let [a, b, c] = near;
    // Which axes the way to the far corner takes first.
    let rank = [
        u8::from(a >= b) + u8::from(a >= c),
        u8::from(a < b) + u8::from(b >= c),
        u8::from(a < c) + u8::from(b < c),
    ];
    let mut sum = 0.0;
    for step in 0..4u8 {
        let on = rank.map(|rank| f64::from(u8::from(rank + step >= 3)));
        let shift = f64::from(step) / 6.0;
        let away: [f64; 3] = std::array::from_fn(|axis| near[axis] - on[axis] + shift);
        let left = REACH - away.iter().map(|v| v * v).sum::<f64>();
        if left > 0.0 {
            let corner = std::array::from_fn(|axis| (cell[axis] + on[axis]) as i64);
            let rise: f64 = slope(corner).iter().zip(away).map(|(s, v)| s * v).sum();
            sum += left.powi(4) * rise;
        }
    }
    HEIGHT * sum
}

/// The slope of the corner of the lattice, from a sum over the lowest eight
/// bits of its three numbers.
fn slope(corner: [i64; 3]) -> [f64; 3] {
    const TABLE: [u32; 8] = [0x15, 0x38, 0x32, 0x2c, 0x0d, 0x13, 0x07, 0x2a];
    let hash: u32 = (0..8)
        .map(|bit| {
            let [i, j, k] = corner.map(|n| ((n >> bit) & 1) as usize);
            TABLE[i << 2 | j << 1 | k]
        })
        .sum();
    let bit = |at: u32| (hash >> at) & 1;
    let sign = |minus: bool| if minus { -1.0 } else { 1.0 };
    let first = match hash & 3 {
        1 => 0,
        2 => 1,
        _ => 2,
    };
    let mut slope = [0.0; 3];
    slope[first] = sign(bit(5) == bit(3));
    let all = hash & 3 == 0;
    if all || bit(2) == 0 {
        slope[(first + 1) % 3] = sign(bit(5) == bit(4));
    }
    if all || bit(2) == 1 {
        slope[(first + 2) % 3] = sign(bit(5) != bit(4) ^ bit(3));
    }
    slope
}

#[cfg(test)]
#[path = "../../tests/unit/nodes/chance.rs"]
mod tests;
