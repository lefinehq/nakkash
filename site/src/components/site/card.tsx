/** The emissive horizon: a dark planet with a white-hot rim blooming into the hue. */
export const Horizon = ({ small }: { small?: boolean }) => (
  <div class={small ? "hz small" : "hz "} aria-hidden="true">
    <div class="hz-body" />
    <div class="hz-rim" />
    <div class="hz-bloom" />
  </div>
);
