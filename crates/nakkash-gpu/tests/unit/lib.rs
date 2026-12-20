use super::*;

#[test]
fn a_4k_grid_fits_the_smallest_binding_an_adapter_may_have() {
    // WebGPU's floor for `max_storage_buffer_binding_size` is 128 MiB.
    assert!(grid_bytes(3840, 2160) <= 128 << 20);
    assert!(grid_bytes(7680, 4320) > 128 << 20);
}

#[test]
fn every_matte_mode_has_its_own_number() {
    let rows = [
        MatteMode::Alpha,
        MatteMode::AlphaInverted,
        MatteMode::Luma,
        MatteMode::LumaInverted,
    ]
    .map(matte_row);
    assert_eq!(rows, [0, 1, 2, 3]);
}

#[test]
fn an_error_on_the_device_is_counted_not_a_panic() {
    let gpu = match Gpu::open() {
        Ok(gpu) => gpu,
        Err(refusal) => {
            eprintln!("skipped: {refusal}");
            return;
        }
    };
    assert_eq!(Accelerator::faults(&gpu), 0);
    // Past the largest buffer the device makes: an error wgpu reports to
    // the handler, which would panic by default.
    let past = gpu.device.limits().max_buffer_size + PIXEL_BYTES;
    let buffer = gpu.buffer(past, BufferKind::Storage);
    assert!(Accelerator::faults(&gpu) >= 1);
    drop(buffer);
    let tally = gpu.tally();
    assert_eq!(tally.faults, Accelerator::faults(&gpu));
    assert!(tally.first_fault.is_some());
    assert_eq!(
        gpu.pool.held().held,
        0,
        "the buffer it could not make is dropped"
    );
}
