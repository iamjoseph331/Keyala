import test, { after } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { parse } from 'parse5';
import { ROOT, SITE, LANGS, PAGES, NOINDEX_PAGES, route, build, all, text } from './build.mjs';

const out = fs.mkdtempSync(path.join(os.tmpdir(), 'keyala-site-test-'));
fs.cpSync(path.join(ROOT, 'site'), out, {recursive:true});
for (const app of ['resume-tailor', 'flashcards', 'daily-reflection']) {
  fs.cpSync(path.join(ROOT, 'examples', app), path.join(out, 'examples', app), { recursive: true });
}
execFileSync('python3', [path.join(ROOT, 'tools/build_news.py'), out]);
build(out);
after(() => fs.rmSync(out, {recursive:true, force:true}));
const attr = (n, k) => n.attrs?.find(a => a.name === k)?.value;
const read = url => parse(fs.readFileSync(path.join(out, url, 'index.html'), 'utf8'));
const one = (doc, fn) => { const nodes=all(doc,fn); assert.equal(nodes.length,1); return nodes[0]; };
const meta = (doc, name) => attr(one(doc,n => n.tagName === 'meta' && attr(n,'name')===name),'content');
const socialAlt = JSON.parse(fs.readFileSync(path.join(ROOT,'site/seo.json'),'utf8'));
const codeBlocks = s => [...s.matchAll(/```[^\n]*\n[\s\S]*?```/g)].map(m=>m[0]);

test('every locale has static content, matching metadata and reciprocal language URLs', () => {
  for (const page of PAGES) for (const lang of LANGS) {
    const url=route(page,lang), doc=read(url);
    assert.equal(attr(one(doc,n=>n.tagName==='html'),'lang'),lang);
    const title=text(one(doc,n=>n.tagName==='title'));
    assert(title.includes('Keyala'));
    assert(meta(doc,'description').length>20);
    assert.equal(meta(doc,'twitter:title'),title);
    assert.equal(meta(doc,'twitter:image'),`${SITE}/media/social/keyala-cover-a-${lang}-v1.png`);
    assert.equal(meta(doc,'twitter:image:alt'),socialAlt[lang].socialAlt);
    for(const [key,value] of Object.entries({'og:image':meta(doc,'twitter:image'),'og:image:type':'image/png','og:image:width':'1200','og:image:height':'630','og:image:alt':socialAlt[lang].socialAlt})) assert.equal(attr(one(doc,n=>n.tagName==='meta' && attr(n,'property')===key),'content'),value);
    assert.equal(attr(one(doc,n=>n.tagName==='meta' && attr(n,'property')==='og:title'),'content'),title);
    assert.equal(attr(one(doc,n=>n.tagName==='link' && attr(n,'rel')==='canonical'),'href'),SITE+url);
    for(const l of [...LANGS,'x-default']) assert.equal(attr(one(doc,n=>n.tagName==='link' && attr(n,'hreflang')===l),'href'),SITE+route(page,l==='x-default'?'en':l));
    assert.equal(all(doc,n=>attr(n,'data-language') && attr(n,'data-language')!==lang).length,0);
    assert(!text(doc).includes('window.KEYALA_STRINGS'));
    assert(!all(doc,n=>n.tagName==='script').some(n=>attr(n,'src')?.includes('i18n.js') || attr(n,'src')?.includes('cdnjs')));
    if(NOINDEX_PAGES.includes(page)) assert.equal(meta(doc,'robots'),'noindex');
    else assert.equal(all(doc,n=>n.tagName==='meta' && attr(n,'name')==='robots' && attr(n,'content').includes('noindex')).length,0);
    assert.equal(all(doc,n=>n.tagName==='a' && attr(n,'data-language-link')!==undefined).length,3);
    if(page==='home') {
      assert.equal(text(one(doc, n=>n.tagName==='h1')), 'Your key, your call.');
      assert.match(title, /^Keyala — .+BYOK/);
      one(doc, n=>attr(n,'id')==='main');
    }
    if(page==='docs') {
      assert.equal(all(doc,n=>n.tagName==='h2').length,9);
      const examples = all(doc,n=>n.tagName==='pre').map(n=>text(n));
      assert.equal(examples.length,18);
      assert(examples.some(code=>code.includes('def poll(request_id, grant_token)') && code.includes('client.get(url)')));
      assert.equal(examples.filter(code=>code.includes('with_raw_response.create') && code.includes('result.status_code == 202')).length,2);
      assert(!text(doc).includes('Loading the docs'));
      assert.equal(attr(one(doc,n=>attr(n,'download')!==undefined),'href'),route('docs',lang)+'keyala.md');
      assert.equal(fs.readFileSync(path.join(out,route('docs',lang),'keyala.md'),'utf8'),fs.readFileSync(path.join(ROOT,`site/docs/keyala${lang==='en'?'':'.'+lang}.md`),'utf8'));
    }
  }
});

