const brief = '/agents/keyala-for-agents.md';
const install = `brew tap iamjoseph331/keyala
brew trust --cask iamjoseph331/keyala/keyala-agent
brew install --cask keyala-agent`;
const pair = 'keyala-agent pair --vendor gemini';
const setup = 'Set up Keyala for me using https://keyala.io/agents/keyala-for-agents.md. Stop before keyala-agent pair. I’ll run it myself.|請依 https://keyala.io/agents/keyala-for-agents.md 幫我設定 Keyala。在執行 keyala-agent pair 前停止，配對由我親自操作。|https://keyala.io/agents/keyala-for-agents.md に従って Keyala を設定してください。keyala-agent pair の実行前に止めてください。ペアリングは自分で行います。';

function terminal(t,part) {
  const prompt = 'We retry a payment after a timeout. What could go wrong?';
  return `<div class="demo session" aria-label="${t('Example agent request|Agent 請求示例|エージェントの依頼例')}">
    <div class="transcript" lang="en">
      <div>● ● ●　claude — ~/payments</div>
      <p><em>you ›</em> Ask Gemini to review this retry plan.</p>
      <p>● I’ll send one question through Keyala.</p>
      <blockquote>keyala_submit gemini-3.6-flash<br>max_tokens 230 / est. $0.0021<br>“${prompt}”</blockquote>
      <div role="status" aria-live="polite" aria-atomic="true">
        <div data-state="idle">Waiting for your phone…</div>
        <div data-state="allowed" hidden><b>Gemini ›</b> The first payment may have succeeded. Reuse the same idempotency key.<br><b>Claude Code ›</b> I’ll check the original payment and add an idempotency check before retrying.</div>
        <div data-state="denied" hidden>Denied. Nothing sent to Gemini. Cost $0.00.</div>
      </div>
    </div>
    <div class="device"><div lang="en">
      <div class="bar"><span>Inbox</span>Review request</div>
      <div class="app"><b>CC</b><div>Claude Code<small>Gemini &middot; gemini-3.6-flash</small></div></div>
      <strong>$0.0021</strong>Estimated cost<div class="caption">What it sends</div>
      <p>${prompt}</p></div>${part('actions')}
    </div>
  </div>`;
}

