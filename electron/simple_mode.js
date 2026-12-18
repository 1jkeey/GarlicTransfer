(function () {
  var isAdv = localStorage.getItem('gt_advanced_mode') === '1';

  // При самом первом запуске сохраняем русский язык в настройки
  if (!localStorage.getItem('gt_lang_initialized')) {
    var langCheck = setInterval(function () {
      var sel = document.getElementById('uiLanguage');
      if (sel && sel.querySelector('option[value="ru-RU"]')) {
        clearInterval(langCheck);
        localStorage.setItem('gt_lang_initialized', '1');
        if (sel.value !== 'ru-RU') {
          sel.value = 'ru-RU';
          sel.dispatchEvent(new Event('change', { bubbles: true }));
        }
      }
    }, 100);
  }

  // В простом режиме прячем только второстепенные разделы
  var hideNames = [
    'history', 'история',
    'crypto', 'encrypt / decrypt', 'шифрование / дешифровка',
    'settings', 'настройки',
    'help', 'справка'
  ];

  // Карта переименования и порядка шагов в простом режиме
  var stepMap = [
    {
      keys: ['console', 'locate ps5', 'консоль', 'найти ps5', '1. подключить ps5'],
      simpleName: '1. Подключить PS5',
      order: '1'
    },
    {
      keys: ['download', 'ps5 to pc', 'загрузка', 'ps5 → пк', '2. скачать сейвы', '2. скачать сохранения'],
      simpleName: '2. Скачать сохранения',
      order: '2'
    },
    {
      keys: ['library', 'local files', 'библиотека', 'локальные файлы', '3. изменить / расшифровать', '3. расшифровать / изменить'],
      simpleName: '3. Расшифровать / Изменить',
      order: '3'
    },
    {
      keys: ['upload', 'pc to ps5', 'отправка', 'пк → ps5', '4. отправить на ps5'],
      simpleName: '4. Отправить на PS5',
      order: '4'
    }
  ];

  function updateUI() {
    var nav = document.querySelector('.sidebar .nav');
    var btn = document.getElementById('toggleAdvancedBtn');
    if (!nav || !btn) return;

    var buttons = document.querySelectorAll('.sidebar button');
    for (var i = 0; i < buttons.length; i++) {
      var b = buttons[i];
      if (b.id === 'toggleAdvancedBtn' || b.id === 'garlicStatus' || b.id === 'openSkinsFolder' || b.id === 'reloadSkins') continue;

      var currentText = b.textContent.replace(/\s+/g, ' ').trim();
      var lowerText = currentText.toLowerCase();

      var matchedStep = null;
      for (var s = 0; s < stepMap.length; s++) {
        if (stepMap[s].keys.indexOf(lowerText) !== -1) {
          matchedStep = stepMap[s];
          break;
        }
      }

      if (matchedStep) {
        if (!b.dataset.gtOrigText && matchedStep.keys.indexOf(lowerText) < 3) {
          b.dataset.gtOrigText = currentText;
        }

        if (!isAdv) {
          if (b.textContent !== matchedStep.simpleName) {
            b.textContent = matchedStep.simpleName;
          }
          b.style.setProperty('order', matchedStep.order, 'important');
        } else {
          if (b.dataset.gtOrigText && b.textContent !== b.dataset.gtOrigText) {
            b.textContent = b.dataset.gtOrigText;
          }
          b.style.removeProperty('order');
        }
        b.style.setProperty('display', '', '');
        continue;
      }

      var shouldHide = !isAdv && hideNames.indexOf(lowerText) !== -1;
      b.style.setProperty('display', shouldHide ? 'none' : '', shouldHide ? 'important' : '');
    }

    var dividers = document.querySelectorAll('.sidebar .nav-divider');
    for (var j = 0; j < dividers.length; j++) {
      dividers[j].style.setProperty('display', !isAdv ? 'none' : '', !isAdv ? 'important' : '');
    }

    var panels = ['cmpUserPanel', 'sidebarSkinPanel', 'privacySidebar'];
    for (var k = 0; k < panels.length; k++) {
      var el = document.getElementById(panels[k]);
      if (el) {
        el.style.setProperty('display', !isAdv ? 'none' : '', !isAdv ? 'important' : '');
      }
    }

    var allNavBtns = nav.querySelectorAll('button:not(#toggleAdvancedBtn)');
    var visibleNavBtn = null;
    for (var v = 0; v < allNavBtns.length; v++) {
      if (allNavBtns[v].offsetWidth > 0) {
        visibleNavBtn = allNavBtns[v];
        break;
      }
    }
    if (visibleNavBtn) {
      btn.className = visibleNavBtn.className.replace(/\bactive\b/g, '').trim();
      btn.style.setProperty('width', visibleNavBtn.offsetWidth + 'px', 'important');
      btn.style.setProperty('margin-left', 'auto', 'important');
      btn.style.setProperty('margin-right', 'auto', 'important');
    }
    btn.style.setProperty('margin-top', '12px', 'important');
    btn.style.setProperty('display', 'block', 'important');
    btn.textContent = isAdv ? '⚙️ Простой режим' : '⚙️ Расширенный режим';
  }

  function setup() {
    var btn = document.getElementById('toggleAdvancedBtn');
    if (btn && !btn.dataset.gtBound) {
      btn.dataset.gtBound = '1';
      btn.addEventListener('click', function (e) {
        e.preventDefault();
        e.stopPropagation();
        e.stopImmediatePropagation();
        isAdv = !isAdv;
        localStorage.setItem('gt_advanced_mode', isAdv ? '1' : '0');
        updateUI();
      }, true);
    }
    updateUI();
  }

  setInterval(setup, 250);
  setup();
})();
