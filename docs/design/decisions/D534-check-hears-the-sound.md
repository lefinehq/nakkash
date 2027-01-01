### D534. `check` hears the sound

- **Decision:** `check` reads the sound files a scene plays and warns of three faults.
  - **`sound_cut`:** a sound is still to be heard for more than 0.1 s where what plays it ends, the scene, its composition or the span of a `comp` layer around it: `W sound_cut voice 299-299f 1.4s >0.1`. Heard is above -40 dBFS at the volume it has there. A layer that ends by its own `span`, or whose `volume` has come down to 0, says how it ends and is not reported. What would go on for longer than the whole scene lasts is music laid under it, and is measured: `M sound_cut music 449-449f 268.9s >0.1`.
  - **`overload`:** the mix peaks more than 1 dB above full scale, printed once, on `scene`, where it is loudest: `W overload scene 96-99f 2.3dB >1`. Every layer is heard as the mix plays it.
  - **`no_sound`:** the file of an audio layer cannot be read, or is in no format there is a decoder for, so it plays nothing: `W no_sound music 0-299f its file cannot be read`. The other rules still run.
  - All three belong to what is broken ([D493](D493-check-says-what-is-broken-and-measures-the-rest.md)). A layer that means it names `sound_cut` or `no_sound` in its `check`.
- **Why:**
  - An agent cannot hear the film and reads the report instead. A voice that lost its last words, a mix that crackles and a misspelled file name all passed as `OK`; the last one failed only at the render.
  - Music mastered to full scale decodes to peaks up to about 1 dB above it, which nobody hears. Two such sounds at once go far past that, and a 16-bit or AAC file cuts the peaks off.
  - Tried on 23 of our own films and professional templates with sound: one template lets a five-minute track run into the end of its 15 s, which is measured, and three of our films peak 1.4 to 3.7 dB above full scale, which nobody had noticed.
- **Not chosen:**
  - Reporting long silence, a film without a voice, or a loudness target. They are choices of the film.
  - Judging a sound its own `span` ends. Its maker wrote where it stops, and a hard stop on a cut is a common effect.
  - A limiter in the mix. It would change how a right scene sounds to hide that another is wrong.
