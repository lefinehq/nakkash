import React from 'react';
import {Composition} from 'remotion';
import {LaunchWeek} from './Scene';

export const RemotionRoot: React.FC = () => {
  return (
    <Composition
      id="LaunchWeek"
      component={LaunchWeek}
      durationInFrames={150}
      fps={30}
      width={1920}
      height={1080}
    />
  );
};
