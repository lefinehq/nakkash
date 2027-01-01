### D540. A text is measured however short it stays

- **Decision:** `contrast` measures two frames a second, and also the middle of every stay of a text that falls between two of them, when it lasts at least 0.1 s. Only that text is measured there.
- **Why:** fast type shows a word for a third of a second. One that came and went between two samples was never measured, so an unreadable one passed unseen.
- **Not chosen:**
  - More samples a second for every text. Each costs four drawings, and nearly all would measure what was measured before.
  - Stays under 0.1 s. A flicker of a frame or two is over before anything is read, and a strobe has hundreds.
