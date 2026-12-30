// Shared by the static build and the local dashboard controls.
export const usd = cents => '$' + (cents/100).toFixed(2);
const sum = values => values.reduce((a,b)=>a+b,0);
const num = n => n.toLocaleString('en-US');
const point = (v,i) => (i/29*1000).toFixed(1)+','+(300-v*300).toFixed(1);

export function chartTable(label, columns, rows) {
  return `<div class="chart-data"><table><caption>${label}</caption><thead><tr><td></td>
    ${columns.map(c=>`<th scope="col">${c}</th>`).join('')}</tr></thead><tbody>
    ${rows.map(([key,...values])=>`<tr><th scope="row">${key}</th>${values.map(v=>`<td>${v}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`;
}

export function plot(dates, series, label, format=num, bars=false, day=0) {
  const totals=dates.map((_,i)=>sum(series.map(s=>s.values[i])));
  const max=Math.max(...totals);
  const power=10**Math.floor(Math.log10(max/4));
  const step=[1,2,2.5,5,10].find(n=>n*power*4>=max)*power;
  const top=Math.ceil(max/step)*step;
  const grid=Array.from({length:1+top/step},(_,i)=>{
    const v=i*step;
    return `<div class="gl" style="bottom:${v/top*100}%"><span>${v>=1000?v/1000+'K':format(v)}</span></div>`;
  }).join('');
  let base=dates.map(()=>0);
  const areas=series.map(({color,values})=>{
    const up=base.map((v,i)=>v+values[i]/top);
    const line='M'+up.map(point).join('L');
    const path=line+'L'+base.map(point).reverse().join('L')+'Z';
    base=up;
    return `<path d="${path}" fill="${color}" fill-opacity=".82"/><path d="${line}" stroke="white" fill="none" stroke-width="2" vector-effect="non-scaling-stroke"/>`;
  }).join('');
  const graph=bars?'':`<svg class="ar" viewBox="0 0 1000 300" preserveAspectRatio="none">${areas}</svg>`;
  const marks=dates.map((date,i)=>{
    const cls=bars?'col':'hit'+(day===i?' sel':'');
    const pos=bars?'':`data-day="${i}" style="left:${i/29*100}%"`;
    const bar=bars?`<i style="height:${totals[i]/top*100}%;background:#2F7D52"></i>`:'';
    return `<div class="${cls} ${i<8?'l':i>20?'r':''}" ${pos}>${bar}<span class="tip"><b>${date}</b>${format(totals[i])}</span></div>`;
  }).join('');
  const axis=[0,7,14,21,28].map(i=>`<span>${dates[i]}</span>`).join('');
  return `<div role="img" aria-label="${label} — ${format(sum(totals))}"><div class="cols"><div class="cplot">${grid}${graph}${marks}</div></div><div class="xax">${axis}</div></div>
    ${chartTable(label,series.map(s=>s.name),dates.map((d,i)=>[d,...series.map(s=>format(s.values[i]))]))}`;
}

export function keyView({keys,dates,units},key=0,unit=0,day=17) {
  const selected=key?[keys[key-1]]:keys;
  const values=k=>unit?k.input_tokens.map((v,i)=>v+k.output_tokens[i]):k.cents;
  const format=unit?num:usd;
  const series=selected.map(k=>({name:k.name,color:k.color,values:values(k)}));
  const rows=keys.map(k=>`<div class="kr" style="opacity:${selected.includes(k)?1:0.38}">
    <i style="background:${k.color}"></i>${k.name} <em>••${k.last4}</em><b>${format(sum(values(k)))}</b></div>`).join('');
  return {
    total:format(sum(series.map(s=>sum(s.values)))),
    chart:plot(dates,series,units[unit],format,false,day)+'<div class="kl">'+rows+'</div>',
    daily:['cents','requests','input_tokens','output_tokens'].map((k,i)=>(i?num:usd)(sum(selected.map(s=>s[k][day]))))
  };
}
