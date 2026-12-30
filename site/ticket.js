// Homepage doors: the stub tears off, drifts, flips half a turn and covers the screen.
// The next page starts under the same sheet, which then lifts away.
// Loaded by the homepage and, first thing in the body, by the three door pages.
(() => {
  const TEAR = 260, FLY = 1140, LIFT = 460;
  const clamp = x => Math.min(1, Math.max(0, x));
  const smooth = x => (x = clamp(x), x*x*(3 - 2*x));
  const span = (t, a, b) => clamp((t - a) / (b - a));
  const rad = Math.PI / 180;

  function print(label) {
    const el = document.createElement('div');
    el.className = 't-print';
    const img = document.createElement('img');
    img.src = '/brand/koala.svg'; img.alt = '';
    const text = document.createElement('span');
    text.textContent = label;
    el.append(img, text);
    return el;
  }

  function cover(kind, label) {
    const el = document.createElement('div');
    el.className = 't-cover t-' + kind;
    el.setAttribute('aria-hidden', 'true');
    el.append(print(label));
    return el;
  }

  // Resolves once the screen is covered. Returns the cover and a cleanup function.
  async function out(card, kind, label) {
    const stub = card.querySelector('.stub');
    const r = stub.getBoundingClientRect();
    const vw = document.documentElement.clientWidth, vh = innerHeight;
    const s0 = Math.max(r.width / vw, r.height / vh);
    const w0 = r.width / s0, h0 = r.height / s0;
    const cx = r.left + r.width/2 - vw/2, cy = r.top + r.height/2 - vh/2;
    const side = cx > vw * .1 ? -1 : 1;          // the corner that lets go last
    const total = TEAR + FLY, steps = Math.round(total / 16);
    const options = { duration: total, fill: 'both' };
    const anims = [];
    const play = (el, frames) => {
      const a = el.animate(frames, options);
      anims.push(a);
      return a;
    };

    // Pose of the whole sheet at each step.
    const poses = Array.from({ length: steps + 1 }, (_, i) => {
      const ms = i / steps * total;
      const rip = span(ms, 0, TEAR), p = span(ms, TEAR, total);
      const angle = -side * (1.2 * smooth(rip / .35) + 5.3 * smooth((rip - .35) / .65)) * (1 - smooth(p / .6));
      const a = angle * rad, px = side * r.width/2, py = -r.height/2;
      const hold = 1 - smooth(p / .5);
      const move = smooth(p);
      // Falling-leaf drift: it swings sideways, dips in the middle of each swing,
      // rises at the ends, and leans into the direction it is travelling.
      const air = smooth(p / .3) * (1 - smooth(span(p, .6, 1)));
      const beat = 2 * Math.PI * .75 * p;
      const swing = side * Math.min(vw * .12, 120) * air;
      const grow = .1 * Math.sin(Math.PI * span(p, 0, .5)) + smooth(span(p, .42, 1));
      return {
        x: cx * (1 - move) + (px - (px*Math.cos(a) - py*Math.sin(a))) * hold + swing * Math.sin(beat),
        y: cy * (1 - move) + (py - (px*Math.sin(a) + py*Math.cos(a)) + 7*smooth(rip)) * hold
          - Math.min(vh * .17, 130) * Math.sin(Math.PI * Math.min(1, p * 1.08)) * (1 - p*.3)
          + Math.min(vh * .035, 26) * Math.cos(2 * beat) * air,
        roll: angle + side * 9 * Math.cos(beat) * air,
        yaw: side * 18 * Math.sin(beat + .7) * air,
        pitch: 9 * smooth(rip) * (1 - p) + 180 * smooth(span(p, .06, .76)) + 6 * Math.sin(2 * beat) * air,
        curl: 10 * smooth(rip) * (1 - p) + 34 * Math.sin(Math.PI * p),
        wave: 8 * air, phase: beat * 2,
        s: s0 * (1 / s0) ** grow,
        open: smooth(span(p, .5, .97)),
      };
    });

    const stage = document.createElement('div');
    stage.className = `t-stage t-${kind} ${kind}`;
    stage.inert = true;
    stage.setAttribute('aria-hidden', 'true');

    const shadow = document.createElement('div');
    shadow.className = 't-shadow';
    Object.assign(shadow.style, { width: vw*1.3+'px', height: vh*1.3+'px', margin: `${-vh*.65}px 0 0 ${-vw*.65}px` });
    play(shadow, poses.map((q, i) => {
      const h = (h0 + (vh - h0) * q.open) / vh, flat = Math.max(.25, Math.abs(Math.cos(q.pitch * rad)));
      return { opacity: Math.min(1, i / 14),
        transform: `translate(${q.x}px,${q.y + 34}px) rotate(${q.roll}deg) scale(${q.s},${q.s*h*flat})` };
    }));

    // Bands hinged outward from the middle, so the paper really bends in space.
    // Every face carries its whole transform. Nested 3D layers are trimmed wrongly
    // by Chrome when part of the paper is off screen.
    const depth = Math.max(1500, vh * 2);
    const pose = q => `perspective(${depth}px) translate(${q.x}px,${q.y}px) rotateZ(${q.roll}deg) rotateY(${q.yaw}deg) rotateX(${q.pitch}deg) scale3d(${q.s},${q.s},${q.s})`;

    const faces = [], half = 7, bh = vh / 2 / half;
    for (const dir of [-1, 1]) {
      for (let i = 0; i < half; i++) {
        // Each band reaches two pixels past its hinge, so no seam shows.
        const lap = 2, H = bh + lap;
        const top = dir < 0 ? vh/2 - (i+1)*bh : vh/2 + i*bh - lap;
        // A steady bend plus a ripple that runs along the sheet from edge to edge.
        const bend = (q, k) => {
          const r = dir < 0 ? -k - .5 : k + .5;
          return (-dir * q.curl / half + q.wave * Math.sin(q.phase - r * .55)) * (k ? 1 : .5);
        };
        const chain = q => {
          let out = pose(q);
          for (let k = 0; k <= i; k++) out += (k ? ` translateY(${dir * bh}px)` : '') + ` rotateX(${bend(q, k)}deg)`;
          return out;
        };

        const front = document.createElement('div'), back = document.createElement('div');
        front.className = 't-face t-front';
        back.className = 't-face t-back';
        for (const el of [front, back]) Object.assign(el.style, {
          left: 0, top: (dir < 0 ? vh/2 - bh : vh/2 - lap)+'px', width: vw+'px', height: H+'px',
          transformOrigin: `50% ${dir < 0 ? bh : lap}px`,
        });
        const mid = H/2 - (dir < 0 ? bh : lap);
        play(front, poses.map(q => ({ transform: chain(q) })));
        play(back, poses.map(q => ({ transform:
          chain(q) + ` translateY(${mid}px) rotateX(180deg) translateY(${-mid}px)` })));
        if (top + H > (vh - h0)/2 && top < (vh + h0)/2) {
          const copy = stub.cloneNode(true);
          copy.style.setProperty('--pad', getComputedStyle(stub).paddingLeft);
          Object.assign(copy.style, { width: r.width+'px', height: r.height+'px',
            left: (vw - w0)/2+'px', top: (vh - h0)/2 - top+'px', transform: `scale(${1/s0})` });
          front.append(copy);
        }
        const face = print(label);
        Object.assign(face.style, { width: vw+'px', height: vh+'px', top: top + H - vh+'px' });
        const paper = document.createElement('div');
        paper.className = 't-paper';
        // Only the middle bands carry the print.
        const printed = Math.abs(top + H/2 - vh/2) < 150 + H/2;
        if (printed) paper.append(face);
        paper.classList.toggle('t-clip', printed);
        back.append(paper);
        // The slice opens from stub size to full screen by its box, not by clip-path:
        // Chrome misplaces an animated clip on some faces turned away in 3D.
        const cuts = poses.map(q => {
          const v = h0 + (vh - h0) * q.open;
          return { side: (vw - w0) / 2 * (1 - q.open),
            up: Math.min(H, Math.max(0, top + H - (vh + v)/2)),
            down: Math.min(H, Math.max(0, (vh - v)/2 - top)) };
        });
        if (cuts.some(c => c.side > .5 || c.up || c.down)) {
          play(paper, cuts.map(c => ({ easing: 'step-end', top: c.up+'px', bottom: c.down+'px', left: c.side+'px', right: c.side+'px',
            visibility: c.up + c.down > bh - .5 ? 'hidden' : 'visible' })));
          if (printed) play(face, cuts.map(c => ({ easing: 'step-end', transform: `translate(${-c.side}px,${-c.up}px)` })));
        }

        const tilt = q => {
          let sum = q.pitch;
          for (let k = 0; k <= i; k++) sum += bend(q, k);
          return sum;
        };
        const shades = poses.map(q => ({ opacity: .3 * (1 - Math.abs(Math.cos(tilt(q) * rad))) }));
        const shade = document.createElement('div');
        shade.className = 't-shade';
        paper.append(shade);
        play(shade, shades);
        faces.push(front, back);
      }
    }

    stage.append(shadow, ...faces);
    document.body.append(stage);
    card.style.setProperty('--stub-h', r.height + 'px');
    card.classList.add('torn');
    // The rest of the ticket recoils when the last tooth lets go.
    card.animate(
      [{ transform: 'none' }, { transform: `translateY(2px) rotate(${side*.35}deg)`, offset: .42 },
       { transform: `translateY(-5px) rotate(${-side*.5}deg)`, offset: .62 }, { transform: 'none' }],
      { duration: TEAR * 1.9, easing: 'ease-out' });

    await Promise.all(anims.map(a => a.finished));
    const sheetCover = cover(kind, label);
    document.body.append(sheetCover);
    stage.remove();
    return { cover: sheetCover, reset() {
      sheetCover.remove();
      card.classList.remove('torn');
      card.style.removeProperty('--stub-h');
    } };
  }

  async function lift(el, page) {
    const a = el.animate(
      [{ transform: 'none' }, { transform: 'translateY(-104%) rotate(-1.5deg)' }],
      { duration: LIFT, easing: 'cubic-bezier(.6,0,.25,1)', fill: 'both' });
    page?.animate([{ transform: 'translateY(34px)' }, { transform: 'none' }],
      { duration: LIFT * 1.25, easing: 'cubic-bezier(.2,.7,.2,1)' });
    await a.finished;
    el.remove();
  }

  const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Arrival: cover the page before its first paint, then lift once it is parsed.
  let arrival;
  try {
    arrival = JSON.parse(sessionStorage.getItem('ticket'));
    sessionStorage.removeItem('ticket');
  } catch {}
  if (arrival?.path === location.pathname && Date.now() - arrival.at < 8000 &&
      document.body?.animate && !reduced()) {
    const sheet = cover(arrival.kind, arrival.label);
    document.body.prepend(sheet);
    const reveal = () => requestAnimationFrame(() => lift(sheet, document.querySelector('main')));
    if (document.readyState === 'loading') addEventListener('DOMContentLoaded', reveal, { once: true });
    else reveal();
  }

  // Departure. Modified clicks and reduced motion keep the browser's own navigation.
  let leaving = false;
  document.addEventListener('click', async event => {
    const link = event.target.closest?.('.tickets .stub a, .others a[data-door]');
    if (!link || event.defaultPrevented || event.button || event.metaKey || event.ctrlKey ||
        event.shiftKey || event.altKey || !link.animate || reduced()) return;
    event.preventDefault();
    if (leaving) return;
    leaving = true;
    const card = link.closest('article') || link, number = card.querySelector('.number');
    const kind = card.dataset.door || card.classList[0];
    const label = number.firstChild.textContent.trim() + ' ' + number.querySelector('b').textContent;
    const hint = document.createElement('link');
    hint.rel = 'prefetch';
    hint.href = link.href;
    document.head.append(hint);
    const { reset } = await out(card, kind, label);
    try {
      sessionStorage.setItem('ticket', JSON.stringify({ kind, label, path: link.pathname, at: Date.now() }));
    } catch {}
    // Restore the ticket for the Back button, or if the next page never arrives.
    const restore = () => {
      clearTimeout(timer);
      removeEventListener('pagehide', restore);
      reset();
      leaving = false;
    };
    const timer = setTimeout(restore, 8000);
    addEventListener('pagehide', restore);
    location.assign(link.href);
  });
})();
