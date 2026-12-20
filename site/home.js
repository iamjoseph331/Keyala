const menu = document.querySelector('.menu');
const toggle = menu.querySelector('summary');
const syncMenu = () => toggle.setAttribute('aria-expanded', String(menu.open));
menu.addEventListener('toggle', syncMenu);
syncMenu();

for (const demo of document.querySelectorAll('.demo')) {
  const allow = demo.querySelector('#allow');
  const deny = demo.querySelector('#deny');
  const replay = demo.querySelector('#replay');

  function showDecision(state) {
    const idle = state === 'idle';
    allow.hidden = deny.hidden = !idle;
    replay.hidden = idle;
    for (const pill of demo.querySelectorAll('[data-result]')) {
      pill.hidden = pill.dataset.result !== state;
    }
    for (const receipt of demo.querySelectorAll('[data-state]')) {
      receipt.hidden = receipt.dataset.state !== state;
    }
    (idle ? allow : replay).focus({ preventScroll: true });
  }

  allow.addEventListener('click', () => showDecision('allowed'));
  deny.addEventListener('click', () => showDecision('denied'));
  replay.addEventListener('click', () => showDecision('idle'));
}
