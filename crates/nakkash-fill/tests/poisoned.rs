//! Every item is written over whatever the block held: vectors filled in
//! blocks the allocator hands out filled with poison, under either byte,
//! hold only what they were made of.

use nakkash_fill::{filled, filled_from};
use nakkash_machine::{GivesBack, blocks};
use rstest::rstest;

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;

/// Pixels in a block well past the store's mebibyte.
const LEN: usize = 300_000;

#[rstest]
#[case::poison_ff(0xFF)]
#[case::poison_7f(0x7F)]
fn a_poisoned_block_holds_only_what_was_made(#[case] byte: u8) {
    blocks::set_poison(Some(byte));
    let mut cleared: Vec<[f32; 4]> = Vec::with_capacity(LEN);
    filled(&mut cleared, LEN, 16_384, |_| [0.0; 4]);
    let mut made: Vec<[f32; 4]> = Vec::with_capacity(LEN);
    filled(&mut made, LEN, 16_384, |i| [i as f32; 4]);
    let mut copied: Vec<[f32; 4]> = Vec::with_capacity(LEN);
    filled_from(&mut copied, &made, 16_384, |_, p| *p);
    blocks::set_poison(None);
    assert!(cleared.iter().all(|p| p.map(f32::to_bits) == [0; 4]));
    assert!(made.iter().enumerate().all(|(i, p)| *p == [i as f32; 4]));
    assert!(copied == made);
}
