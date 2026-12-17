import React from "react";
import { AbsoluteFill, interpolateColors, useCurrentFrame } from "remotion";
import { FPS, inn, out, page, row, tween } from "../anim";

const words = ["Make", "it", "simple.", "Then", "make", "it", "quiet."];

export const KineticType: React.FC = () => {
  const f = useCurrentFrame();
  const accent = interpolateColors(f / FPS, [2.4, 2.7], ["#F5F5F5", "#E76F51"]);
  return (
    <AbsoluteFill style={{ ...page, background: "#111111" }}>
      <AbsoluteFill style={{ opacity: tween(f, 5.5, 0.5, 1, 0, inn) }}>
        <div style={{ ...row(492), fontSize: 96, fontWeight: 700, color: "#F5F5F5" }}>
          {words.map((w, i) => (
            <React.Fragment key={i}>
              {i > 0 ? " " : null}
              <span
                style={{
                  display: "inline-block",
                  opacity: tween(f, 0.2 + i * 0.15, 0.4, 0, 1, out),
                  transform: `translateY(${tween(f, 0.2 + i * 0.15, 0.4, 40, 0, out)}px)`,
                  color: i === words.length - 1 ? accent : undefined,
                }}
              >
                {w}
              </span>
            </React.Fragment>
          ))}
        </div>
        <div style={{ ...row(630), fontSize: 40, fontWeight: 500, color: "#9A9A9A", opacity: tween(f, 2.8, 0.5, 0, 1, out) }}>
          — Mara Lind
        </div>
      </AbsoluteFill>
    </AbsoluteFill>
  );
};
