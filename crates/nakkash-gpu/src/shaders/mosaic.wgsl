// The mosaic (`mosaic.rs`): each block's colour, then every pixel of a
// block painted with it.
//
// The host works out which block each pixel is in, as the CPU does, so the
// blocks' edges are the CPU's to the pixel: for an upright layer the block
// column of each column of pixels and the block row of each row, else the
// block of each pixel. `means` sums the pixels in each block's box that
// are in the block and `centers` copies the pixel under each block's
// middle, one invocation a block, into `dst`, a block's colour each;
// `paint` then writes every pixel from them. Pixels are premultiplied RGBA
// floats.

struct Params {
    // How many invocations run, how many one row of workgroups covers, and
    // the grid's width and height.
    count: u32,
    row: u32,
    width: u32,
    height: u32,
    // How many blocks across; whether `table` holds blocks by column and
    // row (1) or by pixel (0); where the rows' blocks, the blocks' boxes
    // and the pixels under their middles start in it.
    across: u32,
    upright: u32,
    rows_at: u32,
    boxes_at: u32,
    centers_at: u32,
}

// No block: a column, row or middle outside the box or the grid.
const OUTSIDE: u32 = 0xffffffffu;

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> dst: array<vec4<f32>>;
// The layer's pixels.
@group(0) @binding(2) var<storage, read> src: array<vec4<f32>>;
// Which block each pixel is in (see the top), then each block's box of
// pixels, x0, y0 and the past-last x1, y1, then each block's middle pixel.
@group(0) @binding(3) var<storage, read> table: array<u32>;
// Each block's colour.
@group(0) @binding(4) var<storage, read> blocks: array<vec4<f32>>;

fn index(gid: vec3<u32>) -> u32 {
    return gid.y * params.row + gid.x;
}

// The block pixel `i` is in, as an index row by row; OUTSIDE for none.
fn block_of(i: u32) -> u32 {
    if params.upright == 0u {
        return table[i];
    }
    let column = table[i % params.width];
    let block_row = table[params.rows_at + i / params.width];
    if column == OUTSIDE || block_row == OUTSIDE {
        return OUTSIDE;
    }
    return block_row * params.across + column;
}

// Each block's mean: the sum of its pixels over how many there are. The
// sum is in 32-bit floats, where the CPU's is in 64, so a mean may differ
// by the last bits.
@compute @workgroup_size(256)
fn means(@builtin(global_invocation_id) gid: vec3<u32>) {
    let b = index(gid);
    if b >= params.count {
        return;
    }
    let at = params.boxes_at + 4u * b;
    var sum = vec4<f32>(0.0);
    var n = 0u;
    for (var y = table[at + 1u]; y < table[at + 3u]; y++) {
        for (var x = table[at]; x < table[at + 2u]; x++) {
            let i = y * params.width + x;
            if block_of(i) == b {
                sum += src[i];
                n += 1u;
            }
        }
    }
    if n == 0u {
        dst[b] = vec4<f32>(0.0);
    } else {
        dst[b] = sum / f32(n);
    }
}

// Each block's pixel under its middle; transparent when it is off the grid.
@compute @workgroup_size(256)
fn centers(@builtin(global_invocation_id) gid: vec3<u32>) {
    let b = index(gid);
    if b >= params.count {
        return;
    }
    let at = table[params.centers_at + b];
    if at == OUTSIDE {
        dst[b] = vec4<f32>(0.0);
    } else {
        dst[b] = src[at];
    }
}

// Every pixel its block's colour; one outside the box keeps its own.
@compute @workgroup_size(256)
fn paint(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = index(gid);
    if i >= params.count {
        return;
    }
    let b = block_of(i);
    if b == OUTSIDE {
        dst[i] = src[i];
    } else {
        dst[i] = blocks[b];
    }
}
