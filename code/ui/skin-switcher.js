(function () {
  if (window.__tbSkinSwitcher) return;
  window.__tbSkinSwitcher = true;

  var ipc = null;
  try { if (window.ipc && window.ipc.postMessage) ipc = window.ipc; } catch (e) {}

  function selectSkin(id, index) {
    if (ipc) { ipc.postMessage('skin:' + id); return; }
    fetch('/api/skin/select?idx=' + index, { cache: 'no-store' })
      .then(function () { location.reload(); })
      .catch(function () {});
  }

  function installDrag() {
    if (window.__tbDragInstalled) return;
    window.__tbDragInstalled = true;

    var style = document.createElement('style');
    style.textContent = [
      '#drag{width:10px !important}',
      '#drag::after{content:"⋮";position:absolute;left:50%;top:50%;',
      'transform:translate(-50%,-50%);color:rgba(255,255,255,.38);',
      'font:13px/1 "Segoe UI",sans-serif;pointer-events:none}',
      '.bar,.topbar,header{cursor:grab}',
      '.bar button,.topbar button,header button{cursor:pointer}'
    ].join('');
    document.head.appendChild(style);

    var start = null;
    var dragging = false;
    var suppressClick = false;

    function isInteractive(el) {
      if (!el || !el.closest) return false;
      return !!el.closest('button,a,input,select,textarea,[contenteditable],#drag,.sheet,[data-detail]');
    }

    document.addEventListener('mousedown', function (ev) {
      if (ev.button !== 0) return;
      // 新的一次按下视为上一轮拖动已结束，避免误吞后续正常点击
      suppressClick = false;
      if (isInteractive(ev.target)) return;
      start = { x: ev.screenX, y: ev.screenY };
      dragging = false;
    }, true);

    document.addEventListener('mousemove', function (ev) {
      if (!start || dragging || ev.buttons !== 1) return;
      if (Math.abs(ev.screenX - start.x) > 4 || Math.abs(ev.screenY - start.y) > 4) {
        dragging = true;
        suppressClick = true;
        if (ipc) ipc.postMessage('drag');
      }
    }, true);

    document.addEventListener('mouseup', function () {
      start = null;
      dragging = false;
    }, true);

    document.addEventListener('click', function (ev) {
      if (!suppressClick) return;
      suppressClick = false;
      ev.preventDefault();
      ev.stopPropagation();
    }, true);
  }

  function build(data) {
    var current = data.current;
    var skins = data.skins || [];

    var wrap = document.createElement('div');
    wrap.id = 'tb-skin-switcher';
    wrap.style.cssText = [
      'position:fixed', 'left:10px', 'bottom:10px', 'z-index:2147483000',
      'font:11px/1.25 -apple-system,"Segoe UI","Microsoft YaHei",sans-serif',
      'box-sizing:border-box'
    ].join(';');

    var menu = document.createElement('div');
    menu.style.cssText = [
      'position:absolute', 'left:0', 'bottom:34px', 'min-width:170px', 'max-width:260px',
      'max-height:46vh', 'overflow:auto', 'padding:5px', 'display:none',
      'background:rgba(9,16,26,.97)', 'border:1px solid rgba(90,120,150,.38)',
      'border-radius:10px', 'box-shadow:0 14px 34px rgba(0,0,0,.55)',
      'backdrop-filter:blur(8px)', 'box-sizing:border-box'
    ].join(';');

    skins.forEach(function (skin, index) {
      var item = document.createElement('button');
      item.type = 'button';
      item.textContent = skin.name;
      item.title = skin.id;
      var active = skin.id === current;
      item.style.cssText = [
        'display:block', 'width:100%', 'margin:1px 0', 'padding:6px 8px',
        'border:0', 'border-radius:6px', 'cursor:pointer', 'text-align:left',
        'font:11px/1.25 -apple-system,"Segoe UI","Microsoft YaHei",sans-serif',
        'white-space:nowrap', 'overflow:hidden', 'text-overflow:ellipsis',
        'background:' + (active ? 'rgba(35,213,239,.16)' : 'transparent'),
        'color:' + (active ? '#23d5ef' : '#c7d6ea')
      ].join(';');
      item.onmouseenter = function () { if (!active) item.style.background = 'rgba(255,255,255,.07)'; };
      item.onmouseleave = function () { if (!active) item.style.background = 'transparent'; };
      item.onclick = function (ev) {
        ev.stopPropagation();
        menu.style.display = 'none';
        selectSkin(skin.id, index);
      };
      menu.appendChild(item);
    });

    var btn = document.createElement('button');
    btn.type = 'button';
    btn.textContent = '◐';
    btn.title = '切换 UI（Ctrl+Shift+U）';
    btn.style.cssText = [
      'width:26px', 'height:26px', 'padding:0', 'border-radius:50%',
      'border:1px solid rgba(120,150,180,.38)', 'background:rgba(8,15,24,.84)',
      'color:#8da0b8', 'cursor:pointer', 'font-size:13px', 'line-height:1',
      'display:grid', 'place-items:center', 'backdrop-filter:blur(6px)',
      'box-sizing:border-box'
    ].join(';');
    btn.onclick = function (ev) {
      ev.stopPropagation();
      menu.style.display = menu.style.display === 'block' ? 'none' : 'block';
    };

    document.addEventListener('click', function () { menu.style.display = 'none'; });
    document.addEventListener('keydown', function (ev) {
      if (!(ev.ctrlKey && ev.shiftKey)) return;
      if (ev.key !== 'U' && ev.key !== 'u') return;
      ev.preventDefault();
      var index = 0;
      for (var i = 0; i < skins.length; i++) {
        if (skins[i].id === data.current) index = i;
      }
      var nextIndex = (index + 1) % skins.length;
      var next = skins[nextIndex];
      if (next) selectSkin(next.id, nextIndex);
    });

    wrap.appendChild(menu);
    wrap.appendChild(btn);
    document.body.appendChild(wrap);
  }

  function boot() {
    installDrag();
    fetch('/api/skins', { cache: 'no-store' })
      .then(function (r) { return r.json(); })
      .then(function (data) { if (data && data.skins && data.skins.length) build(data); })
      .catch(function () {});
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
