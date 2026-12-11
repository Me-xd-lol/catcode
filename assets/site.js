// Shared site behaviour: OS-aware download highlighting + the cat's blink.
(function () {
  var ua = (navigator.userAgent || "") + " " + (navigator.platform || "");
  var assets = {
    win:   ["dl-win",   "Download for Windows", "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.3/catcode-windows-x86_64.exe"],
    linux: ["dl-linux", "Download for Linux",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.3/catcode-linux-x86_64"],
    mac:   ["dl-mac",   "Download for macOS",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.3/catcode-macos-arm64"]
  };
  var key = /Win/i.test(ua) ? "win" : /Mac|Macintosh/i.test(ua) ? "mac" : /Linux/i.test(ua) ? "linux" : null;
  if (key) {
    var m = assets[key];
    var row = document.getElementById(m[0]);
    if (row) row.classList.add("detected");
    var hero = document.getElementById("hero-dl");
    if (hero) { hero.textContent = m[1]; }
    var nav = document.getElementById("nav-dl");
    if (nav) { nav.textContent = "Download for " + (key === "win" ? "Windows" : key === "mac" ? "macOS" : "Linux"); nav.href = m[2]; }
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
  // Single-page sections: tab links switch panels (CSS animates the swap).
  var reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  var scrollBehavior = reduceMotion ? "auto" : "smooth";
  var navLinks = document.querySelectorAll("[data-panel-link]");
  var panelsById = {};
  document.querySelectorAll(".panel").forEach(function (p) { panelsById[p.id] = p; });
  function activatePanel(name) {
    var found = false;
    Object.keys(panelsById).forEach(function (id) {
      var on = id === "panel-" + name;
      if (on) found = true;
      panelsById[id].hidden = !on;
    });
    if (!found) return;
    navLinks.forEach(function (a) {
      if (a.dataset.panelLink === name) a.setAttribute("aria-current", "page");
      else a.removeAttribute("aria-current");
    });
    if (history.replaceState) history.replaceState(null, "", "#" + name);
    window.scrollTo({ top: 0, behavior: scrollBehavior });
  }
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
      activatePanel(a.dataset.panelLink);
      if (a.id === "hero-dl" && key) flashCmd(key);
    });
  });
  var initialPanel = (location.hash || "").replace("#", "");
  if (initialPanel && panelsById["panel-" + initialPanel]) activatePanel(initialPanel);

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
        activatePanel("download");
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
