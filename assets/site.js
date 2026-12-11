// Shared site behaviour: OS-aware download highlighting + the cat's blink.
(function () {
  var ua = (navigator.userAgent || "") + " " + (navigator.platform || "");
  var assets = {
    win:   ["dl-win",   "Download for Windows", "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.6/catcode-windows-x86_64.exe"],
    linux: ["dl-linux", "Download for Linux",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.6/catcode-linux-x86_64"],
    mac:   ["dl-mac",   "Download for macOS",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.6/catcode-macos-arm64"]
  };
  var key = /Win/i.test(ua) ? "win" : /Mac|Macintosh/i.test(ua) ? "mac" : /Linux/i.test(ua) ? "linux" : null;
  if (key) {
    var m = assets[key];
    var row = document.getElementById(m[0]);
    if (row) row.classList.add("detected");
    var hero = document.getElementById("hero-dl");
    if (hero) { hero.textContent = m[1]; }
  }

  // The cat blinks, and squints when you hover him.
  var eyes = document.getElementById("cat-eyes");
  if (eyes) {
    setInterval(function () {
      if (eyes.textContent === "o.o") eyes.textContent = "-.-";
      else if (eyes.textContent === "-.-") eyes.textContent = "o.o";
    }, 3400);
    var cat = eyes.closest(".ts-cat");
    if (cat) {
      cat.addEventListener("mouseenter", function () { eyes.textContent = ">.<"; });
      cat.addEventListener("mouseleave", function () { eyes.textContent = "o.o"; });
    }
  }
  // One scrolling page: tabs smooth-scroll to sections, and a scrollspy
  // moves the active tab (and its sliding indicator) as you scroll.
  var reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var scrollBehavior = reduceMotion ? "auto" : "smooth";
  var navLinks = document.querySelectorAll("[data-scroll-link]");
  var sectionsById = {};
  document.querySelectorAll(".section").forEach(function (s) { sectionsById[s.id] = s; });
  var indicator = document.getElementById("nav-indicator");
  // Indicator and aria-current belong to the tab bar only. Identical
  // section links elsewhere in the page (hero button, footer, inline
  // text links) must never be measured or marked current.
  var tabScope = indicator ? indicator.parentElement : null;
  var currentSection = "overview";
  var indicatorPlaced = false;

  function moveIndicator(instant) {
    if (!indicator || !tabScope) return;
    var link = tabScope.querySelector('a[data-scroll-link="' + currentSection + '"]');
    if (!link) return;
    // On narrow screens the tab bar scrolls horizontally: keep the active
    // tab in view so the indicator is never positioned off-screen.
    var scroller = tabScope.parentElement;
    if (scroller && scroller.scrollWidth > scroller.clientWidth) {
      var sRect = scroller.getBoundingClientRect();
      var lRect0 = link.getBoundingClientRect();
      if (lRect0.left < sRect.left || lRect0.right > sRect.right) {
        var desired = scroller.scrollLeft + (lRect0.left - sRect.left) - (sRect.width - lRect0.width) / 2;
        scroller.scrollTo({ left: Math.max(0, desired), behavior: "auto" });
      }
    }
    var innerRect = tabScope.getBoundingClientRect();
    var r = link.getBoundingClientRect();
    var x = r.left - innerRect.left;
    if (instant || !indicatorPlaced) {
      // First placement (and resizes): jump, do not slide in from nowhere.
      indicator.style.transition = "none";
      indicator.style.width = r.width + "px";
      indicator.style.transform = "translateX(" + x + "px)";
      indicator.style.opacity = "1";
      void indicator.offsetWidth; // flush layout before restoring the transition
      indicator.style.transition = "";
      indicatorPlaced = true;
      return;
    }
    indicator.style.width = r.width + "px";
    indicator.style.transform = "translateX(" + x + "px)";
    indicator.style.opacity = "1";
  }
  function setActive(name) {
    if (!sectionsById[name]) return;
    currentSection = name;
    if (tabScope) {
      tabScope.querySelectorAll("a[data-scroll-link]").forEach(function (a) {
        if (a.dataset.scrollLink === name) a.setAttribute("aria-current", "page");
        else a.removeAttribute("aria-current");
      });
    }
    if (history.replaceState) history.replaceState(null, "", "#" + name);
    moveIndicator(false);
  }
  // While a click-initiated smooth scroll is travelling, the scrollspy
  // must not steal the active tab for every section it passes through.
  var spyLock = null;
  var spyLockTimer = null;
  function unlockSpy() {
    spyLock = null;
    if (spyLockTimer) { clearTimeout(spyLockTimer); spyLockTimer = null; }
  }
  function goToSection(name) {
    var el = sectionsById[name];
    if (!el) return;
    setActive(name);
    spyLock = name;
    if (spyLockTimer) clearTimeout(spyLockTimer);
    spyLockTimer = setTimeout(unlockSpy, 1800);
    el.scrollIntoView({ behavior: scrollBehavior });
  }
  window.addEventListener("scrollend", unlockSpy, { passive: true });
  window.addEventListener("wheel", unlockSpy, { passive: true });
  window.addEventListener("touchstart", unlockSpy, { passive: true });
  function flashCmd(osKey) {
    var el = document.getElementById("cmd-" + osKey);
    if (!el) return;
    setTimeout(function () {
      el.scrollIntoView({ behavior: scrollBehavior, block: "center" });
      el.classList.add("flash");
      setTimeout(function () { el.classList.remove("flash"); }, 1800);
    }, 60);
  }
  navLinks.forEach(function (a) {
    a.addEventListener("click", function (e) {
      e.preventDefault();
      goToSection(a.dataset.scrollLink);
      if (a.id === "hero-dl" && key) flashCmd(key);
    });
  });

  // Scrollspy: whichever section crosses the middle band owns the tab.
  if ("IntersectionObserver" in window) {
    var spy = new IntersectionObserver(
      function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          if (spyLock && entry.target.id !== spyLock) return;
          if (spyLock) unlockSpy();
          setActive(entry.target.id);
        });
      },
      { rootMargin: "-40% 0px -55% 0px", threshold: 0 }
    );
    Object.keys(sectionsById).forEach(function (id) {
      spy.observe(sectionsById[id]);
    });
  }

  var initialSection = (location.hash || "").replace("#", "");
  // Old Download/Install deep links land on the merged Quick Start section.
  var sectionAliases = { download: "quickstart", install: "quickstart" };
  var aliasTarget = sectionAliases[initialSection] || null;
  if (aliasTarget) initialSection = aliasTarget;
  if (sectionsById[initialSection]) currentSection = initialSection;
  setActive(currentSection);
  if (sectionsById[initialSection]) {
    // A deep link (or alias) to any section: scroll there under scrollspy
    // lock, now and again on load. Without this the observer fires at
    // scroll position 0 before the browser fragment jump and overrides
    // the hash, sending the jump to the wrong section.
    var applyInitialScroll = function () {
      spyLock = currentSection;
      if (spyLockTimer) clearTimeout(spyLockTimer);
      spyLockTimer = setTimeout(unlockSpy, 1800);
      sectionsById[currentSection].scrollIntoView({ behavior: "auto" });
      setActive(currentSection);
    };
    applyInitialScroll();
    window.addEventListener("load", applyInitialScroll);
  }
  window.addEventListener("resize", function () { moveIndicator(true); });
  window.addEventListener("load", function () { moveIndicator(false); });
  if (document.fonts && document.fonts.ready) {
    document.fonts.ready.then(function () { moveIndicator(true); });
  }

  // Platform dropdown on the hero download button.
  var dlCaret = document.getElementById("hero-dl-caret");
  var dlMenu = document.getElementById("dl-menu");
  if (dlCaret && dlMenu) {
    dlCaret.addEventListener("click", function (e) {
      e.stopPropagation();
      var open = dlMenu.hidden;
      dlMenu.hidden = !open;
      dlCaret.setAttribute("aria-expanded", open ? "true" : "false");
    });
    document.addEventListener("click", function (e) {
      if (!dlMenu.hidden && !dlMenu.contains(e.target)) {
        dlMenu.hidden = true;
        dlCaret.setAttribute("aria-expanded", "false");
      }
    });
    document.addEventListener("keydown", function (e) {
      if (e.key === "Escape" && !dlMenu.hidden) {
        dlMenu.hidden = true;
        dlCaret.setAttribute("aria-expanded", "false");
        dlCaret.focus();
      }
    });
    dlMenu.querySelectorAll("[data-os]").forEach(function (b) {
      b.addEventListener("click", function () {
        dlMenu.hidden = true;
        dlCaret.setAttribute("aria-expanded", "false");
        goToSection("quickstart");
        flashCmd(b.dataset.os);
      });
    });
  }

  // Copy buttons on every code block.
  document.querySelectorAll("pre.block").forEach(function (pre) {
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "copy-btn";
    btn.textContent = "Copy";
    btn.addEventListener("click", function () {
      var clone = pre.cloneNode(true);
      var existing = clone.querySelector(".copy-btn");
      if (existing) existing.remove();
      var text = clone.innerText;
      function done() {
        btn.textContent = "Copied ✓";
        setTimeout(function () { btn.textContent = "Copy"; }, 1400);
      }
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(done, done);
      } else {
        var ta = document.createElement("textarea");
        ta.value = text;
        document.body.appendChild(ta);
        ta.select();
        try { document.execCommand("copy"); } catch (err) {}
        ta.remove();
        done();
      }
    });
    pre.appendChild(btn);
  });

  // Theme switching removed: the site is dark-only, like the app default.
})();
