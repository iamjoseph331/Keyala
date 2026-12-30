import words from './features.json' with { type:'json' };
import data from './example.json' with { type:'json' };

export function featureContext(lang, labels) {
  const tr = key => {
    if (!words[key]) throw Error('Missing feature translation: ' + key);
    return lang === 'en' ? key : words[key][lang === 'ja' ? 1 : 0];
  };
  const group = (name, title, values, selected, style='seg') =>
    `<div data-group="${name}" class="${style}" role="group" aria-label="${title}" hidden>
      ${values.map((value,i)=>`<button class="tb" value="${i}" aria-pressed="${i===selected}">${value}</button>`).join('')}</div>`;
  const comparison = (id, title, columns, rows) =>
    `<section id="${id}"><h2>${tr(title)}</h2><table class="comparison" aria-label="${tr(title)}">
      <thead><tr><td></td>${columns.map(c=>`<th scope="col">${tr(c)}</th>`).join('')}</tr></thead>
      <tbody>${rows.map(([label,...cells])=>`<tr><th scope="row">${tr(label)}</th>${cells.map(cell=>
        `<td><b class="${cell.startsWith('+')?'yes':'no'}">${cell.startsWith('+')?'✓':'✗'}</b> ${tr(cell.slice(1))}</td>`).join('')}</tr>`).join('')}</tbody></table></section>`;
  const terms = (title, rows, note, docs=false) =>
    `<section class="trust" id="fine-print"><small>${labels.receipt} / ${lang==='en'?'Fine print':lang==='ja'?'利用条件':'使用細則'}</small>
      <h2>${tr(title)}</h2><dl>${rows.map(([key,val,cls=''])=>`<div class="${cls}"><dt>${tr(key)}</dt><dd>${words[val]?tr(val):val}</dd></div>`).join('')}</dl>
      <div class="personal">${tr(note)}<a href="/${docs?'docs':'privacy'}/">${docs?tr('Read the docs'):labels.data} →</a></div></section>`;
  return {tr,data,group,comparison,terms,example:`<small>${tr('Example')}</small>`,
    store:'https://apps.apple.com/app/id6838141240', consoleUrl:'https://app.keyala.io/console'};
}
