//! One compression session, safe to use: frames in, in order, packets out.

use std::ffi::c_void;
use std::fmt;
use std::ptr::{self, NonNull};
use std::slice;
use std::sync::{Arc, Mutex, PoisonError};

use objc2_core_foundation::{
    CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_core_media::{
    CMSampleBuffer, CMTime, CMVideoCodecType,
    kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms, kCMSampleAttachmentKey_NotSync,
    kCMTimeInvalid, kCMVideoCodecType_AppleProRes4444, kCMVideoCodecType_H264,
    kCMVideoCodecType_HEVC,
};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferCreate, CVPixelBufferGetBaseAddress,
    CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRow,
    CVPixelBufferGetBytesPerRowOfPlane, CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags,
    CVPixelBufferUnlockBaseAddress, kCVImageBufferColorPrimaries_ITU_R_709_2,
    kCVImageBufferTransferFunction_ITU_R_709_2, kCVImageBufferYCbCrMatrix_ITU_R_709_2,
    kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, kCVPixelFormatType_4444AYpCbCr16,
};
use objc2_video_toolbox::{
    VTCompressionSession, VTEncodeInfoFlags, VTSessionSetProperty,
    kVTAlphaChannelMode_StraightAlpha, kVTCompressionPropertyKey_AllowFrameReordering,
    kVTCompressionPropertyKey_AlphaChannelMode, kVTCompressionPropertyKey_AverageBitRate,
    kVTCompressionPropertyKey_ColorPrimaries, kVTCompressionPropertyKey_ExpectedFrameRate,
    kVTCompressionPropertyKey_MaxKeyFrameInterval, kVTCompressionPropertyKey_ProfileLevel,
    kVTCompressionPropertyKey_Quality, kVTCompressionPropertyKey_RealTime,
    kVTCompressionPropertyKey_TransferFunction, kVTCompressionPropertyKey_YCbCrMatrix,
    kVTEncodeFrameOptionKey_ForceKeyFrame, kVTProfileLevel_H264_High_AutoLevel,
    kVTProfileLevel_HEVC_Main_AutoLevel,
};

/// The ticks of a frame: the timescale is the frame rate times this, so a
/// rate to a thousandth of a frame per second is exact.
const FRAME_TICKS: i64 = 1000;

/// The codecs of the system's encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    /// H.264, High profile.
    H264,
    /// HEVC, Main profile.
    Hevc,
    /// Apple ProRes 4444, with straight alpha: every frame a keyframe, for
    /// handing on to be edited.
    ProRes4444,
}

impl Codec {
    fn video_type(self) -> CMVideoCodecType {
        match self {
            Codec::H264 => kCMVideoCodecType_H264,
            Codec::Hevc => kCMVideoCodecType_HEVC,
            Codec::ProRes4444 => kCMVideoCodecType_AppleProRes4444,
        }
    }

    /// The name of the box that holds the decoder's configuration in MP4,
    /// for the codecs that have one.
    fn record_box(self) -> Option<&'static str> {
        match self {
            Codec::H264 => Some("avcC"),
            Codec::Hevc => Some("hvcC"),
            Codec::ProRes4444 => None,
        }
    }

    /// The pixels the codec takes.
    fn pixel_format(self) -> u32 {
        match self {
            Codec::H264 | Codec::Hevc => kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            Codec::ProRes4444 => kCVPixelFormatType_4444AYpCbCr16,
        }
    }
}

/// What a session encodes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    /// The codec.
    pub codec: Codec,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Frames per second, above zero.
    pub fps: f64,
    /// From 0 (smallest) to 1 (closest to the frames): the constant
    /// quality aimed at when there is no [`Settings::average_bitrate`].
    pub quality: f32,
    /// A keyframe at least this often, in frames: every multiple of it is
    /// one, and a cut in the picture may add others.
    pub keyframe_interval: u32,
    /// Bits a second to aim at on average, in place of the quality. The
    /// system's encoders spend less on frames that need less.
    pub average_bitrate: Option<u32>,
}

/// One frame as BT.709 limited-range 4:2:0 planes, rows without padding:
/// chroma is half the luma's size both ways, rounded up.
#[derive(Debug, Clone, Copy)]
pub struct Planes<'a> {
    /// Luma.
    pub y: &'a [u8],
    /// Blue-difference chroma.
    pub cb: &'a [u8],
    /// Red-difference chroma.
    pub cr: &'a [u8],
}

