//! Horizontal kerning between a glyph and a following space, read directly
//! from the font's `GPOS` `kern` feature (with `GDEF` variation deltas and
//! `FeatureVariations`) or, when `GPOS` defines no `kern` feature, from its
//! legacy `kern` table.
//!
//! Hard line endings in project text documents carry a trailing carriage
//! return that the original composer maps to the font's space glyph, kerning
//! the closing glyph against it without adding the space's own advance
//! ([D457]).
//!
//! [D457]: https://github.com/lefinehq/nakkash/blob/main/docs/design/decisions/D457-paragraph-end-glyphs-kern-against-space.md

use parley::FontData;
use skrifa::raw::TableProvider;
use skrifa::raw::tables::gpos::{PairPos, PositionSubtables, ValueRecord};
use skrifa::raw::tables::kern::SubtableKind;
use skrifa::raw::tables::layout::{DeviceOrVariationIndex, Feature};
use skrifa::raw::tables::variations::{DeltaSetIndex, ItemVariationStore};
use skrifa::raw::types::{F2Dot14, GlyphId16};
use skrifa::{FontRef, GlyphId, MetadataProvider, Tag};

/// The horizontal kerning adjustment, in pixels, placed on glyph `first` when
/// followed by the font's space glyph at `size` px and normalised variable-axis
/// coordinates `coords` (F2Dot14 bits).
///
/// Returns `0.0` when the font cannot be read, lacks a space glyph, or defines
/// no horizontal kerning for `(first, space)`.
pub(crate) fn before_space(font: &FontData, coords: &[i16], size: f64, first: u32) -> f64 {
    let Ok(font) = FontRef::from_index(font.data.data(), font.index) else {
        return 0.0;
    };
    let Ok(head) = font.head() else {
        return 0.0;
    };
    let upem = f64::from(head.units_per_em());
    if upem <= 0.0 {
        return 0.0;
    }
    let Some(space) = font.charmap().map(' ').filter(|id| id.to_u32() != 0) else {
        return 0.0;
    };
    let first = GlyphId::new(first);
    let coords: Vec<F2Dot14> = coords.iter().map(|&c| F2Dot14::from_bits(c)).collect();
    let units =
        gpos_kern(&font, &coords, first, space).unwrap_or_else(|| legacy_kern(&font, first, space));
    units * size / upem
}

/// Looks up `(first, space)` across all `GPOS` `kern` feature lookups.
///
/// Returns `None` when the font has no `GPOS` table or no `kern` feature
/// record, so callers know to fall back to the legacy `kern` table only when
/// `GPOS` does not handle kerning itself.
fn gpos_kern(
    font: &FontRef<'_>,
    coords: &[F2Dot14],
    first: GlyphId,
    space: GlyphId,
) -> Option<f64> {
    let gpos = font.gpos().ok()?;
    let features = gpos.feature_list().ok()?;
    let lookups = gpos.lookup_list().ok()?;
    let var_store = (!coords.is_empty())
        .then(|| {
            font.gdef()
                .ok()
                .and_then(|g| g.item_var_store())
                .and_then(Result::ok)
        })
        .flatten();
    let subst = matching_substitutions(&gpos, var_store.as_ref(), coords);
    let mut kern_lookups: Vec<u16> = Vec::new();
    let mut found_feature = false;
    for (index, record) in features.feature_records().iter().enumerate() {
        if record.feature_tag() != Tag::new(b"kern") {
            continue;
        }
        found_feature = true;
        let feature_index = u16::try_from(index).ok()?;
        let feature = substituted_feature(&subst, feature_index)
            .or_else(|| record.feature(features.offset_data()).ok());
        if let Some(feature) = feature {
            kern_lookups.extend(feature.lookup_list_indices().iter().map(|i| i.get()));
        }
    }
    if !found_feature {
        return None;
    }
    // Multi-script fonts share lookups across script records; deduplicate so
    // each lookup applies at most once.
    kern_lookups.sort_unstable();
    kern_lookups.dedup();
    let mut total = 0.0;
    for lookup_index in kern_lookups {
        let Ok(lookup) = lookups.lookups().get(usize::from(lookup_index)) else {
            continue;
        };
        let Ok(PositionSubtables::Pair(subtables)) = lookup.subtables() else {
            continue;
        };
        // Within one lookup, the first subtable that matches consumes it.
        for subtable in subtables.iter().flatten() {
            if let Some(delta) =
                pair_pos_x_advance(&subtable, first, space, var_store.as_ref(), coords)
            {
                total += delta;
                break;
            }
        }
    }
    Some(total)
}

