# Chart build

- Size: 1920x1080
- Frame rate: 30 fps
- Length: 6 s
- Sound: none

A bar chart that builds, for a quarterly report video.

- Background: #0F172A.
- Title "Revenue by quarter", Inter 64 px bold (700), #F8FAFC, its left edge at x 160, its top at y 110, fades in and rises 30 px from 0 s to 0.5 s.
- A baseline, #475569, 1600x4 px, its left edge at x 160 and its top at y 900, draws from left to right from 0.3 s to 0.9 s.
- Five bars, 200 px wide, 120 px apart, the first's left edge at x 240, standing on the baseline. Their heights are 252, 348, 306, 444 and 540 px. Colour #38BDF8, the last #F59E0B.
- Each bar grows up from the baseline over 0.6 s, easing out; the first starts at 0.8 s and each next 0.12 s after the one before.
- Over each bar, 20 px above its top, its value as a label: "$4.2M", "$5.8M", "$5.1M", "$7.4M", "$9.0M", Inter 40 px (600), #E2E8F0, centred on the bar. Each fades in over 0.3 s once its bar has grown.
- Under each bar, 24 px below the baseline, "Q1 2025", "Q2 2025", "Q3 2025", "Q4 2025", "Q1 2026", Inter 32 px (500), #94A3B8, centred, all fading in from 0.6 s to 1.0 s.

Use Inter from `assets/InterVariable.ttf` for all text. No footage, photos or logos: draw everything.
