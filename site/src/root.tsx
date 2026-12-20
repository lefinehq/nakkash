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
        {/* The home page's neighbours enter with their title's render (behaviour/titles.js): hold them hidden from
            the first paint, unless the reader asked for reduced motion. If the titles' script has not taken over
            in 3 s (it failed to load), everything shows. Without script nothing is held.
            First, the lights' trial switch: `?gl=…` sets `data-gl` before the first paint (behaviour/gpu-light.js).
            Trial, 2026-12-20 (REMOVE once Fatih picks): `?dx=1|2|3` sets `data-dx`, the docs' VoidZero terminal takes
            (styles/docs-dx.css, behaviour/docs-dx.ts); no param keeps today's docs. Under `?dx=3` the typed terminals
            hold their text hidden until the docs script runs them (`dx-wait`), shown anyway after 3 s or under reduced motion. */}
        <script
          dangerouslySetInnerHTML={
            "(function(d){var g=new URLSearchParams(location.search).get('gl');if(g&&g!=='0')d.dataset.gl=g})(document.documentElement);" +
            "(function(d){var x=new URLSearchParams(location.search).get('dx');if(!/^[1-3]$/.test(x||''))return;d.dataset.dx=x;if(x!=='3'||matchMedia('(prefers-reduced-motion: reduce)').matches)return;d.classList.add('dx-wait');setTimeout(function(){if(!d.classList.contains('dx-on'))d.classList.remove('dx-wait')},3000)})(document.documentElement);" +
            "(function(d){if(matchMedia('(prefers-reduced-motion: reduce)').matches)return;d.classList.add('tt-wait');setTimeout(function(){if(!d.classList.contains('tt-on'))d.classList.remove('tt-wait')},3000)})(document.documentElement)"
          }
        />
      </head>
      {/* d2b's body classes: the nav sits left of the bar, and "acc" gives primary buttons the ice-blue key. */}
      <body class="nav-left acc">
        <Sprite />
        <RouterOutlet />
      </body>
    </QwikCityProvider>
  );
});