/// One frame, in the pixels its codec takes.
#[derive(Debug, Clone, Copy)]
pub enum Image<'a> {
    /// For H.264 and HEVC.
    Yuv420(Planes<'a>),
    /// For ProRes 4444: per pixel alpha, luma, blue and red difference, in
    /// that order, rows without padding; alpha in full range and straight,
    /// the rest in BT.709 limited range, scaled to 16 bits.
    Ayuv16(&'a [u16]),
}

/// One compressed frame: for H.264 and HEVC, NAL units, each after its
/// length in four bytes; for ProRes, one frame of its own bitstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    /// The NAL units.
    pub data: Vec<u8>,
    /// The number of the frame it shows, counting from 0.
    pub frame: u64,
    /// Whether it decodes without any frame before it.
    pub keyframe: bool,
}

/// A call into the system that failed, with the status it returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// What was being done.
    pub doing: String,
    /// The system's status code.
    pub status: i32,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} failed with status {}", self.doing, self.status)
    }
}

impl std::error::Error for Error {}

/// `Ok` when `status` is the system's success, else the error of `doing`.
fn check(doing: &str, status: i32) -> Result<(), Error> {
    match status {
        0 => Ok(()),
        status => Err(Error {
            doing: doing.to_owned(),
            status,
        }),
    }
}

/// Whether a session must take a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// The file is wrong without it.
    Required,
    /// It helps, and an encoder may refuse it.
    Hint,
}

/// The status of a property an encoder does not take.
const PROPERTY_NOT_SUPPORTED: i32 = -12900;

/// `Ok` when `status` is the system's success, else the error of `doing`
/// the thing `name`.
fn check_named(doing: &str, name: &str, status: i32) -> Result<(), Error> {
    match status {
        0 => Ok(()),
        status => Err(Error {
            doing: format!("{doing} `{name}`"),
            status,
        }),
    }
}

/// What the session's callback hands back, kept apart from the session so
/// the callback can reach it from the system's threads.
struct Output {
    codec: Codec,
    packets: Vec<Packet>,
    /// The decoder's configuration record, from the first frame.
    config: Option<Vec<u8>>,
    failure: Option<Error>,
}

/// One compression session.
pub struct Encoder {
    session: CFRetained<VTCompressionSession>,
    /// Shared with the callback, which holds a pointer to it until the
    /// session is invalidated in `drop`.
    output: Arc<Mutex<Output>>,
    settings: Settings,
    timescale: i32,
    frames: u64,
}

// SAFETY: a compression session may be called from any thread, one call at
// a time, which `&mut self` on every call that touches it ensures; the
// output it shares with the system's threads is behind a mutex.
unsafe impl Send for Encoder {}

impl Encoder {
    /// A session for `settings`, tagged BT.709, without reordered frames so
    /// packets come in the order they are shown.
    ///
    /// # Errors
    /// When the system has no encoder for the codec at this size, or refuses
    /// a setting.
    pub fn new(settings: Settings) -> Result<Encoder, Error> {
        let output = Arc::new(Mutex::new(Output {
            codec: settings.codec,
            packets: Vec::new(),
            config: None,
            failure: None,
        }));
        let refcon = Arc::as_ptr(&output).cast_mut().cast::<c_void>();
        let mut raw: *mut VTCompressionSession = ptr::null_mut();
        let width = i32::try_from(settings.width).unwrap_or(i32::MAX);
        let height = i32::try_from(settings.height).unwrap_or(i32::MAX);
        // SAFETY: no dictionaries are passed; `finished` has the callback's
        // signature; `refcon` points at the output, which outlives the
        // session (see `drop`); `raw` is a valid place for the result.
        let status = unsafe {
            VTCompressionSession::create(
                None,
                width,
                height,
                settings.codec.video_type(),
                None,
                None,
                None,
                Some(finished),
                refcon,
                NonNull::from(&mut raw),
            )
        };
        check("creating a compression session", status)?;
        let raw = NonNull::new(raw).ok_or(Error {
            doing: "creating a compression session".into(),
            status: -1,
        })?;
        // SAFETY: a session from `create` is ours to release.
        let session = unsafe { CFRetained::from_raw(raw) };
        let encoder = Encoder {
            session,
            output,
            settings,
            timescale: (settings.fps * FRAME_TICKS as f64).round() as i32,
            frames: 0,
        };
        encoder.configure()?;
        Ok(encoder)
    }

