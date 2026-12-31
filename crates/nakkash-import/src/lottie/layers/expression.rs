//! Expressions as the ones they were exported from. An exporter writes one
//! as a script that leaves its result in a variable, with calls in place of
//! arithmetic on arrays; the import's own evaluation takes the value of the
//! last statement, and has the calls under other names.

/// The variable an exported expression leaves its result in.
const RESULT: &str = "$bm_rt";

/// The calls exporters write for arithmetic, the older names of two others,
/// and what each is.
const CALLS: [(&str, &str); 12] = [
    ("$bm_sum", "a+b"),
    ("$bm_sub", "a-b"),
    ("$bm_mul", "a*b"),
    ("$bm_div", "a/b"),
    ("$bm_mod", "a%b"),
    ("$bm_neg", "-a"),
    ("sum", "a+b"),
    ("mod", "a%b"),
    ("degrees_to_radians", "degreesToRadians(a)"),
    ("radians_to_degrees", "radiansToDegrees(a)"),
    ("loop_out", "loopOut.apply(null,arguments)"),
    ("loop_in", "loopIn.apply(null,arguments)"),
];

/// The name of a layer or a group as exporters write it, and as it is.
const NAME: (&str, &str) = ("._name", ".name");

/// The expression `text`, which an exporter wrote, for the import to
/// evaluate.
pub(super) fn written(text: &str) -> String {
    let mut made = String::new();
    let text = &named(text);
    for (call, does) in CALLS {
        // One that names it itself keeps its own.
        let own = format!("function {call}(");
        if calls(text, call) && !text.contains(&own) {
            made.push_str(&format!("function {call}(a,b){{return {does}}} "));
        }
    }
    made.push_str(text);
    if text.contains(RESULT) {
        made.push_str("\n;");
        made.push_str(RESULT);
        made.push(';');
    }
    made
}

/// `text` with each [`NAME`] as it is.
fn named(text: &str) -> String {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
    let (written, own) = NAME;
    let mut parts = text.split(written);
    let mut made = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        // A longer word that starts so is another one.
        made.push_str(if part.starts_with(word) { written } else { own });
        made.push_str(part);
    }
    made
}

/// Whether `text` calls `name`, as a word of its own.
fn calls(text: &str, name: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.');
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text.get(at + name.len()..).map(str::trim_start);
        !before.is_some_and(word) && after.is_some_and(|after| after.starts_with('('))
    })
}

#[cfg(test)]
#[path = "../../../tests/unit/lottie/layers/expression.rs"]
mod tests;
