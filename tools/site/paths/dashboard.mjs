import { plot, chartTable, keyView, usd } from '../../../site/charts.mjs';

const stat = (value,label) => `<div><b>${value}</b><span>${label}</span></div>`;

function keysPanel({tr,group,example,data:{you},store,t},model) {
  const {keys,dates,day,units}=model;
  const view=keyView(model,0,0,day);
  return `<div class="dbx"><div class="rowb"><b>${you.provider}</b>${example}</div>
    ${group('key',tr('All keys'),[tr('All keys'),...keys.map(k=>k.name)],0,'tbs')}
    <div class="summary-line"><div aria-live="polite"><div class="big">${view.total}</div><span>${units[0]}</span></div>
    ${group('unit',t('Unit|單位|単位'),[tr('Money'),tr('Usage')],0,'seg sm')}</div>
    <div id="key-chart">${view.chart}</div><hr>
    <h3 class="dh">${tr('Day by day')}</h3>
    <div class="rowb"><button class="nb" value="-1" hidden aria-label="${tr('Previous day')}">←</button>
    <b id="date">${dates[day]}</b><button class="nb" value="1" hidden aria-label="${tr('Next day')}">→</button></div>
    <div class="d4" aria-live="polite" aria-atomic="true"><span class="chart-data">${dates[day]}</span>
    ${['spent','requests','input tokens','output tokens'].map((k,i)=>stat(view.daily[i],tr(k))).join('')}</div>
    </div><div class="dft"><a class="btn primary" href="${store}">${tr('Get the app')} →</a>
    <a class="btn" href="#export">${tr('Export a statement')}</a></div>`;
}

function heatmap({tr,lang,data:{heat_ramp}},rows) {
  const max=Math.max(...rows.flat());
  const hours=rows[0].map((_,i)=>i+':00');
  const weekday=new Intl.DateTimeFormat(lang,{weekday:'short',timeZone:'UTC'});
  const days=rows.map((_,i)=>weekday.format(Date.UTC(2026,10,30+i)));
  const label=tr('When people use it');
  return `<h3 class="dh">${label}</h3><div class="hm" role="img" aria-label="${label} — ${max} ${tr('requests')} (${days[rows.findIndex(r=>r.includes(max))]} ${hours[rows.flat().indexOf(max)%24]})">
    <span></span>${hours.map((_,i)=>`<span>${i%6?'':i}</span>`).join('')}
    ${rows.map((row,d)=>`<span>${days[d]}</span>`+row.map((n,h)=>{
      const color=heat_ramp[Math.ceil(n*5/max)];
      return `<div class="cell ${h>15?'r':h<8?'l':''}" style="background:${color}"><span class="tip"><b>${days[d]} ${hours[h]}</b>${n} ${tr('requests')}</span></div>`;
    }).join('')).join('')}</div>
    ${chartTable(label,hours,rows.map((r,i)=>[days[i],...r]))}`;
}

function ranking(title,rows,format) {
  const max=Math.max(...rows.map(r=>r[1]));
  return `<div><h3 class="dh">${title}</h3><div class="rank">${rows.map(([name,value])=>
    `<div class="rk"><div class="rowb"><span>${name}</span><b>${format(value)}</b></div><div class="trk"><i style="width:${100*value/max}%"></i></div></div>`).join('')}</div></div>`;
}

function appPanel(ctx,dates) {
  const {tr,lang,group,example,data:{developer},consoleUrl}=ctx;
  const countries=new Intl.DisplayNames([lang],{type:'region'});
  const codes={Japan:'JP',Taiwan:'TW','United States':'US',Germany:'DE','United Kingdom':'GB',Canada:'CA'};
  const label=tr('requests in 30 days');
  const reports=developer.map((app,i)=>`<div class="app-report" ${i?'hidden':''}>
    <div class="summary-line"><div><div class="big">${app.requests.toLocaleString(lang)}</div>${label}</div>
    <div class="d2">${stat(app.users,tr('users, {new} new').replace('{new}',app.new_users))}${stat(usd(app.cost_cents),tr('cost'))}</div></div>
    ${plot(dates,[{name:tr('requests'),values:app.daily}],label,String,true)}
    ${heatmap(ctx,app.hours_mon_first)}<hr><div class="two">
      ${ranking(tr('Cost by model'),app.models.map(m=>[m.model,m.cents]),usd)}
      ${ranking(tr('Requests by country'),app.countries.map(c=>[countries.of(codes[c.name]),c.requests]),String)}
    </div></div>`).join('');
  return `<div class="dbx"><div class="rowb"><b>${tr('Report')}</b>${example}</div>
    <b data-fallback>${developer[0].name}</b>${group('app','App',developer.map(a=>a.name),0,'tbs')}
    <div aria-live="polite">${reports}</div></div>
    <div class="dft"><a class="btn primary" href="${consoleUrl}">${tr('Open the console')} →</a></div>`;
}

