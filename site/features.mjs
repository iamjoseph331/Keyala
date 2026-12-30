import {keyView, usd} from './charts.mjs';

const one = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];
function group(name, change) {
  const root=one(`[data-group="${name}"]`);
  const buttons=[...root.querySelectorAll('button')];
  for (const button of buttons) button.onclick=()=>{
    for (const other of buttons) other.setAttribute('aria-pressed',String(button===other));
    change(+button.value,button.textContent);
  };
  root.hidden=false;
}

function coupons() {
  const panels=all('[data-ticket]');
  for (const button of all('[data-go]')) {
    button.onclick=()=>{
      const next=button.dataset.go;
      for (const panel of panels) panel.hidden=panel.dataset.ticket!==next;
      one('.amt').textContent=next==='used'?'$0.9947':'$1.00';
      all('.tt p').forEach((p,i)=>p.hidden=i!==(next==='new'?0:1));
      const visible=panels.find(panel=>!panel.hidden);
      visible.querySelector(next==='claimed'?'[data-go="used"]':'button').focus({preventScroll:true});
    };
    button.hidden=false;
  }
  let each=1,total=20;
  function update(){
    const count=Math.floor(total/each);
    one('.plan .big').textContent=count;
    one('.plan .plr b').textContent='$'+total;
    const sheet=one('.sheet');
    sheet.style.setProperty('--cols',Math.min(count,Math.ceil(Math.sqrt(count*1.25))));
    sheet.innerHTML=`<span class="mt">$${each}</span>`.repeat(count);
  }
  group('each',(_,label)=>{each=Number(label.slice(1));update()});
  group('budget',(_,label)=>{total=Number(label.slice(1));update()});
}

function dashboard() {
  const model=JSON.parse(one('#model').textContent);
  let key=0,unit=0,day=model.day;
  const buttons=all('.nb');
  function render(){
    const view=keyView(model,key,unit,day);
    one('.dbx .big').textContent=view.total;
    one('.dbx .big + span').textContent=model.units[unit];
    one('#key-chart').innerHTML=view.chart;
    one('#date').textContent=one('.d4 .chart-data').textContent=model.dates[day];
    all('.d4 b').forEach((b,i)=>b.textContent=view.daily[i]);
    for (const button of buttons) {
      const next=day+Number(button.value);
      button.setAttribute('aria-disabled',String(!model.dates[next]));
    }
  }
  group('key',i=>{key=i;render()});
  group('unit',i=>{unit=i;render()});
  group('app',i=>all('.app-report').forEach((report,j)=>report.hidden=i!==j));
  for (const button of buttons) {
    button.onclick=()=>{
      if(button.getAttribute('aria-disabled')==='true') return;
      day+=Number(button.value);
      render();
    };
    button.hidden=false;
  }
  one('#key-chart').onclick=event=>{
    const hit=event.target.closest('[data-day]');
    if(hit){day=+hit.dataset.day;render()}
  };
  render();

  const count=one('#count').dataset.label;
  const apps=all('.cks input[value]');
  const rows=all('.paper dl div');
  function calculate(){
    const chosen=apps.filter(a=>a.checked);
    apps.forEach((app,i)=>rows[i].hidden=!app.checked);
    one('#count').textContent=count.replace('{count}',chosen.length);
    one('.paper dl').hidden=one('.paper [aria-live] .rowb').hidden=!chosen.length;
    one('.paper [aria-live] > b').hidden=!!chosen.length;
    one('.paper .big').textContent=usd(chosen.reduce((sum,a)=>sum+Number(a.value),0));
    one('.formats b:last-child').hidden=!one('.csv input').checked;
  }
  one('.cks').onchange=calculate;
  calculate();
  one('.cks').hidden=false;
}

if(one('.tick')) coupons();
if(one('#model')) dashboard();
for (const label of all('[data-fallback]')) label.hidden=true;
