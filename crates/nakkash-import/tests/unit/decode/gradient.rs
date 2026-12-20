//! Unit tests for `src/decode/gradient.rs`.

use pretty_assertions::assert_eq;

use super::*;

/// A map of `alphas` and `colors`, each stop's floats, as the samples lay
/// one out (whitespace between elements, as written).
fn map(alphas: &[&[f64]], colors: &[&[f64]]) -> String {
    let stops = |key: &str, values: &str, stops: &[&[f64]]| {
        let list: String = stops
            .iter()
            .enumerate()
            .map(|(i, floats)| {
                let floats: String = floats.iter().map(|f| format!("<float>{f}</float>\n")).collect();
                format!(
                    "<prop.pair>\n<key>Stop-{i}</key>\n<prop.list>\n<prop.pair>\n<key>{values}</key>\n\
                     <array>\n<array.type><float/></array.type>\n{floats}</array>\n</prop.pair>\n\
                     </prop.list>\n</prop.pair>\n"
                )
            })
            .collect();
        format!(
            "<prop.pair>\n<key>{key}</key>\n<prop.list>\n<prop.pair>\n<key>Stops List</key>\n\
             <prop.list>\n{list}</prop.list>\n</prop.pair>\n<prop.pair>\n<key>Stops Size</key>\n\
             <int type='unsigned' size='32'>{}</int>\n</prop.pair>\n</prop.list>\n</prop.pair>\n",
            stops.len()
        )
    };
    format!(
        "<?xml version='1.0'?>\n<prop.map version='4'>\n<prop.list>\n<prop.pair>\n\
         <key>Gradient Color Data</key>\n<prop.list>\n{}{}</prop.list>\n</prop.pair>\n\
         <prop.pair>\n<key>Gradient Colors</key>\n<string>1.0</string>\n</prop.pair>\n\
         </prop.list>\n</prop.map>\n",
        stops("Alpha Stops", "Stops Alpha", alphas),
        stops("Color Stops", "Stops Color", colors)
    )
}

#[test]
fn a_map_reads_as_its_colour_and_alpha_stops() {
    let text = map(
        &[&[0.0, 0.5, 1.0], &[1.0, 0.5, 0.25]],
        &[
            &[0.21844727, 0.47736329, 0.99, 0.73, 0.19, 1.0],
            &[1.0, 0.5, 0.0, 0.0, 1.0, 1.0],
        ],
    );
    assert_eq!(
        read(&text),
        Some(GradientStops {
            colors: vec![
                ColorStop {
                    offset: 0.21844727,
                    midpoint: 0.47736329,
                    color: [0.99, 0.73, 0.19, 1.0],
                },
                ColorStop {
                    offset: 1.0,
                    midpoint: 0.5,
                    color: [0.0, 0.0, 1.0, 1.0],
                },
            ],
            alphas: vec![
                AlphaStop {
                    offset: 0.0,
                    midpoint: 0.5,
                    alpha: 1.0,
                },
                AlphaStop {
                    offset: 1.0,
                    midpoint: 0.5,
                    alpha: 0.25,
                },
            ],
        })
    );
}

#[test]
fn a_map_laid_out_otherwise_reads_as_nothing() {
    // A colour stop of five floats, an unclosed element, text after the map.
    let short = map(&[&[0.0, 0.5, 1.0]], &[&[0.0, 0.5, 1.0, 0.0, 0.0]]);
    assert_eq!(read(&short), None);
    let whole = map(&[&[0.0, 0.5, 1.0]], &[&[0.0, 0.5, 1.0, 0.0, 0.0, 1.0]]);
    assert!(read(&whole).is_some());
    assert_eq!(read(&whole[..whole.len() - 20]), None);
    assert_eq!(read(&format!("{whole}<x/>")), None);
    assert_eq!(
        read("<prop.map version='4'><prop.list></prop.list></prop.map>"),
        None
    );
}

#[test]
fn elements_nested_too_deep_read_as_nothing() {
    let deep = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
    assert_eq!(read(&deep), None);
}

proptest::proptest! {
    #[test]
    fn reading_any_text_never_panics(text in ".{0,400}") {
        let _ = read(&text);
    }
}
