### D408. Each tool of a composition of nodes blurs its own motion

- **Decision:** `MotionBlur` of a `Transform`, a `Merge`, a `TextPlus` or a mask is the motion blur of the layer it moves ([D57](D057-motion-blur-samples-a-layer-motion-over-the-shutter.md)).
  - **`ShutterAngle`** is the shutter's angle. It opens half of that before the frame, so the blur lies evenly about where things are.
  - **`Quality`** counts the moments to a side, so a frame takes at least twice as many.
  - **Only what a tool moves is blurred by it.** A layer blurs all of its motion, that of the nulls it hangs from included. So where a motion that is blurred meets one that is not, or one with another shutter, the picture between them is a composition of its own. What stands still changes nothing and needs none.
  - **Several layers that move together** are blurred as the one picture they are, a composition too.
  - A composition has one shutter. Where its layers want different ones it takes the longest, which the report names.
- **Why:** titles come in within a few frames. Without the blur their files ask for they jump.
- **Evidence:** the application's published manual says what the settings do. 360 degrees expose a whole frame, a quality of 2 is a moment to each side, and larger angles blur further. `CenterBias` moves the blur's middle, which without it is the frame.
- **Not confirmed**, and named in the report: that the shutter is open for 180 degrees where a file does not say. The few files at hand that state one have 90, 180, 260 or 360.
- **Not read, and named:** `CenterBias`, `SampleSpread`, and a blur that is switched on and off, which is on all along.
