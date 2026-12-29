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

// Leave navigation to the browser for modified clicks and reduced motion.
const tickets = document.querySelector('.tickets');
let departing = false;
tickets?.addEventListener('click', async event => {
  const link = event.target.closest('.stub a');
  if (!link || event.defaultPrevented || event.button || event.metaKey || event.ctrlKey ||
      event.shiftKey || event.altKey || !link.animate ||
      matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  event.preventDefault();
  if (departing) return;
  departing = true;
  const stub = link.closest('.stub');
  const card = stub.closest('article');
  const box = stub.getBoundingClientRect();
  const x = (innerWidth - box.width) / 2 - box.left;
  const y = (innerHeight - box.height) / 2 - box.top;
  const flip = stub.animate([
    { transform:'perspective(900px) rotateZ(0)' },
    { transform:'perspective(900px) translateY(18px) rotateZ(-5deg)', offset:0.25 },
    { transform:`perspective(900px) translate(${x*.45}px,${y*.4}px) rotateX(90deg) rotateZ(-4deg)`, offset:0.53 },
    { transform:`perspective(900px) translate(${x}px,${y}px) rotateX(180deg) scale(1.45)` }
  ], { duration:490, easing:'cubic-bezier(.4,0,.2,1)', fill:'forwards' });
  card.classList.add('departing');
  function reset() {
    clearTimeout(timeout);
    removeEventListener('pagehide', reset);
    flip.cancel();
    card.classList.remove('departing');
    departing = false;
  }
  await flip.finished.catch(() => {});
  addEventListener('pagehide', reset, { once:true });
  const timeout = setTimeout(reset, 1200);
  location.assign(link.href);
});
