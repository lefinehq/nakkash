import React from "react";
import { Composition } from "remotion";
import { FPS } from "./anim";
import { TitleCard } from "./briefs/01-title-card";
import { KineticType } from "./briefs/02-kinetic-type";
import { LowerThird } from "./briefs/03-lower-third";
import { ChartBuild } from "./briefs/04-chart-build";
import { LogoSting } from "./briefs/05-logo-sting";
import { ProductPromo } from "./briefs/06-product-promo";

const size = { fps: FPS, width: 1920, height: 1080 };

export const Root: React.FC = () => (
  <>
    <Composition id="01-title-card" component={TitleCard} durationInFrames={5 * FPS} {...size} />
    <Composition id="02-kinetic-type" component={KineticType} durationInFrames={6 * FPS} {...size} />
    <Composition id="03-lower-third" component={LowerThird} durationInFrames={5 * FPS} {...size} />
    <Composition id="04-chart-build" component={ChartBuild} durationInFrames={6 * FPS} {...size} />
    <Composition id="05-logo-sting" component={LogoSting} durationInFrames={4 * FPS} {...size} />
    <Composition id="06-product-promo" component={ProductPromo} durationInFrames={10 * FPS} {...size} />
  </>
);