    /// Sets the session's properties: the colour for every codec, and the
    /// profile, quality and frame order for those with a choice of them.
    fn configure(&self) -> Result<(), Error> {
        // SAFETY: reading a constant of the framework.
        let primaries = unsafe { kCVImageBufferColorPrimaries_ITU_R_709_2 };
        // SAFETY: reading a constant of the framework.
        let transfer = unsafe { kCVImageBufferTransferFunction_ITU_R_709_2 };
        // SAFETY: reading a constant of the framework.
        let matrix = unsafe { kCVImageBufferYCbCrMatrix_ITU_R_709_2 };
        // SAFETY: reading a constant of the framework.
        let primaries_key = unsafe { kVTCompressionPropertyKey_ColorPrimaries };
        // SAFETY: reading a constant of the framework.
        let transfer_key = unsafe { kVTCompressionPropertyKey_TransferFunction };
        // SAFETY: reading a constant of the framework.
        let matrix_key = unsafe { kVTCompressionPropertyKey_YCbCrMatrix };
        // SAFETY: reading a constant of the framework.
        let real_time = unsafe { kVTCompressionPropertyKey_RealTime };
        let rate = CFNumber::new_f64(self.settings.fps);
        // SAFETY: reading a constant of the framework.
        let rate_key = unsafe { kVTCompressionPropertyKey_ExpectedFrameRate };
        let quality = CFNumber::new_f32(self.settings.quality);
        let average = self
            .settings
            .average_bitrate
            .map(|bits| CFNumber::new_i64(i64::from(bits)));
        let interval = CFNumber::new_i32(self.settings.keyframe_interval as i32);
        // A hint may be refused by an encoder that has no use for it; a
        // requirement may not, or the file would not be what was asked for.
        let mut properties: Vec<(&'static str, &CFString, &CFType, Need)> = vec![
            ("ColorPrimaries", primaries_key, primaries, Need::Required),
            ("TransferFunction", transfer_key, transfer, Need::Required),
            ("YCbCrMatrix", matrix_key, matrix, Need::Required),
            ("RealTime", real_time, CFBoolean::new(false), Need::Hint),
            ("ExpectedFrameRate", rate_key, &rate, Need::Hint),
        ];
        let profile = match self.settings.codec {
            // SAFETY: reading a constant of the framework.
            Codec::H264 => Some(unsafe { kVTProfileLevel_H264_High_AutoLevel }),
            // SAFETY: reading a constant of the framework.
            Codec::Hevc => Some(unsafe { kVTProfileLevel_HEVC_Main_AutoLevel }),
            Codec::ProRes4444 => None,
        };
        if let Some(profile) = profile {
            // SAFETY: reading a constant of the framework.
            let reordering = unsafe { kVTCompressionPropertyKey_AllowFrameReordering };
            // SAFETY: reading a constant of the framework.
            let profile_key = unsafe { kVTCompressionPropertyKey_ProfileLevel };
            // SAFETY: reading a constant of the framework.
            let quality_key = unsafe { kVTCompressionPropertyKey_Quality };
            // SAFETY: reading a constant of the framework.
            let interval_key = unsafe { kVTCompressionPropertyKey_MaxKeyFrameInterval };
            properties.extend([
                // Packets in the order they are shown: the MP4 writer
                // stores no composition offsets.
                (
                    "AllowFrameReordering",
                    reordering,
                    CFBoolean::new(false) as &CFType,
                    Need::Required,
                ),
                ("ProfileLevel", profile_key, profile, Need::Required),
                ("MaxKeyFrameInterval", interval_key, &interval, Need::Hint),
            ]);
            // A quality, or an average bitrate in its place: the session
            // takes one way of spending bits for its whole life, and a rate
            // set on a session that started with a quality is not taken.
            match &average {
                Some(average) => {
                    // SAFETY: reading a constant of the framework.
                    let key = unsafe { kVTCompressionPropertyKey_AverageBitRate };
                    properties.push(("AverageBitRate", key, average, Need::Required));
                }
                None => properties.push(("Quality", quality_key, &quality, Need::Required)),
            }
        } else {
            // SAFETY: reading a constant of the framework.
            let alpha_key = unsafe { kVTCompressionPropertyKey_AlphaChannelMode };
            // SAFETY: reading a constant of the framework.
            let straight = unsafe { kVTAlphaChannelMode_StraightAlpha };
            // The planes carry straight alpha; the default is premultiplied.
            properties.push(("AlphaChannelMode", alpha_key, straight, Need::Required));
        }
        for (name, key, value, need) in properties {
            // SAFETY: each key is a compression property, and each value
            // the type the framework documents for it.
            let status = unsafe { VTSessionSetProperty(&self.session, key, Some(value)) };
            match (status, need) {
                (PROPERTY_NOT_SUPPORTED, Need::Hint) => {}
                (status, _) => check_named("setting the compression property", name, status)?,
            }
        }
        Ok(())
    }

