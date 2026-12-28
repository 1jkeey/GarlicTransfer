(function () {
  // 1. Добавляем гирлянду под шапку окна
  const garland = document.createElement('div');
  garland.id = 'ny-garland';
  const bulbCount = Math.floor(window.innerWidth / 35);
  for (let i = 0; i < bulbCount; i++) {
    const bulb = document.createElement('div');
    bulb.className = 'ny-bulb';
    garland.appendChild(bulb);
  }
  document.body.appendChild(garland);

  // 2. Запускаем легкий падающий снег
  const canvas = document.createElement('canvas');
  canvas.id = 'ny-snow-canvas';
  document.body.appendChild(canvas);
  const ctx = canvas.getContext('2d');

  let width = (canvas.width = window.innerWidth);
  let height = (canvas.height = window.innerHeight);

  window.addEventListener('resize', () => {
    width = canvas.width = window.innerWidth;
    height = canvas.height = window.innerHeight;
  });

  const flakes = Array.from({ length: 45 }, () => ({
    x: Math.random() * width,
    y: Math.random() * height,
    r: Math.random() * 2.5 + 1,
    d: Math.random() * 0.8 + 0.3,
    sway: Math.random() * 2 * Math.PI
  }));

  function draw() {
    ctx.clearRect(0, 0, width, height);
    ctx.fillStyle = 'rgba(255, 255, 255, 0.75)';
    ctx.beginPath();
    for (const f of flakes) {
      ctx.moveTo(f.x, f.y);
      ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
    }
    ctx.fill();

    for (const f of flakes) {
      f.y += f.d;
      f.sway += 0.02;
      f.x += Math.sin(f.sway) * 0.4;
      if (f.y > height) {
        f.y = -5;
        f.x = Math.random() * width;
      }
    }
    requestAnimationFrame(draw);
  }
  draw();
})();
