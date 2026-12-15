import React from "react";
import { AbsoluteFill, useCurrentFrame } from "remotion";
import { abs, out, page, tween } from "../anim";

const bars = [
  { h: 252, value: "$4.2M", quarter: "Q1 2025" },
  { h: 348, value: "$5.8M", quarter: "Q2 2025" },
  { h: 306, value: "$5.1M", quarter: "Q3 2025" },
  { h: 444, value: "$7.4M", quarter: "Q4 2025" },
  { h: 540, value: "$9.0M", quarter: "Q1 2026" },
];

export const ChartBuild: React.FC = () => {
  const f = useCurrentFrame();
  const label: React.CSSProperties = { width: 200, textAlign: "center", whiteSpace: "nowrap" };
  return (
    <AbsoluteFill style={{ ...page, background: "#0F172A" }}>
      <div
        style={{
          ...abs(160, 110),
          fontSize: 64,
          fontWeight: 700,
          color: "#F8FAFC",
          whiteSpace: "nowrap",
          opacity: tween(f, 0, 0.5, 0, 1, out),
          transform: `translateY(${tween(f, 0, 0.5, 30, 0, out)}px)`,
        }}
      >
        Revenue by quarter
      </div>
      <div
        style={{
          ...abs(160, 900),
          width: 1600,
          height: 4,
          background: "#475569",
          transformOrigin: "0 50%",
          transform: `scaleX(${tween(f, 0.3, 0.6, 0, 1, out)})`,
        }}
      />
      {bars.map((b, i) => {
        const left = 240 + i * 320;
        const start = 0.8 + i * 0.12;
        return (
          <React.Fragment key={i}>
            <div
              style={{
                ...abs(left, 900 - b.h),
                width: 200,
                height: b.h,
                background: i === bars.length - 1 ? "#F59E0B" : "#38BDF8",
                transformOrigin: "50% 100%",
                transform: `scaleY(${tween(f, start, 0.6, 0, 1, out)})`,
              }}
            />
            <div style={{ ...abs(left, 900 - b.h - 60), ...label, fontSize: 40, fontWeight: 600, color: "#E2E8F0", opacity: tween(f, start + 0.6, 0.3, 0, 1) }}>
              {b.value}
            </div>
            <div style={{ ...abs(left, 924), ...label, fontSize: 32, fontWeight: 500, color: "#94A3B8", opacity: tween(f, 0.6, 0.4, 0, 1) }}>
              {b.quarter}
            </div>
          </React.Fragment>
        );
      })}
    </AbsoluteFill>
  );
};
