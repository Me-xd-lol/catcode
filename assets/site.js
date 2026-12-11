// Shared site behaviour: OS-aware download highlighting + the cat's blink.
(function () {
  var ua = (navigator.userAgent || "") + " " + (navigator.platform || "");
  var assets = {
    win:   ["dl-win",   "Download for Windows", "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.8/catcode-windows-x86_64.exe"],
    linux: ["dl-linux", "Download for Linux",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.8/catcode-linux-x86_64"],
    mac:   ["dl-mac",   "Download for macOS",   "https://github.com/Me-xd-lol/catcode/releases/download/v1.0.8/catcode-macos-arm64"]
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

  // Language switching: English is the default (and the no-JS content);
  // Russian is opt-in via the toggle and remembered in localStorage.
  // Original markup is captured on load so switching back is exact.
  var RU = {
    __title: "CatCode CLI: крошечный терминальный ИИ-агент",
    heroTitle: ["CatCode CLI<br><span class=\"dim2\">Готов к работе. Прямо сейчас.</span>"],
    heroSub: ["Повседневное кодирование, скрипты или свои агенты: всё начинается здесь.<br>Открытый исходный код, без аккаунтов и серверов. Один статический бинарник."],
    heroGh: ["Исходный код на GitHub"],
    heroDl: ["Скачать CatCode"],
    tsLabel: ["Пример сессии"],
    navLinks: ["Обзор", "Быстрый старт", "Возможности", "Команды", "Вопросы"],
    qsTitle: ["Быстрый старт"],
    qsLead: ["Одна команда устанавливает CatCode v1.0.8, добавляет <code>catcode</code> в PATH и записывает секрет для сброса к заводским настройкам. Предпочитаете ручную загрузку? Таблица ниже содержит бинарники для каждой ОС."],
    qsH3: ["Установка одной командой", "Скачать бинарник напрямую", "Первый запуск", "Linux", "Обновление и удаление", "Сборка из исходников"],
    qsThen: ["Затем откройте <b>новый</b> терминал, выполните <code>cd</code> в папку проекта и введите <code>catcode</code>, как в opencode."],
    qsDlLead: ["Без установщика и аккаунтов. Скачайте файл для своей платформы, сделайте его исполняемым (Linux/macOS) и запустите в терминале."],
    dlTh: ["Платформа", "Файл", "Скачать"],
    dlWinDesc: ['<span class="fname">catcode-windows-x86_64.exe</span><br><span style="color:var(--dim);font-size:.88rem">Запускается в любом терминале: PowerShell, Windows Terminal или cmd.</span>'],
    dlLinuxDesc: ['<span class="fname">catcode-linux-x86_64</span><br><span style="color:var(--dim);font-size:.88rem">Установите в <code>~/.local/bin</code>. Ручные шаги ниже.</span>'],
    dlMacDesc: ['<span class="fname">catcode-macos-arm64</span><br><span style="color:var(--dim);font-size:.88rem"><code>chmod +x catcode-macos-arm64</code>, затем запустите.</span>'],
    dlBtn: ["Скачать", "Скачать", "Скачать"],
    youOs: ["Ваша ОС", "Ваша ОС", "Ваша ОС"],
    stepH: ["Получить бинарник", "Запустить", "Подключить провайдера", "Просто печатайте"],
    stepP: [
      "Используйте установщик одной командой выше, скачайте файл для своей платформы из таблицы или соберите из исходников ниже.",
      "Windows: установщик регистрирует команду <code>catcode</code> через .cmd-обёртку, или запускайте <code>.\\catcode-windows-x86_64.exe</code> напрямую. Linux/macOS: выполните <code>chmod +x</code> для файла, затем <code>./&lt;file&gt;</code>.",
      "При первом запуске открывается настройка: выберите провайдера клавишей Tab, вставьте API-ключ (скрытый ввод), подтвердите базовый URL и модель, нажмите Enter. В любой момент вернуться можно командой <code>/keys</code>. Выбор модели загружает реальный список моделей вашего провайдера.",
      "Введите запрос и нажмите Enter. Введите <code>/</code>, чтобы открыть список команд: имена и аргументы дополняются клавишами Tab и стрелками."
    ],
    qsLinuxP: ["Linux-сборка — это один статический бинарник без установщика и зависимостей, кроме терминала. Установите его в PATH:"],
    qsDesktopP: ["Необязательный значок на рабочем столе (использует иконку приложения из папки <code>icons/</code> в репозитории):"],
    qsConfigP: ["Конфиг хранится в <code>~/.catcode/config.toml</code>; агенты в <code>~/.catcode/agents/</code>, скиллы в <code>~/.catcode/skills/</code>. Секрет сброса <code>/erase</code> работает так же, как на Windows: экспортируйте любую переменную из 24 буквенно-цифровых символов, значение которой состоит ровно из 4 цифр."],
    qsUp1: ["Начиная с v1.0.4, введите <code>/update</code> внутри CatCode, и программа сама установит новейший релиз. В Windows старый бинарник на время замены сохраняется как <code>catcode.old</code> и удаляется автоматически при следующем запуске CatCode."],
    qsUp2: ["Старая сборка без <code>/update</code>? Обновляйтесь вручную: скачайте новый бинарник и замените старый файл. CatCode — это один статический бинарник без установщика и регистрации в системе, поэтому замена файла — это и есть обновление, а ваш конфиг в <code>~/.catcode/config.toml</code> при этом не затрагивается."],
    qsUp3: ["Удаление такое же простое: удалите бинарный файл (а для установок через setup.ps1 — и его папку). При желании также удалите <code>~/.catcode</code>, чтобы стереть ключи и настройки. Переменная окружения с секретом сброса, записанная установщиком, безвредна, если её оставить."],
    qsSourceP: ['Требуется стабильный тулчейн Rust. Нужна старая версия? Смотрите <a href="https://github.com/Me-xd-lol/catcode/releases">все релизы</a>.'],
    qsSecretP: ["Конфиг хранится в <code>~/.catcode/config.toml</code>: относитесь к нему как к секрету, потому что API-ключи лежат там в открытом виде."],
    featTitle: ["Возможности"],
    featLead: ["Всё ниже работает уже сегодня, в одном статическом бинарнике, без аккаунтов и телеметрии."],
    featDt: [
      "<code>/build</code>, который собирает",
      "Все провайдеры и ваш собственный",
      "Отмена через <code>/rewind</code>",
      "Агенты и скиллы",
      "Инструменты MCP",
      "Вкладки, которые именуются сами",
      "Отменяемо, всегда",
      "Память",
      "Темы и наблюдающий кот"
    ],
    featDd: [
      "Опишите приложение; CatCode улучшит запрос, получит от ИИ реальные файлы, запишет их на диск, выполнит <code>cargo build</code> и покажет настоящий результат проверки в чате.",
      "OpenAI, Anthropic, OpenRouter, Google, Meta, Mistral, DeepSeek, xAI и Alibaba встроены, плюс неограниченное число своих OpenAI-совместимых провайдеров через <code>/customadd</code>, у каждого свои ключ, URL и модель. Выбор модели загружает реальный список моделей вашего аккаунта у провайдера.",
      "Каждая сборка сначала сохраняет снимки перезаписываемых файлов. Одна команда удаляет созданное и восстанавливает заменённое.",
      "Markdown-профили в <code>AGENTS/</code> и <code>SKILLS/</code>: наборы инструкций с переопределением модели и усилия, переключаются на лету и подмешиваются в каждый запрос.",
      "Подключайте серверы Model Context Protocol по stdio; их инструменты становятся функциями, доступными модели прямо посреди разговора, и выполняются локально в ограниченном цикле.",
      "Несколько чатов с кликабельными вкладками, заголовки от ИИ, ветвление через <code>/fork</code> и закрытие по <code>Ctrl+Esc</code>.",
      "<code>Esc</code> отменяет любой выполняющийся ответ (поздний ответ выбрасывается), <code>Ctrl+C</code> никогда не выйдет из приложения, а побочные вопросы <code>/btw</code> работают параллельно с основной задачей.",
      "Скажите «запомни, что …» в чате или используйте <code>/memory</code>: факты хранятся в конфиге и отправляются ИИ в следующих запросах.",
      "Одиннадцать тем (mono по умолчанию), центрированный белый кот, который читает ваш ввод и следит за работой ИИ, и сброс к заводским настройкам под защитой секрета, который никогда не попадает в конфиг."
    ],
    cmdTitle: ["Команды и клавиши"],
    cmdLead: ["Введите <code>/</code> в строке запроса для живого дополнения: сначала имена команд, затем аргументы (папки для <code>/cd</code>, темы для <code>/theme</code>, уровни для <code>/effort</code>…)."],
    cmdTh: ["Команда / клавиша", "Действие"],
    cmdAction: [
      "Выбор модели с реальным списком вашего провайдера или напрямую: <code>/model &lt;name&gt;</code>",
      "Усилие рассуждения: low, medium, high, xhigh, max",
      "Одиннадцать тем: midnight, dracula, solar, amber, forest, mono (по умолчанию), ocean, crimson, violet, ember, arctic",
      "Сменить рабочую папку (дополнение папок; <code>OK</code> подтверждает)",
      "Настройка API / центр настроек",
      "Добавить своего провайдера со своими ключом, URL и моделью",
      "Управление профилями агентов и скиллами знаний",
      "Серверы MCP: добавить, удалить, список, инструменты",
      "Улучшить запрос, затем по-настоящему собрать приложение",
      "Побочный вопрос, пока ИИ работает",
      "Новая вкладка чата / ветвление текущего чата",
      "Список, добавить, забыть, очистить или переключить постоянную память",
      "Отменить последнюю сборку <code>/build</code> из снимка",
      "Режим без отвлечений (скрывает маскота)",
      "Сброс к заводским настройкам (код из переменной окружения и подтверждение)",
      "Посмотреть или изменить системный промпт. Сохраняется в конфиг и применяется со следующего сообщения",
      "Проверить новые релизы CatCode на GitHub и установить обновление",
      "Переключить захват мыши. Выключенный режим позволяет выделять текст и копировать Ctrl+C в терминале",
      "Очистить чат, список команд, выход",
      "Отменить выполняющийся ответ (или очистить ввод, когда простаивает)",
      "Новая вкладка / переключение вкладок (клик по вкладке или её ✕ закрывает)",
      "Вызвать отправленные запросы и команды",
      "Прокрутка чата"
    ],
    faqTitle: ["Вопросы и ответы"],
    faqQ: [
      "Где хранятся мои API-ключи?",
      "Можно ли отменить выполняющийся ответ?",
      "Какие провайдеры работают?",
      "Как работает секрет сброса к заводским настройкам?",
      "Работает ли офлайн или из исходников?"
    ],
    faqA: [
      "В <code>~/.catcode/config.toml</code> на вашем компьютере, в открытом виде. Это компромисс, на который идут все локальные CLI. Не коммитьте этот файл и ротируйте ключи, если он когда-нибудь утечёт. Строка состояния никогда не показывает ключи.",
      "Да. Нажмите <code>Esc</code>, пока ИИ думает. Поздний ответ будет выброшен, а не попадёт в чат. <code>Ctrl+C</code> не выйдет из приложения, поэтому копирование текста из терминала остаётся безопасным; выход — по <code>Ctrl+Q</code>.",
      "OpenAI, Anthropic, OpenRouter, Google (Gemini), Meta (Llama API), Mistral, DeepSeek, xAI и Alibaba (Qwen) из коробки, плюс неограниченное число своих OpenAI-совместимых эндпоинтов через <code>/customadd</code>. Переключайте или добавляйте их в любой момент через <code>/keys</code>.",
      "<code>/erase</code> стирает конфиг до состояния первого запуска, но только после ввода 4-значного кода, который живёт в случайно названной переменной окружения на вашем компьютере и никогда в самом конфиге. Запустите <code>setup.ps1</code> один раз (Windows), чтобы его записать; скрипт покажет только имя переменной, никогда сам код.",
      "Для чата нужен HTTPS-доступ к API вашего провайдера, но из исходников всё собирается полностью офлайн через <code>cargo build --release</code> после загрузки зависимостей. Локальные OpenAI-совместимые серверы (Ollama, LM Studio) тоже работают как свои провайдеры."
    ],
    footHome: ["Главная"]
  };
  var OS_LABELS = {
    win: ["Download for Windows", "Скачать для Windows"],
    linux: ["Download for Linux", "Скачать для Linux"],
    mac: ["Download for macOS", "Скачать для macOS"]
  };
  var I18N_MAP = [
    ["heroTitle", ".hero-title"],
    ["heroSub", ".hero-sub"],
    ["heroGh", ".hero-cta .secondary"],
    ["tsLabel", ".ts-label"],
    ["navLinks", ".topnav a[data-scroll-link]"],
    ["qsTitle", "#quickstart h2"],
    ["qsLead", "#quickstart .lead"],
    ["qsH3", "#quickstart > h3"],
    ["qsThen", "#qs-then"],
    ["qsDlLead", "#qs-dl-lead"],
    ["dlTh", "#quickstart table thead th"],
    ["dlWinDesc", "#dl-win td:nth-child(2)"],
    ["dlLinuxDesc", "#dl-linux td:nth-child(2)"],
    ["dlMacDesc", "#dl-mac td:nth-child(2)"],
    ["dlBtn", "#quickstart table .btn.small"],
    ["youOs", ".you-os"],
    ["stepH", "#quickstart .step h3"],
    ["stepP", "#quickstart .step p"],
    ["qsLinuxP", "#qs-linux-p"],
    ["qsDesktopP", "#qs-desktop-p"],
    ["qsConfigP", "#qs-config-p"],
    ["qsUp1", "#qs-up1"],
    ["qsUp2", "#qs-up2"],
    ["qsUp3", "#qs-up3"],
    ["qsSourceP", "#qs-source-p"],
    ["qsSecretP", "#qs-secret-p"],
    ["featTitle", "#features h2"],
    ["featLead", "#features .lead"],
    ["featDt", ".feat dt"],
    ["featDd", ".feat dd"],
    ["cmdTitle", "#commands h2"],
    ["cmdLead", "#commands .lead"],
    ["cmdTh", "#commands thead th"],
    ["cmdAction", "#commands tbody tr td:last-child"],
    ["faqTitle", "#faq h2"],
    ["faqQ", "#faq summary"],
    ["faqA", "#faq details p"],
    ["footHome", "footer a[href=\"#overview\"]"]
  ];
  var EN_ORIG = { __title: document.title };
  I18N_MAP.forEach(function (pair) {
    EN_ORIG[pair[0]] = Array.prototype.map.call(
      document.querySelectorAll(pair[1]),
      function (el) { return el.innerHTML; }
    );
  });
  var cmdRows = document.querySelectorAll("#commands tbody tr");
  var EN_cmdHist = cmdRows[20] ? cmdRows[20].cells[0].innerHTML : "";
  var EN_cmdPgup = cmdRows[22] ? cmdRows[22].cells[0].innerHTML : "";
  var langToggle = document.getElementById("lang-toggle");
  var currentLang = "en";
  function applyLang(lang) {
    var ru = lang === "ru";
    I18N_MAP.forEach(function (pair) {
      var els = document.querySelectorAll(pair[1]);
      els.forEach(function (el, i) {
        var ruVal = RU[pair[0]] ? RU[pair[0]][i] : undefined;
        var v = ru && ruVal !== undefined ? ruVal : EN_ORIG[pair[0]][i];
        if (v !== undefined) el.innerHTML = v;
      });
    });
    if (cmdRows[20]) cmdRows[20].cells[0].innerHTML = ru ? "<code>↑</code> / <code>↓</code> история" : EN_cmdHist;
    if (cmdRows[22]) cmdRows[22].cells[0].innerHTML = ru ? "<code>PgUp</code>/<code>PgDn</code>, колесо мыши" : EN_cmdPgup;
    var hero = document.getElementById("hero-dl");
    if (hero) {
      hero.textContent = key && OS_LABELS[key] ? OS_LABELS[key][ru ? 1 : 0] : ru ? RU.heroDl[0] : "Download CatCode";
    }
    document.documentElement.lang = lang;
    document.title = ru ? RU.__title : EN_ORIG.__title;
    if (langToggle) langToggle.textContent = ru ? "EN" : "RU";
    try { localStorage.setItem("catcode-lang", lang); } catch (e) {}
    currentLang = lang;
  }
  if (langToggle) {
    var savedLang = null;
    try { savedLang = localStorage.getItem("catcode-lang"); } catch (e) {}
    if (savedLang === "ru") applyLang("ru");
    langToggle.addEventListener("click", function () {
      applyLang(currentLang === "ru" ? "en" : "ru");
      moveIndicator(true);
    });
  }

  // Theme switching removed: the site is dark-only, like the app default.
})();
