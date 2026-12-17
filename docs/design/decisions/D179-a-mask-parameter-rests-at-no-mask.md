### D179. A mask parameter rests at no mask

- **Decision:** An effect parameter of the path type (the SDK's control code 12) names one of the layer's masks by its index among them, and stores 0 when it names none. The import takes 0 as that parameter's default, as it takes a slider's or a popup's default from the effect's own definition. A row that is right only at its default (`OnlyDefault`) is therefore quiet for a path parameter at 0 and reports any other value.
- **Why:**
  - The definition of a path parameter stores no default, so every one read as off its default: the 76 `Fill Mask` parameters of `ADBE Fill` in the corpus (4 samples) were reported as "filling only inside a mask" although each stores 0, no mask, and fills the whole layer as the scene's `fill` does.
  - A false report hides the real gaps of a sample and counts it as one gap away from passing when it is not.
- **Consequences:** Only the report changes; no scene and no frame does. A Fill that does name a mask is still reported, until the scene's `fill` can be limited to a mask. Any other effect whose mask parameter is mapped the same way gains the same default.
