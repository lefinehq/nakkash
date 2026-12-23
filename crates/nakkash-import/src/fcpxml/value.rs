//! The small texts attributes hold: rational times, numbers, points,
//! colours, addresses of files, and the frames a format's name states.

use crate::model::Color;

/// The furthest time taken as one, in seconds: some thirty years.
const LATEST: f64 = 1e9;

/// `n/d` or `n`, as its two numbers, where `d` is not zero.
fn ratio(text: &str) -> Option<[f64; 2]> {
    let (n, d) = text.split_once('/').unwrap_or((text, "1"));
    let [n, d] = [n, d].map(|part| part.trim().parse::<f64>().ok().filter(|n| n.is_finite()));
    let (n, d) = (n?, d?);
    (d != 0.0).then_some([n, d])
}

/// A time as the file writes it, such as `1001/30000s` or `5s`, in seconds.
pub(super) fn time(text: &str) -> Option<f64> {
    let text = text.trim();
    let [n, d] = ratio(text.strip_suffix('s').unwrap_or(text))?;
    Some(n / d).filter(|seconds| seconds.abs() <= LATEST)
}

/// The rate whose frames last `text`, a second; `None` where no film's do.
pub(super) fn rate(text: &str) -> Option<f64> {
    let text = text.trim();
    let [n, d] = ratio(text.strip_suffix('s').unwrap_or(text))?;
    // Not one over the quotient, which is less exact.
    Some(d / n).filter(|rate| (0.1..=1000.0).contains(rate))
}

/// A number.
pub(super) fn number(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|n: &f64| n.is_finite())
}

/// `N` numbers with blanks between them.
pub(super) fn numbers<const N: usize>(text: &str) -> Option<[f64; N]> {
    let mut found = text.split_whitespace().map(number);
    let mut values = [0.0; N];
    for value in &mut values {
        *value = found.next()??;
    }
    found.next().is_none().then_some(values)
}

/// A level such as `-6dB`, in decibels.
pub(super) fn decibels(text: &str) -> Option<f64> {
    let text = text.trim();
    let bare = ["dB", "db"]
        .iter()
        .find_map(|unit| text.strip_suffix(unit))
        .unwrap_or(text);
    match bare.trim() {
        "-inf" | "-Inf" => Some(f64::NEG_INFINITY),
        bare => number(bare),
    }
}

/// A colour: three numbers from 0 to 1, or four with its alpha.
pub(super) fn color(text: &str) -> Option<Color> {
    let [r, g, b, a] = numbers::<4>(text).or_else(|| {
        let [r, g, b] = numbers::<3>(text)?;
        Some([r, g, b, 1.0])
    })?;
    Some(Color { r, g, b, a })
}

/// Whether an attribute is on: anything but `0` and `false`.
pub(super) fn is_on(text: Option<&str>) -> bool {
    !matches!(text.map(str::trim), Some("0" | "false"))
}

/// The path of a file from its address: a `file:` address without what is
/// before its path, its escapes undone; any other as it is.
pub(super) fn path(address: &str) -> String {
    let Some(rest) = address.strip_prefix("file:") else {
        return address.to_owned();
    };
    let path = match rest.strip_prefix("//") {
        // What comes before the path is the machine's name.
        Some(rest) => rest.find('/').map_or(rest, |at| &rest[at..]),
        None => rest,
    };
    let bytes = path.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let escaped = bytes
            .get(at + 1..at + 3)
            .filter(|_| byte == b'%')
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        plain.push(escaped.unwrap_or(byte));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&plain).into_owned()
}

/// The frame and the rate the name of a format states, such as
/// `FFVideoFormat1080p2997` or `FFVideoFormat3840x2160p24`.
pub(super) fn named_format(name: &str) -> Option<([u32; 2], f64)> {
    let rest = name.strip_prefix("FFVideoFormat")?;
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    let (frame, scan, rate) = ['p', 'i'].iter().find_map(|scan| {
        let (frame, rate) = rest.split_once(*scan)?;
        Some((frame, *scan, rate))
    })?;
    let size = match frame.split_once('x') {
        Some((width, height)) => [width.parse().ok()?, height.parse().ok()?],
        None => match frame.parse().ok()? {
            720 => [1280, 720],
            1080 => [1920, 1080],
            _ => return None,
        },
    };
    let digits = rate
        .find(|c: char| !c.is_ascii_digit())
        .map_or(rate, |end| &rate[..end]);
    let stated: f64 = match digits {
        "2398" => 24_000.0 / 1001.0,
        "2997" => 30_000.0 / 1001.0,
        "5994" => 60_000.0 / 1001.0,
        "11988" => 120_000.0 / 1001.0,
        whole => whole.parse().ok()?,
    };
    // An interlaced format is named by its fields.
    let rate = if scan == 'i' { stated / 2.0 } else { stated };
    (0.1..=1000.0).contains(&rate).then_some((size, rate))
}

#[cfg(test)]
#[path = "../../tests/unit/fcpxml/value.rs"]
mod tests;