    /// Takes the next frame, and returns the packets ready so far.
    ///
    /// # Errors
    /// When the image is not of the session's size or pixels, or the
    /// system fails.
    pub fn encode(&mut self, image: Image<'_>) -> Result<Vec<Packet>, Error> {
        let buffer = self.pixel_buffer(image)?;
        let frame = self.frames;
        // SAFETY: making a time value has no preconditions.
        let shown = unsafe { CMTime::new(frame as i64 * FRAME_TICKS, self.timescale) };
        // SAFETY: making a time value has no preconditions.
        let duration = unsafe { CMTime::new(FRAME_TICKS, self.timescale) };
        // The system's encoders pass their own interval by a frame or two,
        // so the keyframe that ends one is asked for.
        let ends = frame.is_multiple_of(u64::from(self.settings.keyframe_interval.max(1)));
        let forced = (ends && self.settings.codec != Codec::ProRes4444).then(|| {
            // SAFETY: reading a constant of the framework.
            let key = unsafe { kVTEncodeFrameOptionKey_ForceKeyFrame };
            let yes: &CFType = CFBoolean::new(true);
            CFDictionary::<CFString, CFType>::from_slices(&[key], &[yes])
        });
        // SAFETY: `buffer` is an image buffer; the frame properties, when
        // there are any, are keyed by a string with the boolean the
        // framework documents for it; the frame's reference is its number, which the callback
        // reads as a number and never follows; no flags are asked for.
        let status = unsafe {
            self.session.encode_frame(
                &buffer,
                shown,
                duration,
                forced.as_deref().map(|forced| forced.as_opaque()),
                frame as usize as *mut c_void,
                ptr::null_mut(),
            )
        };
        check("encoding a frame", status)?;
        self.frames += 1;
        self.take()
    }

    /// Aims a session started with an average bitrate at `bits` a second
    /// from the next frame on. A session started with a quality does not
    /// take it.
    ///
    /// # Errors
    /// When the system refuses the rate.
    pub fn set_average_bitrate(&mut self, bits: u32) -> Result<(), Error> {
        let value = CFNumber::new_i64(i64::from(bits));
        // SAFETY: reading a constant of the framework.
        let key = unsafe { kVTCompressionPropertyKey_AverageBitRate };
        // SAFETY: the key is a compression property and the value the
        // number the framework documents for it.
        let status = unsafe { VTSessionSetProperty(&self.session, key, Some(&value)) };
        check_named("setting the compression property", "AverageBitRate", status)?;
        self.settings.average_bitrate = Some(bits);
        Ok(())
    }

    /// Encodes every frame still held and returns their packets.
    ///
    /// # Errors
    /// When the system fails.
    pub fn finish(&mut self) -> Result<Vec<Packet>, Error> {
        // SAFETY: reading a constant of the framework.
        let all = unsafe { kCMTimeInvalid };
        // SAFETY: an invalid time asks for every pending frame.
        let status = unsafe { self.session.complete_frames(all) };
        check("completing the frames", status)?;
        self.take()
    }

    /// The decoder's configuration record (`avcC` or `hvcC`), once a frame
    /// has come out.
    pub fn config(&self) -> Option<Vec<u8>> {
        self.output
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .config
            .clone()
    }

    /// The packets the callback has handed back, or its first failure.
    fn take(&self) -> Result<Vec<Packet>, Error> {
        let mut output = self.output.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(failure) = output.failure.take() {
            return Err(failure);
        }
        Ok(std::mem::take(&mut output.packets))
    }

