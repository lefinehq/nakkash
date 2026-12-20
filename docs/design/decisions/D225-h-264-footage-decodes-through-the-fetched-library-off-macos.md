### D225. H.264 footage decodes through the fetched library off macOS

**Status:** accepted, 2026-12-19.

**Context.** H.264 footage decoded only through the operating system's decoder, so only on macOS ([D60](D060-h-264-footage-decodes-through-the-system-decoder.md)). On Linux every H.264 clip was "video footage in H.264 (drawn as nothing)": 49 of the corpus's samples, and the Linux fidelity runs measured them with white where the footage shows. Since [D184](D184-h-264-on-linux-from-a-fetched-library.md) the codec store may keep Cisco's OpenH264 library for the encoder, and that library decodes too.

**Decision.**

- **Where.** On macOS nothing changes: VideoToolbox decodes. Elsewhere `nakkash-video` decodes H.264 through the OpenH264 library at the path the caller offers (`offer_h264_library`), loaded at run time through the `openh264` binding with only its `libloading` feature, as the encoder does: none of the library's source is compiled in and nakkash never ships it. The CLI offers the library the codec store keeps for the platform (`nakkash codecs fetch`) when it starts. Without it, H.264 footage is reported and drawn as nothing as before, and the report names the command.
- **Feeding.** Each sample's length-prefixed NAL units go in as a byte stream with start codes. A new decoder first gets the parameter sets of `avcC`, one per call; the library refuses a call that holds more than one unit before a picture's slices.
- **Pictures in show order.** The library holds pictures back and hands them out in the order they show. A decoder can now say so: `Output::Shown` carries the pictures that are next to show. The clip keeps the samples decoded and still waiting, by the time they show, and gives each picture to the earliest of them. To get a sample's picture it decodes past that sample until the picture comes out, and at the end of the track it takes what the decoder still holds. The system's decoder still returns each sample's own picture (`Output::Own`), as do the Animation and Photo JPEG decoders.
- **Where decoding starts.** A decoder can refuse a sync sample as a starting point (`Decoder::starts`). The library starts only from an instantaneous decoding refresh, so a seek that lands in a group whose sync sample is only a recovery point (an open group of pictures) starts from an earlier sync sample it accepts. Past the target, a sample shown before the sync sample decoding started from is a leading picture of an open group and refers to pictures before it, so it is left out.
- **Colour** is unchanged: the 4:2:0 planes are copied out with Cb and Cr interleaved and converted by the same code as the system decoder's ([D60](D060-h-264-footage-decodes-through-the-system-decoder.md)).

**Why.**

- Measured on the development Mac against VideoToolbox on all eleven H.264 test clips (B-frames, open groups, BT.601/709, full and limited range, untagged): every frame is identical, byte for byte. Through the library, every frame of the counting clips shows its own number in a straight pass, after any order of seeks and from a clip opened for it alone.
- Draining the library after every sample to get decode order does not work: it runs out of pictures a few B-frames later (state `0x4000`) and fails every sample after. Started from a recovery-point sync sample it fails every sample (`0x12`).
- It is what [D13](D013-codec-licence-policy.md) allows: Cisco builds and distributes the library and pays the format's royalties.
- The unsafe code stays in the binding ([D48](D048-unsafe-code-lives-only-in-platform-bindings.md)): the decoder uses only the binding's safe calls.

**What is verified and what is derived.** Verified by tests: the parameter sets come out of `avcC` whole and in order, and a cut record is refused; only a sample with an IDR slice is a starting point; a library that does not load fails the clip's opening; with the library kept in the store `NAKKASH_CACHE` names (never downloaded by a test), the frames above. Measured by hand: the Linux corpus samples with H.264 footage, before and after.

**Consequences.** A Linux machine that has run `nakkash codecs fetch` draws H.264 footage, so its fidelity runs measure the 49 samples with footage as the Mac does. A seek in a clip made of open groups may decode one group more off macOS. The library decodes 8-bit 4:2:0 progressive streams; 10-bit, 4:2:2 and interlaced H.264 still need the system's decoder. **Not now:** HEVC off macOS; Windows.
