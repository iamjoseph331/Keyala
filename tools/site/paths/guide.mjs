const icons = {
  phone:'M7 2h10v20H7z M10 19h4',
  key:'M10 14a4 4 0 1 1-8 0 4 4 0 0 1 8 0M9 11l10-10m-4 4 4 4m-7-1 3 3',
  settings:'M2 5h12m4 0h4M2 12h4m4 0h12M2 19h12m4 0h4M18 5a2 2 0 1 1-4 0 2 2 0 1 1 4 0M10 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0M18 19a2 2 0 1 1-4 0 2 2 0 1 1 4 0',
  cost:'M4 6a8 3 0 1 0 16 0 8 3 0 1 0-16 0v12a8 3 0 0 0 16 0V6M4 12a8 3 0 0 0 16 0',
  lock:'M4 10h16v11H4z M7 10V7a5 5 0 0 1 10 0v3',
  stop:'M5 22V3h14l-3 5 3 5H5'
};
const icon = name => `<svg class="icon" aria-hidden="true" viewBox="0 0 24 24"><path d="${icons[name]}"/></svg>`;

export function guide({t,part,labels:l,link,step,fine,faq}) {
  const app = 'Flashcards';
  const prompt = 'Make 10 beginner Japanese flashcards about food.';
  const phone = (interactive) => `<div class="device">
    ${interactive?'':part('face')}
    <div lang="en">
      <div class="bar"><span>Inbox</span>Review request</div>
      <div class="app"><b>FC</b><div>${app}<small>OpenAI &middot; gpt-6.1-terra</small></div></div>
      <strong>$0.0101</strong>Estimated cost<div class="caption">What it sends</div>
      <p>${prompt}</p><div class="lock">${icon('lock')} Key shared with app <b>Never</b></div>
    </div>
    ${interactive?part('actions'):'<div class="mock-buttons"><span>Deny</span><span>Allow</span></div>'}
  </div>`;
  const notes = [
    ['Which app|哪個 App|アプリ名','The name the developer chose.|由開發者命名。|開発者が付けた名前です。'],
    ['Estimated cost|預估費用|概算費用','Shown before you approve.|核准前即可確認。|承認前に確認できます。'],
    ['What it sends|送出內容|送信内容','The exact text.|即將送出的完整文字。|送信する文章の全文です。'],
    ['Your decision|由你決定|あなたの判断','Nothing runs until you tap.|等你核准才執行。|承認するまで実行しません。']
  ].map(([title,line])=>`<li><b>${t(title)}</b> ${t(line)}</li>`).join('');
  const apps = [
    ['IP','Interview Prepper','https://iamjoseph331.github.io/interview_prepper/','Mock interviews, graded.|模擬面試與評分。|模擬面接と採点。','A graded session makes several calls.|每次評分練習需呼叫多次。|採点付きの練習では複数回呼び出します。'],
    ['RT','Resume Tailor','/examples/resume-tailor/','Fit a resume to a job post.|依職缺調整履歷。|求人に合わせて履歴書を調整。','Shows its cost ceiling before each job.|執行前顯示費用上限。|実行前に費用の上限を表示します。'],
    ['FC',app,'/examples/flashcards/','A deck on any topic.|自選主題做字卡。|好きなテーマで単語カードを作成。','One gpt-6.1-terra call per deck.|每組字卡呼叫一次 gpt-6.1-terra。|一組につき gpt-6.1-terra を一回呼び出します。'],
    ['DR','Daily Reflection','/examples/daily-reflection/','A few lines, a gentle reply.|寫幾句話，收到溫暖回覆。|短い日記にやさしい返信。','Each message is one call you approve.|每則訊息都要核准一次。|メッセージごとに一回承認します。']
  ];
  const controls = [
    ['settings','Ask each time|每次詢問|毎回確認','Every new connection starts here.|新連線預設逐次詢問。|新しい接続の初期設定です。'],
    ['cost','Count or budget|次數或預算|回数または予算','Allow a number of calls, or spend up to an amount.|指定可呼叫次數或金額上限。|回数か金額に上限を設定します。'],
    ['lock','Revoke an app|撤銷 App 授權|アプリの許可を取り消す','It loses access. Your key and history stay.|停止該 App 存取，保留金鑰和紀錄。|キーと履歴を残してアクセスを止めます。'],
    ['stop','Stop all|全部停止|すべて停止','Every app loses access. Unsent requests are denied.|停止所有 App 存取，拒絕尚未送出的請求。|全アプリのアクセスを止め、未送信の依頼を拒否します。']
  ];
  const mock = body => `<div class="backdrop desktop" lang="en"><span class="image-label">Image</span>${body}</div>`;
  return `<section class="intro">
    <div><b class="badge people">${l.people}</b>
    <h1>${t('Use AI apps with<wbr> my own key|用自己的金鑰<wbr>使用 AI App|自分のキーで<wbr>AI アプリを使う')}</h1>
    <p class="lead">${t('Connect an app, check what it sends, then decide on your phone.|連接 App，確認它要送出的內容，再用手機決定是否核准。|アプリを接続し、送信内容を確認してからスマホで承認するか決めます。')}</p>
    <div class="needs"><small>${t('You need|開始前請準備|必要なもの')}</small>
      <p>${icon('phone')}${t('An iPhone or Android phone|一支 iPhone 或 Android 手機|iPhone または Android スマートフォン')}</p>
      <p>${icon('key')}${t('An API key from OpenAI, Anthropic, Gemini, xAI or OpenRouter. ChatGPT and Claude subscriptions don’t include API credit.|OpenAI、Anthropic、Gemini、xAI 或 OpenRouter 的 API 金鑰。ChatGPT 和 Claude 訂閱不含 API 額度。|OpenAI、Anthropic、Gemini、xAI、OpenRouter のいずれかの API キー。ChatGPT や Claude のサブスクリプションに API 利用料は含まれません。')}</p>
      <p>${icon('settings')}${l.limit}</p>
    </div>${part('join')}${part('release')}
    <a class="jump" href="#s3">${t('Already installed? Connect an app ↓|已安裝？連接 App ↓|インストール済みならアプリを接続 ↓')}</a></div>
    <div class="annotated desktop"><span class="image-label">Image</span>${phone(false)}<ol>${notes}</ol></div>
  </section>
  <section class="walk"><h2>${t('Your first approval|第一次核准|初めての承認')}</h2>
  ${step(1,'s1','Join the test|加入測試|テストに参加',
    'Joining and installing are two steps. iPhone: open the TestFlight invitation. Android: the form asks for an invite. Install from the invitation when it arrives.|申請與安裝分成兩步。iPhone 請開啟 TestFlight 邀請。Android 請先填表申請，收到邀請後再安裝。|申し込みとインストールは別です。iPhone では TestFlight の招待を開きます。Android ではフォームで参加を申し込み、招待が届いてからインストールします。',
    mock('<div class="card wait"><small>Android test / Status</small><p>✓　Form sent</p><p>②　Waiting for your invitation</p><p>③　Install from the invitation</p>The form doesn’t install anything.</div>'))}
  ${step(2,'s2','Add your key|新增金鑰|キーを追加',
    'Keys › Add a provider. Paste a key, add it from your computer, or connect OpenRouter.|在「金鑰」選擇「新增供應商」。貼上金鑰、從電腦新增，或連接 OpenRouter。|「キー」から「プロバイダーを追加」を選びます。キーを貼り付けるか、パソコンから追加するか、OpenRouter に接続します。',
    mock('<div class="mini"><strong>‹　　 Add a provider</strong><p><b>Paste provider key</b>On this phone</p><p><b>Add from computer</b>Scan a QR, paste on the computer</p><p><b>Connect OpenRouter</b>Sign in, no key to copy</p>Checked without a billable call.</div>'))}
  ${step(3,'s3','Connect an app|連接 App|アプリを接続',
    'On the app’s site, tap <b>Connect with Keyala</b>. Scan the QR, tap the link, or type the KY- code. Check the name matches the page you’re on.|在 App 網站按下 <b>Connect with Keyala</b>，掃描 QR Code、點連結或輸入 KY- 代碼。確認 App 名稱與目前網頁相符。|アプリのサイトで <b>Connect with Keyala</b> を押します。QR コード、リンク、KY- で始まるコードのいずれかを使い、サイトとアプリの名前が一致するか確認します。',
    mock('<div class="mini"><strong>‹　　 Review connection</strong><div class="app"><b>FC</b><div>Flashcards<small>Unverified / name chosen by the developer</small></div></div><div class="lock">Provider<b>OpenAI</b></div><div class="lock">Access<b>Ask each time</b></div><div class="mock-buttons"><span>Deny</span><span>Connect</span></div></div>'),
    `<p class="muted">${t('A first connection always asks each time.|首次連線一律逐次詢問。|初回の接続では毎回承認を求めます。')}</p>`)}
  ${step(4,'s4','Approve or deny|核准或拒絕|承認または拒否',
    'Each request shows the app, the model, the text and an estimate. Try it here.|每筆請求都會顯示 App、模型、文字與預估費用。在這裡試試看。|アプリ、モデル、送信する文章、概算費用を確認します。ここで試してみましょう。',
    `<div class="demo" aria-label="${t('Example approval request|核准請求示例|承認リクエストの例')}"><span class="image-label">Image</span>${phone(true)}${part('slip').replaceAll('$0.0056','$0.0101').replaceAll('$0.0016','$0.0032')}</div>`,
    `<ol class="mobile">${notes}</ol><p class="muted">${t('A real approval may cost money. Your provider bills you.|核准真實請求可能產生費用，由供應商向你收費。|実際に承認するとプロバイダーから料金を請求される場合があります。')}</p>
    <a class="btn" href="/examples/flashcards/">${t('Try Flashcards|試用 Flashcards|Flashcards を試す')} →</a><br>
    ${link('/guide/full/#s4',t('No request arrived?|沒收到請求？|リクエストが届かない場合'))}`)}
  </section>
  <section><h2>${t('Try it now|立即試用|今すぐ試す')}</h2>
    <p class="muted">${t('Four example apps, made by Keyala. No sign-up on their side.|Keyala 提供四個範例 App，無須另外註冊。|Keyala のサンプルアプリは個別の登録なしで試せます。')}</p>
    <div class="four">${apps.map(([id,name,href,sub,info])=>`<div class="example"><b>${id}</b><h3>${name}</h3><p class="desktop">${t(sub)}</p><code>${t(info)}</code>${link(href,t('Open|開啟|開く'))}</div>`).join('')}</div>
  </section>
  <section id="s5"><h2>${t('You’re in charge|由你掌控|権限を管理する')}</h2>
    <div class="four">${controls.map(([sym,title,body])=>`<div class="control">${icon(sym)}<h3>${t(title)}</h3>${t(body)}</div>`).join('')}</div>
    <p class="notice">${icon('stop')}${t('Stopping access ends future calls. A request already sent can still finish.|停止存取後無法再發出新請求，已送出的請求仍可能完成。|停止後は新しい呼び出しができません。送信済みの処理は完了する場合があります。')}</p>
  </section>
  ${fine('What happens to your key|你的金鑰如何使用|キーの取り扱い',[
    [l.see,l.none,'green'],[l.get,l.token],[l.keep,l.days],
    [t('Who bills you|誰收費|請求元'),t('Your provider|你的供應商|プロバイダー'),'desktop'],[l.fee,'$0.00','green'],
    [t('Cost on the phone|手機顯示金額|スマホの金額'),t('An estimate, not an invoice|預估金額，實際以帳單為準|概算額。請求額とは異なります'),'desktop'],
    [l.decrypt,l.yes,'red'],[l.advice,l.limit,'amber']
  ],`<span>${l.personal}</span>`)}
  <div id="s9">${faq('/guide/full/','Read the full user guide|閱讀完整使用指南|利用ガイドを読む',[
    ['Who pays?|誰付費？|支払うのは誰ですか？','Your provider bills you for personal calls. A sponsored coupon bills the sponsor.|個人請求由供應商向你收費，贊助券則由贊助者付費。|通常はプロバイダーからあなたに請求されます。クーポン利用時はスポンサーが支払います。'],
    ['What does the app developer see?|開發者看得到什麼？|開発者に何が見えますか？','Their app can read the text it sends and the reply. It never receives your provider key.|App 能讀取它送出的內容與回覆，不會取得供應商金鑰。|アプリが送った文章とその応答を読めます。プロバイダーのキーは渡りません。'],
    ['What if my phone is offline?|手機離線怎麼辦？|スマホがオフラインのときは？','Reconnect and open Inbox. Pending requests expire if you do not decide in time.|恢復連線後開啟收件匣。若未及時核准，請求會過期。|再接続して受信トレイを開きます。期限までに承認しないと失効します。'],
    ['I lost my phone.|手機遺失了怎麼辦？|スマホをなくしたら？','Revoke the keys at your provider and secure your sign-in account.|請先在供應商端撤銷金鑰，並保護登入帳戶。|プロバイダー側でキーを無効にし、ログインアカウントを保護してください。'],
    ['How do I delete everything?|如何刪除帳號和資料？|アカウントとデータを削除するには？','See the <a href="/account-deletion/">account deletion guide</a> for steps and retention limits.|請查看<a href="/account-deletion/">刪除帳號指南</a>的步驟與資料保留期限。|手順と保存期間は<a href="/account-deletion/">アカウント削除ガイド</a>をご覧ください。']
  ])}
  <div class="legacy">${['OpenRouter|OpenRouter|OpenRouter','History and costs|紀錄與費用|履歴と費用','Account safety|帳戶安全|アカウントの安全'].map((title,i)=>`<a id="s${i+6}" href="/guide/full/#s${i+6}">${t(title)} →</a>`).join('')}</div></div>`;
}
