---
name: nakkash-sound
description: Gives a nakkash film its sound - music that carries it, a few effects made from plain words with each hit landing on the picture's frame, and a measured mix at web loudness. Use when a film is silent, when it needs a click, a whoosh, an impact or room sound, or when a sound has to land on a cut.
license: MIT
---

# Sound for a film

nakkash plays sound: a layer `{"id":"tap","audio":"sounds/tap.wav","offset":"120f","volume":0.6}` in a scene is mixed into the movie, from WAV, MP3, FLAC or Ogg. This skill says which sounds to use, makes them, sets their level and puts them on the right frame. You cannot hear the result, so measure it, and tell the user it needs their ears.

## Set up

In the project, `npm install @nakkash/sdk` (Node 22.18 or newer, or Bun). If this skill is installed outside the project, run `npm install --prefix <its folder> @nakkash/sdk`.

Effects are made by [earshot](https://github.com/Leonxlnx/earshot), on the user's own processor, with nothing uploaded. [uv](https://docs.astral.sh/uv/) runs it in a place of its own. Ask the user first: it takes about 800 MB on disk and the download can take several minutes. Then, before you start on the film:

```sh
node sound.ts --setup
```

After that it works offline, and nothing is ever downloaded without `--setup`. It runs on macOS, Windows on x64 and Linux with glibc; not on Windows on ARM or Alpine. There, or without earshot, give every cue a `file` of the user's.

## The order of work

1. **Lock the picture.** Name its moments with labels, and name those labels in the cues: then a cut that moves takes its sound along.
2. **Ask for the music.** It carries the film; effects only mark it. Use the user's own track. earshot has three short loops, `bed/warm`, `bed/playful` and `bed/8bit`, which are good enough for a draft.
3. **Choose two to five moments** for an effect, in the whole film. A sound on every cut is a cartoon. Read each frame from the scene's keys, not from memory.
4. **Use the thing's own sound**: a switch for a lamp, a car door for a tailgate, a key for typing. Never bells, chimes, marimba, piano or synth notes: they clash with the music's key.
5. **Stop the music once**, before the moment that matters, and let it come back on a hit. It is the strongest move there is.
6. **Lay, check and render**, as below. Then ask the user to listen.

## Cues

```json
[
  {"at": 0, "until": "close+3s", "file": "music/track.mp3", "volume": 0.7, "stops": ["close+4f"]},
  {"at": "request+52f", "want": "a push button pressed", "over": 14},
  {"at": "collect+3f", "sound": "car_door/slam"},
  {"at": "close+8f", "sound": "logo/bag", "over": 8}
]
```

```sh
node sound.ts film.json cues.json -o final.mp4              # make, lay, check, level, render
node sound.ts film.json cues.json --write film-sound.json   # only the scene with its sounds
```

`sound.ts` is in this skill's folder. The picture stays as it was. MP4 with sound needs macOS. On Linux and Windows, run `nakkash codecs fetch` once and write `-o final.mov`. In a `film.ts`, `laySounds(film, cues)` adds the layers before `runCli(film)`.

- **`at` is where the hit lands**, not where the file starts: a whoosh begins before its cut and peaks on it. `"from": "start"` begins there instead. On a cut, land the hit three or four frames after the picture changes at 60 fps, and a whoosh on the fastest frame of the move.
- **`want`** is the sound in words, **`sound`** a design by name, **`file`** a recording of the user's. Read what is printed for each: the design that was chosen, and any word that was not understood. If it is the wrong thing, name the design. These suit films: `tick/key`, `thump/door`, `title/bag`, `logo/bag`, `whoosh/fast`, `whoosh/sweep`, `drop/sack`, `car_door/slam`, `rise/breath`.
- **`until`** makes a bed: music, a room, a street. It fades in, holds at `volume` and fades out there. `seconds` asks for a longer one.
- **`stops`** are times at which a bed comes back, after 0.3 s of silence.
- **`seed`** gives another take. The same click nine times is a machine.
- Sounds laid before are replaced, so run it again after each change. What is in `sounds/` is made once and kept.

## Levels

A hit's level is set against what plays around it, so it holds when the music changes. `over` says by how many dB; it is 12 without it.

| Hit | `over` |
|---|---|
| Tick, key, or the hit after a stop | 8 |
| Pop, press, switch | 13-15 |
| The title or logo | 18 |

The film goes out at -14 LUFS with peaks at most -2 dBFS; `--to -16` aims elsewhere. If a hit cannot be loud enough, a note says so: turn the bed down.

## What to check

- The printed loudness is within 1 LUFS of the aim, and no note is left without an answer.
- Two to five effects, and one of them after a stop.
- The first sound within half a second, no dead air after the last.
- The film still works muted. Most people meet it that way.

## Rights

Sounds earshot makes are the user's to use. Music needs a licence that covers advertising. Never take a song from another film. In the handover, name the source of every file and say which sounds were made in code.

## Where this comes from

The sounds are made by [earshot](https://github.com/Leonxlnx/earshot) by Leon Lin. The numbers above come from its study of 35 motion films with sound, under the MIT licence ([LICENSE.txt](LICENSE.txt)). `sound.ts` was written for nakkash.
