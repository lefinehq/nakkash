### D430. A video has a keyframe every so many seconds

- **Decision:** a video file has a keyframe at least every 1 s at `draft`, 2 s at `web` and 0.5 s at `master`, in every codec. `--keyframe-every 0.5s`, or `15f`, sets another interval; a batch variant's `render` takes it as `keyframe_every`. It is rounded down to whole frames, and a cut in the picture may add keyframes. ProRes refuses the option, since each of its frames is one.
- **Why:**
  - A player or an editor that jumps to a moment decodes from the keyframe before it. The interval was 240 frames, 8 s at 30 fps, so films reviewed by jumping back and forth were encoded a second time only for more keyframes ([#577](https://github.com/lefinehq/nakkash/issues/577)).
  - Seconds and not frames, so 24 and 60 fps behave the same.
  - `draft` is made to check timing and `master` to edit, both by jumping. `web` is mostly played through, and its size is paid at every view.
  - Cost against 240 frames, *measured* on a 19.5 s 1080p showcase film at 24 fps:

    | Quality | Interval | H.264 | HEVC |
    | --- | --- | --- | --- |
    | `draft` | 1 s | +7 % | +9 % |
    | `web` | 2 s | −3 % | +4 % |
    | `web` | 1 s | +4 % | +6 % |
    | `web` | 0.5 s | +13 % | +12 % |
    | `master` | 0.5 s | 0 % | +4 % |

    Three calm films of 4 to 5 s grow by 1 to 14 % in H.264 and HEVC at `web`, and by 14 to 40 % in AV1, where a still frame costs next to nothing and a keyframe is most of the file: 46 KB to 65 KB at the most. A size asked for with `--video-size` is met as before.
- **How:** the system's encoders pass the interval they are given by a frame or two (16 frames for 15, 50 for 48), so the frame that ends one is asked for as a keyframe.
