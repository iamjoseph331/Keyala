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

// Reveal each section once. Keep content visible without JS and on history restores.
if ('IntersectionObserver' in window && Element.prototype.animate && document.querySelector('.tickets')) {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const reveal = new IntersectionObserver(entries => {
    for (const {target, isIntersecting} of entries) {
      if (!isIntersecting) continue;
      reveal.unobserve(target);
      if (reduced.matches || target.matches(':focus-within')) continue;
      const delay = target.closest('.tickets') && innerWidth > 760
        ? Array.from(target.parentElement.children).indexOf(target) * 85 : 0;
      target.animate([
        { opacity:0, translate:'0 30px' },
        { opacity:1, translate:'0 0' }
      ], { duration:610, delay, easing:'cubic-bezier(.2,.75,.25,1)', fill:'backwards', id:'scroll-in' });
    }
  });
  for (const section of document.querySelectorAll('.flow, .tickets article, .features, .trust')) {
    if (section.getBoundingClientRect().top >= innerHeight) reveal.observe(section);
  }
  // Freeze the ticket in its final position before the tear measures its stub.
  function settle(event) {
    const ticket = event.target.closest('.tickets article');
    ticket?.getAnimations().find(a => a.id === 'scroll-in')?.finish();
  }
  document.addEventListener('focusin', settle);
  document.addEventListener('pointerdown', settle);
}
