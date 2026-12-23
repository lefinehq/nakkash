//! The parameters that say nothing of a picture: how the application keeps
//! or shows an object, what it worked out from the rest, and how it handles
//! colours that no display of ours has.

use crate::motn::model::Kind;

/// Those every object may have, each with all under it.
const ANY: [&[u64]; 6] = [
    // How light falls on an object in a scene with lights, which none of
    // the files at hand has.
    &[1, 223],
    &[1, 230],
    &[1, 234],
    // How wide a range of colours is brought into another.
    &[1, 243],
    // How far a picture is blurred by a camera.
    &[1, 344],
    // Settings of materials letters may be made of, in a scene with depth.
    &[2, 2000],
];

/// Those of one kind of object.
fn own(kind: &Kind) -> &'static [&'static [u64]] {
    match kind {
        // The size a group is worked in, and how it is listed.
        Kind::Group => &[&[2, 302], &[2, 303], &[2, 312], &[2, 313], &[2, 315]],
        Kind::Shape => &[
            // Which way an outline is closed is with its points.
            &[2, 353, 116],
            // It is drawn to its end; how a mask is shown while working; it
            // is a mask; how a stroke is sampled.
            &[2, 353, 143],
            &[2, 353, 145],
            &[2, 353, 154],
            &[2, 353, 157],
            // How round the corners of an outline are that has none.
            &[2, 353, 152],
            &[2, 353, 159],
            // How a pen moved, which a line of one width does not show.
            &[2, 353, 108, 136],
            &[2, 353, 108, 138],
        ],
        Kind::Image => &[
            // The page of a document, and what is kept of the file's time.
            &[1, 301],
            &[1, 319],
            &[1, 320],
            // The size and the sort of a place for media.
            &[2, 311],
            &[2, 312],
            &[2, 313],
            &[2, 314],
            &[2, 321],
        ],
        Kind::CloneLayer => &[&[1, 311], &[1, 312]],
        Kind::Text => &[
            // The styles of paragraphs are read with the words.
            &[2, 354],
            // How letters are kept sharp.
            &[2, 351],
            &[2, 360],
            // What fills letters, outlines and shadows that have a colour,
            // the parts of a style that are noted whole, and which of the
            // application's styles it started as.
            &[14, 18],
            &[21, 25],
            &[30, 34],
            &[38],
            &[89],
            &[63],
            // How deep letters are scaled.
            &[8, 3],
        ],
        Kind::Generator => &[&[2, 1, 10002], &[2, 1, 10005]],
        _ => &[],
    }
}

/// Whether the parameter at `path` of an object of `kind`, or one it is
/// under, says nothing of its picture.
pub(super) fn is_unseen(kind: &Kind, path: &[u64]) -> bool {
    ANY.iter()
        .chain(own(kind))
        .any(|unseen| path.starts_with(unseen))
}