    /// A pixel buffer holding `image`, in the pixels the codec takes.
    fn pixel_buffer(&self, image: Image<'_>) -> Result<CFRetained<CVPixelBuffer>, Error> {
        let (width, height) = (self.settings.width as usize, self.settings.height as usize);
        let fits = match image {
            Image::Yuv420(planes) => {
                let chroma = width.div_ceil(2) * height.div_ceil(2);
                self.settings.codec != Codec::ProRes4444
                    && planes.y.len() == width * height
                    && planes.cb.len() == chroma
                    && planes.cr.len() == chroma
            }
            Image::Ayuv16(samples) => {
                self.settings.codec == Codec::ProRes4444 && samples.len() == width * height * 4
            }
        };
        if !fits {
            return Err(Error {
                doing: "taking an image of another size or kind".into(),
                status: -1,
            });
        }
        let mut raw: *mut CVPixelBuffer = ptr::null_mut();
        // SAFETY: no attributes are passed; `raw` is a valid place for the
        // result.
        let status = unsafe {
            CVPixelBufferCreate(
                None,
                width,
                height,
                self.settings.codec.pixel_format(),
                None,
                NonNull::from(&mut raw),
            )
        };
        check("making a pixel buffer", status)?;
        let raw = NonNull::new(raw).ok_or(Error {
            doing: "making a pixel buffer".into(),
            status: -1,
        })?;
        // SAFETY: a buffer from `CVPixelBufferCreate` is ours to release.
        let buffer = unsafe { CFRetained::from_raw(raw) };
        let lock = CVPixelBufferLockFlags(0);
        // SAFETY: locking for writing a buffer we own.
        let status = unsafe { CVPixelBufferLockBaseAddress(&buffer, lock) };
        check("locking a pixel buffer", status)?;
        let written = match image {
            Image::Yuv420(planes) => write_yuv420(&buffer, planes, width, height),
            Image::Ayuv16(samples) => write_ayuv16(&buffer, samples, width, height),
        };
        // SAFETY: unlocking the lock taken above, with the same flags.
        let unlocked = unsafe { CVPixelBufferUnlockBaseAddress(&buffer, lock) };
        if !written {
            return Err(Error {
                doing: "reaching a pixel buffer's planes".into(),
                status: -1,
            });
        }
        check("unlocking a pixel buffer", unlocked)?;
        Ok(buffer)
    }
}

/// Writes 4:2:0 `planes` into a locked bi-planar `buffer`: luma, then
/// chroma interleaved. False when the system gives no address.
fn write_yuv420(buffer: &CVPixelBuffer, planes: Planes<'_>, width: usize, height: usize) -> bool {
    let (chroma_width, chroma_height) = (width.div_ceil(2), height.div_ceil(2));
    let (Some((luma, luma_stride)), Some((chroma, chroma_stride))) =
        (plane(buffer, 0), plane(buffer, 1))
    else {
        return false;
    };
    // SAFETY: the buffer is locked and ours alone until unlocked; plane 0
    // holds `height` rows of `luma_stride` bytes.
    let luma = unsafe { slice::from_raw_parts_mut(luma.as_ptr(), luma_stride * height) };
    // SAFETY: as above, plane 1 holds `chroma_height` rows of
    // `chroma_stride` bytes, apart from plane 0.
    let chroma =
        unsafe { slice::from_raw_parts_mut(chroma.as_ptr(), chroma_stride * chroma_height) };
    for (row, line) in planes.y.chunks_exact(width).enumerate() {
        luma[row * luma_stride..][..width].copy_from_slice(line);
    }
    let rows = planes
        .cb
        .chunks_exact(chroma_width)
        .zip(planes.cr.chunks_exact(chroma_width));
    for (row, (cb, cr)) in rows.enumerate() {
        let line = &mut chroma[row * chroma_stride..][..chroma_width * 2];
        for (pair, (&b, &r)) in line.chunks_exact_mut(2).zip(cb.iter().zip(cr)) {
            pair.copy_from_slice(&[b, r]);
        }
    }
    true
}

/// Writes 16-bit AYCbCr `samples` into a locked single-plane `buffer`, each
/// sample little-endian. False when the system gives no address.
fn write_ayuv16(buffer: &CVPixelBuffer, samples: &[u16], width: usize, height: usize) -> bool {
    let base = CVPixelBufferGetBaseAddress(buffer);
    let stride = CVPixelBufferGetBytesPerRow(buffer);
    let Some(base) = NonNull::new(base.cast::<u8>()) else {
        return false;
    };
    // SAFETY: the buffer is locked and ours alone until unlocked; it holds
    // `height` rows of `stride` bytes.
    let bytes = unsafe { slice::from_raw_parts_mut(base.as_ptr(), stride * height) };
    for (row, line) in samples.chunks_exact(width * 4).enumerate() {
        let out = &mut bytes[row * stride..][..width * 8];
        for (pair, sample) in out.chunks_exact_mut(2).zip(line) {
            pair.copy_from_slice(&sample.to_le_bytes());
        }
    }
    true
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: tearing the session down before the output it calls back
        // into is dropped; no call reaches the callback after this returns.
        unsafe { self.session.invalidate() };
    }
}

