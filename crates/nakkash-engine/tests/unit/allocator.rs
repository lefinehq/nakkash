//! The allocator the crate's unit tests run on: [`GivesBack`], as the
//! `nakkash` binary installs it, so the big blocks a frame's thread holds
//! are counted ([`nakkash_machine::held`]) and the block store is wired to
//! the budget the first time a frame is drawn, as in a render.

use nakkash_machine::GivesBack;

#[global_allocator]
static ALLOCATOR: GivesBack = GivesBack;
