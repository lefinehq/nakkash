import { component$ } from "@builder.io/qwik";
import { QwikCityProvider, RouterOutlet } from "@builder.io/qwik-city";
import { RouterHead } from "./components/router-head";
import { Sprite } from "./components/site/icon";

import "./global.css";

export default component$(() => {
  return (
    <QwikCityProvider>
      <head>
        <meta charset="utf-8" />
        <link rel="preload" href="/fonts/Geist-Variable.woff2" as="font" type="font/woff2" crossOrigin="" />
        <RouterHead />
      </head>
      {/* d2b's body classes: the nav sits left of the bar, and "acc" gives primary buttons the ice-blue key. */}
      <body class="nav-left acc" data-gallery="/gallery/">
        <Sprite />
        <RouterOutlet />
      </body>
    </QwikCityProvider>
  );
});