export function agents({lang,t,labels:l,part,link,teach,code,step,fine,faq}) {
  const permissions = [
    ['Starts at|預設權限|初期設定','Ask each time|每次詢問|毎回確認'],
    ['You can allow|可設定|設定できる上限','A count, or a budget|次數或預算|回数または予算'],
    ['Trust mode|信任模式|信頼モード','Refused for agents|Agent 不適用|エージェントでは利用不可'],
    ['Connection lasts|連線期限|有効期間','24 hours by default|預設 24 小時|標準で 24 時間'],
    ['Per call|每次呼叫|一回あたり','Up to US$0.50 estimated|預估最多 US$0.50|概算で最大 US$0.50'],
    ['Waiting at once|同時等待|同時に保留できる数','Up to 3 requests|最多 3 筆|最大 3 件']
  ];
  const flow = [['Check permission|確認權限|権限を確認','keyala_status'],['Ask|提問|質問','keyala_submit'],
    ['Review|審閱|確認',t('on your phone|在手機上|スマホで')],['Collect|取得結果|結果を取得','keyala_get']];
  return `<section class="intro">
    <div><b class="badge agents">${l.agents}</b>
    <h1>${t('Give my coding agent a second opinion|讓程式 Agent<wbr> 取得第二意見|開発エージェントに<wbr>別の意見を')}</h1>
    <p class="lead">${t('Claude Code or Codex asks another model to review a decision. You approve each call on your phone.|讓 Claude Code 或 Codex 請另一個模型複查決策。每次呼叫由你在手機上核准。|Claude Code や Codex が別のモデルに判断の見直しを依頼します。スマホで一件ずつ承認できます。')}</p>
    <div class="cta"><a class="btn primary" href="#setup">${t('Set up on macOS|在 macOS 設定|macOS で設定')} →</a>
    <a class="btn" href="${brief}">${t('Read the agent guide|閱讀 Agent 指南|エージェントガイド')}</a></div>
    ${teach('Set up with your AI agent|讓 AI Agent 協助設定|AI エージェントで設定',setup,t('Copy instructions|複製指示|手順をコピー'))}</div>
    ${terminal(t,part)}
  </section>
  <section class="walk" id="setup"><h2>${t('Set up in four steps|四步完成設定|設定の 4 ステップ')}</h2>
  ${step(1,'install','Install on macOS|在 macOS 安裝|macOS にインストール',
    'Signed and notarized. Homebrew adds the tap, trusts the cask, then installs it.|安裝檔已簽署並通過公證。依序加入 Homebrew tap、信任 cask，再安裝。|署名・公証済みです。Homebrew で tap を追加し、cask を信頼してからインストールします。',
    code(install),`<p class="availability">${t('You also need the <a href="https://apps.apple.com/app/id6838141240">Keyala iPhone app</a> with your provider key saved in it.|另需 <a href="https://apps.apple.com/app/id6838141240">Keyala iPhone App</a>，並先存入供應商金鑰。|<a href="https://apps.apple.com/app/id6838141240">Keyala の iPhone アプリ</a>にプロバイダーのキーを登録しておいてください。')}</p>`)}
  ${step(2,'pair','Pair with your phone|與手機配對|スマホとペアリング',
    'Run it in your own terminal. Enter the code on your phone within 10 minutes. Verify the account and key before pressing Enter. The connection lasts 24 hours by default.|請自己在終端機操作。10 分鐘內在手機輸入代碼，核對帳戶與金鑰後按 Enter。連線預設為 24 小時。|ご自身のターミナルで実行します。10 分以内にスマホでコードを入力し、アカウントとキーを確認して Enter を押します。接続は標準で 24 時間です。',
    `<p class="muted">${t('Connects to app.keyala.io. For a self-hosted server, add --server with its URL.|預設連線至 app.keyala.io。自架伺服器請加上 --server 與網址。|app.keyala.io に接続します。自分で立てたサーバーを使う場合は --server で URL を指定します。')}</p>${code(pair)}`,
    `<p class="muted">${t('Never paste an API key into chat.|請勿將 API 金鑰貼進對話。|チャットに API キーを貼らないでください。')}</p>`)}
  ${step(3,'client','Add it to your client|加入你的工具|クライアントに追加',
    'Register the server with the client you use.|在你使用的工具中註冊 MCP 伺服器。|お使いのクライアントに MCP サーバーを登録します。',
    `<small>Claude Code</small>${code('claude mcp add keyala -- keyala-agent mcp')}
    <small>Codex</small>${code('codex mcp add keyala -- keyala-agent mcp')}
    <p class="muted">${t('Or use the plugin for your client. Pick one method per client.|也可以使用對應的外掛。每個工具只選一種方式。|プラグインも使えます。クライアントごとにどちらか一方を選びます。')}</p>
    <details class="plugins"><summary>${t('Plugin commands|外掛安裝指令|プラグインのコマンド')}</summary>
      ${code("claude plugin marketplace add 'iamjoseph331/Keyala#keyala-agent-v0.1.0' --sparse .claude-plugin sdk/agent-mcp/plugin\nclaude plugin install keyala@keyala",'Claude Code')}
      ${code("codex plugin marketplace add iamjoseph331/Keyala --ref keyala-agent-v0.1.0 --sparse .claude-plugin --sparse sdk/agent-mcp/plugin\ncodex plugin add keyala@keyala",'Codex')}
    </details>`)}
  ${step(4,'workflow-'+lang,'Ask for a second opinion|請另一個模型複查|別の意見を聞く',
    'Ask in plain words. Read the exact text on your phone, then Allow or Deny. The answer lands in the same conversation.|用平常說話的方式提問。在手機確認全文後核准或拒絕。結果會回到原本的對話。|普段の言葉で質問します。スマホで全文を確認し、承認か拒否を選びます。回答は同じ会話に届きます。',
    `<ol class="sequence">${flow.map(([label,value])=>`<li><b>${t(label)}</b><code>${value}</code></li>`).join('')}</ol>`)}
  </section>
  <section><h2>${t('How permission works|授權如何運作|権限の仕組み')}</h2>
  <p class="muted">${t('Revoke any time from the phone. A request already being sent can’t be recalled.|隨時可在手機撤銷授權。已開始送出的請求無法撤回。|スマホでいつでも取り消せます。送信が始まった依頼は取り消せません。')}</p>
  <div class="pair"><div class="card rules">${permissions.map(([k,v])=>`<p><span>${t(k)}</span><b>${t(v)}</b></p>`).join('')}</div>
  <div class="card contract desktop">
    <small>${t('For agents / The contract|Agent 呼叫規則|エージェントの呼び出し仕様')}</small>
    ${link(brief,t('Plain-text brief|純文字指南|テキスト版'))}
    <pre>keyala_status   ${t('check before asking|先確認權限|権限を確認')}
keyala_submit   ${t('one bounded text call|一次文字請求|テキストを一回送信')}
keyala_get      ${t('same request_id until done|沿用 request_id|同じ request_id で照会')}</pre>
    <b>pending</b>　${t('keep the request_id and poll|保留 request_id 並輪詢|同じ ID で照会')}<br>
    <b>denied / expired</b>　${t('stop and tell the human|停止並通知使用者|停止して利用者に報告')}<br>
    <b>uncertain</b>　${t('stop. Never retry blindly|停止，請勿直接重試|停止。安易に再送しない')}
  </div></div></section>
  ${fine('Honest boundaries|授權界線|権限の範囲',[
    [t('Agents that see your key|能看到金鑰的 Agent|キーが見えるエージェント'),l.none,'green'],
    [t('What the agent holds|Agent 保管的資料|エージェントが持つもの'),t('A grant. Still a credential|授權權杖，仍須保密|認証情報となるトークン'),'amber'],
    [t('What gets sent to the AI provider|送給 AI 供應商的內容|AI 提供元に届くもの'),t('The request you authorize|你授權的請求|許可したリクエスト')],
    [t('Who bills you|收費方|請求元'),t('Your provider|你的供應商|プロバイダー'),'desktop'],
    [l.estimate,t('Not an invoice|非實際帳單|請求額とは異なります'),'desktop'],
    [l.decrypt,l.yes,'red'],[t('Input|輸入|入力'),t('Text only. No streaming or tools|純文字，不支援串流或工具|テキストのみ。ストリーミングとツールは非対応'),'desktop']
  ],link('/developers/',l['developers.link']))}
  ${faq('/agents/api-keys/','Direct HTTPS guide|直接使用 HTTPS|HTTPS での呼び出し',[
    ['Does my whole workspace get shared?|整個工作區都會被分享嗎？|作業フォルダー全体が送信されますか？','Keyala forwards the submitted request. Check for file contents or secrets in the prompt before approving.|Keyala 轉送的是提交的請求。核准前請檢查提示詞是否含有檔案內容或機密。|Keyala が転送するのは送信された依頼です。承認前にファイルの内容や秘密情報が含まれていないか確認してください。'],
    ['Do I approve every call?|每筆請求都要核准嗎？|毎回承認しますか？','Yes by default. A count or budget can allow later calls automatically within limits. Trust mode is unavailable.|預設逐筆核准。設定次數或預算後，範圍內可自動核准。Agent 不支援信任模式。|初期設定では毎回承認します。回数や金額の範囲で自動承認もできます。信頼モードは使えません。'],
    ['Which providers?|支援哪些供應商？|対応するプロバイダーは？','OpenAI, OpenRouter and Gemini. xAI awaits validation. Check keyala_status for allowed models.|OpenAI、OpenRouter 與 Gemini。xAI 尚待驗證。用 keyala_status 確認可用模型。|OpenAI、OpenRouter、Gemini です。xAI は検証待ちです。利用可能なモデルは keyala_status で確認します。'],
    ['Why does the connection end?|連線為何會結束？|なぜ接続が切れますか？','A grant can expire or be revoked. Check its expiry before you pair again.|授權可能到期或遭撤銷。重新配對前請先確認期限。|期限切れや取り消しが考えられます。再接続の前に期限を確認してください。'],
    ['Building an app for other people?|要為其他人開發 App？|ほかの人向けのアプリを作るには？','Use a registered app and a separate grant for each user.|註冊 App，為每位使用者取得獨立授權。|アプリを登録して利用者ごとに許可を取得します。']
  ])}`;
}

