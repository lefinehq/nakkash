import React from "react";
import { AbsoluteFill, Img, Sequence, staticFile, useCurrentFrame } from "remotion";
import { abs, back, FPS, out, page, tween } from "../anim";

const text: React.CSSProperties = { whiteSpace: "nowrap" };

export const ProductPromo: React.FC = () => {
  const f = useCurrentFrame();
  const rise = (start: number, dur: number, by: number): React.CSSProperties => ({
    opacity: tween(f, start, dur, 0, 1, out),
    transform: `translateY(${tween(f, start, dur, by, 0, out)}px)`,
  });
  const slide = (start: number): React.CSSProperties => ({
    opacity: tween(f, start, 0.4, 0, 1, out),
    transform: `translateX(${tween(f, start, 0.4, -60, 0, out)}px)`,
  });
  return (
    <AbsoluteFill style={{ ...page, background: "#F1F5F9" }}>
      <Sequence from={6.6 * FPS} layout="none">
        <AbsoluteFill style={{ background: "#1E1B4B", opacity: tween(f, 6.6, 0.5, 0, 1) }} />
      </Sequence>
      <Img
        src={staticFile("product.png")}
        style={{
          ...abs(900, 100),
          width: 880,
          height: 880,
          opacity: tween(f, 0, 0.8, 0, 1, out),
          transform: `translateX(${tween(f, 0, 0.8, 200, 0, out)}px) scale(${tween(f, 0, 10, 1, 1.08)})`,
        }}
      />
      <Sequence durationInFrames={3.3 * FPS} layout="none">
        <div style={{ opacity: tween(f, 3.0, 0.3, 1, 0) }}>
          <div style={{ ...abs(140, 400), ...text, fontSize: 140, fontWeight: 800, color: "#0F172A", ...rise(0.3, 0.6, 50) }}>Meet Aero</div>
          <div style={{ ...abs(140, 554), ...text, fontSize: 52, fontWeight: 500, color: "#334155", ...rise(0.5, 0.6, 50) }}>
            Quiet, everywhere.
          </div>
        </div>
      </Sequence>
      <Sequence from={3.3 * FPS} durationInFrames={3.3 * FPS} layout="none">
        <div style={{ opacity: tween(f, 6.3, 0.3, 1, 0) }}>
          {["40-hour battery", "Adaptive noise control", "Folds flat"].map((line, i) => (
            <div key={i} style={{ ...abs(140, 372 + i * 120), ...text, fontSize: 56, fontWeight: 600, color: "#0F172A", ...slide(3.4 + i * 0.25) }}>
              {line}
            </div>
          ))}
        </div>
      </Sequence>
      <Sequence from={6.6 * FPS} layout="none">
        <div style={{ ...abs(140, 380), ...text, fontSize: 120, fontWeight: 800, color: "#FFFFFF", ...rise(6.9, 0.5, 40) }}>From $129</div>
        <div
          style={{
            ...abs(140, 565),
            width: 420,
            height: 110,
            borderRadius: 55,
            background: "#F59E0B",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            fontSize: 48,
            fontWeight: 700,
            color: "#1E1B4B",
            opacity: tween(f, 7.5, 0.4, 0, 1, out),
            transform: `scale(${tween(f, 7.5, 0.4, 0.6, 1, back)})`,
          }}
        >
          Order today
        </div>
      </Sequence>
    </AbsoluteFill>
  );
};
