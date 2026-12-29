(function () {
  var isAdv = localStorage.getItem('gt_advanced_mode') === '1';

  var hideNames = [
    'guided save', 'пошаговое сохранение',
    'history', 'история',
    'crypto', 'encrypt / decrypt', 'шифрование / дешифровка',
    'settings', 'настройки',
    'help', 'справка'
  ];

  var stepMap = [
    {
      keys: ['console', 'locate ps5', 'консоль', 'найти ps5'],
      simpleName: '1. Подключить PS5',
      order: '1'
    },
    {
      keys: ['download', 'ps5 to pc', 'загрузка', 'ps5 → пк'],
      simpleName: '2. Скачать сохранения',
      order: '2'
    },
    {
      keys: ['library', 'local files', 'библиотека', 'локальные файлы'],
      simpleName: '3. Расшифровать / Изменить',
      order: '3'
    },
    {
      keys: ['upload', 'pc to ps5', 'отправка', 'пк → ps5'],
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
        if (stepMap[s].keys.indexOf(lowerText) !== -1 || stepMap[s].simpleName.toLowerCase() === lowerText) {
          matchedStep = stepMap[s];
          break;
        }
      }

      if (matchedStep) {
        if (!b.dataset.gtOrigText && matchedStep.keys.indexOf(lowerText) !== -1) {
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
    }
    btn.style.setProperty('order', '99', 'important');
    btn.style.setProperty('margin-top', '12px', 'important');
    btn.style.setProperty('display', 'block', 'important');
    btn.style.setProperty('text-align', 'left', 'important');
    btn.textContent = isAdv ? '⚙️ Простой режим' : '⚙️ Расширенный режим';
    var qrBtn = document.getElementById('gtOpenQrBtn');
    if (qrBtn) {
      if (visibleNavBtn) qrBtn.className = visibleNavBtn.className.replace(/\bactive\b/g, '').trim();
      qrBtn.style.setProperty('order', '100', 'important');
      qrBtn.style.setProperty('margin-top', '8px', 'important');
      qrBtn.style.setProperty('display', 'block', 'important');
      qrBtn.style.setProperty('text-align', 'left', 'important');
    }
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
      if (!isAdv) {
        var firstStep = document.querySelector('.sidebar .nav button[data-page="console"]');
        if (firstStep) firstStep.click();
      }
    }, true);
  }

  var qrBtn = document.getElementById('gtOpenQrBtn');
  if (qrBtn && !qrBtn.dataset.gtBound) {
    qrBtn.dataset.gtBound = '1';
    qrBtn.addEventListener('click', function (e) {
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      if (window.__gtOpenRemoteModal) window.__gtOpenRemoteModal();
    }, true);
  }

  updateUI();
}


  setInterval(setup, 250);
  setup();
})();
(function () {
  // Компактный локальный генератор QR-кода без интернета и CSP-блокировок
    const QR = (() => {
    const EXP = new Uint8Array(512), LOG = new Uint8Array(256);
    for (let i = 0, x = 1; i < 255; i++) {
      EXP[i] = EXP[i + 255] = x; LOG[x] = i;
      x = (x << 1) ^ (x & 128 ? 0x11d : 0);
    }
    const mul = (a, b) => (a && b ? EXP[LOG[a] + LOG[b]] : 0);
    const polyMul = (p, q) => {
      const r = new Uint8Array(p.length + q.length - 1);
      for (let i = 0; i < p.length; i++)
        for (let j = 0; j < q.length; j++) r[i + j] ^= mul(p[i], q[j]);
      return r;
    };
    const rsEncode = (data, ecLen) => {
      let g = new Uint8Array([1]);
      for (let i = 0; i < ecLen; i++) g = polyMul(g, new Uint8Array([1, EXP[i]]));
      const res = new Uint8Array(data.length + ecLen);
      res.set(data);
      for (let i = 0; i < data.length; i++) {
        const c = res[i];
        if (c) for (let j = 0; j < g.length; j++) res[i + j] ^= mul(g[j], c);
      }
      return res.slice(data.length);
    };
    // Version 3 (29x29, max 53 bytes) & Version 4 (33x33, max 78 bytes), ECC L
    const VERS = [
      [3, 70, 15, 55, [6, 22]],
      [4, 100, 20, 80, [6, 26]],
      [5, 134, 26, 108, [6, 30]]
    ];
    function make(text) {
      const bytes = new TextEncoder().encode(text);
      const [ver, totalCw, ecCw, dataCw, align] = VERS.find(v => bytes.length + 2 <= v[3]) || VERS[2];
      const size = ver * 4 + 17, bits = [];
      const push = (val, len) => { for (let i = len - 1; i >= 0; i--) bits.push((val >>> i) & 1); };
      push(4, 4); push(bytes.length, 8); bytes.forEach(b => push(b, 8));
      push(0, Math.min(4, dataCw * 8 - bits.length));
      while (bits.length % 8) bits.push(0);
      const cw = new Uint8Array(dataCw);
      for (let i = 0; i < bits.length / 8 && i < dataCw; i++) {
        let v = 0; for (let b = 0; b < 8; b++) v = (v << 1) | bits[i * 8 + b]; cw[i] = v;
      }
      for (let i = Math.ceil(bits.length / 8), p = 0; i < dataCw; i++, p++) cw[i] = p % 2 ? 0x11 : 0xec;
      const full = new Uint8Array(totalCw);
      full.set(cw); full.set(rsEncode(cw, ecCw), dataCw);

      const m = Array.from({ length: size }, () => new Int8Array(size));
      const fn = Array.from({ length: size }, () => new Uint8Array(size));
      const set = (r, c, v) => { if (r >= 0 && r < size && c >= 0 && c < size) { m[r][c] = v ? 1 : 0; fn[r][c] = 1; } };
      const finder = (r, c) => {
        for (let dr = -1; dr <= 7; dr++) for (let dc = -1; dc <= 7; dc++)
          set(r + dr, c + dc, dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6 && (dr === 0 || dr === 6 || dc === 0 || dc === 6 || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4)));
      };
      finder(0, 0); finder(0, size - 7); finder(size - 7, 0);
      for (let i = 8; i < size - 8; i++) { set(6, i, i % 2 === 0); set(i, 6, i % 2 === 0); }
      for (const r of align) for (const c of align) {
        if (fn[r][c]) continue;
        for (let dr = -2; dr <= 2; dr++) for (let dc = -2; dc <= 2; dc++)
          set(r + dr, c + dc, Math.abs(dr) === 2 || Math.abs(dc) === 2 || (!dr && !dc));
      }
      for (let i = 0; i < 9; i++) if (i !== 6) { fn[8][i] = 1; fn[i][8] = 1; }
      for (let i = 0; i < 8; i++) { fn[8][size - 1 - i] = 1; fn[size - 1 - i][8] = 1; }
      set(size - 8, 8, 1);

      let bitIdx = 0, up = true;
      for (let col = size - 1; col > 0; col -= 2) {
        if (col === 6) col--;
        for (let i = 0; i < size; i++) {
          const r = up ? size - 1 - i : i;
          for (let dc = 0; dc < 2; dc++) {
            const c = col - dc;
            if (!fn[r][c]) {
              const bit = ((full[bitIdx >> 3] || 0) >>> (7 - (bitIdx & 7))) & 1;
              m[r][c] = bit ^ ((r + c) % 2 === 0 ? 1 : 0);
              bitIdx++;
            }
          }
        }
        up = !up;
      }
      // Standard ECC-L + Mask-0 format bits (MSB first -> bit 14..0)
      for (let i = 0; i < 15; i++) {
        const bit = (0x77c4 >>> (14 - i)) & 1;
        if (i < 6) m[8][i] = bit;
        else if (i < 8) m[8][i + 1] = bit;
        else m[8][size - 15 + i] = bit;

        if (i < 8) m[size - 1 - i][8] = bit;
        else if (i < 9) m[15 - i][8] = bit;
        else m[14 - i][8] = bit;
      }
      return m;
    }
    return {
      draw(canvas, text, px = 220) {
        const grid = make(text), n = grid.length, pad = 4, scale = Math.max(4, Math.floor(px / (n + pad * 2)));
        canvas.width = canvas.height = (n + pad * 2) * scale;
        const ctx = canvas.getContext('2d');
        ctx.fillStyle = '#fff'; ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.fillStyle = '#000';
        for (let r = 0; r < n; r++) for (let c = 0; c < n; c++)
          if (grid[r][c]) ctx.fillRect((c + pad) * scale, (r + pad) * scale, scale, scale);
      }
    };
  })();
  let timerHandle = null;
  window.__gtOpenRemoteModal = async function () {
    let modal = document.getElementById('gtRemoteModal');
    if (!modal) {
      modal = document.createElement('div');
      modal.id = 'gtRemoteModal';
      modal.innerHTML =
        '<div class="gt-qr-card">' +
          '<h3>📱 Пульт на телефон</h3>' +
          '<p class="gt-qr-desc">Наведите камеру телефона (в той же Wi-Fi сети):</p>' +
          '<div class="gt-qr-box"><canvas id="gtQrCanvas"></canvas></div>' +
          '<div id="gtQrUrl" class="gt-qr-url"></div>' +
          '<div id="gtQrTimer" class="gt-qr-timer">Осталось 05:00</div>' +
          '<button id="gtQrCloseBtn" type="button" class="gt-qr-close">Закрыть и остановить сервер</button>' +
        '</div>';
      document.body.appendChild(modal);
      document.getElementById('gtQrCloseBtn').onclick = async () => {
        modal.classList.remove('open');
        if (timerHandle) clearInterval(timerHandle);
        const inv = window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
        if (inv) try { await inv('stop_remote_session'); } catch (_) {}
      };
    }

    const inv = window.__TAURI__?.core?.invoke || window.__TAURI_INTERNALS__?.invoke;
    const urlEl = document.getElementById('gtQrUrl');
    const timerEl = document.getElementById('gtQrTimer');
    modal.classList.add('open');

    if (!inv) {
      urlEl.textContent = 'Ошибка: Tauri API не найдено';
      return;
    }

    try {
      urlEl.textContent = 'Запуск локального сервера...';
      const session = await inv('start_remote_session', { payload: { uploadOptions: {} } });
      QR.draw(document.getElementById('gtQrCanvas'), session.url, 220);
      urlEl.textContent = session.url;
      let left = session.expiresInSec || 300;
      if (timerHandle) clearInterval(timerHandle);
      timerHandle = setInterval(() => {
        left--;
        const m = String(Math.floor(Math.max(0, left) / 60)).padStart(2, '0');
        const s = String(Math.max(0, left) % 60).padStart(2, '0');
        timerEl.textContent = left > 0 ? `Осталось ${m}:${s} — сервер закроется сам` : 'Время вышло — сервер закрыт';
        if (left <= 0) clearInterval(timerHandle);
      }, 1000);
    } catch (err) {
      urlEl.textContent = 'Ошибка запуска пульта: ' + (err?.message || err);
    }
  };
})();

