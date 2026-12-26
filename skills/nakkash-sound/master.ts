/**
 * The last step of a mix: its loudness as ITU-R BS.1770 measures it, a gain
 * to the loudness asked for, and a limiter that holds the peaks down.
 * A sound is one `Float32Array` a channel, at 48 kHz.
 */
import { readFileSync, writeFileSync } from "node:fs";

export type Sound = Float32Array[];

export const RATE = 48000;

/** Reads a WAV of 32-bit floats, which is what nakkash writes. */
export function readWav(path: string): Sound {
  const bytes = readFileSync(path);
  let channels = 0;
  for (let at = 12; at + 8 <= bytes.length; ) {
    const name = bytes.toString("latin1", at, at + 4);
    const size = bytes.readUInt32LE(at + 4);
    if (name === "fmt ") {
      if (bytes.readUInt16LE(at + 8) !== 3 || bytes.readUInt32LE(at + 12) !== RATE) {
        throw new Error(`${path} is not a 48 kHz float WAV`);
      }
      channels = bytes.readUInt16LE(at + 10);
    } else if (name === "data") {
      const length = Math.floor(Math.min(size, bytes.length - at - 8) / (4 * channels));
      return Array.from({ length: channels }, (_, c) =>
        Float32Array.from({ length }, (_, i) => bytes.readFloatLE(at + 8 + 4 * (i * channels + c))),
      );
    }
    at += 8 + size + (size % 2);
  }
  throw new Error(`${path} holds no sound`);
}

export function writeWav(path: string, sound: Sound): void {
  const channels = sound.length;
  const length = sound[0]!.length;
  const bytes = Buffer.alloc(44 + length * channels * 4);
  bytes.write("RIFF", 0, "latin1");
  bytes.writeUInt32LE(bytes.length - 8, 4);
  bytes.write("WAVEfmt ", 8, "latin1");
  bytes.writeUInt32LE(16, 16);
  bytes.writeUInt16LE(3, 20);
  bytes.writeUInt16LE(channels, 22);
  bytes.writeUInt32LE(RATE, 24);
  bytes.writeUInt32LE(RATE * channels * 4, 28);
  bytes.writeUInt16LE(channels * 4, 32);
  bytes.writeUInt16LE(32, 34);
  bytes.write("data", 36, "latin1");
  bytes.writeUInt32LE(bytes.length - 44, 40);
  sound.forEach((channel, c) => channel.forEach((v, i) => bytes.writeFloatLE(v, 44 + 4 * (i * channels + c))));
  writeFileSync(path, bytes);
}

/** `[b0, b1, b2, a1, a2]` of BS.1770's two filters at 48 kHz: the head's shelf, then the low cut. */
const WEIGHTING = [
  [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585],
  [1, -2, 1, -1.99004745483398, 0.99007225036621],
];

function weighted(channel: Float32Array): Float64Array {
  let from = Float64Array.from(channel);
  for (const [b0, b1, b2, a1, a2] of WEIGHTING as [number, number, number, number, number][]) {
    const to = new Float64Array(from.length);
    let [x1, x2, y1, y2] = [0, 0, 0, 0];
    for (let i = 0; i < from.length; i++) {
      const x = from[i]!;
      const y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
      [x2, x1, y2, y1] = [x1, x, y1, y];
      to[i] = y;
    }
    from = to;
  }
  return from;
}

const mean = (values: number[]): number => values.reduce((sum, v) => sum + v, 0) / values.length;
const lufs = (power: number): number => -0.691 + 10 * Math.log10(power);

/** Integrated loudness in LUFS; `-Infinity` for silence. */
export function loudness(sound: Sound): number {
  const channels = sound.map(weighted);
  const [block, hop] = [0.4 * RATE, 0.1 * RATE];
  const powers: number[] = [];
  for (let from = 0; from + block <= channels[0]!.length; from += hop) {
    let sum = 0;
    for (const channel of channels) for (let i = from; i < from + block; i++) sum += channel[i]! ** 2;
    powers.push(sum / block);
  }
  const heard = powers.filter((p) => lufs(p) > -70);
  if (!heard.length) return -Infinity;
  const gate = lufs(mean(heard)) - 10;
  return lufs(mean(heard.filter((p) => lufs(p) > gate)));
}

