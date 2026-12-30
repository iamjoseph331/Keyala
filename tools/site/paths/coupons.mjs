function ticket({tr,labels,part,example}) {
  const row = (title,value) => `<div class="kc"><span>${tr(title)}</span><b>${value}</b></div>`;
  const go = (state,label) => `<button data-go="${state}" hidden>${label}</button>`;
  const result = (used) => `<div class="ts drop" data-ticket="${used?'used':'denied'}" hidden>
    ${row('Draft a welcome email',used?'$0.0053':'$0.00')}
    ${used?row('Paid by','Paperplane'):row('Sent to OpenAI',tr('No'))}
    <div class="rowb"><b class="${used?'yes':'no'}">${used?'✓ '+labels.approved:labels.denied}</b>${go('new',labels.replay)}</div></div>`;
  return `<div class="stage"><div class="blob"></div><div class="tick" aria-live="polite" aria-atomic="true">
    ${part('face')}<div class="tt"><div class="rowb"><b class="tile">PP</b><div><b>Paperplane</b><br>OpenAI / gpt-6.1-terra</div>${example}</div>
    <div class="amt">$1.00</div><p>${tr('of AI, paid by the app')}</p><p hidden>${tr('left on this coupon')}</p></div>
    <div class="ts" data-ticket="new">${row('Your API key',tr('Not needed'))}${row('Valid',tr('7 days after claim'))}${go('claimed',tr('Claim coupon'))}</div>
    <div class="ts drop" data-ticket="claimed" hidden>${row('Draft a welcome email','$0.0056')}<span>${tr('Estimated cost')}</span>
    <div class="acts">${go('denied',tr('Deny'))}${go('used',tr('Allow'))}</div></div>
    ${result(true)}${result(false)}</div></div>`;
}

function budget({tr,group,example}) {
  const choice = (key,title,values,index) => `<div><b>${tr(title)}</b>
    <span data-fallback>${values[index]}</span>${group(key,tr(title),values,index)}</div>`;
  return `<section id="budget"><h2>${tr('Set the budget')}</h2>
    <div class="plan"><div class="plc">
      ${choice('each','Each coupon',['$1','$2','$5'],0)}
      ${choice('budget','Total budget',['$10','$20','$50'],1)}
      <div aria-live="polite" aria-atomic="true"><div class="big">20</div>${tr('people can try your app')}</div>
    </div><div class="pls">${example}<div class="sheet" aria-hidden="true">${'<span class="mt">$1</span>'.repeat(20)}</div>
      <div class="plr"><div><b>$20</b><span>${tr('in coupons')}</span></div>
      <div><b>1</b><span>${tr('per account')}</span></div><div><b>${tr('7 days')}</b><span>${tr('then unused money returns')}</span></div></div>
    </div></div></section>`;
}

function steps({tr}) {
  // Decorative square pattern, deliberately not a real redemption code.
  const qr = Array.from({length:21*21},(_,i)=> {
    const x=i%21, y=Math.floor(i/21);
    const d=Math.min(...[[3,3],[17,3],[3,17]].map(([a,b])=>Math.max(Math.abs(x-a),Math.abs(y-b))));
    return (d<=4 ? d===3||d<=1 : Math.sin(i*i)>0) ? `M${x} ${y}h1v1h-1Z` : '';
  }).join('');
  const items=[
    ['Create','Pick a model, a budget and a dedicated key.',[['Model','gpt-6.1-terra'],['Each','$1'],['Budget','$20']].map(([k,v])=>`<div class="kvl">${tr(k)}<b>${v}</b></div>`).join('')],
    ['Share','One link or QR code for everyone.',`<svg viewBox="0 0 21 21" width="96"><path d="${qr}"/></svg>`],
    ['They claim','No API key. One tap on the phone.',`<b class="mt">$1</b><b>${tr('Coupon claimed')}</b>`],
    ['They approve','Every call still asks first.',`<div class="rowb">${tr('Welcome email')} <b>$0.0056</b></div><div class="acts"><span>${tr('Deny')}</span><span>${tr('Allow')}</span></div>`]
  ];
  return `<section id="how"><h2>${tr('One link, four steps')}</h2><div class="strip4">${items.map(([name,text,image],i)=>
    `<div class="s4"><small>No. 0${i+1}</small><div class="s4v" aria-hidden="true">${image}</div><h3>${tr(name)}</h3><p>${tr(text)}</p></div>`).join('')}</div></section>`;
}

function report({tr,example,data:{coupon_report:rows}}) {
  return `<section id="report"><h2>${tr('See what it did')}</h2><p class="lead">${tr('Totals only. You never see who claimed or what they wrote.')}</p>
    <div class="panel"><div class="rowb"><b>${tr('Launch week')}</b>${example}</div>
    <div><span class="big">$${rows[0].usd.toFixed(2)}</span> ${tr('spent of $20')}</div>
    <div class="sbar" aria-hidden="true">${rows.map(r=>`<i style="flex:${r.usd};background:${r.color}"></i>`).join('')}</div>
    <div class="lg">${rows.map(r=>`<span><i style="background:${r.color}"></i>${tr(r.label)} <b>$${r.usd.toFixed(2)}</b></span>`).join('')}</div>
    <div class="plr">${['claimed','tried it','used it all'].map((k,i)=>`<div><b>${[14,11,3][i]}</b><span>${tr(k)}</span></div>`).join('')}</div>
    <div class="claim-count" aria-hidden="true">${'<i class="mt"></i>'.repeat(14)}${'<i class="mt o"></i>'.repeat(6)}</div>
    <div class="rowb">${tr('14 of 20 claimed')}<b>${tr('6 left')}</b></div></div></section>`;
}

export function coupons(ctx) {
  const {tr,labels,comparison,terms,store,consoleUrl}=ctx;
  ctx.doors = door => door(1,'dashboard',tr('See how people use my app'),tr('See the dashboard'))+door(1);
  return `<section class="intro"><div><b class="chip">Keyala ${labels.coupons}</b>
    <h1>${tr('Give people')}<span>${tr('a first try.')}</span></h1>
    <p class="lead">${tr('A coupon pays for someone’s first AI calls in your app. They need no API key.')}</p>
    <div class="links"><a class="btn primary" href="${consoleUrl}">${tr('Create a coupon')} →</a><a class="btn" href="${store}">${tr('I have a coupon')}</a></div></div>
    ${ticket(ctx)}</section>${budget(ctx)}${steps(ctx)}${report(ctx)}
    ${comparison('compare','Why not a free trial?',['Coupon','Free trial','Paste a key'],[
      ['User needs a key','+No','+No','-Yes'],['Spend per person','+Fixed','-Your code decides','-Their own bill'],
      ['Approves each call','+Yes','-No','-No'],['Your key in your code','+No','-Yes','+No']
    ])}
    ${terms('Who pays for what',[
      ['Calls made with a coupon','The app owner'],['Billed by','Their AI provider'],['When the coupon runs out','It stops','yes'],
      ['Falls back to your own key','Never','yes'],['Keyala fee','$0.00','yes'],['Works with','OpenAI, Anthropic, OpenRouter'],
      ['Is the budget a hard cap on the bill?','No. Set a limit at the provider too','no']
    ],'Coupons are not credit. They can’t be cashed out.',true)}`;
}
