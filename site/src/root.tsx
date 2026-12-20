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
        {/* Trial, 2026-12-20 (removed once Fatih picks): ?eb=1|2|3 picks the eyebrow icon treatment (default 2) and
            ?seam=1|2|3|4 the section seams (default none); see the trial block at the end of styles/site.css. */}
        {/* The home page's neighbours enter with their title's render (behaviour/titles.js): hold them hidden from
            the first paint, unless the reader asked for reduced motion. If the titles' script has not taken over
            in 3 s (it failed to load), everything shows. Without script nothing is held. */}
        <script
          dangerouslySetInnerHTML={
            "(function(d){var q=new URLSearchParams(location.search);d.dataset.eb=/^[1-3]$/.test(q.get('eb')||'')?q.get('eb'):'2';if(/^[1-4]$/.test(q.get('seam')||''))d.dataset.seam=q.get('seam');if(matchMedia('(prefers-reduced-motion: reduce)').matches)return;d.classList.add('tt-wait');setTimeout(function(){if(!d.classList.contains('tt-on'))d.classList.remove('tt-wait')},3000)})(document.documentElement)"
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
