(function () {
  var root = document.documentElement;
  var reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var langButtons = Array.prototype.slice.call(document.querySelectorAll("[data-set-lang]"));
  var langGroup = document.querySelector(".lang");
  var navToggles = Array.prototype.slice.call(document.querySelectorAll("[data-nav-toggle]"));
  var mobileNav = document.getElementById("mobile-nav");
  var header = document.querySelector("[data-header]");
  var navLinks = Array.prototype.slice.call(document.querySelectorAll(".lp-nav a[href^='#']"));
  var titles = {
    en: "Synector - Windows supervisor and automation",
    ru: "Synector - супервизор Windows и автоматизация"
  };
  var descriptions = {
    en: "A native Windows supervisor. Catch a trigger, check the conditions, run a chain of actions in the tray, and clean up what it started. Pure Rust, no web engine, no telemetry.",
    ru: "Нативный супервизор для Windows. Ловит триггер, проверяет условия, выполняет цепочку действий в трее и убирает за собой. Чистый Rust, без веб-движка и телеметрии."
  };
  var ticking = false;

  function currentLang() {
    return root.dataset.lang === "ru" ? "ru" : "en";
  }

  function applyLang(lang, persist) {
    root.dataset.lang = lang;
    root.lang = lang;
    document.title = titles[lang] || titles.en;
    var meta = document.querySelector('meta[name="description"]');
    if (meta) {
      meta.setAttribute("content", descriptions[lang] || descriptions.en);
    }
    if (langGroup) {
      langGroup.setAttribute("aria-label", lang === "ru" ? "Язык" : "Language");
    }
    langButtons.forEach(function (button) {
      button.setAttribute("aria-pressed", String(button.dataset.setLang === lang));
    });
    navToggles.forEach(function (toggle) {
      var sr = toggle.querySelector(".sr-only");
      if (sr) {
        sr.textContent = lang === "ru" ? "Меню" : "Menu";
      }
    });
    if (persist) {
      try {
        localStorage.setItem("synector-lang", lang);
      } catch (error) {}
    }
  }

  function setMenu(open) {
    navToggles.forEach(function (toggle) {
      toggle.setAttribute("aria-expanded", String(open));
    });
    if (mobileNav) {
      mobileNav.hidden = !open;
    }
  }

  langButtons.forEach(function (button) {
    button.addEventListener("click", function () {
      applyLang(button.dataset.setLang, true);
    });
  });

  navToggles.forEach(function (toggle) {
    toggle.addEventListener("click", function () {
      setMenu(toggle.getAttribute("aria-expanded") !== "true");
    });
  });

  if (mobileNav) {
    mobileNav.addEventListener("click", function (event) {
      if (event.target.closest("a")) {
        setMenu(false);
      }
    });
  }

  function updateNav() {
    ticking = false;
    if (header) {
      header.classList.toggle("is-scrolled", window.scrollY > 28);
    }
    var current = "";
    navLinks.forEach(function (link) {
      var id = link.getAttribute("href").slice(1);
      var section = document.getElementById(id);
      if (section && section.getBoundingClientRect().top <= 120) {
        current = id;
      }
    });
    navLinks.forEach(function (link) {
      link.classList.toggle("is-active", link.getAttribute("href") === "#" + current);
    });
  }

  function onScroll() {
    if (!ticking) {
      ticking = true;
      window.requestAnimationFrame(updateNav);
    }
  }

  window.addEventListener("scroll", onScroll, { passive: true });
  window.addEventListener("resize", onScroll);
  window.addEventListener("keydown", function (event) {
    if (event.key === "Escape") {
      setMenu(false);
    }
  });

  (function setupShotPreview() {
    var layer = document.querySelector("[data-preview-layer]");
    var thumbs = Array.prototype.slice.call(document.querySelectorAll("[data-preview-src]"));
    if (!layer || !thumbs.length) {
      return;
    }
    var image = layer.querySelector("img");

    function show(thumb) {
      if (!image) {
        return;
      }
      image.src = thumb.getAttribute("data-preview-src");
      image.alt = thumb.getAttribute("data-preview-alt") || "";
      layer.classList.add("is-open");
      layer.setAttribute("aria-hidden", "false");
    }

    function hide() {
      layer.classList.remove("is-open");
      layer.setAttribute("aria-hidden", "true");
    }

    thumbs.forEach(function (thumb) {
      thumb.addEventListener("mouseenter", function () {
        show(thumb);
      });
      thumb.addEventListener("mouseleave", hide);
      thumb.addEventListener("focus", function () {
        show(thumb);
      });
      thumb.addEventListener("blur", hide);
      thumb.addEventListener("click", function () {
        show(thumb);
      });
    });

    document.addEventListener("pointerdown", function (event) {
      if (!event.target.closest("[data-preview-src]")) {
        hide();
      }
    }, true);
    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape") {
        hide();
      }
    });
    window.addEventListener("scroll", hide, { passive: true });
  })();

  (function setupReveal() {
    if (!("IntersectionObserver" in window) || reducedMotion) {
      return;
    }
    var targets = Array.prototype.slice.call(document.querySelectorAll(
      ".b-section-head, .b-ability, .b-story, .b-editor-main, .b-editor-side, .b-power > div, .b-doc-link, .b-install-panel"
    ));
    if (!targets.length) {
      return;
    }

    targets.forEach(function (target) {
      target.classList.add("b-reveal");
      var siblings = target.parentElement ? Array.prototype.slice.call(target.parentElement.children) : [];
      var index = Math.max(0, siblings.indexOf(target));
      target.style.setProperty("--reveal-delay", (Math.min(index, 3) * 70) + "ms");
    });

    var observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (entry.isIntersecting) {
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      });
    }, { threshold: 0.12, rootMargin: "0px 0px -6% 0px" });

    targets.forEach(function (target) {
      observer.observe(target);
    });
  })();

  applyLang(currentLang(), false);
  updateNav();
})();
