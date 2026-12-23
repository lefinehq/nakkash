import React from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { abs, inn, out, page, row, tween } from "../anim";

export const TitleCard: React.FC = () => {
  const f = useCurrentFrame();
  return (
    <AbsoluteFill style={{ ...page, background: "#F4F1EA" }}>
      <AbsoluteFill style={{ opacity: tween(f, 4.6, 0.4, 1, 0, inn) }}>
        <div
          style={{
            ...abs(340, 240),
            width: 1240,
            height: 600,
            borderRadius: 40,
            background: "#1D3557",
            opacity: tween(f, 0, 0.6, 0, 1, out),
            transform: `scale(${tween(f, 0, 0.6, 0.9, 1, out)})`,
          }}
        />
        <div
          style={{
            ...row(440),
            fontSize: 120,
            fontWeight: 800,
            color: "#FFFFFF",
            opacity: tween(f, 0.3, 0.7, 0, 1, out),
            transform: `translateY(${tween(f, 0.3, 0.7, 60, 0, out)}px)`,
          }}
        >
          The Quiet Season
        </div>
        <div
          style={{
            ...abs(840, 596),
            width: 240,
            height: 8,
            borderRadius: 4,
            background: "#E9C46A",
            transform: `scaleX(${tween(f, 0.5, 0.4, 0, 1, out)})`,
          }}
        />
        <div style={{ ...row(656), fontSize: 48, fontWeight: 500, color: "#D8E2EC", opacity: tween(f, 0.7, 0.5, 0, 1, out) }}>
          A film in four chapters
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};
