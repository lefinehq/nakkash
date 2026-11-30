// The landing page's behaviour, inlined at the end of the page: reveals as
// things come into view, films that play only while seen, the hero film
// growing to the full width with the scroll, the floating nav and the
// chapter bar's current chapter. Under reduced motion nothing moves or
// plays by itself: everything stands, and films get their controls.
(function () {
  var root = document.documentElement;
  var still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var films = [].slice.call(document.querySelectorAll("[data-film]"));

  if (still || !("IntersectionObserver" in window)) {
    root.classList.add("lp-still");
    films.forEach(function (v) {
      v.controls = true;
    });
    return;
  }
  root.classList.add("lp-moving");

  // Reveals: once, as the element reaches the screen, so a normal scroll never meets a blank.
  var reveal = new IntersectionObserver(
    function (entries) {
      entries.forEach(function (e) {
        if (!e.isIntersecting) return;
        (e.target.lpWipe || e.target).classList.add("is-in");
        reveal.unobserve(e.target);
      });
    },
    { rootMargin: "0px 0px 6% 0px", threshold: 0 },
  );
  [].slice.call(document.querySelectorAll("[data-reveal],[data-steps]")).forEach(function (el) {
    reveal.observe(el);
  });
  // A wiped stage is clipped to nothing until it opens, so the observer
  // watches its chapter instead.
  [].slice.call(document.querySelectorAll("[data-wipe]")).forEach(function (el) {
    el.parentElement.lpWipe = el;
    reveal.observe(el.parentElement);
  });

  // Films: load when near, play at a third in view, pause when gone.
  var play = new IntersectionObserver(
    function (entries) {
      entries.forEach(function (e) {
        var v = e.target;
        if (e.isIntersecting && e.intersectionRatio >= 0.35) {
          if (v.preload === "none") v.preload = "auto";
          var p = v.play();
          if (p && p.catch) p.catch(function () {});
        } else if (!v.paused) {
          v.pause();
        }
      });
    },
    { threshold: [0, 0.35, 0.7] },
  );
  films.forEach(function (v) {
    play.observe(v);
  });

  // The nav floats once the page leaves the top; the hero film loses its
  // inset over the first 60 % of a screen of scroll.
  var nav = document.querySelector("[data-nav]");
  var reel = document.querySelector("[data-reel]");
  var ticking = false;
  function frame() {
    ticking = false;
    var y = window.scrollY;
    if (nav) nav.classList.toggle("is-floating", y > 24);
    if (reel) {
      var p = Math.min(1, Math.max(0, y / (window.innerHeight * 0.6)));
      reel.style.setProperty("--p", p.toFixed(4));
    }
  }
  window.addEventListener(
    "scroll",
    function () {
      if (!ticking) {
        ticking = true;
        requestAnimationFrame(frame);
      }
    },
    { passive: true },
  );
  frame();

  // The chapter bar marks the chapter that holds the middle of the screen.
  var bar = document.querySelector("[data-chbar]");
  if (bar) {
    var current = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (e) {
          if (!e.isIntersecting) return;
          var id = e.target.getAttribute("data-chapter");
          [].slice.call(bar.querySelectorAll("[data-ch]")).forEach(function (a) {
            var on = a.getAttribute("data-ch") === id;
            a.classList.toggle("is-current", on);
            if (on) a.setAttribute("aria-current", "true");
            else a.removeAttribute("aria-current");
          });
        });
      },
      { rootMargin: "-45% 0px -50% 0px" },
    );
    [].slice.call(document.querySelectorAll("[data-chapter]")).forEach(function (c) {
      current.observe(c);
    });
  }
})();
