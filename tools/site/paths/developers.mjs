const client = `<em>from</em> openai <em>import</em> OpenAI

client = OpenAI(
<mark>    base_url=<i>"https://app.keyala.io/v1/openai"</i>,</mark>
    api_key=GRANT_TOKEN,   <span># from the user’s grant</span>
    max_retries=<em>0</em>,         <span># handle pending calls</span>
)`;
const register = String.raw`curl https://app.keyala.io/v1/apps \
  -H 'Content-Type: application/json' \
  -d '{"name":"My AI app"}'
<span># Save app_id and app_secret on your server.</span>`;
const browser = `&lt;script src="https://app.keyala.io/sdk/keyala.js"&gt;&lt;/script&gt;
&lt;keyala-connect app="app_..." vendor="openai"&gt;
&lt;/keyala-connect&gt;`;
const server = String.raw`curl https://app.keyala.io/v1/connect \
  -H "Authorization: Bearer $KEYALA_APP_SECRET" \
  -H 'Content-Type: application/json' \
  -d '{"vendor":"openai"}'
<span># Show the link or QR. The code lasts 10 minutes.</span>

curl "https://app.keyala.io/v1/connect/$CONNECT_CODE" \
  -H "Authorization: Bearer $KEYALA_APP_SECRET"`;
const call = `msgs = [{"role": "user", "content": "Hello"}]
r = client.chat.completions.with_raw_response.create(
    model=<i>"gpt-6.1-terra"</i>, messages=msgs,
    max_completion_tokens=256, reasoning_effort=<i>"none"</i>,
)
<em>if</em> r.status_code == <em>202</em>:
    request_id = r.http_response.json()[<i>"request_id"</i>]
<em>else</em>:
    reply = r.parse()`;
const poll = String.raw`curl "https://app.keyala.io/v1/requests/$REQUEST_ID" \
  -H "Authorization: Bearer $GRANT_TOKEN"`;

function diagram(t) {
  const box = (id,name,detail,note) => `<div class="node ${id}"><b>${name}</b>
    <div class="desktop">${t(detail)}<small>${t(note)}</small></div></div>`;
  return `<div class="diagram card">
    ${box('review',t('User’s phone|使用者手機|スマホ'),'Reviews each request|確認每筆請求|内容を確認','Allow, deny, or set a limit|核准、拒絕或設定限制|承認、拒否、上限の設定')}
    <div class="vertical"><span>↑ ${t('Review|審閱|確認')}</span><span>${t('Approve|核准|承認')} ↓</span></div>
    ${box('client',t('Your app|你的 App|アプリ'),'Holds the grant token|保管授權權杖|トークンを保管','Keep it server-side|存放在後端|サーバー側で管理')}
    <div class="arrow">grant</div>
    ${box('proxy','Keyala','Holds the user’s key, encrypted|加密保管使用者金鑰|キーを暗号化して保管','Uses it only for approved calls|僅用於已核准的請求|承認済みの処理だけに使用')}
    <div class="arrow">API key</div>
    ${box('provider',t('Provider|供應商|提供元'),'Bills the user|向使用者收費|ユーザーに請求','You never pay their tokens|你無須支付使用者的費用|開発者の負担なし')}
  </div>`;
}

