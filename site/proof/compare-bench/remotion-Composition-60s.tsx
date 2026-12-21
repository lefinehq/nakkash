import { AbsoluteFill, Composition, Easing, continueRender, delayRender, interpolate, staticFile, useCurrentFrame } from "remotion";

// The font, loaded before the first frame (Remotion's documented FontFace + delayRender pattern).
const waitForFont = delayRender("Inter Variable");
const inter = new FontFace("Inter Variable", `url('${staticFile("InterVariable.ttf")}') format('truetype')`, { weight: "100 900" });
inter.load().then(() => { document.fonts.add(inter); continueRender(waitForFont); }).catch((err) => console.log("font", err));

const S = 30; // fps
const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
const out = Easing.out(Easing.cubic);
const inOut = Easing.inOut(Easing.cubic);
// a tween from a to b over seconds [t0, t1]
const tw = (f: number, t0: number, t1: number, a: number, b: number, easing: (t: number) => number) =>
  interpolate(f, [t0 * S, t1 * S], [a, b], { ...clamp, easing });

export const MyComponent: React.FC = () => {
  const f = useCurrentFrame() % 300;
  const barX = tw(f, 0, 2, 0, 1, out);
  const boxX = f < 5 * S ? tw(f, 1, 5, 0, 960, inOut) : tw(f, 5, 9, 960, 0, inOut);
  const boxR = tw(f, 1, 9, 0, 180, inOut);
  const dotS = tw(f, 0.5, 1.5, 0, 1, out);
  const dotY = f < 6 * S ? tw(f, 2, 6, 0, 180, inOut) : tw(f, 6, 9, 180, 0, inOut);
  const titleY = tw(f, 0.5, 1.5, 40, 0, out);
  const titleO = f < 9 * S ? tw(f, 0.5, 1.5, 0, 1, out) : tw(f, 9, 9.8, 1, 0, inOut);
  return (
    <AbsoluteFill style={{ backgroundColor: "#0b0b10" }}>
      <div style={{ position: "absolute", left: 560, top: 948, width: 800, height: 24, borderRadius: 12, background: "#46d19e", transform: `scaleX(${barX})` }} />
      <div style={{ position: "absolute", left: 320, top: 420, width: 320, height: 320, borderRadius: 48, background: "#5b8cff", transform: `translateX(${boxX}px) rotate(${boxR}deg)` }} />
      <div style={{ position: "absolute", left: 860, top: 480, width: 200, height: 200, borderRadius: "50%", background: "#ffb547", transform: `translateY(${dotY}px) scale(${dotS})` }} />
      <div style={{ position: "absolute", left: 0, width: 1920, top: 132, height: 96, lineHeight: "96px", textAlign: "center", fontFamily: "Inter Variable", fontSize: 96, fontWeight: 600, color: "#f2f4ff", opacity: titleO, transform: `translateY(${titleY}px)` }}>
        Write a scene.
      </div>
    </AbsoluteFill>
  );
};

export const MyComposition = () => (
  <Composition id="MyComp" component={MyComponent} durationInFrames={1800} fps={30} width={1920} height={1080} />
);
