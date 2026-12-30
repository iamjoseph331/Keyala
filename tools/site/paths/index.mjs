import { coupons } from './coupons.mjs';
import { dashboard } from './dashboard.mjs';
import { featureContext } from './features.mjs';
import { serializeOuter } from 'parse5';
import { guide } from './guide.mjs';
import { developers } from './developers.mjs';
import { agents, keys } from './agents.mjs';

export const pathPages = { guide, developers, agents, coupons, dashboard, 'agents/api-keys': keys };
const routes = ['guide', 'developers', 'agents'];
const groups = ['people', 'developers', 'agents'];

export function renderPath(home, page, lang, labels) {
  const index = ['en', 'zh-Hant', 'ja'].indexOf(lang);
  function t(line) {
    const parts = line.split('|');
    if (parts.length !== 3 || !parts[index]) throw Error('Missing translation: ' + line);
    return parts[index];
  }
  // Share the homepage navigation, enrollment links and demo controls at build time.
  const parts = new Map();
  function collect(node) {
    const cls = node.attrs?.find(a => a.name === 'class')?.value;
    if (cls) parts.set(cls, node);
    for (const child of node.childNodes || []) collect(child);
  }
  collect(home);
  const part = cls => serializeOuter(parts.get(cls));
  const current = page.split('/')[0];
  const nav = part('wrap top').replace(`href="/${current}/"`, `href="/${current}/" aria-current="page"`);
  let sequence = 0;
  const door = (i, route=routes[i], title=labels[groups[i]+'.title'], action=labels[groups[i]+'.link']) => `<a href="/${route}/"${feature ? ` data-door="${groups[i]}"` : ''}>
    <div class="number">No. 0${feature ? ++sequence : i+1} <b class="badge ${groups[i]}">${labels[groups[i]]}</b></div>
    <h3>${title} <span>→</span></h3>
    <div class="tear"></div><strong${feature ? ' class="stub"' : ''}>${action} →</strong>
  </a>`;
  const link = (url, label) => `<a class="jump" href="${url}">${label} →</a>`;
  const faq = (url, title, rows) => `<section class="questions" id="questions">
    <div><h2>${t('Questions|常見問題|よくある質問')}</h2>${link(url,t(title))}</div>
    <div>${rows.map(([q,a])=>`<details><summary>${t(q)}</summary><p>${t(a)}</p></details>`).join('')}</div>
  </section>`;
  const fine = (heading, rows, note) => `<section class="trust" id="limits">
    <small>${labels.receipt} &middot; ${t('Fine print|使用細則|ご利用条件')}</small>
    <h2>${t(heading)}</h2><dl>${rows.map(([label,value,cls=''])=>
      `<div class="${cls}"><dt>${label}</dt><dd>${value}</dd></div>`).join('')}</dl>
    <div class="personal">${note}<a href="/privacy/">${labels.data}</a></div>
  </section>`;
  const step = (n,id,title,body,visual,extra='') => `<section class="station ${n===4?'decision':''}" id="${id}">
    <div class="instruction"><small>No. 0${n}</small>
    <div><h3>${t(title)}</h3><p>${t(body)}</p>${extra}</div></div>
    <div class="visual">${visual}</div>
  </section>`;
  const copy = t('Copy|複製|コピー');
  const button = (name=copy) => `<button type="button" class="copy" hidden>${name}</button>`;
  const code = (body,file='terminal',cls='') => `<div class="snippet ${cls}">
    <div>${file}${button()}</div><pre tabindex="0"><code>${body}</code></pre>
  </div>`;
  const teach = (name,prompt,action) => `<details class="teach">
    <summary><strong>${t(name)}</strong></summary>
    <code>${t(prompt)}</code>${button(action)}
  </details>`;
  const ctx = { lang,t,labels,part,faq,fine,step,code,link,teach };
  const feature = page === 'coupons' || page === 'dashboard';
  if (feature) Object.assign(ctx, featureContext(lang, labels));
  const body = pathPages[page](ctx);
  return `<!doctype html><html lang="${lang}"><head>
    <meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
    <meta name="theme-color" content="#245E3E">
    <link rel="preload" href="/fonts/fraunces-latin.woff2" as="font" type="font/woff2" crossorigin>
    <link rel="preload" href="/fonts/figtree-latin.woff2" as="font" type="font/woff2" crossorigin>
    <link rel="stylesheet" href="/base.css"><link rel="stylesheet" href="/home.css">
    <link rel="stylesheet" href="/paths.css">
    ${feature ? '<link rel="stylesheet" href="/features.css"><script type="module" src="/features.mjs"></script>' : ''}
    <script defer src="/home.js"></script><script defer src="/paths.js"></script>
  </head><body class="path ${current}-page"><script src="/ticket.js"></script>
    <a class="skip" href="#main">Skip to content</a>${nav}
    <main class="wrap" id="main">
      <article lang="${lang}" data-language="${lang}"${page==='agents/api-keys'?' id="guide"':''}>${body}</article>
      <section class="others"><h2>${t('Other doors|其他入口|ほかの使い方')}</h2>
      <div>${ctx.doors ? ctx.doors(door) : routes.map((r,i)=>r===current?'':door(i)).join('')}</div></section>
      <div class="feedback" role="status" data-ok="${t('Copied|已複製|コピーしました')}" data-error="${t('Select and copy the text below|請選取下方文字複製|下のテキストを選択してコピーしてください')}"></div>
    </main>${part('footer')}
  </body></html>`;
}