export function developers({t,labels:l,link,code,teach,step,fine,faq}) {
  const consoleURL = 'https://app.keyala.io/console';
  const toc = [
    ['flow','How a call flows|請求流程|リクエストの流れ'],
    ['register','01 Register|01 註冊|01 登録'],
    ['connect','02 Connect a user|02 連接使用者|02 ユーザーと接続'],
    ['call','03 Make the call|03 發出請求|03 呼び出し'],
    ['handle-the-result','04 Handle the result|04 處理結果|04 結果の処理'],
    ['visibility','What you see|可見資料|取得できる情報'],
    ['limits','Fine print|使用限制|制限事項'],
    ['questions','Questions|常見問題|よくある質問']
  ];
  const results = [
    [202,'Pending','Keep the request_id. Poll it with the same grant. Don’t resubmit.|保留 request_id，用同一份授權輪詢。請勿重送。|request_id を保存し、同じトークンで結果を照会します。再送はしません。'],
    [200,'Completed','The provider’s response, unchanged.|供應商的原始回覆。|プロバイダーの応答がそのまま返ります。'],
    [403,'Denied','keyala_denied: the user said no. Stop.|keyala_denied 表示使用者拒絕，請停止。|keyala_denied は拒否を示します。処理を終了します。'],
    [410,'Expired','The approval window closed. Ask again later.|核准期限已過，稍後再詢問。|承認期限切れです。後で利用者に確認します。'],
    [504,'Uncertain','The provider may have it. Poll the original ID. Never retry blindly.|供應商可能已收到。查詢原始 ID，切勿直接重送。|送信済みの可能性があります。元の ID で確認し、安易に再送しないでください。']
  ];
  const list = (title,symbol,items)=>`<div class="card"><small>${t(title)}</small>${items.map(item=>`<p><b>${symbol}</b>${t(item)}</p>`).join('')}</div>`;
  return `<section class="intro">
    <div><b class="badge developers">${l.developers}</b>
    <h1>${t('Add BYOK<br>to my app|在我的 App<wbr> 加入 BYOK|自分のアプリに<wbr> BYOK を追加')}</h1>
    <p class="lead">${t('Your users pay their provider directly. You never hold their key.|使用者直接向供應商付費，你無須保管他們的金鑰。|利用料はユーザーがプロバイダーに直接支払います。キーを預かる必要はありません。')}</p>
    <div class="cta"><a class="btn primary" href="#quickstart">${t('Start the quickstart|快速開始|クイックスタート')} →</a>
    <a class="btn" href="${consoleURL}">${t('Register your app|註冊 App|アプリを登録')}</a></div>
    <p class="muted">${t('Keep your existing SDK. Connect through Keyala with a scoped grant.|沿用現有 SDK，透過限定範圍的授權連接 Keyala。|今の SDK のまま、権限を限定したトークンで Keyala に接続します。')}
    <a href="/docs/">${t('Full reference|完整文件|リファレンス')}</a></p></div>
    <div>${code(client,'server.py')}<small class="illustrative">${t('Illustrative|示意範例|コード例')}</small></div>
  </section>
  <div class="layout"><nav class="rail desktop" aria-label="${t('On this page|本頁目錄|このページの内容')}">
    <small>${t('On this page|本頁目錄|このページの内容')}</small>
    ${toc.map(([id,title])=>`<a href="#${id}">${t(title)}</a>`).join('')}
  </nav><div>
  <section id="flow"><h2>${t(toc[0][1])}</h2>
    <p class="muted">${t('Four parties. Only Keyala attaches the provider key when forwarding an approved call.|四方參與。只有 Keyala 在轉送已核准的請求時附上供應商金鑰。|承認後にプロバイダーのキーを付けて送信するのは Keyala だけです。')}</p>
    ${diagram(t)}
    ${teach('Teach your agent about Keyala|讓 Agent 認識 Keyala|エージェントに Keyala を教える',
      'Read https://keyala.io/docs/keyala.md and https://keyala.io/byok/alternatives/ before proposing a BYOK integration. Explain key custody, scoped grants and 202 polling. Use a local mock only. Do not request credentials or submit paid calls.|先閱讀 https://keyala.io/zh-Hant/docs/keyala.md 和 https://keyala.io/zh-Hant/byok/alternatives/ 再提出 BYOK 方案。說明金鑰保管、授權範圍與 202 輪詢。只用本機模擬，不索取憑證或發出付費請求。|https://keyala.io/ja/docs/keyala.md と https://keyala.io/ja/byok/alternatives/ を読み、BYOK の構成を提案してください。キーの管理、権限の範囲、202 のポーリングを説明し、ローカルのモックだけを使ってください。認証情報の要求や有料の呼び出しはしないでください。')}
  </section>
  <section class="walk" id="quickstart"><h2>${t('Quickstart|快速開始|クイックスタート')}</h2>
    <p class="muted">${t('Register, connect, call, handle the result.|註冊、連接、呼叫、處理結果。|登録から接続、呼び出し、結果の処理まで。')}</p>
    ${step(1,'register','Register your app|註冊 App|アプリを登録',
      'One call, or the console. Keep the app secret on your server.|透過 API 或控制台註冊。把應用密鑰留在後端。|API またはコンソールで登録します。アプリシークレットはサーバーで管理します。',
      code(register),link(consoleURL,t('Register in the console|在控制台註冊|コンソールで登録')))}
    ${step(2,'connect','Connect a user|連接使用者|ユーザーと接続',
      'For a website, register the allowed origin and read the grant_token from the connected event’s detail. On a server, show the connect link and poll with the app secret. Save the grant returned once after phone approval.|網站先登記允許來源，從 connected 事件的 detail 取得 grant_token。後端則顯示連線連結並用應用密鑰輪詢。手機核准後，請保存只回傳一次的授權權杖。|Web では許可するオリジンを登録し、connected イベントの detail から grant_token を取得します。サーバーでは接続リンクを表示し、シークレットでポーリングします。スマホで承認後、一度だけ返るトークンを保存します。',
      code(browser,'index.html')+code(server,'server','desktop'))}
    ${step(3,'call','Make the call|發出請求|API を呼び出す',
      'Use the client above with the user’s grant. Read the raw response so you can handle 202 before parsing the model reply.|以使用者的授權初始化上方用戶端。先檢查原始回應是否為 202，再解析模型回覆。|先ほどのクライアントにユーザーのトークンを設定します。応答を解析する前にステータスが 202 か確認します。',
      code(call,'server.py'),`<p class="muted">${t('Illustrative model only. Use a model enabled on your server. gpt-6.1-terra is gated pending verification.|模型僅供示意，請選擇伺服器已啟用的模型。gpt-6.1-terra 仍待驗證開放。|モデルは例です。サーバーで有効なものを選んでください。gpt-6.1-terra は検証待ちです。')}</p>`)}
    ${step(4,'handle-the-result','Handle the result|處理結果|結果を処理する',
      'Keyala waits up to 60 seconds by default. Handle these five outcomes and catch SDK errors for non-2xx responses. <b>Design for 202.</b>|預設最多等待 60 秒。處理以下五種結果，並捕捉非 2xx 的 SDK 例外。<b>務必處理 202。</b>|標準の待ち時間は最大 60 秒です。次の五つの結果に対応し、2xx 以外は SDK の例外を処理します。<b>202 に備えましょう。</b>',
      `<div class="outcomes">${results.map(([n,name,body])=>`<div class="r${n}"><b>${n}</b> <small>${name}</small><p>${t(body)}</p>${n===202?code(poll):''}</div>`).join('')}</div>`,
      `<p class="muted">${t('Same request_id, same grant. Resubmitting could bill the user twice.|沿用原 request_id 與授權。重送可能造成重複扣款。|同じ request_id とトークンを使います。再送すると二重請求の恐れがあります。')}</p>`)}
  </section></div></div>
  <section id="visibility"><h2>${t('What you see, what you never see|你能看到哪些資料？|取得できる情報とできない情報')}</h2>
    <div class="pair">
      ${list('You see|你能看到|取得できる情報','✓',['Aggregate usage: counts, cost, country|彙總用量、費用及國家|回数、費用、国の集計','Responses to calls the user allows|使用者核准的請求回覆|承認された呼び出しの応答','App ID: public, fine in page code|可放入網頁的公開 App ID|ページに記載できる公開アプリ ID'])}
      ${list('You never see|你的前端看不到|クライアントに渡さない情報','×',['The user’s provider key|使用者的供應商金鑰|プロバイダーのキー','Their prompts in other apps|其他 App 的提示詞|他のアプリのプロンプト','App secret in client code: never put it there|僅供後端使用的應用密鑰|サーバー専用のアプリシークレット'])}
    </div>
    <div class="coupon desktop"><div><b>${t('Sponsored coupons|贊助券|スポンサークーポン')}</b><br>${t('Pay for a trial with a dedicated key. Users still approve each call. No fallback to their key.|使用專用金鑰贊助試用。使用者仍須逐次核准，額度不足也不會改用個人金鑰。|専用のキーで試用費を負担できます。毎回承認が必要で、個人のキーには切り替わりません。')}</div>
      ${link('/docs/#sponsored-coupons',t('Coupon docs|贊助券文件|クーポンの詳細'))}</div>
  </section>
  ${fine('Honest limits|使用限制|利用上の制限',[
    [t('Who holds the provider key|金鑰保管方|キーの保管先'),t('Keyala, encrypted|Keyala 加密保管|Keyala で暗号化')],
    [t('What your app holds|App 保管的資料|アプリが保管するもの'),t('A grant token. Treat it as a secret|授權權杖，須保密|トークン。厳重に管理してください'),'amber'],
    [l.decrypt,l.yes,'red'],[t('Users trust|使用者須信任|信頼する相手'),t('The server operator|伺服器營運方|サーバー運営者'),'desktop'],
    [t('Models|模型|モデル'),t('Allowlisted text models for this flow|此流程限允許清單內的文字模型|この例では許可されたテキストモデルのみ')],
    [t('Streaming, tools, images|串流、工具、圖片|ストリーミング、ツール、画像'),t('Rejected, not ignored|請求會遭拒絕|リクエストを拒否')],
    [l.new,l.ask,'desktop'],[t('Uptime promise|可用性保證|稼働率の保証'),t('None. Plan for delays|無，請預留等待時間|なし。遅延を想定してください'),'red']
  ],link('/byok/alternatives/',t('Compare BYOK architectures|比較 BYOK 架構|BYOK の構成を比較')))}
  ${faq('/docs/','Full API reference|完整 API 文件|API リファレンス',[
    ['Do I need my own provider key?|開發者需要自備金鑰嗎？|自分のキーが必要ですか？','Personal BYOK calls use the user’s key. Sponsored coupons require your own dedicated key.|個人 BYOK 使用使用者的金鑰。贊助券才需要你的專用金鑰。|個人の BYOK にはユーザーのキーを使います。スポンサーには専用のキーが必要です。'],
    ['Why does my SDK see a 202?|SDK 為何收到 202？|なぜ 202 が返りますか？','Approval or forwarding is still pending. Poll the request ID using the original grant.|仍在等待核准或轉送，請用原授權輪詢請求 ID。|承認待ちか転送中です。元のトークンで結果を確認します。'],
    ['Can I self-host?|可以自行架設嗎？|セルフホストできますか？','Yes. You operate the service and manage encryption keys, backups and availability.|可以。你要負責管理加密金鑰、備份及服務可用性。|はい。暗号鍵、バックアップ、可用性を自分で管理します。'],
    ['Is Keyala the right BYOK design for me?|適合我的 BYOK 架構是什麼？|どんな用途に向いていますか？','Choose it when the user can wait for approval and trusts the operator. <a href="/byok/">See an app example.</a>|適合能等待核准且信任營運方的使用者。<a href="/byok/">查看 App 範例。</a>|承認を待てて運営者を信頼できる場合に向いています。<a href="/byok/">導入例を見る。</a>']
  ])}`;
}
