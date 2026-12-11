// Shared site behaviour: OS-aware download highlighting + the cat's blink.
(function () {
  var ua = (navigator.userAgent || "") + " " + (navigator.platform || "");
  var assets = {
    win:   ["dl-win",   "Download for Windows", "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.0/catcode-windows-x86_64.exe"],
    linux: ["dl-linux", "Download for Linux",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.0/catcode-linux-x86_64"],
    mac:   ["dl-mac",   "Download for macOS",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.0/catcode-macos-arm64"]
  };
  var key = /Win/i.test(ua) ? "win" : /Mac|Macintosh/i.test(ua) ? "mac" : /Linux/i.test(ua) ? "linux" : null;
  if (key) {
    var m = assets[key];
    var row = document.getElementById(m[0]);
    if (row) row.classList.add("detected");
    var hero = document.getElementById("hero-dl");
    if (hero) { hero.textContent = m[1]; hero.href = m[2]; }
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
    var cat = eyes.closest(".cat") || eyes.closest(".term-cat");
    if (cat) {
      cat.addEventListener("mouseenter", function () { eyes.textContent = ">.<"; });
      cat.addEventListener("mouseleave", function () { eyes.textContent = "o.o"; });
    }
  }
})();
