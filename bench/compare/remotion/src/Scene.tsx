import React from 'react';
import {AbsoluteFill, Easing, interpolate, useCurrentFrame} from 'remotion';

const EASE_OUT = Easing.bezier(0, 0, 0.58, 1);
const CARD_COUNT = 5;
const CARD_WIDTH = 260;
const CARD_HEIGHT = 380;
const CARD_RADIUS = 24;
const CARD_GAP = 40;
const ROW_LEFT = (1920 - (CARD_COUNT * CARD_WIDTH + (CARD_COUNT - 1) * CARD_GAP)) / 2;
const CARD_TOP = 680 - CARD_HEIGHT / 2;

const CARDS = Array.from({length: CARD_COUNT}, (_, index) => ({
  id: `card${index + 1}`,
  x: ROW_LEFT + index * (CARD_WIDTH + CARD_GAP),
  startFrame: 15 + index * 6,
  fill: '#F5F3EE',
}));

export const LaunchWeek: React.FC = () => {
  const frame = useCurrentFrame();

  const titleProgress = interpolate(frame, [0, 12], [0, 1], {
    easing: EASE_OUT,
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <AbsoluteFill style={{backgroundColor: '#0B0D12', fontFamily: 'Inter Variable, sans-serif'}}>
      <div
        style={{
          position: 'absolute',
          left: 0,
          right: 0,
          top: 260 - 58,
          textAlign: 'center',
          fontSize: 96,
          fontWeight: 700,
          lineHeight: 1.2,
          color: '#F5F3EE',
          opacity: titleProgress,
          transform: `translateY(${(1 - titleProgress) * 24}px)`,
        }}
      >
        Launch Week
      </div>
      {CARDS.map((card) => {
        const progress = interpolate(frame, [card.startFrame, card.startFrame + 12], [0, 1], {
          easing: EASE_OUT,
          extrapolateLeft: 'clamp',
          extrapolateRight: 'clamp',
        });
        return (
          <div
            key={card.id}
            style={{
              position: 'absolute',
              left: card.x,
              top: CARD_TOP,
              width: CARD_WIDTH,
              height: CARD_HEIGHT,
              borderRadius: CARD_RADIUS,
              backgroundColor: card.fill,
              opacity: progress,
              transform: `translateY(${(1 - progress) * 60}px)`,
            }}
          />
        );
      })}
    </AbsoluteFill>
  );
};