/** Windowed sincs that read the curve between two samples, a quarter, a half and three quarters along. */
const TAPS = 12;
const BETWEEN = [0.25, 0.5, 0.75].map((part) =>
  Array.from({ length: TAPS }, (_, k) => {
    const x = k - TAPS / 2 + 1 - part;
    return (Math.sin(Math.PI * x) / (Math.PI * x)) * Math.cos((Math.PI * x) / (TAPS + 1)) ** 2;
  }),
);

/**
 * How high the curve goes at each sample and up to the next, over all channels.
 * Between two samples under `quiet` it is not looked at.
 */
function heights(sound: Sound, quiet: number): Float32Array {
  const high = new Float32Array(sound[0]!.length);
  for (const channel of sound) {
    for (let i = 0; i < high.length; i++) {
      let top = Math.abs(channel[i]!);
      if (Math.max(top, Math.abs(channel[i + 1] ?? 0)) > quiet) {
        for (const taps of BETWEEN) {
          let v = 0;
          for (let k = 0; k < TAPS; k++) v += taps[k]! * (channel[i + k - TAPS / 2 + 1] ?? 0);
          top = Math.max(top, Math.abs(v));
        }
      }
      high[i] = Math.max(high[i]!, top);
    }
  }
  return high;
}

/** The true peak in dBFS. */
export function peak(sound: Sound): number {
  const top = (values: Float32Array): number => values.reduce((a, b) => Math.max(a, Math.abs(b)), 0);
  const sample = Math.max(...sound.map(top));
  return 20 * Math.log10(top(heights(sound, sample / 4)));
}

/**
 * `sound` times `gain`, turned down smoothly around every peak above
 * `ceiling`: the gain needed is known 5 ms ahead, held as long after, and
 * averaged over both, so it never steps and no peak passes.
 */
function limited(sound: Sound, gain: number, ceiling: number): Sound {
  const reach = 0.005 * RATE;
  const need = heights(sound, ceiling / gain / 4).map((h) => Math.min(1, ceiling / Math.max(h * gain, 1e-9)));
  const held = new Float32Array(need.length);
  const queue: number[] = [];
  let head = 0;
  for (let i = 0; i < need.length + reach; i++) {
    if (i < need.length) {
      while (queue.length > head && need[queue[queue.length - 1]!]! >= need[i]!) queue.pop();
      queue.push(i);
    }
    const at = i - reach;
    if (at < 0) continue;
    while (queue[head]! < at - reach) head++;
    held[at] = need[queue[head]!]!;
  }
  const smooth = new Float32Array(need.length);
  const value = (i: number): number => held[Math.min(Math.max(i, 0), held.length - 1)]!;
  let sum = 0;
  for (let i = -reach; i <= reach; i++) sum += value(i);
  for (let i = 0; i < smooth.length; i++) {
    smooth[i] = Math.min(sum / (2 * reach + 1), need[i]!);
    sum += value(i + reach + 1) - value(i - reach);
  }
  return sound.map((channel) => channel.map((v, i) => v * gain * smooth[i]!));
}

/** `sound` at `aim` LUFS, as near as the ceiling allows, with peaks at most `ceiling` dBFS. */
export function mastered(sound: Sound, aim: number, ceiling = -2): Sound {
  const now = loudness(sound);
  if (now === -Infinity) throw new Error("the film is silent");
  let gain = aim - now;
  let best = sound;
  // The limiter takes loudness away, so the gain makes up for it, up to 6 dB: more would flatten the hits.
  for (let turn = 0; turn < 4; turn++) {
    best = limited(sound, 10 ** (gain / 20), 10 ** (ceiling / 20));
    const short = aim - loudness(best);
    if (short < 0.1) break;
    gain = Math.min(gain + short, aim - now + 6);
  }
  return best;
}
