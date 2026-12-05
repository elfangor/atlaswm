// atlaswm website — minimal, dependency-free, reduced-motion-safe JS.
(function () {
  "use strict";

  // Tells the CSS that JavaScript runs, so scroll-reveal may hide sections
  // until they come into view (without it, everything stays visible).
  document.documentElement.classList.add("js");

  // --- Mobile nav toggle ---
  var toggle = document.querySelector(".nav__toggle");
  var links = document.getElementById("nav-links");
  if (toggle && links) {
    toggle.addEventListener("click", function () {
      var open = links.classList.toggle("is-open");
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
    });
    // Close the menu after following an in-page link.
    links.addEventListener("click", function (e) {
      if (e.target.tagName === "A") {
        links.classList.remove("is-open");
        toggle.setAttribute("aria-expanded", "false");
      }
    });
  }

  // --- Click a demo video to view it fullscreen (click again or Esc to exit) ---
  var demoVids = document.querySelectorAll(".media-vid");
  for (var d = 0; d < demoVids.length; d++) {
    demoVids[d].addEventListener("click", function () {
      // A video showing native controls (reduced motion) has its own play
      // and fullscreen buttons: a click there must not go fullscreen.
      if (this.controls) return;
      var v = this;
      if (document.fullscreenElement) {
        document.exitFullscreen();
      } else if (v.requestFullscreen) {
        v.requestFullscreen();
      } else if (v.webkitRequestFullscreen) {
        v.webkitRequestFullscreen();
      } else if (v.webkitEnterFullscreen) {
        v.webkitEnterFullscreen(); // iOS Safari
      }
    });
  }

  // --- Videos marked data-autoplay start here, never by themselves: under
  // prefers-reduced-motion they keep their poster and get controls instead
  // (and without JavaScript the poster simply stays). ---
  var still = window.matchMedia &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var autoVids = document.querySelectorAll("video[data-autoplay]");
  for (var a = 0; a < autoVids.length; a++) {
    if (still) {
      autoVids[a].controls = true;
    } else {
      var p = autoVids[a].play();
      if (p && p.catch) p.catch(function () {});
    }
  }

  // --- Scroll-reveal --- (skipped entirely under prefers-reduced-motion;
  // CSS already shows .reveal elements when motion is reduced).
  var prefersReduced =
    window.matchMedia &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  var revealables = document.querySelectorAll(".reveal");
  if (prefersReduced || !("IntersectionObserver" in window)) {
    // Make everything visible immediately.
    for (var i = 0; i < revealables.length; i++) {
      revealables[i].classList.add("is-in");
    }
    return;
  }

  var observer = new IntersectionObserver(
    function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      });
    },
    { rootMargin: "0px 0px -10% 0px", threshold: 0.05 }
  );

  revealables.forEach(function (el) {
    observer.observe(el);
  });
})();