/// Where plane `index` of a locked `buffer` starts, and the bytes a row
/// takes; none when the system gives no address.
fn plane(buffer: &CVPixelBuffer, index: usize) -> Option<(NonNull<u8>, usize)> {
    let base = CVPixelBufferGetBaseAddressOfPlane(buffer, index);
    let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, index);
    Some((NonNull::new(base.cast::<u8>())?, stride))
}

/// The session's callback: one compressed frame, or a failure, on one of the
/// system's threads.
unsafe extern "C-unwind" fn finished(
    output: *mut c_void,
    frame: *mut c_void,
    status: i32,
    _flags: VTEncodeInfoFlags,
    sample: *mut CMSampleBuffer,
) {
    // SAFETY: `output` is the pointer `Encoder::new` gave the session, to an
    // output that outlives it.
    let output = unsafe { &*output.cast_const().cast::<Mutex<Output>>() };
    let mut output = output.lock().unwrap_or_else(PoisonError::into_inner);
    if status != 0 {
        output.failure.get_or_insert(Error {
            doing: "encoding a frame".into(),
            status,
        });
        return;
    }
    // A frame the encoder dropped has no sample.
    let Some(sample) = NonNull::new(sample) else {
        return;
    };
    // SAFETY: the system passes a valid sample for the length of the call.
    let sample = unsafe { sample.as_ref() };
    match read(sample, frame as usize as u64) {
        Ok(packet) => {
            if output.config.is_none() {
                output.config = config(sample, output.codec);
            }
            output.packets.push(packet);
        }
        Err(failure) => {
            output.failure.get_or_insert(failure);
        }
    }
}

/// A sample's bytes and whether it is a keyframe.
fn read(sample: &CMSampleBuffer, frame: u64) -> Result<Packet, Error> {
    let failure = Error {
        doing: "reading a compressed frame".into(),
        status: -1,
    };
    // SAFETY: a valid sample.
    let block = unsafe { sample.data_buffer() }.ok_or(failure.clone())?;
    // SAFETY: a valid block buffer.
    let length = unsafe { block.data_length() };
    let mut data = vec![0u8; length];
    if length > 0 {
        let destination = NonNull::from(data.as_mut_slice()).cast::<c_void>();
        // SAFETY: `destination` holds `length` bytes.
        let status = unsafe { block.copy_data_bytes(0, length, destination) };
        check("reading a compressed frame", status)?;
    }
    Ok(Packet {
        data,
        frame,
        keyframe: is_keyframe(sample),
    })
}

/// Whether a sample decodes on its own: whether it lacks the "not sync"
/// attachment.
fn is_keyframe(sample: &CMSampleBuffer) -> bool {
    // SAFETY: a valid sample; nothing is created.
    let Some(attachments) = (unsafe { sample.sample_attachments_array(false) }) else {
        return true;
    };
    // SAFETY: the framework documents one dictionary per sample.
    let attachments = unsafe { attachments.cast_unchecked::<CFDictionary>() };
    let Some(first) = attachments.get(0) else {
        return true;
    };
    // SAFETY: attachment dictionaries are keyed by strings.
    let first = unsafe { first.cast_unchecked::<CFString, CFType>() };
    // SAFETY: reading a constant of the framework.
    let not_sync = unsafe { kCMSampleAttachmentKey_NotSync };
    !first
        .get(not_sync)
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .is_some_and(|value| value.as_bool())
}

/// The decoder's configuration record a sample's format carries.
fn config(sample: &CMSampleBuffer, codec: Codec) -> Option<Vec<u8>> {
    // SAFETY: a valid sample.
    let format = unsafe { sample.format_description() }?;
    // SAFETY: reading a constant of the framework.
    let key = unsafe { kCMFormatDescriptionExtension_SampleDescriptionExtensionAtoms };
    // SAFETY: a valid format description.
    let atoms = unsafe { format.extension(key) }?;
    let atoms = atoms.downcast::<CFDictionary>().ok()?;
    // SAFETY: the extension atoms are keyed by box name.
    let atoms = unsafe { atoms.cast_unchecked::<CFString, CFType>() };
    let name = CFString::from_static_str(codec.record_box()?);
    let record = atoms.get(&name)?.downcast::<CFData>().ok()?;
    Some(record.to_vec())
}

#[cfg(test)]
#[path = "../tests/unit/encoder.rs"]
mod tests;