export function keys({t,labels:l,link,code,fine}) {
  const stages = [
    ['Pair outside chat|在對話外配對|チャットの外で接続',
      'Your local client starts pairing. Show the code to the human, who chooses a key on their phone. Keep connect_secret private.|本機用戶端開始配對。讓使用者在手機確認代碼並選擇金鑰，妥善保管 connect_secret。|ローカルクライアントで接続を開始します。利用者がスマホでコードを確認してキーを選びます。connect_secret は非公開にします。',
      'POST /v1/agent/connect\n{"vendor":"openai","client_label":"Local reviewer"}'],
    ['Verify the grant|核對授權|権限を確認',
      'Poll with the pairing secret. Claim grant_token once, then verify the masked account, key, models, limits and expires_at using the grant.|用配對密鑰輪詢，領取僅回傳一次的 grant_token。再用權杖確認遮罩帳戶、金鑰、模型、限制與 expires_at。|ペアリング用の秘密情報で照会し、一度だけ返る grant_token を保存します。トークンでアカウント、キー、モデル、制限、expires_at を確認します。',
      'GET /v1/connect/{code}\nAuthorization: Bearer {connect_secret}\n\nGET /v1/agent/grant\nAuthorization: Bearer {grant_token}'],
    ['Submit one text request|送出一筆文字請求|一件だけ送信',
      'Choose an allowed model and a new Idempotency-Key per task. Bound the output. The MCP equivalent is keyala_status followed by keyala_submit.|選擇允許的模型，每個新任務使用新的 Idempotency-Key，限制輸出長度。MCP 對應操作是先用 keyala_status，再用 keyala_submit。|許可されたモデルを選び、処理ごとに新しい Idempotency-Key と出力上限を設定します。MCP では keyala_status の後に keyala_submit を使います。',
      'POST /v1/openai/chat/completions\nAuthorization: Bearer {grant_token}\nContent-Type: application/json\nIdempotency-Key: {operation_id}\nX-Keyala-Wait: 0\n\n{"model":"MODEL_FROM_GRANT","max_tokens":230,\n "messages":[{"role":"user","content":"Review this retry plan: retry a timed-out payment."}]}'],
    ['Collect the same request|取回同一筆結果|同じ依頼の結果を取得',
      'For 202 pending, ask for phone review and poll using the same grant and request_id. Never submit again to check progress. Stop on denied, expired or uncertain. A provider may already have processed an uncertain request.|收到 202 pending 時請使用者在手機審閱，以原授權和 request_id 查詢，切勿重送。遇到 denied、expired 或 uncertain 就停止。結果不明時，供應商可能已處理請求。|202 pending ならスマホで確認を依頼し、同じトークンと request_id で照会します。再送せず、denied、expired、uncertain では停止します。結果が不明でも処理済みの可能性があります。',
      'GET /v1/requests/{request_id}\nAuthorization: Bearer {grant_token}\n\n# MCP\nkeyala_get(request_id="req_demo")']
  ];
  return `<section class="intro">
    <div><b class="badge agents">${l.agents}</b>
    <h1>${t('How can an agent call an API without my key?|如何讓 Agent<wbr> 呼叫 API，<wbr>又不交出金鑰？|キーを渡さずに<wbr> API を呼ぶには？')}</h1>
    <p class="lead">${t('Keep the provider key in Keyala. A local client stores a limited grant so the model can request a call without seeing either credential.|將供應商金鑰存入 Keyala，由本機用戶端保管有限授權。模型可提出請求，無須取得任一憑證。|プロバイダーのキーは Keyala に、権限を限定したトークンはローカルクライアントに保存します。モデルにはどちらも渡さずに依頼できます。')}</p>
    <div class="cta"><a class="btn primary" href="/agents/#setup">${l['agents.link']} →</a><a class="btn" href="${brief}">${t('HTTPS reference|HTTPS 文件|HTTPS 仕様')}</a></div>
    <p class="availability">${t('Send the example requests over HTTPS to app.keyala.io.|以下範例透過 HTTPS 傳送至 app.keyala.io。|以下の例では、app.keyala.io に HTTPS で送信します。')}</p></div>
    <div class="card rules">${[
      ['Provider key|供應商金鑰|プロバイダーのキー','Keyala server|Keyala 伺服器|Keyala サーバー'],
      ['Grant token|授權權杖|トークン','Local client|本機用戶端|ローカルクライアント'],
      ['First approval|首次核准|初回の承認','Your phone|你的手機|スマホ'],
      ['Default lifetime|預設期限|標準の有効期間','24 hours|24 小時|24 時間']].map(([k,v])=>`<p><span>${t(k)}</span><b>${t(v)}</b></p>`).join('')}</div>
  </section>
  <section class="walk"><h2>${t('One review over HTTPS|用 HTTPS 完成一次複查|HTTPS でレビューを依頼する')}</h2>
    ${stages.map(([title,body,sample],i)=>`<div class="station"><div class="instruction"><small>No. 0${i+1}</small><div><h3>${t(title)}</h3>${t(body)}</div></div><div class="visual">${code(sample,'HTTPS')}</div></div>`).join('')}
  </section>
  ${fine('Protect both credentials|保護兩種憑證|二つの認証情報を守る',[
    [l.decrypt,l.yes,'red'],[t('Prompts and logs|提示詞與日誌|プロンプトとログ'),t('No keys or grants|不含金鑰或權杖|キーやトークンを含めない'),'amber'],
    [t('For app developers|開發 App|アプリ開発者向け'),'<a href="/byok/">BYOK</a>']
  ],link('/byok/alternatives/',t('Compare BYOK architectures|比較 BYOK 架構|BYOK の構成を比較')))}`;
}
