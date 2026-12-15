import React from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { abs, back, FPS, out, page, row, tween } from "../anim";

export const LogoSting: React.FC = () => {
  const f = useCurrentFrame();
  const ringOn = f / FPS >= 0.35;
  return (
    <AbsoluteFill style={{ ...page, background: "#FFFFFF" }}>
      <div
        style={{
          ...abs(850, 360),
          width: 220,
          height: 220,
          borderRadius: "50%",
          border: "6px solid #4F46E5",
          boxSizing: "border-box",
          opacity: ringOn ? tween(f, 0.35, 0.75, 0.6, 0, out) : 0,
          transform: `scale(${tween(f, 0.35, 0.75, 1, 520 / 220, out)})`,
        }}
      />
      <div
        style={{
          ...abs(850, 360),
          width: 220,
          height: 220,
          borderRadius: "50%",
          background: "#4F46E5",
          transform: `scale(${tween(f, 0.1, 0.5, 0, 1, back)})`,
        }}
      />
      <div
        style={{
          ...abs(915, 425),
          width: 90,
          height: 90,
          background: "#FFFFFF",
          transform: `rotate(${tween(f, 0.4, 0.5, -90, 45, out)}deg) scale(${tween(f, 0.4, 0.5, 0, 1, out)})`,
        }}
      />
      <div
        style={{
          ...row(656),
          fontSize: 88,
          fontWeight: 700,
          color: "#111827",
          opacity: tween(f, 0.8, 0.6, 0, 1, out),
          letterSpacing: tween(f, 0.8, 0.6, 30, 0, out),
        }}
      >
        Fold Studio
      </div>
    </AbsoluteFill>
  );
};
