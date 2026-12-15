import React from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { abs, FPS, inn, out, page, tween } from "../anim";

export const LowerThird: React.FC = () => {
  const f = useCurrentFrame();
  const open = f / FPS < 4.4 ? tween(f, 0, 0.5, 0, 1, out) : tween(f, 4.4, 0.4, 1, 0, inn);
  const accent = f / FPS < 4.5 ? tween(f, 0, 0.2, 0, 1) : tween(f, 4.5, 0.2, 1, 0);
  const text = (start: number): React.CSSProperties => {
    const leaving = f / FPS >= 4.2;
    return {
      whiteSpace: "nowrap",
      opacity: leaving ? tween(f, 4.2, 0.25, 1, 0, inn) : tween(f, start, 0.4, 0, 1, out),
      transform: `translateX(${leaving ? tween(f, 4.2, 0.25, 0, -30, inn) : tween(f, start, 0.4, -40, 0, out)}px)`,
    };
  };
  return (
    <AbsoluteFill style={{ ...page, background: "#24303A" }}>
      <div
        style={{
          ...abs(120, 785),
          width: 760,
          height: 150,
          borderRadius: 12,
          background: "#101418",
          opacity: 0.92,
          transformOrigin: "0 50%",
          transform: `scaleX(${open})`,
        }}
      />
      <div style={{ ...abs(120, 785), width: 10, height: 150, background: "#F2A541", opacity: accent }} />
      <div style={{ ...abs(170, 800), fontSize: 64, fontWeight: 700, color: "#FFFFFF", ...text(0.25) }}>Dana Okafor</div>
      <div style={{ ...abs(172, 880), fontSize: 34, fontWeight: 500, color: "#C9D2DA", ...text(0.4) }}>
        Head of Research, Northwind Labs
      </div>
    </AbsoluteFill>
  );
};
