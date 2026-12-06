package io.keyala.android

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource

enum class Text(val resource: Int) {
    Requests(R.string.requests), Apps(R.string.apps), Keys(R.string.keys), Settings(R.string.settings),
    Welcome(R.string.welcome), Tagline(R.string.tagline), Google(R.string.google_sign_in), Passkey(R.string.passkey_sign_in),
    OperatorLogin(R.string.operator_login), Username(R.string.username), Password(R.string.password), SignIn(R.string.sign_in),
    Server(R.string.server), Save(R.string.save), Cancel(R.string.cancel), Close(R.string.close), Refresh(R.string.refresh),
    Pending(R.string.pending), History(R.string.history), Empty(R.string.empty), Scan(R.string.scan_qr), EnterCode(R.string.enter_code), Review(R.string.review),
    Payload(R.string.payload), Response(R.string.response), Estimate(R.string.estimate), Actual(R.string.actual), Purged(R.string.purged),
    Allow(R.string.allow), Deny(R.string.deny), Once(R.string.once), Count(R.string.count), Budget(R.string.budget), Trust(R.string.trust), Ask(R.string.ask),
    Amount(R.string.amount), Policy(R.string.policy), Revoke(R.string.revoke), Edit(R.string.edit), Vendor(R.string.vendor), Billing(R.string.billing), Model(R.string.model),
    AddKey(R.string.add_key), ApiKey(R.string.api_key), Delete(R.string.delete), OpenRouter(R.string.openrouter_connect),
    KeyPrivacy(R.string.key_privacy), NoKeyFallback(R.string.no_key_fallback), Route(R.string.route_openrouter), RouteHint(R.string.route_hint),
    DeviceAuth(R.string.device_auth), Account(R.string.account), Passkeys(R.string.passkeys), AddPasskey(R.string.add_passkey),
    FreshIdentity(R.string.fresh_identity), WebPassword(R.string.web_password), PasswordHint(R.string.password_hint),
    StopAll(R.string.stop_all), StopAllHint(R.string.stop_all_hint), RevokeSessions(R.string.revoke_sessions), Logout(R.string.logout),
    DeleteAccount(R.string.delete_account), DeleteHint(R.string.delete_hint), ConfirmDelete(R.string.confirm_delete),
    Confirm(R.string.confirm), ConfirmHint(R.string.confirm_hint), Phishing(R.string.phishing_warning), Unverified(R.string.unverified_app),
    Origin(R.string.origin), Expires(R.string.expires), FirstGrant(R.string.first_grant), Claim(R.string.claim), ConfirmKey(R.string.confirm_key),
    EnrollmentHint(R.string.enrollment_hint), CurrentKey(R.string.current_key), CandidateKey(R.string.candidate_key),
    WebLogin(R.string.web_login), Browser(R.string.browser), Country(R.string.country), WebLoginHint(R.string.web_login_hint),
    More(R.string.load_more), Error(R.string.error), Okay(R.string.okay), Status(R.string.status), OAuthHint(R.string.oauth_hint),
    ServerHint(R.string.server_hint), LoginPending(R.string.login_pending), ConnectedApps(R.string.connected_apps), TrustHint(R.string.trust_hint),
    Offline(R.string.offline_hint), RouteSummary(R.string.route_summary), Notifications(R.string.notifications), NotificationHint(R.string.notification_hint),
    InvalidAmount(R.string.invalid_amount), AppName(R.string.app_name)
}
@Composable fun t(text: Text): String = stringResource(text.resource)
