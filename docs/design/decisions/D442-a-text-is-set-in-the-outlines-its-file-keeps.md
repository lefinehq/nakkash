### D442. A text is set in the outlines its file keeps

- **Decision:** a Lottie file may keep the outline and the advance of each character its texts show. The import makes a TrueType font of them, `<font>-Outlines.ttf`, saves it beside the scene ([D438](D438-files-inside-a-project-are-saved-beside-its-scene.md)) and sets the texts in it. They stay live text.
  - Outlines are written on 16,384 units an em, their cubics as quadratics at most half a unit away.
  - A character the texts show and the file has no outline for is empty and takes no room, as in the player.
- **Why:**
  - The player draws these outlines, so the picture is the same on a machine without the font.
  - As text it can be changed, by hand or through a slot, as long as the new words use characters the file has. Text drawn as shapes could not.
- **Consequence:** the outlines are only those of the characters used. For other words the scene has to name the whole font.
- **Not chosen:**
  - Shape layers for each letter: text animators and slots would have nothing to work on.
  - Looking for the font on the machine: the same file would then look different from one machine to the next ([D33](D033-text-is-shaped-from-font-assets.md)).