/// Finds the first matching `FeatureVariations` substitution table for `coords`,
/// if any, returning pairs of `(feature_index, Feature)`.
fn matching_substitutions<'a>(
    gpos: &skrifa::raw::tables::gpos::Gpos<'a>,
    var_store: Option<&ItemVariationStore<'a>>,
    coords: &[F2Dot14],
) -> Vec<(u16, Feature<'a>)> {
    if coords.is_empty() {
        return Vec::new();
    }
    let Some(Ok(variations)) = gpos.feature_variations() else {
        return Vec::new();
    };
    let data = variations.offset_data();
    for record in variations.feature_variation_records() {
        let matches = match record.condition_set(data) {
            None => true,
            Some(Ok(conditions)) => conditions
                .evaluate(coords, |packed| {
                    let index = DeltaSetIndex {
                        outer: (packed >> 16) as u16,
                        inner: (packed & 0xFFFF) as u16,
                    };
                    Ok(var_store
                        .and_then(|store| store.compute_delta(index, coords))
                        .map_or(0.0, |d| d.to_f64()))
                })
                .unwrap_or(false),
            Some(Err(_)) => false,
        };
        if !matches {
            continue;
        }
        let Some(Ok(table)) = record.feature_table_substitution(data) else {
            return Vec::new();
        };
        let subst_data = table.offset_data();
        return table
            .substitutions()
            .iter()
            .filter_map(|entry| {
                let feature = entry.alternate_feature(subst_data).ok()?;
                Some((entry.feature_index(), feature))
            })
            .collect();
    }
    Vec::new()
}

fn substituted_feature<'a>(
    substitutions: &[(u16, Feature<'a>)],
    feature_index: u16,
) -> Option<Feature<'a>> {
    substitutions
        .iter()
        .find(|(idx, _)| *idx == feature_index)
        .map(|(_, feature)| feature.clone())
}

/// Evaluates `value_record1`'s horizontal advance adjustment in a `PairPos`
/// subtable when `subtable` matches `(first, space)`.
///
/// `ValueRecord::x_advance_device()` resolves device/variation offsets relative
/// to `record.offset_data()` (`PairSet` for formats 1/3, `PairPos` for formats
/// 2/4), matching the shaper.
fn pair_pos_x_advance(
    subtable: &PairPos<'_>,
    first: GlyphId,
    space: GlyphId,
    var_store: Option<&ItemVariationStore<'_>>,
    coords: &[F2Dot14],
) -> Option<f64> {
    match subtable {
        PairPos::Format1(t) => {
            let first16 = GlyphId16::try_from(first).ok()?;
            let space16 = GlyphId16::try_from(space).ok()?;
            let cov_idx = usize::try_from(t.coverage().ok()?.get(first16)?).ok()?;
            let pair_set = t.pair_sets().get(cov_idx).ok()?;
            let record = pair_set.find_pair_value_record(space16)?;
            Some(value_x_advance(record.value_record1(), var_store, coords))
        }
        PairPos::Format2(t) => {
            t.coverage().ok()?.get(first)?;
            let c1 = u16::try_from(t.class_def1().ok()?.get(first)).ok()?;
            let c2 = u16::try_from(t.class_def2().ok()?.get(space)).ok()?;
            let [v1, _] = t.value_record_refs(c1, c2)?;
            Some(value_x_advance(&v1, var_store, coords))
        }
        PairPos::Format3(t) => {
            let cov_idx = usize::try_from(t.coverage().ok()?.get(first)?).ok()?;
            let pair_set = t.pair_sets().get(cov_idx).ok()?;
            let space_u32 = space.to_u32();
            let record = pair_set
                .pair_value_records()
                .iter()
                .flatten()
                .find(|r| r.second_glyph().to_u32() == space_u32)?;
            Some(value_x_advance(record.value_record1(), var_store, coords))
        }
        PairPos::Format4(t) => {
            t.coverage().ok()?.get(first)?;
            let c1 = u16::try_from(t.class_def1().ok()?.get(first)).ok()?;
            let c2 = u16::try_from(t.class_def2().ok()?.get(space)).ok()?;
            let [v1, _] = t.value_record_refs(c1, c2)?;
            Some(value_x_advance(&v1, var_store, coords))
        }
    }
}

/// Horizontal advance adjustment in design units, including any variable-font
/// `VariationIndex` delta (kept fractional until scaled to pixels, matching
/// the shaper).
fn value_x_advance(
    record: &ValueRecord<'_>,
    var_store: Option<&ItemVariationStore<'_>>,
    coords: &[F2Dot14],
) -> f64 {
    let mut total = f64::from(record.x_advance().unwrap_or(0));
    if let (Some(store), false) = (var_store, coords.is_empty())
        && let Some(Ok(DeviceOrVariationIndex::VariationIndex(var_idx))) = record.x_advance_device()
    {
        let idx = DeltaSetIndex {
            outer: var_idx.delta_set_outer_index(),
            inner: var_idx.delta_set_inner_index(),
        };
        if let Some(delta) = store.compute_delta(idx, coords) {
            total += delta.to_f64();
        }
    }
    total
}

/// Horizontal kerning adjustment for `(first, space)` from legacy `kern`
/// subtables.
fn legacy_kern(font: &FontRef<'_>, first: GlyphId, space: GlyphId) -> f64 {
    let Ok(kern) = font.kern() else {
        return 0.0;
    };
    let mut total = 0.0;
    for subtable in kern.subtables().flatten() {
        if !subtable.is_horizontal() || subtable.is_cross_stream() {
            continue;
        }
        let delta = match subtable.kind().ok() {
            Some(SubtableKind::Format0(st)) => st.kerning(first, space),
            Some(SubtableKind::Format2(st)) => st.kerning(first, space),
            Some(SubtableKind::Format3(st)) => st.kerning(first, space),
            _ => None,
        };
        if let Some(delta) = delta {
            total += f64::from(delta);
        }
    }
    total
}
