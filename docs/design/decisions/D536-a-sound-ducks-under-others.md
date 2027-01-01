### D536. A sound ducks under others

- **Decision:** an `audio` or `comp` layer may name the sounds of its list its own comes down under: `"duck":"voice"`, or `"duck":"line-1 line-2 12dB"`.
  - It comes down by 10 dB unless it says another level, up to 60 dB, and multiplies with `volume`, so fades stay as they are written.
  - A sound is heard above -40 dBFS, as the mix plays it there, its `volume` and fades included and any ducking of its own left out. So the order of the layers does not matter, and two sounds may duck under each other.
  - It is down when the other sound begins: it takes 0.2 s to come down, ending there, and 0.6 s to come back from where the other ends. A pause of up to 1 s is bridged.
  - Those numbers suit a voice. Each can be said after the level, in any order, a word and its value: `above -24dB`, `attack 0s`, `hold 0s`, `release 0.15s`. Music under a drum: `"duck":"kick 6dB attack 0s hold 0s release 0.15s"`. Where the next sound begins before it is back, it goes down again from where it is.
  - What follows the sound, an `audio-spectrum` or a track with `@level`, sees it ducked, as the mix plays it.
- **Why:**
  - Words under music at the same level cannot be followed. Writing the keys by hand means finding each sentence in the file, and they are wrong as soon as the voice is recorded again, moved, or is a template's slot. A name stays right.
  - 10 dB is heard as half as loud. The music can still be made out, and a voice stands clear of it.
  - The levels are known before the mix starts, so the music is down by the first word. A compressor, which hears the voice as it comes, cuts into that word.
- **Not chosen:**
  - Letting `volume` follow a level with `@level`. It moves with every syllable, and the music pumps.
  - Keys of their own for the level and the times. They mean nothing without `duck`, and a layer has many keys already.
  - Writing `volume` keys from a command. They go stale when the voice changes.
