document.addEventListener('click', function (ev) {
  var t = ev.target;
  if (t && t.nodeType === 3) t = t.parentElement;
  if (!t || typeof t.closest !== 'function') return;
  var btn = t.closest('[data-copy]');
  if (!btn) return;
  var text = btn.getAttribute('data-copy');
  if (text === null) return;
  var labelEl = btn.querySelector('.s-copy-label') || btn;
  var orig = btn.getAttribute('data-copy-orig');
  if (orig === null) {
    orig = labelEl.textContent || 'Copy';
    btn.setAttribute('data-copy-orig', orig);
  }
  var copiedText = btn.getAttribute('data-copied-label') || 'Copied';
  var confirm = function () {
    btn.setAttribute('data-copied', 'true');
    labelEl.textContent = copiedText;
    if (btn._surcoCopyTimer) clearTimeout(btn._surcoCopyTimer);
    btn._surcoCopyTimer = setTimeout(function () {
      btn.removeAttribute('data-copied');
      labelEl.textContent = orig;
      btn._surcoCopyTimer = 0;
    }, 1600);
  };
  var fallback = function () {
    var root = btn.closest('.s-code, .s-card');
    var target = root && root.querySelector('.s-code-lines, .s-type-code');
    if (!target) return;
    var range = document.createRange();
    range.selectNodeContents(target);
    var sel = window.getSelection();
    if (sel) {
      sel.removeAllRanges();
      sel.addRange(range);
    }
  };
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(text).then(confirm, fallback);
  } else {
    fallback();
  }
});
