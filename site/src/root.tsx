import { component$ } from "@builder.io/qwik";
import { QwikCityProvider, RouterOutlet } from "@builder.io/qwik-city";
import { RouterHead } from "./components/router-head";
import { Sprite } from "./components/site/icon";

import "./global.css";

const DOCS_VT =
  "(function(d){var D=/^\\/docs\\//,S=sessionStorage;" +
  "addEventListener('pageswap',function(e){if(!e.viewTransition||!e.activation)return;" +
  "if(!D.test(location.pathname)||!D.test(new URL(e.activation.entry.url).pathname))return;" +
  "var c=document.getElementById('content'),s=document.getElementById('sidebar');" +
  "S.setItem('nk-vt',String(c?c.getBoundingClientRect().top:0));if(s)S.setItem('nk-rail',s.scrollTop);d.classList.add('vt-docs')});" +
  "addEventListener('pagereveal',function(e){var v=e.viewTransition,f=window.navigation&&navigation.activation&&navigation.activation.from;" +
  "if(!v||!f||!D.test(location.pathname)||!D.test(new URL(f.url).pathname))return;" +
  "var r=[].map.call(document.querySelectorAll('#sidebar a'),function(a){return a.pathname}),i=r.indexOf(new URL(f.url).pathname),j=r.indexOf(location.pathname);" +
  "var c=document.getElementById('content'),t=c?c.getBoundingClientRect().top:0,b=document.querySelector('.docs-bar'),n=document.querySelector('.appbar');" +
  "var top=b&&b.offsetHeight?b.getBoundingClientRect().bottom:n?n.getBoundingClientRect().bottom:0;" +
  "d.style.setProperty('--vt-dy',(+(S.getItem('nk-vt')||t)-t)+'px');d.style.setProperty('--vt-clip',Math.max(0,top-t)+'px');d.classList.add('vt-docs');" +
  "v.types.add('docs');v.types.add(i>=0&&j>=0&&j<i?'back':'fwd');" +
  "v.finished.finally(function(){d.classList.remove('vt-docs');d.style.removeProperty('--vt-dy');d.style.removeProperty('--vt-clip')})})" +
  "})(document.documentElement)";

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
            First, the lights: drawn live by default (`data-gl="1"`, behaviour/gpu-light.js); `?gl=0` keeps the posters and video
            loops, `?gl=webgpu|webgl` forces a path. Set before the first paint.
            Trial, 2026-12-20 (removed once Fatih picks): ?cmp=1|2|3 shows the comparison section (`#compare`) in that take;
            without it the section is hidden (styles/compare.css). */}
        <script
          dangerouslySetInnerHTML={
            "(function(d){var g=new URLSearchParams(location.search).get('gl');if(g!=='0')d.dataset.gl=g||'1'})(document.documentElement);" +
            "(function(d){var c=new URLSearchParams(location.search).get('cmp');if(/^[1-3]$/.test(c||''))d.dataset.cmp=c})(document.documentElement);" +
            "(function(d){if(matchMedia('(prefers-reduced-motion: reduce)').matches)return;d.classList.add('tt-wait');setTimeout(function(){if(!d.classList.contains('tt-on'))d.classList.remove('tt-wait')},3000)})(document.documentElement)"
          }
        />
        {/* A page change inside the docs (Fatih: "sayfalar arası geçişi animate edelim"): the frame stays, the page
            cross-fades with a 12 px slide, down the rail or back up it, and the rail's bar slides to the new item.
            The old page records where its content stood; the new one sets the transition's types and the offsets
            the docs' keyframes read (styles/docs.css). Registered here, before the first paint, as pagereveal
            needs. Browsers without cross-document view transitions navigate plainly. */}
        <script dangerouslySetInnerHTML={DOCS_VT} />
      </head>
      {/* d2b's body classes: the nav sits left of the bar, and "acc" gives primary buttons the ice-blue key. */}
      <body class="nav-left acc">
        <Sprite />
        <RouterOutlet />
      </body>
    </QwikCityProvider>
  );
});
