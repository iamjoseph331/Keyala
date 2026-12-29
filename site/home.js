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
  const {left, top, width, height} = stub.getBoundingClientRect();
  const dx = (innerWidth - width) / 2 - left;
  const dy = (innerHeight - height) / 2 - top;
  const direction = dx < 0 ? -1 : 1;
  const lift = Math.min(innerHeight * .17, 140);
  const scale = Math.min(1.48, innerWidth * .92 / width);
  const sheet = document.createElement('div');
  sheet.className = 'paper-flight ' + card.className;
  sheet.inert = true;
  sheet.setAttribute('aria-hidden', 'true');
  Object.assign(sheet.style, {
    top:top + 'px', left:left + 'px', width:width + 'px', height:height + 'px'
  });
  const duration = 1160;
  const options = {duration, fill:'both'};
  // A traveling bend releases the torn edge first, then ripples through the paper.
  const count = 16;
  const pad = getComputedStyle(stub).paddingLeft;
  for (let i = 0; i < count; i++) {
    const strip = document.createElement('div');
    const front = stub.cloneNode(true);
    front.style.setProperty('--pad', pad);
    const back = document.createElement('div');
    back.className = 'paper-back';
    const inset = 'inset(0 ' + (100 - (i+1)*100/count - .16) + '% 0 ' + (i*100/count) + '%)';
    front.style.clipPath = back.style.clipPath = inset;
    strip.append(front, back);
    sheet.append(strip);
    const u = i / count;
    strip.style.transformOrigin = u*100 + '% 50%';
    const frames = [];
    for (let step = 0; step <= 48; step++) {
      const t = step / 48;
      const bend = x => {
        const progress = Math.min(1, Math.max(0, (t - x*.14)/.13));
        const peel = 28 * (.5 - .5*Math.cos(Math.PI*progress)) * Math.max(0, 1-t/.4);
        const ripple = Math.sin(Math.PI*t)**2 * Math.sin(4*Math.PI*t - x*4.2);
        return peel + ripple*Math.min(16, height*.14);
      };
      const y = bend(u);
      const slope = (bend(u+1/count)-y)*count/width;
      frames.push({transform:`translateY(${y}px) skewY(${Math.atan(slope)}rad)`});
    }
    strip.animate(frames, options);
  }
  document.body.append(sheet);
  card.style.setProperty('--stub-height', height + 'px');
  card.classList.add('departing');

  // Smooth continuous arc. The sheet crests above the destination and drifts back.
  const path = [];
  for (let i = 0; i <= 60; i++) {
    const t = i / 60;
    const smooth = x => x*x*(3-2*x);
    const p = smooth(Math.max(0,(t-.15)/.85));
    const turn = smooth(Math.min(1,Math.max(0,(t-.27)/.61)));
    const sway = Math.sin(2*Math.PI*p);
    const x = dx*p + direction * sway * Math.min(52,innerWidth*.07);
    const y = dy*p - lift*Math.sin(Math.PI*p) + 12*Math.sin(Math.PI*t);
    const roll = direction*(-12*sway + 3*Math.sin(Math.PI*t));
    const pitch = 180*turn + 12*Math.sin(4*Math.PI*p);
    const size = 1 + (scale-1)*p - .1*Math.sin(2*Math.PI*p);
    path.push({transform:`perspective(1100px) translate3d(${x}px,${y}px,0) rotateZ(${roll}deg) rotateY(${18*Math.sin(Math.PI*p)}deg) rotateX(${pitch}deg) scale(${size})`});
  }
  const flight = sheet.animate(path, options);
  function reset() {
    clearTimeout(timeout);
    removeEventListener('pagehide', reset);
    sheet.remove();
    card.style.removeProperty('--stub-height');
    card.classList.remove('departing');
    departing = false;
  }
  await flight.finished.catch(() => {});
  const timeout = setTimeout(reset, 1500);
  addEventListener('pagehide', reset, {once:true});
  location.assign(link.href);
});
