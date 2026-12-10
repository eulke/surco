document.querySelectorAll('.cmd').forEach(function (button) {
  var said = button.querySelector('.act');
  var word = said ? said.textContent : 'copy';
  button.addEventListener('click', function () {
    var copied = function () {
      button.classList.add('copied');
      if (said) said.textContent = 'copied';
      setTimeout(function () {
        button.classList.remove('copied');
        if (said) said.textContent = word;
      }, 1600);
    };
    var selected = function () {
      var target = button.parentElement && button.parentElement.querySelector('.line');
      if (!target) return;
      var range = document.createRange();
      range.selectNodeContents(target);
      var selection = window.getSelection();
      if (selection) {
        selection.removeAllRanges();
        selection.addRange(range);
      }
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(button.getAttribute('data-copy') || '').then(copied, selected);
    } else {
      selected();
    }
  });
});