function statement({tr,lang,example,data:{statement:s,period}}) {
  const dates=new Intl.DateTimeFormat(lang,{dateStyle:'medium',timeZone:'UTC'});
  const range=dates.formatRange(new Date(period.first),new Date(period.last));
  const total=s.apps.reduce((n,a)=>n+(a.checked?a.cents:0),0);
  return `<section class="exb" id="export"><div class="htx"><div>
    <h2>${tr('Export it.')}<br>${tr('Expense it.')}</h2><p class="lead">${tr('Pick the apps you used for work. Send your company one PDF.')}</p></div>
    <fieldset class="cks" hidden><legend>${tr('Apps to include')}</legend>
    ${s.apps.map(a=>`<label class="ck"><input type="checkbox" value="${a.cents}" ${a.checked?'checked':''}>${a.name}<b>${usd(a.cents)}</b></label>`).join('')}
    <label class="ck csv"><input type="checkbox" ${s.csv?'checked':''}>${tr('Include CSV')}</label></fieldset>
    <div class="fx"><b>${tr('By app, day or request')}</b><b>English, 繁體中文, 日本語</b></div></div>
    <div class="pw"><div class="paper"><div class="rowb"><code>${s.number}</code>${example}</div>
    <h3>${s.label}</h3><div>${range} / <span id="count" data-label="${tr('{count} of 4 apps')}">${tr('{count} of 4 apps').replace('{count}',s.apps.filter(a=>a.checked).length)}</span></div>
    <dl>${s.apps.map(a=>`<div ${a.checked?'':'hidden'}><dt>${a.name}</dt><dd>${usd(a.cents)}</dd></div>`).join('')}
    <div><dt>${tr('Keyala fee')}</dt><dd>$0.00</dd></div></dl>
    <div aria-live="polite"><div class="rowb"><b>${tr('Total')}</b><strong class="big">${usd(total)}</strong></div>
    <b hidden>${tr('Choose at least one app')}</b></div>
    <div class="formats"><b>PDF</b><b>CSV</b>${tr('Usage statement, not an invoice')}</div></div></div></section>`;
}

export function dashboard(ctx) {
  const {lang,tr,labels,comparison,terms,data:{period,you}}=ctx;
  ctx.doors=door=>door(0)+door(1,'coupons',tr('Pay for people’s first try'),tr('See coupons'));
  const date=new Intl.DateTimeFormat(lang,{month:'short',day:'numeric',timeZone:'UTC'});
  const model={dates:period.days.map(d=>date.format(new Date(d))),keys:you.keys,day:period.days.indexOf(you.selected_day),
    units:[tr('spent in 30 days'),tr('tokens in 30 days')]};
  const panel=(chip,where,title,body)=>`<section class="dp"><div class="dhd"><div class="rowb"><b class="chip">${tr(chip)}</b>${tr(where)}</div>
    <h2>${tr(title)}</h2></div>${body}</section>`;
  return `<div class="dash-head"><b class="chip">Keyala ${labels.dashboard}</b>
    <h1>${tr('Two dashboards.')}<span>${tr('One for each side.')}</span></h1>
    <p class="lead">${tr('See what every key costs you, and how people use every app you build.')}</p></div>
    <div class="dps"><script type="application/json" id="model">${JSON.stringify(model)}</script>
      ${panel('For you','In the app','For every key',keysPanel(ctx,model))}
      ${panel('For developers','In the console','For every app',appPanel(ctx,model.dates))}</div>
    ${statement(ctx)}
    ${comparison('privacy','Who sees what',['You','The developer'],[
      ['Requests and cost','+Your own','+Totals'],['Models','+Yes','+Totals'],['Busy hours, countries','-No','+Totals'],
      ['Prompts and answers','+Your own','-Never'],['Names and emails','+Your own','-Never'],['API keys','+Name and last 4','-Never']
    ])}
    ${terms('What the numbers mean',[
      ['Covers','Calls sent through Keyala'],['Cost','Based on usage your provider reports'],['Unknown cost','Left blank, never guessed','yes'],
      ['Calls paid by a coupon','Counted for the app owner'],['Statements kept','90 days'],['Keyala fee','$0.00','yes'],
      ['Is this your invoice?','No. Your provider sends that','no']
    ],'Developers see totals, never people.')}`;
}