test('TestFlight pages show all seven localized task goals before optional steps', () => {
  const headings = ['Install and sign in', '安裝與登入', 'インストールとサインイン'];
  const forms = {
    'en': 'https://docs.google.com/forms/d/e/1FAIpQLSdqT46s_9CAEkFoq_1YImjQ2rrBOMtjLoo-Ora2qWRq18n_NQ/viewform',
    'zh-Hant': 'https://docs.google.com/forms/d/e/1FAIpQLSeym6NgP_VFPEh_fdAvUWnTndogjh-Jy6ngaDjWQkb574BRlA/viewform',
    'ja': 'https://docs.google.com/forms/d/e/1FAIpQLScOWcYcknRf1R76zxO-cL6VLR_2RQpekE-PN176NG2D8kYlmg/viewform',
  };
  for (const [index, lang] of LANGS.entries()) {
    const doc = read(route('testflight', lang));
    const article = one(doc, n => n.tagName === 'article');
    assert.equal(attr(article, 'lang'), lang);
    assert.equal(text(all(article, n => n.tagName === 'h2')[0]), headings[index]);
    const tasks = all(article, n => attr(n, 'data-task') !== undefined);
    assert.deepEqual(tasks.map(n => attr(n, 'data-task')), ['understand', 'key', 'connect', 'approve', 'deny', 'history', 'revoke']);
    for (const task of tasks) {
      const goal = one(task, n => n.tagName === 'h3');
      const details = one(task, n => n.tagName === 'details');
      assert(task.childNodes.indexOf(goal) < task.childNodes.indexOf(details));
      assert.equal(attr(details, 'open'), undefined);
      assert(text(one(details, n => n.tagName === 'summary')).trim());
      assert(text(details).trim().length > 50);
    }
    const firstTaskInstructions = one(tasks[0], n => n.parentNode === tasks[0] && n.tagName === 'p');
    assert(text(firstTaskInstructions).trim().length > 20);
    one(tasks[2], n => attr(n, 'href') === 'https://iamjoseph331.github.io/interview_prepper/');
    assert.equal(text(one(tasks[3], n => n.tagName === 'code')), 'claude-haiku-5-5');
    assert.equal(attr(one(article, n => attr(n, 'data-video-guide') !== undefined), 'href'), route('guide/full', lang));
    assert.equal(attr(one(article, n => attr(n, 'href') === 'mailto:support@keyala.io'), 'href'), 'mailto:support@keyala.io');
    const feedback = one(article, n => attr(n, 'id') === 'feedback-form');
    assert.equal(attr(one(feedback, n => n.tagName === 'a'), 'href'), forms[lang]);
    one(article, n => attr(n, 'href') === 'https://apps.apple.com/app/testflight/id899247664');
    assert.equal(all(article, n => n.tagName === 'script').length, 0);
  }
});

test('every TestFlight locale links to both optional examples with their own model instructions', () => {
  const titles = ['Optional example apps', '選做的範例 App', '任意で試せるサンプルアプリ'];
  for (const [index, lang] of LANGS.entries()) {
    const doc = read(route('testflight', lang));
    const examples = one(doc, n => attr(n, 'id') === 'optional-examples');
    assert.equal(text(one(examples, n => n.tagName === 'h2')), titles[index]);
    assert.deepEqual(
      all(examples, n => n.tagName === 'a').map(n => new URL(attr(n, 'href'), SITE).href),
      ['https://keyala.io/examples/flashcards/', 'https://keyala.io/examples/daily-reflection/'],
    );
    assert.deepEqual(all(examples, n => n.tagName === 'code').map(text), ['gpt-4o-mini', 'anthropic/claude-haiku-5.5']);
  }
});

