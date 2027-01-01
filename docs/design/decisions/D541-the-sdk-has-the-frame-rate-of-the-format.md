### D541. The SDK has the frame rate of the format

- **Decision:** `createScene` without `fps` makes a scene of 30 frames a second, as a scene file without `fps` is. It made one of 24.
- **Why:** the same film written in the two ways ran at two speeds, and nothing said so. The commands of the SDK that read a scene already took 30.
- **What changes:** a script that gives no `fps` and counts in frames plays a quarter faster; `fps: 24` brings back what it had.
