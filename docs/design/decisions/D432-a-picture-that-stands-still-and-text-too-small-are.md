### D432. A picture that stands still and text too small are reported

- **Decision:** `check` warns of two things a viewer meets and a list of layers does not show.
  - **`still`:** in a scene of 10 s and longer, the picture does not change at all for more than 1.5 s, `W still scene 899-999f 1.7s >1.5`.
  - **`small_text`:** for more than 1 s there is text on screen and the largest of it is under 32 px on a canvas whose short side is 1080 px, `W small_text eta 120-300f 22px <32`. A layer that means it says `"check":{"small_text":"intended"}` ([D132](D132-check-measures-what-can-show-tells-copies-once-and-skips.md)).
  - Both are measured in the one pass over the frames ([D90](D090-a-frame-is-drawn-from-a-plan-that-knows-what-each-drawing-is.md)), from the drawings `flash` reads and the frame's evaluated state, so no frame is drawn for them.
- **Why:**
  - An agent reads the report and not the film. The two commonest faults of a film nobody watched, a card that sits there and an interface shown whole in type nobody can read, passed every rule.
  - The limit of `still` was set between films. The longest dead stretch of the two best films at hand was 1.2 s, a closing card is held 1 to 1.5 s, and a film that felt slow had stretches of 2.4 s and 3.6 s.
  - `still` leaves scenes under 10 s alone, because those are title cards and lower thirds: with no such limit it warned on five of the shipped examples, all of them held on purpose.
- **Not chosen:**
  - Warning of each small text. An interface is full of them, and they are texture beside a line that can be read.
  - Rules of taste from the same source, against corner labels, counters, kickers above a headline and layouts set to the left. They are right for some films and wrong for others, so they belong in a skill and not in `check`.
  - A tolerance for change that hardly shows. Where that lies depends on the screen, and equal is equal on every machine.