test('translated documents preserve every code sample, inline code token and section structure', () => {
  const en=fs.readFileSync(path.join(ROOT,'site/docs/keyala.md'),'utf8');
  const headings=read(route('docs','en'));
  const ids=all(headings,n=>['h2','h3'].includes(n.tagName)).map(n=>attr(n,'id'));
  const inline=s=>new Set([...s.replace(/```[\s\S]*?```/g,'').matchAll(/`([^`]+)`/g)].map(m=>m[1]));
  for(const lang of ['zh-Hant','ja']){
    const md=fs.readFileSync(path.join(ROOT,`site/docs/keyala.${lang}.md`),'utf8');
    assert.deepEqual(codeBlocks(md),codeBlocks(en));
    assert.deepEqual([...en.matchAll(/^#{1,3} /gm)].map(m=>m[0]),[...md.matchAll(/^#{1,3} /gm)].map(m=>m[0]));
    for(const token of inline(en)) assert(inline(md).has(token),`${lang} missing inline token: ${token}`);
    assert.deepEqual(all(read(route('docs',lang)),n=>['h2','h3'].includes(n.tagName)).map(n=>attr(n,'id')),ids);
  }
});

test('sitemap XML namespaces, locale relationships and indexability', () => {
  execFileSync('python3',['-c',`
import xml.etree.ElementTree as E
from pathlib import Path
root=E.parse(${JSON.stringify(path.join(out,'sitemap.xml'))}).getroot()
ns={'s':'http://www.sitemaps.org/schemas/sitemap/0.9','x':'http://www.w3.org/1999/xhtml'}
assert root.tag=='{'+ns['s']+'}urlset'
urls=root.findall('s:url',ns)
locs=[u.find('s:loc',ns).text for u in urls]
assert len(locs)==len(set(locs))
posts=list(Path(${JSON.stringify(path.join(ROOT,'site/news/posts'))}).glob("*.md"))
assert len(locs)==${(PAGES.length - NOINDEX_PAGES.length) * LANGS.length}+len(posts), locs
for u in urls:
 loc=u.find('s:loc',ns).text
 assert not any('/'+p+'/' in loc for p in ['privacy','support','testflight','review','tutorials'])
 links=u.findall('x:link',ns)
 assert len(links)>=2
 assert any(l.get('href')==loc for l in links)
 assert any(l.get('hreflang')=='x-default' for l in links)
 for l in links: assert l.get('href') in locs
`]);
});

test('generated locale pages and news articles have valid local resources and anchors', () => {
  const pages=[];
  function walk(dir){for(const f of fs.readdirSync(dir,{withFileTypes:true})){if(f.isDirectory())walk(path.join(dir,f.name));else if(f.name==='index.html')pages.push(path.join(dir,f.name));}}
  walk(out);
  const failures=[];
  for(const file of pages){
    const relative=path.relative(out,file);
    if(relative.startsWith('review/') || relative.startsWith('tutorials/')) continue;
    const url='/'+relative.replace(/index.html$/,''); const doc=parse(fs.readFileSync(file,'utf8'));
    for(const n of all(doc,n=>n.attrs))for(const k of ['href','src','poster']){
      const v=attr(n,k);if(!v || /^(mailto:|data:|tel:)/.test(v))continue;
      const target=new URL(v,SITE+url);if(target.origin!==SITE)continue;
      let dest=path.join(out,decodeURIComponent(target.pathname));if(target.pathname.endsWith('/'))dest=path.join(dest,'index.html');
      if(!fs.existsSync(dest)){failures.push(`${url} -> ${v}`);continue;}
      if(target.hash && dest.endsWith('.html')){
        const anchor=decodeURIComponent(target.hash.slice(1));const d=parse(fs.readFileSync(dest,'utf8'));
        if(!all(d,n=>attr(n,'id')===anchor).length)failures.push(`${url} -> missing anchor ${v}`);
      }
    }
  }
  assert.deepEqual(failures,[]);
});


test('published covers are 1200x630 PNGs and every news article uses its own locale cover', () => {
  for (const lang of LANGS) {
    const file=path.join(out,`media/social/keyala-cover-a-${lang}-v1.png`);
    const image=fs.readFileSync(file);
    assert.deepEqual([...image.subarray(0,8)],[137,80,78,71,13,10,26,10]);
    assert.equal(image.readUInt32BE(16),1200);
    assert.equal(image.readUInt32BE(20),630);
    assert(image.length < 1000000, 'Keep sharing images below 1 MB');
  }
  for (const post of fs.readdirSync(path.join(ROOT,'site/news/posts'))) {
    const match=post.match(/^(.*)\.(en|zh-Hant|ja)\.md$/);
    if(!match)continue;
    const [,stem,lang]=match;
    const doc=read(`/news/${stem}/${lang}/`);
    assert.equal(meta(doc,'twitter:image'),`${SITE}/media/social/keyala-cover-a-${lang}-v1.png`);
    assert.equal(attr(one(doc,n=>n.tagName==='meta' && attr(n,'property')==='og:image'),'content'),meta(doc,'twitter:image'));
  }
});


test('search favicon assets and site name are available to crawlers', () => {
  const png = fs.readFileSync(path.join(out,'brand/favicon-96x96.png'));
  assert.equal(png.readUInt32BE(16),96); assert.equal(png.readUInt32BE(20),96);
  const apple=fs.readFileSync(path.join(out,'brand/apple-touch-icon.png'));
  assert.equal(apple.readUInt32BE(16),180); assert.equal(apple.readUInt32BE(20),180);
  const ico=fs.readFileSync(path.join(out,'favicon.ico'));
  assert.equal(ico.readUInt16LE(2),1); assert.equal(ico.readUInt16LE(4),1);
  assert.equal(ico[6],48); assert.equal(ico[7],48);
  for(const page of PAGES)for(const lang of LANGS){
    const doc=read(route(page,lang));
    assert.equal(attr(one(doc,n=>n.tagName==='link' && attr(n,'rel')==='icon' && attr(n,'type')==='image/png'),'href'),'/brand/favicon-96x96.png');
    assert.equal(attr(one(doc,n=>n.tagName==='link' && attr(n,'rel')==='apple-touch-icon'),'href'),'/brand/apple-touch-icon.png');
    const data=all(doc,n=>n.tagName==='script' && attr(n,'type')==='application/ld+json');
    if(page==='home' && lang==='en')assert.deepEqual(JSON.parse(text(data[0])),{'@context':'https://schema.org','@type':'WebSite',name:'Keyala',url:SITE+'/'});
    else assert.equal(data.length,0);
  }
  assert(fs.readFileSync(path.join(out,'robots.txt'),'utf8').includes('Allow: /'));
});


test('KFA offers a static agent brief and names the public server and app in every locale', () => {
  const brief = fs.readFileSync(path.join(out, 'agents/keyala-for-agents.md'), 'utf8');
  assert(brief.includes('Use the production server `https://app.keyala.io`'));
  assert.doesNotMatch(brief + fs.readFileSync(path.join(out, 'llms.txt'), 'utf8'), /by invitation|only if invited|staging/i);
  assert(brief.includes('Idempotency-Key'));
  assert(brief.includes('Do not automatically retry uncertain calls'));
  for (const lang of LANGS) {
    const doc = read(route('agents', lang));
    const article = one(doc, n => n.tagName === 'article');
    assert.equal(attr(article, 'lang'), lang);
    one(article, n => n.tagName === 'h1');
    one(article, n => attr(n, 'class') === 'availability');
    assert(all(article, n => n.tagName === 'a' && attr(n, 'href') === '/agents/keyala-for-agents.md').length >= 2);
    assert.equal(all(article, n => n.tagName === 'li').length, 4);
    assert(!all(article, n => n.tagName === 'script').length);
  }
});

test('homepage renders three localized paths, an idle receipt and trust details without scripts', () => {
  for (const lang of LANGS) {
    const doc = read(route('home', lang));
    const main = one(doc, n => n.tagName === 'main');
    const tickets = all(main, n => n.tagName === 'article');
    assert.equal(tickets.length, 3);
    for (const [i, page] of ['guide', 'developers', 'agents'].entries()) {
      const title = text(one(tickets[i], n => n.tagName === 'h3'));
      assert(title.length > 5);
      if (lang === 'en') assert.equal(title, [
        'Use AI apps with my own key', 'Add BYOK to my app', 'Give my coding agent a second opinion'
      ][i]);
      one(tickets[i], n => n.tagName === 'a' && attr(n, 'href') === route(page, lang));
    }
    assert.doesNotMatch(text(doc), /preview|experimental|staging|coming soon/i);
    one(doc, n => attr(n, 'href') === 'https://app.keyala.io/console');
    one(main, n => attr(n, 'href') === 'https://apps.apple.com/app/id6838141240');
    assert(!all(main,n=>attr(n,'href')?.includes('docs.google.com/forms')).length);
    const steps = one(main,n=>attr(n,'class')==='flow-steps');
    assert.equal(all(steps,n=>n.tagName==='li').length,4);
    assert.doesNotMatch(text(main), /你|あなた/);
    const live = one(main, n => attr(n, 'aria-live') === 'polite');
    for (const [state, cost] of Object.entries({idle:'$0.0056', allowed:'$0.0016', denied:'$0.00'})) {
      const receipt = one(live, n => attr(n, 'data-state') === state);
      assert.equal(attr(receipt, 'hidden') === undefined, state === 'idle');
      assert(text(receipt).includes(cost));
    }
    for (const tag of ['dt', 'dd']) assert.equal(all(main, n => n.tagName === tag).length, 7);
  }
});

test('the three doors share one ticket transition on both sides of the navigation', () => {
  const scripts = doc => all(doc, n => n.tagName === 'script' && attr(n, 'src') === '/ticket.js');
  for (const lang of LANGS) {
    const home = read(route('home', lang));
    assert.equal(scripts(home).length, 1);
    for (const n of all(home, n => n.tagName === 'article')) assert(['people', 'developers', 'agents'].includes(attr(n, 'class')));
    for (const page of ['guide', 'developers', 'agents']) {
      const doc = read(route(page, lang));
      const [script] = scripts(doc);
      // It must run before the page content paints, so it is first in the body and not deferred.
      assert.equal(script, one(doc, n => n.tagName === 'body').childNodes[0]);
      assert.equal(attr(script, 'defer'), undefined);
    }
  }
});

test('static integration guides link to local comparisons, setup and each other', () => {
  for (const lang of LANGS) for (const page of ['byok', 'agents/api-keys']) {
    const app = page === 'byok';
    const article = one(read(route(page, lang)), n => n.tagName === 'article');
    assert.equal(attr(article, 'data-language'), lang);
    assert.equal(attr(article, 'hidden'), undefined);
    one(article, n => n.tagName === 'h1');
    for (const target of ['byok/alternatives', app ? 'docs' : 'agents', app ? 'agents/api-keys' : 'byok'])
      one(article, n => n.tagName === 'a' && attr(n, 'href')?.split('#')[0] === route(target, lang));
    if (app) {
      const table = one(article,n=>n.tagName==='table');
      assert.equal(all(table,n=>attr(n,'scope')==='row').length,5);
      const jumps = all(table,n=>attr(n,'class')==='jump');
      assert.equal(attr(jumps[1],'href'),'#keyala');
      const reviews = all(article,n=>attr(n,'class')==='review');
      assert.equal(reviews.length,5);
      for (const [i,link] of jumps.entries()) {
        const id = attr(reviews[i],'id');
        assert.equal(attr(link,'href'),'#'+id);
        const image = one(reviews[i],n=>n.tagName==='img');
        assert.equal(attr(image,'src'),'/byok/screens/'+id+'.webp');
        assert(attr(image,'alt'));
        assert(fs.existsSync(path.join(out,attr(image,'src'))));
        const review = one(article,n=>attr(n,'id')===attr(link,'href').slice(1));
        one(review,n=>attr(n,'class')==='source' && attr(n,'href').startsWith('https://'));
      }
      for (const host of ['openrouter.ai','byoky.com','www.litellm.ai','vercel.com'])
        one(table,n=>attr(n,'href')?.startsWith('https://'+host+'/'));
      for (const product of ['Byoky','LiteLLM','OpenRouter','Vercel AI Gateway','Keyala']) assert(text(article).includes(product));
    }
    assert.match(text(article), app ? /grant_token[\s\S]*202/ : /app\.keyala\.io[\s\S]*keyala_get/);
  }
});

test('localized journeys retain deep links, separate Build from Docs and render without JS', () => {
  const sitemap = fs.readFileSync(path.join(out, 'sitemap.xml'), 'utf8');
  for (const lang of LANGS) {
    for (const page of ['home', 'developers', 'guide', 'agents', 'agents/api-keys']) {
      const url = route(page, lang);
      assert(sitemap.includes(`<loc>${SITE}${url}</loc>`));
      const doc = read(url);
      const nav = one(doc, n => attr(n,'id') === 'navigation');
      for (const target of ['developers','docs','guide','agents']) {
        const link = one(nav, n => attr(n,'data-language-link') === undefined && attr(n,'href') === route(target,lang));
        assert.equal(attr(link,'aria-current') === 'page', page.split('/')[0] === target);
      }
      one(doc, n => n.tagName === 'h1');
      assert.equal(all(doc, n=>attr(n,'class') === 'rail desktop').length, page === 'developers' ? 1 : 0);
      if (['guide','agents','developers'].includes(page)) {
        assert.equal(all(doc,n=>attr(n,'class')?.split(' ').includes('station')).length,4);
        const questions = one(doc,n=>attr(n,'id')==='questions');
        const items = all(questions,n=>n.tagName==='details');
        assert(items.length>=4 && items.every(n=>attr(n,'open')===undefined));
      }
      if (page === 'guide') {
        for(let i=1;i<=9;i++) one(doc,n=>attr(n,'id')==='s'+i);
        assert.equal(text(doc).split('Make 10 beginner Japanese flashcards about food.').length,3);
        assert(text(doc).includes('$0.0032'));
        one(doc,n=>attr(n,'id')==='allow');
      }
      if (page === 'developers' || page === 'agents') {
        const panel = one(doc,n=>attr(n,'class')==='teach');
        assert.equal(panel.tagName,'details');
        const summary = one(panel,n=>n.tagName==='summary');
        assert.equal(text(summary).trim(),text(one(summary,n=>n.tagName==='strong')).trim());
        assert.match(text(one(panel,n=>n.tagName==='code')), /https:\/\/keyala.io/);
      }
      if (page === 'developers') {
        const decision = one(doc,n=>attr(n,'id')==='handle-the-result');
        for (const status of [202,200,403,410,504]) one(decision,n=>attr(n,'class')==='r'+status);
        assert(text(decision).includes('/v1/requests/$REQUEST_ID'));
        assert(text(doc).includes('max_retries=0'));
      }
      if (page === 'agents') {
        assert(text(one(doc,n=>attr(n,'data-state')==='allowed')).includes('idempotency'));
        assert(text(one(doc,n=>attr(n,'data-state')==='denied')).includes('$0.00'));
        assert(text(doc).includes('keyala-agent pair --vendor gemini'));
      }
    }
  }
});

test('localized store artwork and iPhone launch news are available without JavaScript', () => {
  const store = 'https://apps.apple.com/app/id6838141240';
  const feed = fs.readFileSync(path.join(out,'news/feed.xml'),'utf8');
  for (const lang of LANGS) {
    const home = read(route('home',lang));
    const join = one(home,n=>attr(n,'class')==='join');
    const apple = one(join,n=>n.tagName==='a');
    assert.equal(attr(apple,'href'),store);
    const badge = one(apple,n=>n.tagName==='img');
    assert.equal(attr(badge,'src'),`/media/stores/app-store.${lang}.svg`);
    assert(attr(badge,'alt').includes('App Store'));
    const upcoming = one(join,n=>attr(n,'class')==='upcoming');
    assert.match(text(upcoming),/2027.*Google Play/);
    const url = `/news/2026-12-30-keyala-ios/${lang}/`;
    one(read(route('news',lang)),n=>attr(n,'href')===url);
    const guide = read(route('guide',lang));
    one(guide,n=>attr(n,'href')===store);
    one(guide,n=>attr(n,'href')===url);
    assert(feed.includes(SITE+url));
    const post = one(read(url),n=>n.tagName==='article');
    one(post,n=>attr(n,'href')===store);
    one(post,n=>attr(n,'href')===route('guide',lang));
    one(post,n=>attr(n,'src')===`/media/news/ios-launch.${lang}.webp`);
  }
});

test('featured tools lead to localized, usable static demos and two onward doors', () => {
  for (const lang of LANGS) {
    const home=read(route('home',lang));
    const features=one(home,n=>attr(n,'id')==='features');
    const sections=all(home,n=>n.tagName==='section');
    assert.equal(attr(sections[sections.indexOf(features)+1],'class'),'trust');
    for (const page of ['coupons','dashboard']) {
      const url=route(page,lang);
      one(features,n=>attr(n,'href')===url);
      const doc=read(url);
      one(doc,n=>attr(n,'aria-current')==='page' && attr(n,'href')===url);
      one(doc,n=>n.tagName==='h1');
      const onward=all(doc,n=>attr(n,'data-door'));
      assert.deepEqual(onward.map(n=>attr(n,'href')),
        (page==='coupons'?['dashboard','developers']:['guide','coupons']).map(p=>route(p,lang)));
      const article=one(doc,n=>n.tagName==='article');
      for (const control of all(article,n=>['input','button'].includes(n.tagName))) {
        let node=control;
        while(node && attr(node,'hidden')===undefined) node=node.parentNode;
        assert(node,'inactive demo controls must be hidden until initialized');
      }
      if(page==='coupons') {
        const sheet=one(article,n=>attr(n,'class')==='sheet');
        assert.equal(sheet.childNodes.length,20);
        assert(text(article).includes("$0.0053"));
        assert.equal(all(article,n=>attr(n,'data-ticket')).length,4);
      } else {
        const chart=one(article,n=>attr(n,'id')==='key-chart');
        assert.equal(all(chart,n=>n.tagName==='path').length,6);
        assert.equal(all(article,n=>attr(n,'role')==='img').length,5);
        assert.equal(all(article,n=>n.tagName==='table').length,6);
        for(const amount of ['$50.31','$3.64','$12.84','$27.18','$34.71']) assert(text(article).includes(amount));
      }
    }
  }
});

test('dashboard charts and expense example reconcile with the daily data', async () => {
  const {keyView}=await import('../../site/charts.mjs');
  const {period,you,developer,statement,coupon_report}=JSON.parse(fs.readFileSync(new URL('./paths/example.json',import.meta.url)));
  const sum=xs=>xs.reduce((a,b)=>a+b,0);
  const model={dates:period.days,keys:you.keys,units:['Money','Usage']};
  const day=period.days.indexOf(you.selected_day);
  assert.deepEqual([0,1,2,3].map(i=>keyView(model,i,0,day).total),['$50.31','$14.81','$28.12','$7.38']);
  assert.deepEqual(keyView(model,0,1,day).daily,['$3.64','64','86,746','28,750']);
  assert.equal(sum(statement.apps.map(a=>a.cents)),5031);
  assert.equal(sum(coupon_report.map(r=>Math.round(r.usd*100))),2000);
  for (const app of developer) {
    assert.equal(sum(app.daily),app.requests);
    assert.equal(sum(app.hours_mon_first.flat()),app.requests);
    assert.equal(sum(app.models.map(m=>m.cents)),app.cost_cents);
    assert.equal(sum(app.countries.map(c=>c.requests)),app.requests);
  }
});
