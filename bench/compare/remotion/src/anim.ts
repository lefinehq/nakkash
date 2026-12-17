// What every brief shares: the frame rate, the curves the briefs name, a clamped tween in seconds,
// and Inter, loaded from the same file every tool in the suite draws its text with.
import React from "react";
import { continueRender, delayRender, Easing, interpolate, staticFile } from "remotion";

export const FPS = 30;
export const out = Easing.out(Easing.cubic);
export const inn = Easing.in(Easing.cubic);
export const back = Easing.out(Easing.back(1.70158));
export const linear = (t: number) => t;

/** `from` to `to` over `dur` seconds from `start`, held before and after. */
export const tween = (
  frame: number,
  start: number,
  dur: number,
  from: number,
  to: number,
  easing: (t: number) => number = linear,
) =>
  interpolate(frame / FPS, [start, start + dur], [from, to], {
    easing,
    extrapolateLeft: "clamp",
    extrapolateRight: "clamp",
  });

export const abs = (left: number, top: number): React.CSSProperties => ({ position: "absolute", left, top });
export const row = (top: number): React.CSSProperties => ({
  position: "absolute",
  left: 0,
  top,
  width: 1920,
  textAlign: "center",
  whiteSpace: "nowrap",
});

const font = new FontFace("Inter", `url(${staticFile("InterVariable.ttf")}) format("truetype")`, {
  weight: "100 900",
});
const waiting = delayRender("Inter");
font
  .load()
  .then(() => {
    document.fonts.add(font);
    continueRender(waiting);
  })
  .catch((e) => {
    throw e;
  });

export const page: React.CSSProperties = { fontFamily: "Inter", lineHeight: 1 };
